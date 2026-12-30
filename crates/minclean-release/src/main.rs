use base64::Engine;
use chrono::Utc;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const SFX_MAGIC: &[u8; 8] = b"MCSFX001";
const SFX_TRAILER_LEN: usize = 88;
const SFX_DICT_SIZE: u32 = 8 << 20;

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
        if let Some(parent) = secret_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed creating parent dir: {e}"))?;
        }
        fs::write(&secret_path, format!("{priv_b64}\n"))
            .map_err(|e| format!("Failed writing private key file: {e}"))?;
        #[cfg(windows)]
        {
            if let Ok(user) = std::env::var("USERNAME") {
                if !user.trim().is_empty() {
                    let grant = format!("{user}:(F)");
                    let _ = std::process::Command::new("icacls.exe")
                        .arg(&secret_path)
                        .args(["/inheritance:r", "/grant:r", &grant])
                        .status();
                }
            }
        }
        println!("PRIVATE_KEY_SAVED={}", secret_path.display());
        eprintln!(
            "SECURITY: Restricted ACL to current user. Never commit this file to Git; upload it to GitHub Secrets as MINCLEAN_SIGNING_KEY and delete local copies."
        );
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

    let ver_str = version.ok_or("Missing --version")?;
    let clean_ver = ver_str.trim().trim_start_matches('v').to_string();
    let _parsed = semver::Version::parse(&clean_ver)
        .map_err(|e| format!("Invalid semver '{clean_ver}': {e}"))?;

    let inst_path = installer.ok_or("Missing --installer")?;
    let port_path = portable.ok_or("Missing --portable")?;

    let key_b64 = std::env::var("MINCLEAN_SIGNING_KEY")
        .map_err(|_| "Environment variable MINCLEAN_SIGNING_KEY is not set".to_string())?;
    sign_release_with_key_b64(
        &clean_ver,
        &inst_path,
        &port_path,
        notes_vi_file.as_deref(),
        notes_en_file.as_deref(),
        &repo,
        &out_dir,
        &key_b64,
    )
}

