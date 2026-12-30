use super::safety::{
    clean_directory_contents_with_policy, delete_path_safe_with_policy, measure_path,
    to_extended_path, CleanOutcome, DeleteMode, DeleteSafetyPolicy,
};
use crate::scanner::arena::FileArena;
use ahash::AHashSet;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevArtifactDto {
    pub id: String,
    pub project_name: String,
    pub project_root: String,
    pub artifact_path: String,
    pub artifact_kind: String,
    pub ecosystem: String,
    pub manifest_file: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub last_touched_ts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalDevCacheDto {
    pub id: String,
    pub name: String,
    pub ecosystem: String,
    pub path: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub read_only_info: bool,
    pub note_vi: String,
    pub note_en: String,
}

struct ArtifactRule {
    folder_name: &'static str,
    ecosystem: &'static str,
    required_manifests: &'static [&'static str],
    ext_manifests: &'static [&'static str],
}

const ARTIFACT_RULES: &[ArtifactRule] = &[
    ArtifactRule {
        folder_name: "node_modules",
        ecosystem: "Node.js",
        required_manifests: &["package.json"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: "target",
        ecosystem: "Rust / Maven",
        required_manifests: &["Cargo.toml", "pom.xml"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".next",
        ecosystem: "Next.js",
        required_manifests: &["package.json"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".nuxt",
        ecosystem: "Nuxt",
        required_manifests: &["package.json"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".svelte-kit",
        ecosystem: "SvelteKit",
        required_manifests: &["package.json"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".angular",
        ecosystem: "Angular",
        required_manifests: &["angular.json", "package.json"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".astro",
        ecosystem: "Astro",
        required_manifests: &["package.json"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".turbo",
        ecosystem: "Turborepo",
        required_manifests: &["package.json", "turbo.json"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".vite",
        ecosystem: "Vite",
        required_manifests: &["package.json"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".parcel-cache",
        ecosystem: "Parcel",
        required_manifests: &["package.json"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: "__pycache__",
        ecosystem: "Python",
        required_manifests: &["pyproject.toml", "requirements.txt", "setup.py"],
        ext_manifests: &[".py"],
    },
    ArtifactRule {
        folder_name: ".venv",
        ecosystem: "Python",
        required_manifests: &["pyproject.toml", "requirements.txt", "setup.py", "Pipfile"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: "venv",
        ecosystem: "Python",
        required_manifests: &["pyproject.toml", "requirements.txt", "setup.py"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".pytest_cache",
        ecosystem: "Python",
        required_manifests: &["pyproject.toml", "requirements.txt", "pytest.ini"],
        ext_manifests: &[".py"],
    },
    ArtifactRule {
        folder_name: ".mypy_cache",
        ecosystem: "Python",
        required_manifests: &["pyproject.toml", "requirements.txt", "mypy.ini"],
        ext_manifests: &[".py"],
    },
    ArtifactRule {
        folder_name: ".ruff_cache",
        ecosystem: "Python",
        required_manifests: &["pyproject.toml", "ruff.toml", "requirements.txt"],
        ext_manifests: &[".py"],
    },
    ArtifactRule {
        folder_name: "obj",
        ecosystem: ".NET",
        required_manifests: &[],
        ext_manifests: &[".csproj", ".fsproj", ".vbproj"],
    },
    ArtifactRule {
        folder_name: "bin",
        ecosystem: ".NET",
        required_manifests: &[],
        ext_manifests: &[".csproj", ".fsproj", ".vbproj"],
    },
    ArtifactRule {
        folder_name: ".gradle",
        ecosystem: "Gradle",
        required_manifests: &[
            "build.gradle",
            "build.gradle.kts",
            "settings.gradle",
            "settings.gradle.kts",
        ],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: ".dart_tool",
        ecosystem: "Flutter / Dart",
        required_manifests: &["pubspec.yaml"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: "cmake-build-debug",
        ecosystem: "CMake C/C++",
        required_manifests: &["CMakeLists.txt"],
        ext_manifests: &[],
    },
    ArtifactRule {
        folder_name: "cmake-build-release",
        ecosystem: "CMake C/C++",
        required_manifests: &["CMakeLists.txt"],
        ext_manifests: &[],
    },
];

fn verify_sibling_manifest(parent_dir: &Path, rule: &ArtifactRule) -> Option<String> {
    for &m in rule.required_manifests {
        if parent_dir.join(m).exists() {
            return Some(m.to_string());
        }
    }
    if !rule.ext_manifests.is_empty() {
        if let Ok(rd) = fs::read_dir(to_extended_path(parent_dir)) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let lower = name.to_ascii_lowercase();
                if rule.ext_manifests.iter().any(|ext| lower.ends_with(ext)) {
                    return Some(name);
                }
            }
        }
    }
    None
}

fn read_project_name(parent_dir: &Path, manifest: &str) -> String {
    if manifest.eq_ignore_ascii_case("package.json") {
        if let Ok(raw) = fs::read_to_string(parent_dir.join("package.json")) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(name) = val.get("name").and_then(|v| v.as_str()) {
                    if !name.trim().is_empty() {
                        return name.to_string();
                    }
                }
            }
        }
    } else if manifest.eq_ignore_ascii_case("Cargo.toml") {
        if let Ok(raw) = fs::read_to_string(parent_dir.join("Cargo.toml")) {
            let mut in_package = false;
            for line in raw.lines().take(60) {
                let trimmed = line.trim();
                if trimmed.starts_with('[') {
                    in_package = trimmed == "[package]";
                    continue;
                }
                if in_package {
                    if let Some(rest) = trimmed.strip_prefix("name") {
                        if let Some(eq) = rest.trim().strip_prefix('=') {
                            let clean = eq.trim().trim_matches('"').trim_matches('\'');
                            if !clean.is_empty() {
                                return clean.to_string();
                            }
                        }
                    }
                }
            }
        }
    }
    parent_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| parent_dir.to_string_lossy().into_owned())
}

fn compute_project_last_touched_ts(parent_dir: &Path) -> i64 {
    fn touch_mtime(path: &Path, latest: &mut i64) {
        if let Ok(md) = fs::symlink_metadata(path) {
            if let Ok(m) = md.modified() {
                if let Ok(dur) = m.duration_since(UNIX_EPOCH) {
                    let ts = dur.as_secs() as i64;
                    if ts > *latest {
                        *latest = ts;
                    }
                }
            }
        }
    }

    let mut latest = 0i64;
    // Check Git reflog / index mtimes which reliably reflect recent commits & staging
    let git_dir = parent_dir.join(".git");
    if git_dir.is_dir() {
        touch_mtime(&git_dir.join("index"), &mut latest);
        touch_mtime(&git_dir.join("HEAD"), &mut latest);
        touch_mtime(&git_dir.join("logs").join("HEAD"), &mut latest);
    }

    // Walk up to 2 levels deep (skipping build/artifact dirs) so edits inside `src/` are detected
    let mut stack: Vec<(PathBuf, usize)> = vec![(parent_dir.to_path_buf(), 0)];
    let mut visited_entries = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        if depth > 2 || visited_entries > 400 {
            continue;
        }
        let Ok(rd) = fs::read_dir(to_extended_path(&dir)) else {
            continue;
        };
        for e in rd.flatten() {
            visited_entries += 1;
            if visited_entries > 400 {
                break;
            }
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "node_modules"
                    | "target"
                    | ".next"
                    | ".nuxt"
                    | ".svelte-kit"
                    | ".turbo"
                    | ".vite"
                    | ".angular"
                    | ".astro"
                    | ".venv"
                    | "venv"
                    | ".git"
                    | "__pycache__"
                    | ".gradle"
                    | ".dart_tool"
                    | "dist"
                    | "build"
                    | "obj"
                    | "bin"
                    | "vendor"
            ) {
                continue;
            }
            if let Ok(md) = e.metadata() {
                if let Ok(m) = md.modified() {
                    if let Ok(dur) = m.duration_since(UNIX_EPOCH) {
                        let ts = dur.as_secs() as i64;
                        if ts > latest {
                            latest = ts;
                        }
                    }
                }
                if depth < 2 && md.is_dir() && !md.file_type().is_symlink() {
                    stack.push((e.path(), depth + 1));
                }
            }
        }
    }
    latest
}

/// Instant sub-second dev artifact discovery directly on top of an already-scanned `FileArena` (MFT or Win32)!
pub fn scan_dev_artifacts_from_arena(arena: &FileArena) -> Vec<DevArtifactDto> {
    let mut candidates: Vec<(u32, &'static ArtifactRule)> = Vec::new();
    let mut seen_paths: AHashSet<String> = AHashSet::new();

    for (idx, node) in arena.nodes.iter().enumerate() {
        if idx == 0
            || !node.is_dir()
            || node.is_deleted()
            || node.effective_size(false) < 1024 * 128
        {
            continue;
        }
        let name = arena.node_name(idx as u32);
        let Some(rule) = ARTIFACT_RULES
            .iter()
            .find(|r| r.folder_name.eq_ignore_ascii_case(name))
        else {
            continue;
        };
        let full = arena.full_path(idx as u32);
        let lower = full.to_ascii_lowercase();
        // Skip nested artifacts and OS/global-store internals
        if lower.contains("\\node_modules\\")
            || lower.contains("\\target\\")
            || lower.contains("\\.venv\\")
            || lower.contains("\\venv\\")
            || lower.contains("\\windows\\")
            || lower.contains("\\program files\\")
            || lower.contains("\\program files (x86)\\")
            || lower.contains("\\appdata\\local\\pnpm\\")
        {
            continue;
        }
        if seen_paths.insert(lower) {
            candidates.push((idx as u32, rule));
        }
    }

    let mut out: Vec<DevArtifactDto> = candidates
        .into_par_iter()
        .filter_map(|(nid, rule)| {
            let art_path = PathBuf::from(arena.full_path(nid));
            if fs::symlink_metadata(to_extended_path(&art_path)).is_err() {
                return None;
            }
            let parent = art_path.parent()?;
            let manifest = verify_sibling_manifest(parent, rule)?;
            let node = &arena.nodes[nid as usize];
            let eco = if rule.folder_name == "target" && manifest == "Cargo.toml" {
                "Rust"
            } else if rule.folder_name == "target" && manifest == "pom.xml" {
                "Maven"
            } else {
                rule.ecosystem
            };
            Some(DevArtifactDto {
                id: art_path.to_string_lossy().into_owned(),
                project_name: read_project_name(parent, &manifest),
                project_root: parent.to_string_lossy().into_owned(),
                artifact_path: art_path.to_string_lossy().into_owned(),
                artifact_kind: rule.folder_name.to_string(),
                ecosystem: eco.to_string(),
                manifest_file: manifest,
                size_bytes: node.effective_size(false),
                file_count: node.desc_files as u64,
                last_touched_ts: compute_project_last_touched_ts(parent),
            })
        })
        .collect();

    out.sort_unstable_by_key(|a| Reverse(a.size_bytes));
    out
}

/// Scans user-specified workspace folders directly for manifest-verified build artifacts.
pub fn scan_dev_artifacts_in_roots(roots: &[String]) -> Vec<DevArtifactDto> {
    let mut found: Vec<(PathBuf, PathBuf, &'static ArtifactRule, String)> = Vec::new();
    let mut seen: AHashSet<String> = AHashSet::new();
    let mut stack: Vec<(PathBuf, usize)> = roots
        .iter()
        .map(|r| (PathBuf::from(r), 0usize))
        .filter(|(p, _)| p.exists() && p.is_dir())
        .collect();

    while let Some((dir, depth)) = stack.pop() {
        if depth > 7 {
            continue;
        }
        let Ok(rd) = fs::read_dir(to_extended_path(&dir)) else {
            continue;
        };
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if !ft.is_dir() || ft.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.eq_ignore_ascii_case(".git")
                || name.eq_ignore_ascii_case("$RECYCLE.BIN")
                || name.eq_ignore_ascii_case("System Volume Information")
            {
                continue;
            }
            let child_path = dir.join(&name);
            if let Some(rule) = ARTIFACT_RULES
                .iter()
                .find(|r| r.folder_name.eq_ignore_ascii_case(&name))
            {
                if let Some(manifest) = verify_sibling_manifest(&dir, rule) {
                    let key = child_path.to_string_lossy().to_ascii_lowercase();
                    if seen.insert(key) {
                        found.push((dir.clone(), child_path, rule, manifest));
                    }
                    continue;
                }
            }
            stack.push((child_path, depth + 1));
        }
    }

    let mut out: Vec<DevArtifactDto> = found
        .into_par_iter()
        .map(|(parent, art_path, rule, manifest)| {
            let (file_count, size_bytes) = measure_path(&art_path);
            let eco = if rule.folder_name == "target" && manifest == "Cargo.toml" {
                "Rust"
            } else if rule.folder_name == "target" && manifest == "pom.xml" {
                "Maven"
            } else {
                rule.ecosystem
            };
            DevArtifactDto {
                id: art_path.to_string_lossy().into_owned(),
                project_name: read_project_name(&parent, &manifest),
                project_root: parent.to_string_lossy().into_owned(),
                artifact_path: art_path.to_string_lossy().into_owned(),
                artifact_kind: rule.folder_name.to_string(),
                ecosystem: eco.to_string(),
                manifest_file: manifest,
                size_bytes,
                file_count,
                last_touched_ts: compute_project_last_touched_ts(&parent),
            }
        })
        .collect();

    out.sort_unstable_by_key(|a| Reverse(a.size_bytes));
    out
}

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var(key)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

pub fn scan_global_dev_caches() -> Vec<GlobalDevCacheDto> {
    let home = env_dir("USERPROFILE").unwrap_or_default();
    let local = env_dir("LOCALAPPDATA").unwrap_or_default();
    let roaming = env_dir("APPDATA").unwrap_or_default();

    let cargo_home = env_dir("CARGO_HOME").unwrap_or_else(|| home.join(".cargo"));
    let go_cache = env_dir("GOCACHE").unwrap_or_else(|| local.join("go-build"));
    let go_mod_cache =
        env_dir("GOMODCACHE").unwrap_or_else(|| home.join("go").join("pkg").join("mod"));
    let gradle_home = env_dir("GRADLE_USER_HOME").unwrap_or_else(|| home.join(".gradle"));
    let local_npm = local.join("npm-cache");
    let roaming_npm = roaming.join("npm-cache");
    let local_npm_has_entries = fs::read_dir(&local_npm)
        .ok()
        .and_then(|mut rd| rd.next())
        .is_some();
    let npm_cache = if local_npm_has_entries {
        local_npm
    } else if roaming_npm.exists() {
        roaming_npm
    } else {
        local_npm
    };

    let specs: Vec<(&str, &str, &str, PathBuf, bool, &str, &str)> = vec![
        (
            "cache_npm",
            "npm Cache",
            "Node.js",
            npm_cache,
            false,
            "Bộ đệm gói npm tải về (tự tải lại khi npm install)",
            "Downloaded npm tarball cache (safe to rebuild)",
        ),
        (
            "cache_pnpm",
            "pnpm Global Store",
            "Node.js",
            local.join("pnpm").join("store"),
            true,
            "Chỉ đọc (khuyên chạy `pnpm store prune` để dọn gọn mà không làm hỏng metadata store)",
            "Read-only telemetry (run `pnpm store prune` to cleanly prune unreferenced packages)",
        ),
        (
            "cache_yarn",
            "Yarn Cache",
            "Node.js",
            local.join("Yarn").join("Cache"),
            false,
            "Bộ đệm gói Yarn",
            "Yarn package archive cache",
        ),
        (
            "cache_bun",
            "Bun Install Cache",
            "Bun",
            home.join(".bun").join("install").join("cache"),
            false,
            "Bộ đệm tải gói của Bun runtime",
            "Bun package installation cache",
        ),
        (
            "cache_cargo_reg",
            "Cargo Registry Cache",
            "Rust",
            cargo_home.join("registry").join("cache"),
            false,
            "Các tệp .crate nén trong CARGO_HOME/registry/cache",
            "Compressed .crate archives in CARGO_HOME/registry/cache",
        ),
        (
            "cache_cargo_src",
            "Cargo Registry Extracted Sources",
            "Rust",
            cargo_home.join("registry").join("src"),
            false,
            "Mã nguồn crate đã giải nén (Cargo tự giải nén lại khi build)",
            "Unpacked crate sources in CARGO_HOME/registry/src (auto-extracted on build)",
        ),
        (
            "cache_cargo_git",
            "Cargo Git Checkouts",
            "Rust",
            cargo_home.join("git").join("checkouts"),
            false,
            "Bản clone dependency git cũ của Cargo",
            "Cached Cargo git dependency checkouts",
        ),
        (
            "cache_pip",
            "Python pip Cache",
            "Python",
            local.join("pip").join("cache"),
            false,
            "Bộ đệm wheel & tarball của pip",
            "Python pip wheel and HTTP cache",
        ),
        (
            "cache_uv",
            "Python uv Cache",
            "Python",
            local.join("uv").join("cache"),
            false,
            "Bộ đệm siêu tốc của Astral uv",
            "Astral uv package & wheel cache",
        ),
        (
            "cache_nuget",
            "NuGet Global Packages",
            ".NET",
            home.join(".nuget").join("packages"),
            false,
            "Gói NuGet toàn cục (dotnet restore sẽ tự tải lại khi cần)",
            "Global NuGet packages cache",
        ),
        (
            "cache_gradle",
            "Gradle Caches",
            "Java / Android",
            gradle_home.join("caches"),
            false,
            "Bộ đệm build & dependency của Gradle",
            "Gradle dependency and transform caches",
        ),
        (
            "cache_maven",
            "Maven Local Repository (.m2)",
            "Java / Maven",
            home.join(".m2").join("repository"),
            false,
            "Kho thư viện JAR Maven cục bộ (tự tải lại khi build)",
            "Local Maven JAR repository cache",
        ),
        (
            "cache_go",
            "Go Build Cache (GOCACHE)",
            "Go",
            go_cache,
            false,
            "Bộ đệm biên dịch Go (GOCACHE)",
            "Go compiler build cache (GOCACHE)",
        ),
        (
            "cache_gomod",
            "Go Module Cache (GOMODCACHE)",
            "Go",
            go_mod_cache,
            false,
            "Bộ đệm module Go đã tải về",
            "Downloaded Go module cache (GOMODCACHE)",
        ),
        (
            "cache_huggingface",
            "HuggingFace Hub Cache",
            "AI / ML",
            home.join(".cache").join("huggingface").join("hub"),
            true,
            "Chỉ đọc — chứa trọng số mô hình AI dung lượng lớn (tự kiểm tra trước khi xóa)",
            "Read-only telemetry — large AI model weights (inspect before removing)",
        ),
        (
            "info_ollama",
            "Ollama Local LLM Models",
            "AI / ML",
            home.join(".ollama").join("models"),
            true,
            "Chỉ đọc (khuyên dùng `ollama rm <model>` để gỡ mô hình an toàn)",
            "Read-only telemetry (run `ollama rm <model>` to remove models cleanly)",
        ),
        (
            "info_docker_wsl",
            "Docker Desktop WSL2 Disk",
            "Docker / WSL2",
            local.join("Docker").join("wsl"),
            true,
            "Chỉ đọc (khuyên dùng lệnh `docker system prune` hoặc `wsl --shutdown` để thu gọn VHDX an toàn)",
            "Read-only telemetry (run `docker system prune` to compact VHDX safely)",
        ),
    ];

    let mut out: Vec<GlobalDevCacheDto> = specs
        .into_par_iter()
        .filter(|(_, _, _, p, _, _, _)| !p.as_os_str().is_empty() && p.exists())
        .map(|(id, name, eco, path, ro, note_vi, note_en)| {
            let (file_count, size_bytes) = measure_path(&path);
            GlobalDevCacheDto {
                id: id.to_string(),
                name: name.to_string(),
                ecosystem: eco.to_string(),
                path: path.to_string_lossy().into_owned(),
                size_bytes,
                file_count,
                read_only_info: ro,
                note_vi: note_vi.to_string(),
                note_en: note_en.to_string(),
            }
        })
        .filter(|c| c.size_bytes > 0)
        .collect();

    out.sort_unstable_by_key(|a| Reverse(a.size_bytes));
    out
}

pub fn clean_dev_paths(
    paths: &[String],
    mode: DeleteMode,
    clean_contents_only: bool,
) -> CleanOutcome {
    let mut total = CleanOutcome::default();
    for raw in paths {
        let p = Path::new(raw);
        let res = if clean_contents_only {
            clean_directory_contents_with_policy(
                p,
                mode,
                None,
                None,
                DeleteSafetyPolicy::VerifiedCacheOrArtifact,
            )
        } else {
            delete_path_safe_with_policy(p, mode, DeleteSafetyPolicy::VerifiedCacheOrArtifact)
        };
        match res {
            Ok(sub) => {
                total.items_removed += sub.items_removed;
                total.bytes_reclaimed += sub.bytes_reclaimed;
                total.skipped_locked += sub.skipped_locked;
                total.errors.extend(sub.errors);
            }
            Err(e) => total.errors.push(e),
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_verification_prevents_false_positives() {
        let tmp = tempfile::tempdir().unwrap();
        let rust_proj = tmp.path().join("my_rust_app");
        fs::create_dir_all(rust_proj.join("target").join("debug")).unwrap();
        fs::write(
            rust_proj.join("Cargo.toml"),
            "[dependencies]\nserde = { version = \"1\", name = \"wrong\" }\n[package]\nname = \"my_rust_app\"\n",
        )
        .unwrap();
        fs::write(
            rust_proj.join("target").join("debug").join("app.exe"),
            vec![1u8; 8192],
        )
        .unwrap();

        let random_dir = tmp.path().join("photos");
        fs::create_dir_all(random_dir.join("target")).unwrap();
        fs::write(
            random_dir.join("target").join("vacation.jpg"),
            vec![2u8; 8192],
        )
        .unwrap();

        let results = scan_dev_artifacts_in_roots(&[tmp.path().to_string_lossy().into_owned()]);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].project_name, "my_rust_app");
        assert_eq!(results[0].ecosystem, "Rust");
        assert_eq!(results[0].size_bytes, 8192);
    }
}
