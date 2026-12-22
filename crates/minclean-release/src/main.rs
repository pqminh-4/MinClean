use base64::Engine;
use chrono::Utc;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const SFX_MAGIC: &[u8; 8] = b"MCSFX001";
const SFX_TRAILER_LEN: usize = 88;
/// Must stay <= `minclean-setup::sfx::SFX_DICT_SIZE` (8 MiB) so presets 7..=9 remain extractable!
const SFX_MAX_DICT_SIZE: u32 = 8 << 20;

const ALLOWED_MANIFEST_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArtifactSpec {
    url: String,
    blake3: String,
    size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestArtifacts {
    windows_x64_nsis: ArtifactSpec,
    windows_x64_portable: ArtifactSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateManifest {
    schema_version: u32,
    version: String,
    published_at: String,
    release_url: String,
    notes_vi: String,
    notes_en: String,
    artifacts: ManifestArtifacts,
}

fn ensure_parent_dir(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating parent dir: {e}"))?;
    }
    Ok(())
}

fn validate_https_github_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(
                    c,
                    '@' | '"' | '\'' | '`' | '|' | '&' | ';' | '^' | '<' | '>'
                )
        })
    {
        return Err(format!("Unsafe or malformed manifest URL: {trimmed}"));
    }
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err(format!("Manifest URL must use HTTPS: {trimmed}"));
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if !ALLOWED_MANIFEST_HOSTS.iter().any(|&h| h == host) {
        return Err(format!(
            "Manifest URL host '{host}' is not an allowed GitHub host"
        ));
    }
    Ok(())
}

fn validate_repo_slug(repo: &str) -> Result<(), String> {
    let parts: Vec<&str> = repo.split('/').collect();
    if parts.len() != 2
        || parts.iter().any(|p| {
            p.is_empty()
                || !p
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
    {
        return Err(format!(
            "Invalid --repo slug '{repo}' (expected owner/repo)"
        ));
    }
    Ok(())
}

fn validate_blake3_hex(hex: &str) -> Result<(), String> {
    let clean = hex.trim();
    if clean.len() != 64 || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("Invalid BLAKE3 hex digest: '{clean}'"));
    }
    Ok(())
}

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn from_hex(hex: &str) -> Result<Vec<u8>, String> {
    let clean = hex.trim();
    if !clean.len().is_multiple_of(2) {
        return Err("Invalid hex length".to_string());
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&clean[i..i + 2], 16)
                .map_err(|e| format!("Invalid hex byte at {i}: {e}"))
        })
        .collect()
}

