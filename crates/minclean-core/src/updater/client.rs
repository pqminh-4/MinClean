use super::apply::detect_install_kind;
use super::verify::{
    embedded_pubkey_bytes, is_newer_stable_version, validate_download_url,
    verify_manifest_signature,
};
use super::{ArtifactSpec, InstallKind, UpdateDownloadProgress, UpdateInfo, UpdateManifest};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/pqminh-4/MinClean/releases/latest/download/latest.json";
pub const DEFAULT_SIGNATURE_URL: &str =
    "https://github.com/pqminh-4/MinClean/releases/latest/download/latest.json.sig";

const MAX_MANIFEST_BYTES: u64 = 512 * 1024; // 512 KB cap for manifest safety

fn build_agent(timeout_secs: u64) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();
    // Disable automatic redirects so EVERY redirect hop is explicitly validated against
    // `ALLOWED_DOWNLOAD_HOSTS` before connecting!
    let cfg = ureq::Agent::config_builder()
        .tls_config(tls)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .user_agent(format!("MinClean-Updater/{}", env!("CARGO_PKG_VERSION")))
        .build();
    cfg.into()
}

fn resolve_redirect_url(base_url: &str, location: &str) -> String {
    let loc = location.trim();
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return loc.to_string();
    }
    if let Some(scheme_end) = base_url.find("://") {
        let after_scheme = &base_url[scheme_end + 3..];
        let origin_len = after_scheme
            .find('/')
            .map(|p| scheme_end + 3 + p)
            .unwrap_or(base_url.len());
        let origin = &base_url[..origin_len];
        if loc.starts_with('/') {
            return format!("{origin}{loc}");
        }
        return format!("{origin}/{loc}");
    }
    loc.to_string()
}

fn get_validated(
    agent: &ureq::Agent,
    initial_url: &str,
    allow_localhost_http: bool,
) -> Result<ureq::http::Response<ureq::Body>, String> {
    let mut current_url = initial_url.to_string();
    for _hop in 0..=5 {
        validate_download_url(&current_url, allow_localhost_http)?;
        let resp = agent
            .get(&current_url)
            .call()
            .map_err(|e| format!("HTTP request failed: {e}"))?;
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let loc = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "Redirect response missing Location header".to_string())?;
            current_url = resolve_redirect_url(&current_url, loc);
            continue;
        }
        return Ok(resp);
    }
    Err("Too many HTTP redirects while fetching update".to_string())
}

/// Checks GitHub Releases (`pqminh-4/MinClean`) for a newer signed stable version.
pub fn check_for_updates(current_version: &str) -> Result<Option<UpdateInfo>, String> {
    let pubkey = embedded_pubkey_bytes()?;
    let install_kind = detect_install_kind();
    check_for_updates_from(
        DEFAULT_MANIFEST_URL,
        DEFAULT_SIGNATURE_URL,
        current_version,
        &pubkey,
        install_kind,
        false,
    )
}