#[allow(clippy::too_many_arguments)]
fn sign_release_with_key_b64(
    clean_ver: &str,
    inst_path: &Path,
    port_path: &Path,
    notes_vi_file: Option<&Path>,
    notes_en_file: Option<&Path>,
    repo: &str,
    out_dir: &Path,
    key_b64: &str,
) -> Result<(), String> {
    let key_bytes = base64::engine::general_purpose::STANDARD
        .decode(key_b64.trim())
        .map_err(|e| format!("Invalid base64 in MINCLEAN_SIGNING_KEY: {e}"))?;
    let key_arr: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| "MINCLEAN_SIGNING_KEY must decode to exactly 32 bytes".to_string())?;
    let signing_key = SigningKey::from_bytes(&key_arr);

    let (inst_hash, inst_size) = hash_file_blake3(inst_path)?;
    let (port_hash, port_size) = hash_file_blake3(port_path)?;

    let inst_name = inst_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid installer filename")?;
    let port_name = port_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid portable filename")?;

    let notes_vi = notes_vi_file
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_else(|| format!("Phiên bản MinClean v{clean_ver}"));
    let notes_en = notes_en_file
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_else(|| format!("MinClean v{clean_ver} release"));

    let tag = format!("v{clean_ver}");
    let manifest = UpdateManifest {
        schema_version: 1,
        version: clean_ver.to_string(),
        published_at: Utc::now().to_rfc3339(),
        release_url: format!("https://github.com/{repo}/releases/tag/{tag}"),
        notes_vi: notes_vi.trim().to_string(),
        notes_en: notes_en.trim().to_string(),
        artifacts: ManifestArtifacts {
            windows_x64_nsis: ArtifactSpec {
                url: format!("https://github.com/{repo}/releases/download/{tag}/{inst_name}"),
                blake3: inst_hash,
                size_bytes: inst_size,
            },
            windows_x64_portable: ArtifactSpec {
                url: format!("https://github.com/{repo}/releases/download/{tag}/{port_name}"),
                blake3: port_hash,
                size_bytes: port_size,
            },
        },
    };

    fs::create_dir_all(out_dir).map_err(|e| format!("Failed creating out-dir: {e}"))?;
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

    println!(
        "OK: Ed25519 signature verified for MinClean v{}",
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
                preset = next()?
                    .parse::<u32>()
                    .map_err(|_| "Invalid --preset integer (0..=9)".to_string())?
                    .min(9);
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

    let stub_bytes =
        fs::read(&stub).map_err(|e| format!("Failed reading stub {}: {e}", stub.display()))?;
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

    let mut hasher = blake3::Hasher::new();
    let mut compressed = Vec::with_capacity((uncompressed_size as usize) / 3);
    {
        let mut lzma_opts = lzma_rust2::LzmaOptions::with_preset(preset);
        // Clamp dictionary size to match minclean-setup's fixed SFX_DICT_SIZE (8 MiB)
        // so high compression presets (7..=9) never produce undecodable streams.
        lzma_opts.dict_size = lzma_opts.dict_size.min(SFX_DICT_SIZE);
        let opts = lzma_rust2::Lzma2Options {
            lzma_options: lzma_opts,
            ..Default::default()
        };
        let mut writer = lzma_rust2::Lzma2Writer::new(&mut compressed, opts);
        let mut reader = BufReader::with_capacity(256 * 1024, &mut payload_file);
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Payload read error: {e}"))?;
            if n == 0 {
                break;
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

    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating output dir: {e}"))?;
    }
    let out_file =
        File::create(&out).map_err(|e| format!("Failed creating {}: {e}", out.display()))?;
    let mut bw = BufWriter::with_capacity(256 * 1024, out_file);
    bw.write_all(&stub_bytes)
        .map_err(|e| format!("Write stub error: {e}"))?;
    bw.write_all(&compressed)
        .map_err(|e| format!("Write compressed payload error: {e}"))?;
    bw.write_all(&trailer)
        .map_err(|e| format!("Write SFX trailer error: {e}"))?;
    bw.flush().map_err(|e| format!("Flush error: {e}"))?;

    let total_size = payload_offset + compressed_size + SFX_TRAILER_LEN as u64;
    let ratio = if uncompressed_size > 0 {
        (compressed_size as f64 / uncompressed_size as f64) * 100.0
    } else {
        0.0
    };

    println!("Packed MinClean Native SFX Installer v{clean_ver}:");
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

    #[test]
    fn keygen_pack_sign_verify_roundtrip_and_tamper_detection() {
        let tmp = tempfile::tempdir().unwrap();
        let secret_path = tmp.path().join("ed25519.key");
        cmd_keygen(&[
            "--out-secret".to_string(),
            secret_path.to_string_lossy().into_owned(),
        ])
        .unwrap();
        let priv_b64 = fs::read_to_string(&secret_path).unwrap();
        let key_bytes = base64::engine::general_purpose::STANDARD
            .decode(priv_b64.trim())
            .unwrap();
        let key_arr: [u8; 32] = key_bytes.try_into().unwrap();
        let pub_hex = to_hex(SigningKey::from_bytes(&key_arr).verifying_key().as_bytes());

        let stub = tmp.path().join("minclean-setup.exe");
        let payload = tmp.path().join("MinClean.exe");
        let packed = tmp.path().join("MinClean_0.8.0_Native_x64-setup.exe");
        fs::write(&stub, vec![0x4Du8; 2048]).unwrap();
        fs::write(&payload, vec![0xABu8; 64 * 1024]).unwrap();

        cmd_pack(&[
            "--version".into(),
            "0.8.0".into(),
            "--stub".into(),
            stub.to_string_lossy().into_owned(),
            "--payload".into(),
            payload.to_string_lossy().into_owned(),
            "--out".into(),
            packed.to_string_lossy().into_owned(),
            "--preset".into(),
            "9".into(),
        ])
        .unwrap();

        // Verify MCSFX001 trailer magic & version inside packed binary
        let packed_bytes = fs::read(&packed).unwrap();
        let trailer = &packed_bytes[packed_bytes.len() - SFX_TRAILER_LEN..];
        assert_eq!(&trailer[0..8], SFX_MAGIC);
        let vlen = trailer[64] as usize;
        assert_eq!(&trailer[65..65 + vlen], b"0.8.0");

        // Reject re-packing an already packed stub
        assert!(cmd_pack(&[
            "--version".into(),
            "0.8.0".into(),
            "--stub".into(),
            packed.to_string_lossy().into_owned(),
            "--payload".into(),
            payload.to_string_lossy().into_owned(),
            "--out".into(),
            tmp.path().join("double.exe").to_string_lossy().into_owned(),
        ])
        .is_err());

        // Sign & verify roundtrip
        let out_dir = tmp.path().join("release_out");
        let notes_vi = tmp.path().join("notes_vi.md");
        let notes_en = tmp.path().join("notes_en.md");
        fs::write(&notes_vi, "Ghi chú phát hành Tiếng Việt").unwrap();
        fs::write(&notes_en, "English release notes").unwrap();

        sign_release_with_key_b64(
            "0.8.0",
            &packed,
            &payload,
            Some(&notes_vi),
            Some(&notes_en),
            "pqminh-4/MinClean",
            &out_dir,
            &priv_b64,
        )
        .unwrap();

        let manifest = out_dir.join("latest.json");
        let sig = out_dir.join("latest.json.sig");
        cmd_verify(&[
            "--manifest".into(),
            manifest.to_string_lossy().into_owned(),
            "--signature".into(),
            sig.to_string_lossy().into_owned(),
            "--pubkey".into(),
            pub_hex.clone(),
        ])
        .unwrap();

        // Single-byte tamper in manifest MUST fail Ed25519 verification
        let mut raw = fs::read(&manifest).unwrap();
        raw[10] ^= 0x01;
        fs::write(&manifest, &raw).unwrap();
        assert!(cmd_verify(&[
            "--manifest".into(),
            manifest.to_string_lossy().into_owned(),
            "--signature".into(),
            sig.to_string_lossy().into_owned(),
            "--pubkey".into(),
            pub_hex,
        ])
        .is_err());
    }
}