fn hash_file_blake3(path: &Path) -> Result<(String, u64), String> {
    let mut f = File::open(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let meta = f
        .metadata()
        .map_err(|e| format!("Cannot stat {}: {e}", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("Read error {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok((hasher.finalize().to_hex().to_string(), meta.len()))
}

fn cmd_keygen(args: &[String]) -> Result<(), String> {
    let mut out_secret_file: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--out-secret" {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing path after --out-secret".to_string())?;
            out_secret_file = Some(PathBuf::from(val));
            i += 2;
        } else {
            return Err(format!("Unknown argument: {}", args[i]));
        }
    }

    let mut rng = rand::rngs::OsRng;
    let signing_key = SigningKey::generate(&mut rng);
    let verifying_key = signing_key.verifying_key();

    let pub_hex = to_hex(verifying_key.as_bytes());
    let priv_b64 = base64::engine::general_purpose::STANDARD.encode(signing_key.to_bytes());

    println!("PUBLIC_KEY_HEX={pub_hex}");

    if let Some(secret_path) = out_secret_file {
        ensure_parent_dir(&secret_path)?;
        fs::write(&secret_path, format!("{priv_b64}\n"))
            .map_err(|e| format!("Failed writing private key file: {e}"))?;
        println!("PRIVATE_KEY_SAVED={}", secret_path.display());
    } else {
        println!("MINCLEAN_SIGNING_KEY={priv_b64}");
        eprintln!();
        eprintln!("IMPORTANT: Never commit MINCLEAN_SIGNING_KEY to Git!");
        eprintln!("Store it in GitHub Repository Secrets as MINCLEAN_SIGNING_KEY.");
    }
    Ok(())
}

fn cmd_sign(args: &[String]) -> Result<(), String> {
    let mut version: Option<String> = None;
    let mut installer: Option<PathBuf> = None;
    let mut portable: Option<PathBuf> = None;
    let mut notes_vi_file: Option<PathBuf> = None;
    let mut notes_en_file: Option<PathBuf> = None;
    let mut repo = "pqminh-4/MinClean".to_string();
    let mut out_dir = PathBuf::from(".");

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let next = || {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| format!("Missing value for {flag}"))
        };
        match flag {
            "--version" => version = Some(next()?),
            "--installer" => installer = Some(PathBuf::from(next()?)),
            "--portable" => portable = Some(PathBuf::from(next()?)),
            "--notes-vi" => notes_vi_file = Some(PathBuf::from(next()?)),
            "--notes-en" => notes_en_file = Some(PathBuf::from(next()?)),
            "--repo" => repo = next()?,
            "--out-dir" => out_dir = PathBuf::from(next()?),
            _ => return Err(format!("Unknown argument: {flag}")),
        }
        i += 2;
    }

    validate_repo_slug(&repo)?;

    let ver_str = version.ok_or("Missing --version")?;
    let clean_ver = ver_str.trim().trim_start_matches('v').to_string();
    let _parsed = semver::Version::parse(&clean_ver)
        .map_err(|e| format!("Invalid semver '{clean_ver}': {e}"))?;

    let inst_path = installer.ok_or("Missing --installer")?;
    let port_path = portable.ok_or("Missing --portable")?;

    let key_b64 = std::env::var("MINCLEAN_SIGNING_KEY")
        .map_err(|_| "Environment variable MINCLEAN_SIGNING_KEY is not set".to_string())?;
    let key_bytes = base64::engine::general_purpose::STANDARD
        .decode(key_b64.trim())
        .map_err(|e| format!("Invalid base64 in MINCLEAN_SIGNING_KEY: {e}"))?;
    let key_arr: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| "MINCLEAN_SIGNING_KEY must decode to exactly 32 bytes".to_string())?;
    let signing_key = SigningKey::from_bytes(&key_arr);

    let (inst_hash, inst_size) = hash_file_blake3(&inst_path)?;
    let (port_hash, port_size) = hash_file_blake3(&port_path)?;
    if inst_size == 0 || port_size == 0 {
        return Err("Refusing to sign empty installer or portable artifact".to_string());
    }

    // If installer carries an MCSFX001 trailer, verify its version matches --version!
    if inst_size >= SFX_TRAILER_LEN as u64 {
        let mut f =
            File::open(&inst_path).map_err(|e| format!("Cannot inspect installer trailer: {e}"))?;
        use std::io::{Seek, SeekFrom};
        if f.seek(SeekFrom::End(-(SFX_TRAILER_LEN as i64))).is_ok() {
            let mut raw = [0u8; SFX_TRAILER_LEN];
            if f.read_exact(&mut raw).is_ok() && &raw[0..8] == SFX_MAGIC {
                let vlen = (raw[64] as usize).min(23);
                let trailer_ver = String::from_utf8_lossy(&raw[65..65 + vlen]);
                if trailer_ver != clean_ver {
                    return Err(format!(
                        "Installer SFX trailer version '{trailer_ver}' does not match --version '{clean_ver}'"
                    ));
                }
            }
        }
    }

    let inst_name = inst_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid installer filename")?;
    let port_name = port_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid portable filename")?;

    let notes_vi = match notes_vi_file {
        Some(p) => fs::read_to_string(&p)
            .map_err(|e| format!("Failed reading --notes-vi {}: {e}", p.display()))?,
        None => format!("Phiên bản MinClean v{clean_ver}"),
    };
    let notes_en = match notes_en_file {
        Some(p) => fs::read_to_string(&p)
            .map_err(|e| format!("Failed reading --notes-en {}: {e}", p.display()))?,
        None => format!("MinClean v{clean_ver} release"),
    };

    let tag = format!("v{clean_ver}");
    let release_url = format!("https://github.com/{repo}/releases/tag/{tag}");
    let inst_url = format!("https://github.com/{repo}/releases/download/{tag}/{inst_name}");
    let port_url = format!("https://github.com/{repo}/releases/download/{tag}/{port_name}");
    validate_https_github_url(&release_url)?;
    validate_https_github_url(&inst_url)?;
    validate_https_github_url(&port_url)?;

    let manifest = UpdateManifest {
        schema_version: 1,
        version: clean_ver.clone(),
        published_at: Utc::now().to_rfc3339(),
        release_url,
        notes_vi: notes_vi.trim().to_string(),
        notes_en: notes_en.trim().to_string(),
        artifacts: ManifestArtifacts {
            windows_x64_nsis: ArtifactSpec {
                url: inst_url,
                blake3: inst_hash,
                size_bytes: inst_size,
            },
            windows_x64_portable: ArtifactSpec {
                url: port_url,
                blake3: port_hash,
                size_bytes: port_size,
            },
        },
    };

    fs::create_dir_all(&out_dir).map_err(|e| format!("Failed creating out-dir: {e}"))?;
    let json_bytes = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Failed serializing latest.json: {e}"))?
        + "\n";

    let sig: Signature = signing_key.sign(json_bytes.as_bytes());
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());

    let manifest_out = out_dir.join("latest.json");
    let sig_out = out_dir.join("latest.json.sig");
    fs::write(&manifest_out, json_bytes.as_bytes())
        .map_err(|e| format!("Failed writing latest.json: {e}"))?;
    fs::write(&sig_out, format!("{sig_b64}\n"))
        .map_err(|e| format!("Failed writing latest.json.sig: {e}"))?;

    println!("Signed release v{clean_ver}:");
    println!("  manifest:  {}", manifest_out.display());
    println!("  signature: {}", sig_out.display());
    println!(
        "  pubkey:    {}",
        to_hex(signing_key.verifying_key().as_bytes())
    );
    Ok(())
}