/// Parameterized update checker used by both production and local mock-server tests.
pub fn check_for_updates_from(
    manifest_url: &str,
    sig_url: &str,
    current_version: &str,
    pubkey: &[u8; 32],
    install_kind: InstallKind,
    allow_localhost_http: bool,
) -> Result<Option<UpdateInfo>, String> {
    validate_download_url(manifest_url, allow_localhost_http)?;
    validate_download_url(sig_url, allow_localhost_http)?;

    let agent = build_agent(15);

    let mut m_resp = get_validated(&agent, manifest_url, allow_localhost_http)
        .map_err(|e| format!("Failed fetching update manifest: {e}"))?;
    let mut raw_manifest = Vec::with_capacity(2048);
    m_resp
        .body_mut()
        .as_reader()
        .take(MAX_MANIFEST_BYTES)
        .read_to_end(&mut raw_manifest)
        .map_err(|e| format!("Failed reading update manifest: {e}"))?;

    let mut s_resp = get_validated(&agent, sig_url, allow_localhost_http)
        .map_err(|e| format!("Failed fetching update signature: {e}"))?;
    let mut sig_str = String::new();
    s_resp
        .body_mut()
        .as_reader()
        .take(1024)
        .read_to_string(&mut sig_str)
        .map_err(|e| format!("Failed reading update signature: {e}"))?;

    // 1. Cryptographic Ed25519 verification BEFORE trusting any JSON field!
    verify_manifest_signature(&raw_manifest, &sig_str, pubkey)?;

    // 2. Parse manifest & validate schema + semver
    let manifest: UpdateManifest = serde_json::from_slice(&raw_manifest)
        .map_err(|e| format!("Signed manifest JSON is invalid: {e}"))?;

    if manifest.schema_version != 1 {
        return Err(format!(
            "Unsupported update manifest schema version: {}",
            manifest.schema_version
        ));
    }

    if !is_newer_stable_version(current_version, &manifest.version)? {
        return Ok(None);
    }

    let artifact = match install_kind {
        InstallKind::NsisInstalled { .. } => manifest.artifacts.windows_x64_nsis,
        InstallKind::Portable { .. } => manifest.artifacts.windows_x64_portable,
    };

    // 3. Validate both artifact URL and release URL host/TLS before exposing UpdateInfo
    validate_download_url(&artifact.url, allow_localhost_http)?;
    validate_download_url(&manifest.release_url, allow_localhost_http)?;

    Ok(Some(UpdateInfo {
        current_version: current_version.to_string(),
        version: manifest.version,
        published_at: manifest.published_at,
        release_url: manifest.release_url,
        notes_vi: manifest.notes_vi,
        notes_en: manifest.notes_en,
        install_kind,
        artifact,
    }))
}

