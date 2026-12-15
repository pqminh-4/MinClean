use base64::Engine;
use chrono::Utc;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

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
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating parent dir: {e}"))?;
        }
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
        version: clean_ver.clone(),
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

    let parsed: UpdateManifest = serde_json::from_slice(&raw_manifest)
        .map_err(|e| format!("Manifest JSON invalid: {e}"))?;

    println!(
        "OK: Ed25519 signature verified for MinClean v{}",
        parsed.version
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(|s| s.as_str()) {
        Some("keygen") => cmd_keygen(&args[1..]),
        Some("sign") => cmd_sign(&args[1..]),
        Some("verify") => cmd_verify(&args[1..]),
        _ => {
            eprintln!("Usage:");
            eprintln!("  minclean-release keygen [--out-secret <path>]");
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