fn cmd_verify(args: &[String]) -> Result<(), String> {
    let mut manifest_path: Option<PathBuf> = None;
    let mut sig_path: Option<PathBuf> = None;
    let mut pubkey_hex: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let next = || {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| format!("Missing value for {flag}"))
        };
        match flag {
            "--manifest" => manifest_path = Some(PathBuf::from(next()?)),
            "--signature" => sig_path = Some(PathBuf::from(next()?)),
            "--pubkey" => pubkey_hex = Some(next()?),
            _ => return Err(format!("Unknown argument: {flag}")),
        }
        i += 2;
    }

    let m_path = manifest_path.ok_or("Missing --manifest")?;
    let s_path = sig_path.ok_or("Missing --signature")?;
    let pk_hex = pubkey_hex.ok_or("Missing --pubkey")?;

    let raw_manifest = fs::read(&m_path).map_err(|e| format!("Read manifest failed: {e}"))?;
    let raw_sig = fs::read_to_string(&s_path).map_err(|e| format!("Read sig failed: {e}"))?;

    let pk_bytes = from_hex(&pk_hex)?;
    let pk_arr: [u8; 32] = pk_bytes
        .try_into()
        .map_err(|_| "Public key must be 32 bytes (64 hex chars)".to_string())?;
    let vk = VerifyingKey::from_bytes(&pk_arr)
        .map_err(|e| format!("Invalid Ed25519 public key: {e}"))?;

    let sig_bytes = base64::engine::general_purpose::STANDARD
        .decode(raw_sig.trim())
        .map_err(|e| format!("Invalid signature base64: {e}"))?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "Ed25519 signature must be 64 bytes".to_string())?;
    let sig = Signature::from_bytes(&sig_arr);

    vk.verify_strict(&raw_manifest, &sig)
        .map_err(|e| format!("Ed25519 signature verification FAILED: {e}"))?;

    let parsed: UpdateManifest =
        serde_json::from_slice(&raw_manifest).map_err(|e| format!("Manifest JSON invalid: {e}"))?;

    if parsed.schema_version != 1 {
        return Err(format!(
            "Unsupported manifest schemaVersion: {} (expected 1)",
            parsed.schema_version
        ));
    }
    semver::Version::parse(&parsed.version)
        .map_err(|e| format!("Invalid manifest version '{}': {e}", parsed.version))?;
    validate_https_github_url(&parsed.release_url)?;
    validate_https_github_url(&parsed.artifacts.windows_x64_nsis.url)?;
    validate_https_github_url(&parsed.artifacts.windows_x64_portable.url)?;
    validate_blake3_hex(&parsed.artifacts.windows_x64_nsis.blake3)?;
    validate_blake3_hex(&parsed.artifacts.windows_x64_portable.blake3)?;
    if parsed.artifacts.windows_x64_nsis.size_bytes == 0
        || parsed.artifacts.windows_x64_portable.size_bytes == 0
    {
        return Err("Manifest contains zero-byte artifact size".to_string());
    }

    println!(
        "OK: Ed25519 signature and schema verified for MinClean v{}",
        parsed.version
    );
    Ok(())
}