/// Streams an update artifact to disk while computing BLAKE3 on-the-fly, reporting progress,
/// supporting cooperative cancellation, and deleting `.part` immediately on error/hash mismatch.
pub fn download_update_artifact<F>(
    artifact: &ArtifactSpec,
    dest_path: &Path,
    cancel: &Arc<AtomicBool>,
    allow_localhost_http: bool,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(UpdateDownloadProgress),
{
    validate_download_url(&artifact.url, allow_localhost_http)?;

    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating update cache directory: {e}"))?;
    }

    let part_path = PathBuf::from(format!("{}.part", dest_path.display()));
    let _ = fs::remove_file(&part_path);

    let agent = build_agent(300);
    let mut resp = get_validated(&agent, &artifact.url, allow_localhost_http)
        .map_err(|e| format!("Failed downloading update package: {e}"))?;

    let header_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let total_bytes = if artifact.size_bytes > 0 {
        artifact.size_bytes
    } else {
        header_len
    };

    let mut file = File::create(&part_path)
        .map_err(|e| format!("Cannot create staging file {}: {e}", part_path.display()))?;
    let mut reader = resp.body_mut().as_reader();
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];

    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut downloaded: u64 = 0;

    let download_res: Result<(), String> = loop {
        if cancel.load(Ordering::Relaxed) {
            break Err("Update download cancelled".to_string());
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) => n,
            Err(e) => break Err(format!("Network error while downloading update: {e}")),
        };
        if let Err(e) = file.write_all(&buf[..n]) {
            break Err(format!("Disk write error while staging update: {e}"));
        }
        hasher.update(&buf[..n]);
        downloaded += n as u64;

        if last_emit.elapsed() >= Duration::from_millis(75) {
            let elapsed_s = started.elapsed().as_secs_f64().max(0.001);
            on_progress(UpdateDownloadProgress {
                downloaded_bytes: downloaded,
                total_bytes: total_bytes.max(downloaded),
                bytes_per_sec: (downloaded as f64 / elapsed_s) as u64,
                verifying: false,
            });
            last_emit = Instant::now();
        }
    };

    drop(file);

    if let Err(err) = download_res {
        let _ = fs::remove_file(&part_path);
        return Err(err);
    }

    on_progress(UpdateDownloadProgress {
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.max(downloaded),
        bytes_per_sec: (downloaded as f64 / started.elapsed().as_secs_f64().max(0.001)) as u64,
        verifying: true,
    });

    // Verify computed BLAKE3 against the Ed25519-signed manifest hash
    let actual_hex = hasher.finalize().to_hex().to_string();
    let expected_hex = artifact.blake3.trim().to_ascii_lowercase();
    if actual_hex != expected_hex {
        let _ = fs::remove_file(&part_path);
        return Err(format!(
            "BLAKE3 integrity check failed! File deleted for safety (expected {expected_hex}, got {actual_hex})"
        ));
    }

    let _ = fs::remove_file(dest_path);
    fs::rename(&part_path, dest_path).map_err(|e| {
        let _ = fs::remove_file(&part_path);
        format!("Failed finalizing verified update package: {e}")
    })?;

    Ok(dest_path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::ManifestArtifacts;
    use base64::Engine;
    use ed25519_dalek::{Signer, SigningKey};
    use std::io::Write as IoWrite;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn end_to_end_signed_check_download_and_corrupt_rejection() {
        let sk = SigningKey::from_bytes(&[42u8; 32]);
        let pk = sk.verifying_key().to_bytes();

        let payload_bytes = vec![0x5Au8; 192 * 1024]; // 192 KB mock binary
        let good_hash = blake3::hash(&payload_bytes).to_hex().to_string();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://127.0.0.1:{}", addr.port());

        let manifest = UpdateManifest {
            schema_version: 1,
            version: "0.3.0".to_string(),
            published_at: "2026-12-15T12:00:00Z".to_string(),
            release_url: "https://github.com/pqminh-4/MinClean/releases/tag/v0.3.0".to_string(),
            notes_vi: "Bản cập nhật thử nghiệm".to_string(),
            notes_en: "Test update release".to_string(),
            artifacts: ManifestArtifacts {
                windows_x64_nsis: ArtifactSpec {
                    url: format!("{base}/setup.exe"),
                    blake3: good_hash.clone(),
                    size_bytes: payload_bytes.len() as u64,
                },
                windows_x64_portable: ArtifactSpec {
                    url: format!("{base}/MinClean.exe"),
                    blake3: good_hash.clone(),
                    size_bytes: payload_bytes.len() as u64,
                },
            },
        };
        let manifest_bytes = serde_json::to_vec(&manifest).unwrap();
        let sig_b64 =
            base64::engine::general_purpose::STANDARD.encode(sk.sign(&manifest_bytes).to_bytes());

        let mut bad_payload = payload_bytes.clone();
        bad_payload[4096] ^= 0xFF;

        let m_clone = manifest_bytes.clone();
        let s_clone = sig_b64.as_bytes().to_vec();
        let p_clone = payload_bytes.clone();
        let b_clone = bad_payload.clone();

        let srv = thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut req_buf = [0u8; 2048];
                let n = stream.read(&mut req_buf).unwrap_or(0);
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                let req_path = req_str
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let body: &[u8] = match req_path {
                    "/latest.json" => &m_clone,
                    "/latest.json.sig" => &s_clone,
                    "/MinClean.exe" => &p_clone,
                    "/corrupt.exe" => &b_clone,
                    _ => &[],
                };
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(body);
            }
        });

        let tmp = tempfile::tempdir().unwrap();
        let info = check_for_updates_from(
            &format!("{base}/latest.json"),
            &format!("{base}/latest.json.sig"),
            "0.2.0",
            &pk,
            InstallKind::Portable {
                exe_path: tmp.path().join("MinClean.exe"),
            },
            true,
        )
        .unwrap()
        .expect("Expected update 0.3.0 available");

        assert_eq!(info.version, "0.3.0");

        // 1. Valid download verifies BLAKE3 cleanly
        let cancel = Arc::new(AtomicBool::new(false));
        let dest = tmp.path().join("staged_MinClean.exe");
        let mut saw_verify = false;
        let verified = download_update_artifact(&info.artifact, &dest, &cancel, true, |p| {
            if p.verifying {
                saw_verify = true;
            }
        })
        .unwrap();
        assert!(verified.exists());
        assert!(saw_verify);

        // 2. Corrupt download MUST fail BLAKE3 check AND remove staging .part file!
        let corrupt_spec = ArtifactSpec {
            url: format!("{base}/corrupt.exe"),
            blake3: good_hash,
            size_bytes: bad_payload.len() as u64,
        };
        let corrupt_dest = tmp.path().join("corrupt_out.exe");
        let err = download_update_artifact(&corrupt_spec, &corrupt_dest, &cancel, true, |_| {});
        assert!(err.is_err());
        assert!(!corrupt_dest.exists());
        assert!(!PathBuf::from(format!("{}.part", corrupt_dest.display())).exists());

        let _ = srv.join();
    }

    #[test]
    fn follows_github_style_302_redirects_with_sas_ampersand_queries() {
        use ed25519_dalek::{Signer, SigningKey};
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let sk = SigningKey::from_bytes(&[19u8; 32]);
        let pk = sk.verifying_key().to_bytes();

        let payload_bytes = vec![0x5Au8; 64 * 1024];
        let good_hash = blake3::hash(&payload_bytes).to_hex().to_string();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://127.0.0.1:{}", addr.port());

        let manifest = UpdateManifest {
            schema_version: 1,
            version: "0.8.0".to_string(),
            published_at: "2026-12-30T12:00:00Z".to_string(),
            release_url: "https://github.com/pqminh-4/MinClean/releases/tag/v0.8.0".to_string(),
            notes_vi: "Kiểm thử redirect".to_string(),
            notes_en: "Redirect test".to_string(),
            artifacts: ManifestArtifacts {
                windows_x64_nsis: ArtifactSpec {
                    url: format!("{base}/releases/download/v0.8.0/setup.exe"),
                    blake3: good_hash.clone(),
                    size_bytes: payload_bytes.len() as u64,
                },
                windows_x64_portable: ArtifactSpec {
                    url: format!("{base}/releases/download/v0.8.0/MinClean.exe"),
                    blake3: good_hash.clone(),
                    size_bytes: payload_bytes.len() as u64,
                },
            },
        };
        let manifest_bytes = serde_json::to_vec(&manifest).unwrap();
        let sig_b64 =
            base64::engine::general_purpose::STANDARD.encode(sk.sign(&manifest_bytes).to_bytes());

        let m_clone = manifest_bytes.clone();
        let s_clone = sig_b64.as_bytes().to_vec();
        let p_clone = payload_bytes.clone();
        let base_srv = base.clone();

        let srv = thread::spawn(move || {
            for _ in 0..7 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut req_buf = [0u8; 2048];
                let n = stream.read(&mut req_buf).unwrap_or(0);
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                let req_path = req_str
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");

                let resp = match req_path {
                    "/releases/latest/download/latest.json" => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {base_srv}/releases/download/v0.8.0/latest.json\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes(),
                    "/releases/download/v0.8.0/latest.json" => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {base_srv}/cdn/latest.json?sp=r&sv=2018-11-09&sr=b&sig=abc%2B123&jwt=tok.en\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes(),
                    "/releases/latest/download/latest.json.sig" => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {base_srv}/cdn/latest.json.sig?sp=r&sv=2018-11-09&sig=sig1&jwt=tok2\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes(),
                    "/releases/download/v0.8.0/MinClean.exe" => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {base_srv}/cdn/MinClean.exe?sp=r&sv=2018-11-09&se=2026&sig=xyz&jwt=tok3\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes(),
                    p if p.starts_with("/cdn/latest.json?") => {
                        let mut h = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            m_clone.len()
                        )
                        .into_bytes();
                        h.extend_from_slice(&m_clone);
                        h
                    }
                    p if p.starts_with("/cdn/latest.json.sig?") => {
                        let mut h = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            s_clone.len()
                        )
                        .into_bytes();
                        h.extend_from_slice(&s_clone);
                        h
                    }
                    p if p.starts_with("/cdn/MinClean.exe?") => {
                        let mut h = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            p_clone.len()
                        )
                        .into_bytes();
                        h.extend_from_slice(&p_clone);
                        h
                    }
                    _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_vec(),
                };
                let _ = stream.write_all(&resp);
            }
        });

        let tmp = tempfile::tempdir().unwrap();
        let info = check_for_updates_from(
            &format!("{base}/releases/latest/download/latest.json"),
            &format!("{base}/releases/latest/download/latest.json.sig"),
            "0.7.0",
            &pk,
            InstallKind::Portable {
                exe_path: tmp.path().join("MinClean.exe"),
            },
            true,
        )
        .unwrap()
        .expect("Expected 0.8.0 update through 302 SAS redirects");
        assert_eq!(info.version, "0.8.0");

        let cancel = Arc::new(AtomicBool::new(false));
        let dest = tmp.path().join("downloaded.exe");
        let verified =
            download_update_artifact(&info.artifact, &dest, &cancel, true, |_| {}).unwrap();
        assert!(verified.exists());
        let _ = srv.join();
    }
}
