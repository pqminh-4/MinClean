use ahash::AHashMap;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Write;
use std::path::Path;

pub const FLAG_DIR: u16 = 1 << 0;
pub const FLAG_HIDDEN: u16 = 1 << 1;
pub const FLAG_SYSTEM: u16 = 1 << 2;
pub const FLAG_COMPRESSED: u16 = 1 << 3;
pub const FLAG_SPARSE: u16 = 1 << 4;
pub const FLAG_REPARSE: u16 = 1 << 5;
pub const FLAG_HARDLINK_DUP: u16 = 1 << 6;
pub const FLAG_DELETED_IN_SESSION: u16 = 1 << 7;
pub const FLAG_DEV_ARTIFACT: u16 = 1 << 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionStat {
    pub extension: String,
    pub file_count: u64,
    pub total_bytes: u64,
    pub category: u8,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportNodeRow {
    path: String,
    name: String,
    kind: &'static str,
    allocated_bytes: u64,
    logical_bytes: u64,
    files: u32,
    dirs: u32,
    modified_ts: i64,
}

/// Escapes a CSV cell and neutralizes Excel formula injection (`=`, `+`, `-`, `@`, tab/CR).
fn csv_escape_cell(raw: &str) -> String {
    let safe = if raw.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{raw}")
    } else {
        raw.to_string()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanMode {
    NtfsMft,
    Win32Parallel,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCategory {
    Folder = 0,
    Code = 1,
    Build = 2,
    Video = 3,
    Image = 4,
    Archive = 5,
    Executable = 6,
    Document = 7,
    Other = 8,
}

#[derive(Debug, Clone, Copy)]
pub struct FileNode {
    pub parent: u32,
    pub first_child: u32,
    pub next_sibling: u32,
    pub name_offset: u32,
    pub name_len: u16,
    pub flags: u16,
    pub category: u8,
    pub hardlink_count: u8,
    pub logical_size: u64,
    pub allocated_size: u64,
    pub modified_ts: i64,
    pub desc_files: u32,
    pub desc_dirs: u32,
}

impl FileNode {
    #[inline]
    pub fn is_dir(&self) -> bool {
        (self.flags & FLAG_DIR) != 0
    }

    #[inline]
    pub fn is_deleted(&self) -> bool {
        (self.flags & FLAG_DELETED_IN_SESSION) != 0
    }

    /// Unified size metric for both visualization and statistics:
    /// - Logical mode: always returns `logical_size`.
    /// - Allocated mode: returns `allocated_size`; falls back to `logical_size` ONLY for tiny
    ///   non-sparse NTFS resident files (<4KB) so sparse 0-cluster files (e.g. `$BadClus`, sparse VHDX)
    ///   never inflate disk usage!
    #[inline]
    pub fn effective_size(&self, use_logical: bool) -> u64 {
        if use_logical {
            self.logical_size
        } else if self.allocated_size > 0 {
            self.allocated_size
        } else if !self.is_dir() && (self.flags & FLAG_SPARSE) == 0 && self.logical_size < 4096 {
            self.logical_size
        } else {
            0
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub root_path: String,
    pub scan_mode: ScanMode,
    pub elapsed_ms: u64,
    pub total_files: u32,
    pub total_dirs: u32,
    pub total_logical_bytes: u64,
    pub total_allocated_bytes: u64,
    pub root_node_id: u32,
    pub category_bytes: [u64; 9],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BreadcrumbItem {
    pub id: u32,
    pub name: String,
}

pub fn classify_name(name: &str, is_dir: bool) -> (FileCategory, bool) {
    if is_dir {
        let lower = name.to_ascii_lowercase();
        let is_dev = matches!(
            lower.as_str(),
            "node_modules"
                | "target"
                | ".next"
                | ".nuxt"
                | ".svelte-kit"
                | ".turbo"
                | ".parcel-cache"
                | ".vite"
                | ".angular"
                | ".astro"
                | "__pycache__"
                | ".venv"
                | "venv"
                | ".pytest_cache"
                | ".mypy_cache"
                | ".ruff_cache"
                | ".gradle"
                | ".dart_tool"
                | "obj"
                | "bin"
                | "cmake-build-debug"
                | "cmake-build-release"
        );
        return (
            if is_dev {
                FileCategory::Build
            } else {
                FileCategory::Folder
            },
            is_dev,
        );
    }

    let ext = match name.rfind('.') {
        Some(pos) if pos + 1 < name.len() => &name[pos + 1..],
        _ => return (FileCategory::Other, false),
    };

    let cat = match ext.to_ascii_lowercase().as_str() {
        "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "py" | "go" | "java" | "kt" | "cs"
        | "cpp" | "cc" | "c" | "h" | "hpp" | "swift" | "rb" | "php" | "vue" | "svelte" | "html"
        | "css" | "scss" | "json" | "toml" | "yaml" | "yml" | "xml" | "sql" | "sh" | "ps1"
        | "bat" | "md" | "dart" | "zig" => FileCategory::Code,

        "pdb" | "obj" | "o" | "rlib" | "rmeta" | "d" | "pyc" | "pyo" | "class" | "map"
        | "tsbuildinfo" | "cache" | "tmp" | "log" | "bak" | "dmp" => FileCategory::Build,

        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "flv" | "m4v" | "mp3" | "wav" | "flac"
        | "ogg" | "aac" | "m4a" | "opus" => FileCategory::Video,

        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" | "tif" | "tiff"
        | "psd" | "ai" | "fig" | "blend" | "fbx" | "glb" | "gltf" | "raw" | "heic" | "avif" => {
            FileCategory::Image
        }

        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "zst" | "bz2" | "iso" | "img" | "vhd"
        | "vhdx" | "vmdk" | "qcow2" | "wim" | "esd" | "cab" => FileCategory::Archive,

        "exe" | "dll" | "msi" | "msix" | "sys" | "so" | "dylib" | "pak" | "vpk" | "bin" | "dat"
        | "appx" => FileCategory::Executable,

        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "csv" | "parquet"
        | "db" | "sqlite" | "sqlite3" | "epub" | "rtf" => FileCategory::Document,

        _ => FileCategory::Other,
    };

    (cat, false)
}

pub struct FileArena {
    pub root_path: String,
    pub scan_mode: ScanMode,
    pub fallback_reason: Option<String>,
    pub elapsed_ms: u64,
    /// Monotonic counter incremented on in-place mutations (`mark_deleted`) so UI caches invalidate cleanly.
    pub generation: u64,
    pub nodes: Vec<FileNode>,
    pub name_pool: Vec<u8>,
    /// CSR sorted child node ids (sorted descending by effective allocated size then logical size)
    pub children_sorted: Vec<u32>,
    /// Per-node (start_idx, len) into `children_sorted`
    pub child_ranges: Vec<(u32, u32)>,
    pub category_bytes: [u64; 9],
}

impl FileArena {
    pub fn with_capacity(root_path: String, scan_mode: ScanMode, est_nodes: usize) -> Self {
        let mut arena = Self {
            root_path: root_path
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_string(),
            scan_mode,
            fallback_reason: None,
            elapsed_ms: 0,
            generation: 1,
            nodes: Vec::with_capacity(est_nodes),
            name_pool: Vec::with_capacity(est_nodes.saturating_mul(18)),
            children_sorted: Vec::new(),
            child_ranges: Vec::new(),
            category_bytes: [0u64; 9],
        };
        let display_root = if arena.root_path.len() == 2 && arena.root_path.ends_with(':') {
            format!("{}\\", arena.root_path)
        } else {
            arena.root_path.clone()
        };
        arena.push_root(&display_root);
        arena
    }

    pub fn is_drive_root(&self) -> bool {
        self.root_path.len() == 2 && self.root_path.ends_with(':')
    }

    fn push_root(&mut self, display_name: &str) {
        let offset = self.name_pool.len() as u32;
        self.name_pool.extend_from_slice(display_name.as_bytes());
        self.nodes.push(FileNode {
            parent: u32::MAX,
            first_child: u32::MAX,
            next_sibling: u32::MAX,
            name_offset: offset,
            name_len: display_name.len().min(u16::MAX as usize) as u16,
            flags: FLAG_DIR,
            category: FileCategory::Folder as u8,
            hardlink_count: 1,
            logical_size: 0,
            allocated_size: 0,
            modified_ts: 0,
            desc_files: 0,
            desc_dirs: 0,
        });
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn add_node(
        &mut self,
        parent: u32,
        name: &str,
        flags: u16,
        logical_size: u64,
        allocated_size: u64,
        modified_ts: i64,
        hardlink_count: u8,
    ) -> u32 {
        let id = self.nodes.len() as u32;
        let offset = self.name_pool.len() as u32;
        let bytes = name.as_bytes();
        let len = bytes.len().min(u16::MAX as usize);
        self.name_pool.extend_from_slice(&bytes[..len]);

        let is_dir = (flags & FLAG_DIR) != 0;
        let (cat, is_dev) = classify_name(name, is_dir);
        let final_flags = if is_dev {
            flags | FLAG_DEV_ARTIFACT
        } else {
            flags
        };

        let prev_first = if (parent as usize) < self.nodes.len() {
            let p = &mut self.nodes[parent as usize];
            let old = p.first_child;
            p.first_child = id;
            old
        } else {
            u32::MAX
        };

        self.nodes.push(FileNode {
            parent,
            first_child: u32::MAX,
            next_sibling: prev_first,
            name_offset: offset,
            name_len: len as u16,
            flags: final_flags,
            category: cat as u8,
            hardlink_count: hardlink_count.max(1),
            logical_size,
            allocated_size,
            modified_ts,
            desc_files: 0,
            desc_dirs: 0,
        });
        id
    }

    #[inline]
    pub fn node_name(&self, id: u32) -> &str {
        let Some(n) = self.nodes.get(id as usize) else {
            return "";
        };
        let start = n.name_offset as usize;
        let end = start + n.name_len as usize;
        self.name_pool
            .get(start..end)
            .and_then(|s| std::str::from_utf8(s).ok())
            .unwrap_or("")
    }

    pub fn full_path(&self, id: u32) -> String {
        if id == 0 || (id as usize) >= self.nodes.len() {
            return if self.is_drive_root() {
                format!("{}\\", self.root_path)
            } else {
                self.root_path.clone()
            };
        }
        let mut parts: Vec<&str> = Vec::with_capacity(12);
        let mut cur = id;
        let mut guard = 0;
        while cur != 0 && cur != u32::MAX && (cur as usize) < self.nodes.len() && guard < 256 {
            parts.push(self.node_name(cur));
            cur = self.nodes[cur as usize].parent;
            guard += 1;
        }
        let mut out = String::with_capacity(self.root_path.len() + parts.len() * 14);
        out.push_str(&self.root_path);
        for part in parts.iter().rev() {
            if !out.ends_with('\\') {
                out.push('\\');
            }
            out.push_str(part);
        }
        out
    }

    /// O(depth) Unicode case-insensitive path lookup directly on the arena tree (zero full scans!).
    pub fn find_node_by_path(&self, target_path: &str) -> Option<u32> {
        let cleaned = target_path
            .trim()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase();
        let root_norm = self.root_path.trim_end_matches('\\').to_lowercase();
        if cleaned == root_norm {
            return Some(0);
        }
        let prefix = format!("{root_norm}\\");
        let remainder = cleaned.strip_prefix(&prefix)?;
        let mut cur = 0u32;
        for seg in remainder.split('\\').filter(|s| !s.is_empty()) {
            let mut next = None;
            for &cid in self.children_of(cur) {
                if !self.nodes[cid as usize].is_deleted()
                    && self.node_name(cid).to_lowercase() == seg
                {
                    next = Some(cid);
                    break;
                }
            }
            cur = next?;
        }
        Some(cur)
    }

    /// Aggregates disk usage and file counts by file extension inside the `root_id` subtree.
    pub fn extension_stats(&self, root_id: u32, use_logical: bool) -> Vec<ExtensionStat> {
        let Some(root) = self.nodes.get(root_id as usize) else {
            return Vec::new();
        };
        if root.is_deleted() {
            return Vec::new();
        }
        let mut map: AHashMap<String, (u64, u64, u8)> = AHashMap::with_capacity(256);
        let mut stack = vec![root_id];
        while let Some(u) = stack.pop() {
            for &cid in self.children_of(u) {
                let Some(cn) = self.nodes.get(cid as usize) else {
                    continue;
                };
                if cn.is_deleted() {
                    continue;
                }
                if cn.is_dir() {
                    stack.push(cid);
                } else {
                    let sz = cn.effective_size(use_logical);
                    if !use_logical && (cn.flags & FLAG_HARDLINK_DUP) != 0 {
                        continue;
                    }
                    let name = self.node_name(cid);
                    let ext = match name.rsplit_once('.') {
                        Some((stem, e)) if !stem.is_empty() && !e.is_empty() && e.len() <= 16 => {
                            format!(".{}", e.to_lowercase())
                        }
                        _ => "(no ext)".to_string(),
                    };
                    let entry = map.entry(ext).or_insert((0, 0, cn.category));
                    entry.0 = entry.0.saturating_add(1);
                    entry.1 = entry.1.saturating_add(sz);
                }
            }
        }

        let mut stats: Vec<ExtensionStat> = map
            .into_iter()
            .map(
                |(extension, (file_count, total_bytes, category))| ExtensionStat {
                    extension,
                    file_count,
                    total_bytes,
                    category,
                },
            )
            .collect();
        stats.sort_unstable_by(|a, b| {
            b.total_bytes
                .cmp(&a.total_bytes)
                .then_with(|| b.file_count.cmp(&a.file_count))
                .then_with(|| a.extension.cmp(&b.extension))
        });
        stats
    }

    /// Exports the `root_id` subtree (up to `max_rows` largest entries, or all if `None`) to UTF-8 CSV with BOM.
    pub fn export_subtree_csv(
        &self,
        root_id: u32,
        out_path: &Path,
        max_rows: Option<usize>,
    ) -> Result<usize, String> {
        let rows = self.collect_export_rows(root_id, max_rows);
        let mut f = std::fs::File::create(out_path)
            .map_err(|e| format!("Failed creating CSV export file: {e}"))?;
        // Write UTF-8 BOM so Excel opens Vietnamese paths cleanly
        f.write_all(&[0xEF, 0xBB, 0xBF])
            .map_err(|e| format!("CSV write error: {e}"))?;
        writeln!(
            f,
            "Path,Name,Kind,AllocatedBytes,LogicalBytes,Files,Dirs,ModifiedUnixTs"
        )
        .map_err(|e| format!("CSV header write error: {e}"))?;

        for r in &rows {
            writeln!(
                f,
                "{},{},{},{},{},{},{},{}",
                csv_escape_cell(&r.path),
                csv_escape_cell(&r.name),
                r.kind,
                r.allocated_bytes,
                r.logical_bytes,
                r.files,
                r.dirs,
                r.modified_ts
            )
            .map_err(|e| format!("CSV row write error: {e}"))?;
        }
        Ok(rows.len())
    }

    /// Exports the `root_id` subtree to structured JSON.
    pub fn export_subtree_json(
        &self,
        root_id: u32,
        out_path: &Path,
        max_rows: Option<usize>,
    ) -> Result<usize, String> {
        let rows = self.collect_export_rows(root_id, max_rows);
        let count = rows.len();
        let file = std::fs::File::create(out_path)
            .map_err(|e| format!("Failed creating JSON export file: {e}"))?;
        let writer = std::io::BufWriter::new(file);
        serde_json::to_writer_pretty(writer, &rows)
            .map_err(|e| format!("JSON export serialization error: {e}"))?;
        Ok(count)
    }

    fn collect_export_rows(&self, root_id: u32, max_rows: Option<usize>) -> Vec<ExportNodeRow> {
        let Some(root) = self.nodes.get(root_id as usize) else {
            return Vec::new();
        };
        if root.is_deleted() {
            return Vec::new();
        }
        let mut rows = Vec::with_capacity(1024);
        let mut stack = vec![root_id];
        let limit = max_rows.unwrap_or(200_000);
        while let Some(u) = stack.pop() {
            let n = &self.nodes[u as usize];
            if n.is_deleted() {
                continue;
            }
            rows.push(ExportNodeRow {
                path: self.full_path(u),
                name: self.node_name(u).to_string(),
                kind: if n.is_dir() { "dir" } else { "file" },
                allocated_bytes: n.effective_size(false),
                logical_bytes: n.logical_size,
                files: if n.is_dir() { n.desc_files } else { 1 },
                dirs: n.desc_dirs,
                modified_ts: n.modified_ts,
            });
            if rows.len() >= limit {
                break;
            }
            if n.is_dir() {
                let children = self.children_of(u);
                for &cid in children.iter().rev() {
                    stack.push(cid);
                }
            }
        }
        rows
    }

    pub fn breadcrumbs(&self, id: u32) -> Vec<BreadcrumbItem> {
        let mut chain = Vec::with_capacity(10);
        let mut cur = id;
        let mut guard = 0;
        while cur != u32::MAX && (cur as usize) < self.nodes.len() && guard < 256 {
            chain.push(BreadcrumbItem {
                id: cur,
                name: self.node_name(cur).to_string(),
            });
            if cur == 0 {
                break;
            }
            cur = self.nodes[cur as usize].parent;
            guard += 1;
        }
        chain.reverse();
        chain
    }

    /// Iterative BFS level-order bottom-up aggregation + parallel CSR child sorting.
    /// Zero recursion -> immune to stack overflow on deeply nested directories.
    pub fn finalize(&mut self, elapsed_ms: u64) {
        self.elapsed_ms = elapsed_ms;
        let n = self.nodes.len();
        if n == 0 {
            return;
        }

        // 1. Collect cycle-safe BFS traversal order starting from root (0)
        let mut order: Vec<u32> = Vec::with_capacity(n);
        let mut queue: VecDeque<u32> = VecDeque::with_capacity(1024);
        let mut visited: Vec<bool> = vec![false; n];
        visited[0] = true;
        queue.push_back(0);

        let mut child_counts: Vec<u32> = vec![0u32; n];
        let mut valid_edges: Vec<(u32, u32)> = Vec::with_capacity(n);
        let mut cat_bytes = [0u64; 9];

        while let Some(u) = queue.pop_front() {
            order.push(u);
            let mut c = self.nodes[u as usize].first_child;
            let mut cnt = 0u32;
            let mut sibling_guard = 0usize;
            while c != u32::MAX && (c as usize) < n && sibling_guard < n {
                sibling_guard += 1;
                if !visited[c as usize] {
                    visited[c as usize] = true;
                    // Guarantee parent link matches BFS tree parent for bottom-up rollup
                    self.nodes[c as usize].parent = u;
                    cnt += 1;
                    valid_edges.push((u, c));
                    let cn = &self.nodes[c as usize];
                    if cn.is_dir() {
                        queue.push_back(c);
                    } else {
                        if (cn.flags & FLAG_HARDLINK_DUP) == 0 {
                            let cidx = (cn.category as usize).min(8);
                            let sz = cn.effective_size(false);
                            cat_bytes[cidx] = cat_bytes[cidx].saturating_add(sz);
                        }
                        order.push(c);
                    }
                }
                c = self.nodes[c as usize].next_sibling;
            }
            child_counts[u as usize] = cnt;
        }
        self.category_bytes = cat_bytes;

        // 2. Bottom-up size & count rollup
        for &idx in order.iter().rev() {
            if idx == 0 {
                continue;
            }
            let node = self.nodes[idx as usize];
            let p_idx = node.parent;
            if p_idx == u32::MAX || (p_idx as usize) >= n {
                continue;
            }
            let parent = &mut self.nodes[p_idx as usize];
            if node.is_dir() {
                parent.logical_size = parent.logical_size.saturating_add(node.logical_size);
                parent.allocated_size = parent.allocated_size.saturating_add(node.allocated_size);
                parent.desc_files = parent.desc_files.saturating_add(node.desc_files);
                parent.desc_dirs = parent.desc_dirs.saturating_add(node.desc_dirs + 1);
            } else {
                parent.logical_size = parent.logical_size.saturating_add(node.logical_size);
                if (node.flags & FLAG_HARDLINK_DUP) == 0 {
                    parent.allocated_size = parent
                        .allocated_size
                        .saturating_add(node.effective_size(false));
                }
                parent.desc_files = parent.desc_files.saturating_add(1);
            }
            if node.modified_ts > parent.modified_ts {
                parent.modified_ts = node.modified_ts;
            }
        }

        // 3. Build CSR flat children buffer strictly from cycle-safe `valid_edges`
        self.child_ranges = vec![(0u32, 0u32); n];
        let mut cursor = 0u32;
        for (i, &cnt) in child_counts.iter().enumerate() {
            if cnt > 0 {
                self.child_ranges[i] = (cursor, cnt);
                cursor += cnt;
            }
        }
        self.children_sorted = vec![0u32; valid_edges.len()];
        let mut write_cursors: Vec<u32> = self.child_ranges.iter().map(|r| r.0).collect();
        for (u, c) in valid_edges {
            let pos = write_cursors[u as usize] as usize;
            if pos < self.children_sorted.len() {
                self.children_sorted[pos] = c;
                write_cursors[u as usize] += 1;
            }
        }

        // 4. Sort each directory's slice descending by effective allocated size (then logical) in parallel
        let nodes_ref = &self.nodes;
        let ranges_ref = &self.child_ranges;
        let mut dir_indices: Vec<usize> = (0..n).filter(|&i| ranges_ref[i].1 > 1).collect();
        dir_indices.sort_unstable_by_key(|&i| ranges_ref[i].0);

        let mut slices: Vec<&mut [u32]> = Vec::with_capacity(dir_indices.len());
        let mut rest = self.children_sorted.as_mut_slice();
        let mut consumed = 0usize;
        for i in dir_indices {
            let (start, cnt) = ranges_ref[i];
            let skip = (start as usize) - consumed;
            let (_, tail) = rest.split_at_mut(skip);
            let (chunk, next_rest) = tail.split_at_mut(cnt as usize);
            slices.push(chunk);
            rest = next_rest;
            consumed = (start + cnt) as usize;
        }

        slices.into_par_iter().for_each(|slice| {
            slice.sort_unstable_by(|&a, &b| {
                let na = &nodes_ref[a as usize];
                let nb = &nodes_ref[b as usize];
                nb.effective_size(false)
                    .cmp(&na.effective_size(false))
                    .then_with(|| nb.logical_size.cmp(&na.logical_size))
            });
        });
    }

    #[inline]
    pub fn children_of(&self, id: u32) -> &[u32] {
        let Some(&(start, cnt)) = self.child_ranges.get(id as usize) else {
            return &[];
        };
        if cnt == 0 {
            return &[];
        }
        let s = start as usize;
        let e = s + cnt as usize;
        self.children_sorted.get(s..e).unwrap_or(&[])
    }

    pub fn summary(&self) -> ScanSummary {
        let root = &self.nodes[0];
        ScanSummary {
            root_path: self.full_path(0),
            scan_mode: self.scan_mode,
            elapsed_ms: self.elapsed_ms,
            total_files: root.desc_files,
            total_dirs: root.desc_dirs,
            total_logical_bytes: root.logical_size,
            total_allocated_bytes: root.allocated_size,
            root_node_id: 0,
            category_bytes: self.category_bytes,
        }
    }

    /// Marks a node (and its descendants) deleted in memory, subtracts sizes & `category_bytes`,
    /// re-sorts affected ancestor CSR slices, and bumps `generation`.
    pub fn mark_deleted(&mut self, node_id: u32) -> bool {
        if node_id == 0 || (node_id as usize) >= self.nodes.len() {
            return false;
        }
        // Guard against double-deletion if this node or any ancestor was already deleted
        let mut check = node_id;
        let mut g = 0;
        while check != u32::MAX && (check as usize) < self.nodes.len() && g < 256 {
            if self.nodes[check as usize].is_deleted() {
                return false;
            }
            if check == 0 {
                break;
            }
            check = self.nodes[check as usize].parent;
            g += 1;
        }

        let target = self.nodes[node_id as usize];
        let del_alloc = if target.is_dir() {
            target.allocated_size
        } else if (target.flags & FLAG_HARDLINK_DUP) == 0 {
            target.effective_size(false)
        } else {
            0
        };
        let del_logic = target.logical_size;
        let del_files = if target.is_dir() {
            target.desc_files
        } else {
            1
        };
        let del_dirs = if target.is_dir() {
            target.desc_dirs + 1
        } else {
            0
        };

        // Mark subtree deleted, zero sizes so CSR re-sort sinks deleted items, and update `category_bytes`
        let mut stack = vec![node_id];
        while let Some(cur) = stack.pop() {
            if (cur as usize) >= self.nodes.len() || self.nodes[cur as usize].is_deleted() {
                continue;
            }
            let n = self.nodes[cur as usize];
            if n.is_dir() {
                if let Some(&(start, cnt)) = self.child_ranges.get(cur as usize) {
                    let s = start as usize;
                    let e = (s + cnt as usize).min(self.children_sorted.len());
                    stack.extend_from_slice(&self.children_sorted[s..e]);
                }
            } else if (n.flags & FLAG_HARDLINK_DUP) == 0 {
                let cidx = (n.category as usize).min(8);
                self.category_bytes[cidx] =
                    self.category_bytes[cidx].saturating_sub(n.effective_size(false));
            }
            let slot = &mut self.nodes[cur as usize];
            slot.flags |= FLAG_DELETED_IN_SESSION;
            slot.allocated_size = 0;
            slot.logical_size = 0;
            slot.desc_files = 0;
            slot.desc_dirs = 0;
        }

        // Subtract up ancestor chain and re-sort each ancestor's children slice
        let mut cur = target.parent;
        let mut guard = 0;
        while cur != u32::MAX && (cur as usize) < self.nodes.len() && guard < 256 {
            {
                let p = &mut self.nodes[cur as usize];
                p.allocated_size = p.allocated_size.saturating_sub(del_alloc);
                p.logical_size = p.logical_size.saturating_sub(del_logic);
                p.desc_files = p.desc_files.saturating_sub(del_files);
                p.desc_dirs = p.desc_dirs.saturating_sub(del_dirs);
            }
            if let Some(&(start, cnt)) = self.child_ranges.get(cur as usize) {
                if cnt > 1 {
                    let s = start as usize;
                    let e = (s + cnt as usize).min(self.children_sorted.len());
                    let nodes_ref = &self.nodes;
                    self.children_sorted[s..e].sort_unstable_by(|&a, &b| {
                        let na = &nodes_ref[a as usize];
                        let nb = &nodes_ref[b as usize];
                        nb.effective_size(false)
                            .cmp(&na.effective_size(false))
                            .then_with(|| nb.logical_size.cmp(&na.logical_size))
                    });
                }
            }
            if cur == 0 {
                break;
            }
            cur = self.nodes[cur as usize].parent;
            guard += 1;
        }

        self.generation = self.generation.saturating_add(1);
        true
    }

    /// Returns up to `limit` largest non-deleted files inside `scope_root` (in-RAM, no disk I/O).
    pub fn top_largest_files(&self, scope_root: u32, use_logical: bool, limit: usize) -> Vec<u32> {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;

        if limit == 0 || (scope_root as usize) >= self.nodes.len() {
            return Vec::new();
        }
        let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::with_capacity(limit + 1);
        let mut stack = vec![scope_root];

        while let Some(cur) = stack.pop() {
            let Some(n) = self.nodes.get(cur as usize) else {
                continue;
            };
            if n.is_deleted() {
                continue;
            }
            if n.is_dir() {
                for &cid in self.children_of(cur) {
                    stack.push(cid);
                }
            } else if use_logical || (n.flags & FLAG_HARDLINK_DUP) == 0 {
                let sz = n.effective_size(use_logical);
                if sz == 0 {
                    continue;
                }
                if heap.len() < limit {
                    heap.push(Reverse((sz, cur)));
                } else if let Some(&Reverse((min_sz, _))) = heap.peek() {
                    if sz > min_sz {
                        heap.pop();
                        heap.push(Reverse((sz, cur)));
                    }
                }
            }
        }

        let mut items: Vec<(u64, u32)> = heap.into_iter().map(|Reverse(x)| x).collect();
        items.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        items.into_iter().map(|(_, id)| id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arena_rollup_and_hardlink_dedup() {
        let mut arena = FileArena::with_capacity("C:\\".into(), ScanMode::NtfsMft, 16);
        let dir_a = arena.add_node(0, "Projects", FLAG_DIR, 0, 0, 100, 1);
        let dir_b = arena.add_node(dir_a, "Node_Modules", FLAG_DIR, 0, 0, 200, 1);
        arena.add_node(dir_b, "big.js", 0, 5000, 8192, 250, 1);
        arena.add_node(
            dir_b,
            "dup_hardlink.js",
            FLAG_HARDLINK_DUP,
            5000,
            8192,
            250,
            2,
        );
        arena.add_node(0, "video.mp4", 0, 1_000_000, 1_003_520, 300, 1);

        arena.finalize(12);

        assert_eq!(arena.nodes[0].desc_files, 3);
        assert_eq!(arena.nodes[0].desc_dirs, 2);
        assert_eq!(arena.nodes[dir_b as usize].allocated_size, 8192);
        assert_eq!(arena.nodes[dir_b as usize].logical_size, 10000);
        assert_eq!(arena.nodes[0].allocated_size, 1_003_520 + 8192);
        assert_eq!(arena.node_name(arena.children_of(0)[0]), "video.mp4");
        assert_eq!(arena.full_path(dir_b), "C:\\Projects\\Node_Modules");
        assert_ne!(arena.nodes[dir_b as usize].flags & FLAG_DEV_ARTIFACT, 0);
        assert_eq!(
            arena.find_node_by_path("c:\\projects\\node_modules"),
            Some(dir_b)
        );
    }

    #[test]
    fn mark_deleted_updates_category_bytes_resorts_and_prevents_double_subtract() {
        let mut arena = FileArena::with_capacity("D:\\".into(), ScanMode::NtfsMft, 16);
        let d_big = arena.add_node(0, "BigDir", FLAG_DIR, 0, 0, 100, 1);
        let f_vid = arena.add_node(d_big, "movie.mkv", 0, 10_000_000, 10_000_000, 100, 1);
        let d_med = arena.add_node(0, "MedDir", FLAG_DIR, 0, 0, 100, 1);
        arena.add_node(d_med, "archive.zip", 0, 2_000_000, 2_000_000, 100, 1);
        arena.finalize(5);

        assert_eq!(arena.children_of(0)[0], d_big);
        assert_eq!(
            arena.category_bytes[FileCategory::Video as usize],
            10_000_000
        );

        let gen_before = arena.generation;
        assert!(arena.mark_deleted(f_vid));
        assert!(arena.generation > gen_before);
        // Double delete must be a no-op
        assert!(!arena.mark_deleted(f_vid));
        assert_eq!(arena.category_bytes[FileCategory::Video as usize], 0);
        assert_eq!(arena.nodes[d_big as usize].allocated_size, 0);
        assert_eq!(arena.nodes[0].allocated_size, 2_000_000);
        // Root children MUST be re-sorted so MedDir comes before now-empty BigDir!
        assert_eq!(arena.children_of(0)[0], d_med);
    }

    #[test]
    fn sparse_zero_allocated_file_never_inflates_allocated_metric() {
        let mut arena = FileArena::with_capacity("C:\\".into(), ScanMode::NtfsMft, 8);
        let sparse_id = arena.add_node(0, "huge.vhdx", FLAG_SPARSE, 500_000_000_000, 0, 100, 1);
        let real_id = arena.add_node(0, "app.exe", 0, 4_000_000, 4_000_000, 100, 1);
        arena.finalize(2);

        assert_eq!(arena.nodes[sparse_id as usize].effective_size(false), 0);
        assert_eq!(
            arena.nodes[sparse_id as usize].effective_size(true),
            500_000_000_000
        );
        assert_eq!(arena.category_bytes[FileCategory::Archive as usize], 0);
        assert_eq!(arena.children_of(0)[0], real_id);
    }

    #[test]
    fn resident_rollup_utf8_find_and_top_largest_files() {
        let mut arena = FileArena::with_capacity("D:\\".into(), ScanMode::NtfsMft, 16);
        let vn_dir = arena.add_node(0, "Tài Liệu Dự Án", FLAG_DIR, 0, 0, 100, 1);
        // Tiny resident NTFS file (<4KB) has allocated_size = 0, logical_size = 512
        let tiny_id = arena.add_node(vn_dir, "ghi_chú.txt", 0, 512, 0, 100, 1);
        let huge_id = arena.add_node(vn_dir, "backup.iso", 0, 9_000_000, 9_000_000, 200, 1);
        let mid_id = arena.add_node(0, "video.mp4", 0, 4_000_000, 4_000_000, 150, 1);
        arena.finalize(3);

        // Resident file size must roll up cleanly into parent allocated_size
        assert_eq!(arena.nodes[tiny_id as usize].effective_size(false), 512);
        assert_eq!(arena.nodes[vn_dir as usize].allocated_size, 9_000_512);

        // UTF-8 safe case-insensitive lookup must work for mixed-case Vietnamese diacritics
        assert_eq!(
            arena.find_node_by_path("D:\\Tài Liệu Dự Án\\ghi_chú.txt"),
            Some(tiny_id)
        );
        assert_eq!(
            arena.find_node_by_path("d:\\tài liệu dự án\\GHI_CHÚ.TXT"),
            Some(tiny_id)
        );
        assert_eq!(arena.find_node_by_path("D:\\không_tồn_tại"), None);

        // Extension aggregation & CSV/JSON export
        let exts = arena.extension_stats(0, false);
        assert_eq!(exts[0].extension, ".iso");
        assert_eq!(exts[0].total_bytes, 9_000_000);
        assert_eq!(exts[1].extension, ".mp4");
        assert_eq!(exts[2].extension, ".txt");

        let tmp = tempfile::tempdir().unwrap();
        let csv_path = tmp.path().join("report.csv");
        let json_path = tmp.path().join("report.json");
        assert!(arena.export_subtree_csv(0, &csv_path, None).unwrap() >= 4);
        assert!(arena.export_subtree_json(0, &json_path, None).unwrap() >= 4);
        let csv_raw = std::fs::read_to_string(&csv_path).unwrap();
        assert!(csv_raw.contains("Tài Liệu Dự Án"));
        assert_eq!(csv_escape_cell("=CMD|' /C calc'!A0"), "'=CMD|' /C calc'!A0");

        // top_largest_files returns descending non-deleted files only
        let top = arena.top_largest_files(0, false, 2);
        assert_eq!(top, vec![huge_id, mid_id]);

        arena.mark_deleted(huge_id);
        let top_after = arena.top_largest_files(0, false, 5);
        assert_eq!(top_after, vec![mid_id, tiny_id]);
    }
}