fn cmd_pack(args: &[String]) -> Result<(), String> {
    let mut version: Option<String> = None;
    let mut stub_path: Option<PathBuf> = None;
    let mut payload_path: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut preset: u32 = 6;

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let next = || {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| format!("Missing value for {flag}"))
        };
        match flag {
            "--version" => version = Some(next()?),
            "--stub" => stub_path = Some(PathBuf::from(next()?)),
            "--payload" => payload_path = Some(PathBuf::from(next()?)),
            "--out" => out_path = Some(PathBuf::from(next()?)),
            "--preset" => {
                let raw = next()?
                    .parse::<u32>()
                    .map_err(|_| "Invalid --preset integer (0..=9)".to_string())?;
                if raw > 9 {
                    return Err(format!("Invalid --preset {raw}: must be between 0 and 9"));
                }
                preset = raw;
            }
            _ => return Err(format!("Unknown argument: {flag}")),
        }
        i += 2;
    }

    let ver_str = version.ok_or("Missing --version")?;
    let clean_ver = ver_str.trim().trim_start_matches('v').to_string();
    semver::Version::parse(&clean_ver).map_err(|e| format!("Invalid SemVer '{clean_ver}': {e}"))?;
    if clean_ver.len() > 23 {
        return Err("Version string exceeds 23-byte SFX trailer limit".to_string());
    }

    let stub = stub_path.ok_or("Missing --stub")?;
    let payload = payload_path.ok_or("Missing --payload")?;
    let out = out_path.ok_or("Missing --out")?;

    if out == stub || out == payload {
        return Err("Output path --out must not overwrite --stub or --payload".to_string());
    }

    let stub_bytes =
        fs::read(&stub).map_err(|e| format!("Failed reading stub {}: {e}", stub.display()))?;
    if stub_bytes.len() < 2 || &stub_bytes[0..2] != b"MZ" {
        return Err(format!(
            "Stub {} is not a valid Windows PE executable (missing MZ header)",
            stub.display()
        ));
    }
    if stub_bytes.len() >= SFX_TRAILER_LEN
        && &stub_bytes[stub_bytes.len() - SFX_TRAILER_LEN..stub_bytes.len() - SFX_TRAILER_LEN + 8]
            == SFX_MAGIC
    {
        return Err(
            "Stub already contains an MCSFX001 trailer; pass a clean minclean-setup.exe"
                .to_string(),
        );
    }

    let mut payload_file = File::open(&payload)
        .map_err(|e| format!("Failed opening payload {}: {e}", payload.display()))?;
    let uncompressed_size = payload_file
        .metadata()
        .map_err(|e| format!("Failed stat payload: {e}"))?
        .len();
    if uncompressed_size < 2 {
        return Err(format!(
            "Payload {} is empty or too small to be a valid executable",
            payload.display()
        ));
    }

    let mut hasher = blake3::Hasher::new();
    let mut compressed = Vec::with_capacity((uncompressed_size as usize) / 3);
    {
        // Cap LZMA2 dictionary at `SFX_MAX_DICT_SIZE` (8 MiB) so presets 7..=9 remain
        // 100% extractable by `minclean-setup`'s 8 MiB `Lzma2Reader`!
        let mut lzma_options = lzma_rust2::LzmaOptions::with_preset(preset);
        lzma_options.dict_size = lzma_options.dict_size.min(SFX_MAX_DICT_SIZE);
        let opts = lzma_rust2::Lzma2Options {
            lzma_options,
            ..Default::default()
        };
        let mut writer = lzma_rust2::Lzma2Writer::new(&mut compressed, opts);
        let mut reader = BufReader::with_capacity(256 * 1024, &mut payload_file);
        let mut buf = vec![0u8; 256 * 1024];
        let mut first_chunk = true;
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Payload read error: {e}"))?;
            if n == 0 {
                break;
            }
            if first_chunk {
                first_chunk = false;
                if n < 2 || &buf[0..2] != b"MZ" {
                    return Err(format!(
                        "Payload {} is not a valid Windows PE executable (missing MZ header)",
                        payload.display()
                    ));
                }
            }
            hasher.update(&buf[..n]);
            writer
                .write_all(&buf[..n])
                .map_err(|e| format!("LZMA2 compression error: {e}"))?;
        }
        writer
            .finish()
            .map_err(|e| format!("LZMA2 finish error: {e}"))?;
    }
    let payload_hash = *hasher.finalize().as_bytes();
    let payload_offset = stub_bytes.len() as u64;
    let compressed_size = compressed.len() as u64;

    let mut trailer = [0u8; SFX_TRAILER_LEN];
    trailer[0..8].copy_from_slice(SFX_MAGIC);
    trailer[8..16].copy_from_slice(&payload_offset.to_le_bytes());
    trailer[16..24].copy_from_slice(&compressed_size.to_le_bytes());
    trailer[24..32].copy_from_slice(&uncompressed_size.to_le_bytes());
    trailer[32..64].copy_from_slice(&payload_hash);
    trailer[64] = clean_ver.len() as u8;
    trailer[65..65 + clean_ver.len()].copy_from_slice(clean_ver.as_bytes());

    ensure_parent_dir(&out)?;
    let tmp_out = PathBuf::from(format!("{}.tmp", out.display()));
    {
        let out_file = File::create(&tmp_out)
            .map_err(|e| format!("Failed creating {}: {e}", tmp_out.display()))?;
        let mut bw = BufWriter::with_capacity(256 * 1024, out_file);
        bw.write_all(&stub_bytes)
            .map_err(|e| format!("Write stub error: {e}"))?;
        bw.write_all(&compressed)
            .map_err(|e| format!("Write compressed payload error: {e}"))?;
        bw.write_all(&trailer)
            .map_err(|e| format!("Write SFX trailer error: {e}"))?;
        bw.flush().map_err(|e| format!("Flush error: {e}"))?;
    }
    let _ = fs::remove_file(&out);
    fs::rename(&tmp_out, &out).map_err(|e| {
        let _ = fs::remove_file(&tmp_out);
        format!("Failed finalizing {}: {e}", out.display())
    })?;

    let total_size = payload_offset + compressed_size + SFX_TRAILER_LEN as u64;
    let ratio = if uncompressed_size > 0 {
        (compressed_size as f64 / uncompressed_size as f64) * 100.0
    } else {
        0.0
    };

    println!("Packed Studio Aurora SFX Installer v{clean_ver}:");
    println!("  output:     {}", out.display());
    println!(
        "  stub:       {:.2} MB ({} B)",
        payload_offset as f64 / 1_048_576.0,
        payload_offset
    );
    println!(
        "  payload:    {:.2} MB -> {:.2} MB ({:.1}% LZMA2)",
        uncompressed_size as f64 / 1_048_576.0,
        compressed_size as f64 / 1_048_576.0,
        ratio
    );
    println!(
        "  total:      {:.2} MB ({} B)",
        total_size as f64 / 1_048_576.0,
        total_size
    );
    println!("  blake3:     {}", to_hex(&payload_hash));
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(|s| s.as_str()) {
        Some("keygen") => cmd_keygen(&args[1..]),
        Some("pack") => cmd_pack(&args[1..]),
        Some("sign") => cmd_sign(&args[1..]),
        Some("verify") => cmd_verify(&args[1..]),
        _ => {
            eprintln!("Usage:");
            eprintln!("  minclean-release keygen [--out-secret <path>]");
            eprintln!("  minclean-release pack --version <ver> --stub <minclean-setup.exe> --payload <MinClean.exe> --out <setup.exe> [--preset 0..9]");
            eprintln!("  minclean-release sign --version <ver> --installer <exe> --portable <exe> [--notes-vi <file>] [--notes-en <file>] [--repo <owner/repo>] [--out-dir <dir>]");
            eprintln!("  minclean-release verify --manifest <latest.json> --signature <latest.json.sig> --pubkey <hex>");
            std::process::exit(2);
        }
    };

    if let Err(err) = res {
        eprintln!("ERROR: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn make_fake_pe(size: usize, fill: u8) -> Vec<u8> {
        let mut buf = vec![fill; size.max(64)];
        buf[0] = b'M';
        buf[1] = b'Z';
        for (i, b) in buf.iter_mut().enumerate().skip(2) {
            *b = fill.wrapping_add((i % 251) as u8);
        }
        buf
    }

    fn verify_sfx_unpack(sfx_path: &Path, expected_payload: &[u8], expected_ver: &str) {
        let bytes = fs::read(sfx_path).unwrap();
        assert!(bytes.len() > SFX_TRAILER_LEN);
        let t = &bytes[bytes.len() - SFX_TRAILER_LEN..];
        assert_eq!(&t[0..8], SFX_MAGIC);
        let offset = u64::from_le_bytes(t[8..16].try_into().unwrap()) as usize;
        let comp_sz = u64::from_le_bytes(t[16..24].try_into().unwrap()) as usize;
        let uncomp_sz = u64::from_le_bytes(t[24..32].try_into().unwrap()) as usize;
        let expected_hash: [u8; 32] = t[32..64].try_into().unwrap();
        let vlen = t[64] as usize;
        let ver = std::str::from_utf8(&t[65..65 + vlen]).unwrap();

        assert_eq!(ver, expected_ver);
        assert_eq!(uncomp_sz, expected_payload.len());
        assert_eq!(offset + comp_sz + SFX_TRAILER_LEN, bytes.len());

        // Decompress with the exact 8 MiB dictionary size used by minclean-setup!
        let compressed = &bytes[offset..offset + comp_sz];
        let mut reader =
            lzma_rust2::Lzma2Reader::new(Cursor::new(compressed), SFX_MAX_DICT_SIZE, None);
        let mut out = Vec::new();
        reader.read_to_end(&mut out).unwrap();

        assert_eq!(out, expected_payload);
        assert_eq!(*blake3::hash(&out).as_bytes(), expected_hash);
    }

    #[test]
    fn pack_roundtrips_presets_2_6_and_9_with_8mib_decoder() {
        let tmp = tempfile::tempdir().unwrap();
        let stub = tmp.path().join("stub.exe");
        let payload = tmp.path().join("payload.exe");
        let stub_data = make_fake_pe(4096, 0x10);
        let payload_data = make_fake_pe(256 * 1024, 0x42);
        fs::write(&stub, &stub_data).unwrap();
        fs::write(&payload, &payload_data).unwrap();

        for preset in ["2", "6", "9"] {
            let out = tmp.path().join(format!("setup_p{preset}.exe"));
            let args: Vec<String> = vec![
                "--version".into(),
                "0.5.0".into(),
                "--stub".into(),
                stub.to_string_lossy().into(),
                "--payload".into(),
                payload.to_string_lossy().into(),
                "--out".into(),
                out.to_string_lossy().into(),
                "--preset".into(),
                preset.into(),
            ];
            cmd_pack(&args).unwrap_or_else(|e| panic!("preset {preset} failed: {e}"));
            verify_sfx_unpack(&out, &payload_data, "0.5.0");
        }
    }

    #[test]
    fn ensure_parent_dir_handles_bare_filename() {
        assert!(ensure_parent_dir(Path::new("setup.exe")).is_ok());
    }

    #[test]
    fn pack_rejects_invalid_inputs_presets_overwrites_and_double_pack() {
        let tmp = tempfile::tempdir().unwrap();
        let stub = tmp.path().join("stub.exe");
        let payload = tmp.path().join("payload.exe");
        let not_pe = tmp.path().join("bad.bin");
        let empty = tmp.path().join("empty.exe");
        let out = tmp.path().join("out.exe");
        fs::write(&stub, make_fake_pe(1024, 1)).unwrap();
        fs::write(&payload, make_fake_pe(4096, 2)).unwrap();
        fs::write(&not_pe, b"NOT_A_PE_BINARY").unwrap();
        fs::write(&empty, b"").unwrap();

        assert!(cmd_pack(&[
            "--version".into(),
            "0.5.0".into(),
            "--stub".into(),
            stub.to_string_lossy().into(),
            "--payload".into(),
            payload.to_string_lossy().into(),
            "--out".into(),
            out.to_string_lossy().into(),
            "--preset".into(),
            "10".into(),
        ])
        .is_err());

        assert!(cmd_pack(&[
            "--version".into(),
            "0.5.0".into(),
            "--stub".into(),
            stub.to_string_lossy().into(),
            "--payload".into(),
            payload.to_string_lossy().into(),
            "--out".into(),
            stub.to_string_lossy().into(),
        ])
        .is_err());

        assert!(cmd_pack(&[
            "--version".into(),
            "0.5.0".into(),
            "--stub".into(),
            not_pe.to_string_lossy().into(),
            "--payload".into(),
            payload.to_string_lossy().into(),
            "--out".into(),
            out.to_string_lossy().into(),
        ])
        .is_err());

        assert!(cmd_pack(&[
            "--version".into(),
            "0.5.0".into(),
            "--stub".into(),
            stub.to_string_lossy().into(),
            "--payload".into(),
            empty.to_string_lossy().into(),
            "--out".into(),
            out.to_string_lossy().into(),
        ])
        .is_err());
        assert!(cmd_pack(&[
            "--version".into(),
            "0.5.0".into(),
            "--stub".into(),
            stub.to_string_lossy().into(),
            "--payload".into(),
            not_pe.to_string_lossy().into(),
            "--out".into(),
            out.to_string_lossy().into(),
        ])
        .is_err());

        cmd_pack(&[
            "--version".into(),
            "0.5.0".into(),
            "--stub".into(),
            stub.to_string_lossy().into(),
            "--payload".into(),
            payload.to_string_lossy().into(),
            "--out".into(),
            out.to_string_lossy().into(),
            "--preset".into(),
            "1".into(),
        ])
        .unwrap();
        let out2 = tmp.path().join("out2.exe");
        let err = cmd_pack(&[
            "--version".into(),
            "0.5.0".into(),
            "--stub".into(),
            out.to_string_lossy().into(),
            "--payload".into(),
            payload.to_string_lossy().into(),
            "--out".into(),
            out2.to_string_lossy().into(),
        ])
        .unwrap_err();
        assert!(err.contains("MCSFX001"));
    }

    #[test]
    fn sign_and_verify_roundtrip_and_reject_tamper_mismatch_and_bad_notes() {
        let tmp = tempfile::tempdir().unwrap();
        let stub = tmp.path().join("stub.exe");
        let portable = tmp.path().join("MinClean.exe");
        let installer = tmp.path().join("MinClean_0.5.0_Native_x64-setup.exe");
        let out_dir = tmp.path().join("out");
        let notes_vi = tmp.path().join("vi.txt");
        let notes_en = tmp.path().join("en.txt");
        fs::write(&stub, make_fake_pe(2048, 3)).unwrap();
        fs::write(&portable, make_fake_pe(8192, 4)).unwrap();
        fs::write(&notes_vi, "Ghi chú tiếng Việt").unwrap();
        fs::write(&notes_en, "English release notes").unwrap();

        cmd_pack(&[
            "--version".into(),
            "0.5.0".into(),
            "--stub".into(),
            stub.to_string_lossy().into(),
            "--payload".into(),
            portable.to_string_lossy().into(),
            "--out".into(),
            installer.to_string_lossy().into(),
            "--preset".into(),
            "1".into(),
        ])
        .unwrap();

        let sk = SigningKey::from_bytes(&[42u8; 32]);
        let pub_hex = to_hex(sk.verifying_key().as_bytes());
        let priv_b64 = base64::engine::general_purpose::STANDARD.encode(sk.to_bytes());
        // SAFETY: Single-test environment variable for deterministic Ed25519 signing test
        unsafe {
            std::env::set_var("MINCLEAN_SIGNING_KEY", &priv_b64);
        }

        assert!(cmd_sign(&[
            "--version".into(),
            "0.5.0".into(),
            "--installer".into(),
            installer.to_string_lossy().into(),
            "--portable".into(),
            portable.to_string_lossy().into(),
            "--notes-vi".into(),
            tmp.path().join("nonexistent.txt").to_string_lossy().into(),
            "--out-dir".into(),
            out_dir.to_string_lossy().into(),
        ])
        .is_err());

        let mismatch = cmd_sign(&[
            "--version".into(),
            "0.6.0".into(),
            "--installer".into(),
            installer.to_string_lossy().into(),
            "--portable".into(),
            portable.to_string_lossy().into(),
            "--out-dir".into(),
            out_dir.to_string_lossy().into(),
        ])
        .unwrap_err();
        assert!(mismatch.contains("does not match"));

        cmd_sign(&[
            "--version".into(),
            "0.5.0".into(),
            "--installer".into(),
            installer.to_string_lossy().into(),
            "--portable".into(),
            portable.to_string_lossy().into(),
            "--notes-vi".into(),
            notes_vi.to_string_lossy().into(),
            "--notes-en".into(),
            notes_en.to_string_lossy().into(),
            "--repo".into(),
            "pqminh-4/MinClean".into(),
            "--out-dir".into(),
            out_dir.to_string_lossy().into(),
        ])
        .unwrap();

        let manifest = out_dir.join("latest.json");
        let sig = out_dir.join("latest.json.sig");
        cmd_verify(&[
            "--manifest".into(),
            manifest.to_string_lossy().into(),
            "--signature".into(),
            sig.to_string_lossy().into(),
            "--pubkey".into(),
            pub_hex.clone(),
        ])
        .unwrap();

        let mut tampered = fs::read_to_string(&manifest).unwrap();
        tampered = tampered.replace("0.5.0", "0.9.9");
        let bad_manifest = tmp.path().join("tampered.json");
        fs::write(&bad_manifest, &tampered).unwrap();
        assert!(cmd_verify(&[
            "--manifest".into(),
            bad_manifest.to_string_lossy().into(),
            "--signature".into(),
            sig.to_string_lossy().into(),
            "--pubkey".into(),
            pub_hex.clone(),
        ])
        .is_err());

        let bad_schema = fs::read_to_string(&manifest)
            .unwrap()
            .replace("\"schemaVersion\": 1", "\"schemaVersion\": 2");
        let bad_schema_path = tmp.path().join("bad_schema.json");
        let bad_schema_sig = tmp.path().join("bad_schema.sig");
        fs::write(&bad_schema_path, bad_schema.as_bytes()).unwrap();
        let s2 = base64::engine::general_purpose::STANDARD
            .encode(sk.sign(bad_schema.as_bytes()).to_bytes());
        fs::write(&bad_schema_sig, s2).unwrap();
        let err = cmd_verify(&[
            "--manifest".into(),
            bad_schema_path.to_string_lossy().into(),
            "--signature".into(),
            bad_schema_sig.to_string_lossy().into(),
            "--pubkey".into(),
            pub_hex,
        ])
        .unwrap_err();
        assert!(err.contains("schemaVersion"));
    }

    #[test]
    fn url_and_repo_validators_reject_injection_and_spoofing() {
        assert!(validate_repo_slug("pqminh-4/MinClean").is_ok());
        assert!(validate_repo_slug("bad/repo/extra").is_err());
        assert!(validate_repo_slug("owner/bad repo").is_err());
        assert!(validate_https_github_url(
            "https://github.com/pqminh-4/MinClean/releases/tag/v0.5.0"
        )
        .is_ok());
        assert!(validate_https_github_url("https://github.com@evil.com/MinClean.exe").is_err());
        assert!(validate_https_github_url("http://github.com/pqminh-4/MinClean").is_err());
        assert!(validate_blake3_hex(&"a".repeat(64)).is_ok());
        assert!(validate_blake3_hex("not-hex").is_err());
    }
}
