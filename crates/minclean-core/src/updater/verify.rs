use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;

/// Embedded Ed25519 Public Key for MinClean official releases (`pqminh-4/MinClean`).
/// Private signing key lives exclusively in GitHub Actions Secret `MINCLEAN_SIGNING_KEY`.
pub const EMBEDDED_PUBLIC_KEY_HEX: &str =
    "d1f30d96ecdb24c7c4474ce4c70ab27c48f8d8c796bdc8ff20ad7911987f680d";

const ALLOWED_DOWNLOAD_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

pub fn parse_pubkey_hex(hex: &str) -> Result<[u8; 32], String> {
    let clean = hex.trim();
    if clean.len() != 64 {
        return Err(format!(
            "Ed25519 public key hex must be 64 characters (got {})",
            clean.len()
        ));
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16)
            .map_err(|e| format!("Invalid hex in public key: {e}"))?;
    }
    Ok(out)
}

pub fn embedded_pubkey_bytes() -> Result<[u8; 32], String> {
    parse_pubkey_hex(EMBEDDED_PUBLIC_KEY_HEX)
}

/// Strictly verifies an Ed25519 detached signature (base64) over the exact raw `latest.json` bytes.
pub fn verify_manifest_signature(
    raw_manifest_bytes: &[u8],
    signature_b64: &str,
    pubkey_bytes: &[u8; 32],
) -> Result<(), String> {
    let vk = VerifyingKey::from_bytes(pubkey_bytes)
        .map_err(|e| format!("Invalid embedded Ed25519 verifying key: {e}"))?;

    let sig_vec = base64::engine::general_purpose::STANDARD
        .decode(signature_b64.trim())
        .map_err(|e| format!("Invalid base64 update signature: {e}"))?;
    let sig_arr: [u8; 64] = sig_vec
        .try_into()
        .map_err(|_| "Update signature must be exactly 64 bytes".to_string())?;
    let sig = Signature::from_bytes(&sig_arr);

    vk.verify_strict(raw_manifest_bytes, &sig).map_err(|_| {
        "Ed25519 signature verification failed — update manifest rejected!".to_string()
    })
}

/// Enforces HTTPS-only, strict GitHub release host allowlist, and blocks userinfo (`@`)
/// spoofing, whitespace, control characters, and shell/HTML metacharacters while permitting
/// standard URL query parameters (`&`, `=`, `%`, `+`) used by GitHub Releases CDN redirects.
pub fn validate_download_url(url: &str, allow_localhost_http: bool) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '"' | '\'' | '`' | '|' | ';' | '^' | '<' | '>' | '\\')
        })
    {
        return Err(format!(
            "Unsafe or malformed update URL rejected: {trimmed}"
        ));
    }

    if allow_localhost_http {
        if let Some(rest) = trimmed.strip_prefix("http://127.0.0.1:") {
            let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            let port_part = &rest[..authority_end];
            if !port_part.is_empty() && port_part.chars().all(|c| c.is_ascii_digit()) {
                return Ok(());
            }
            return Err(format!("Invalid localhost test URL: {trimmed}"));
        }
    }

    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err(format!(
            "Insecure update URL rejected (HTTPS required): {trimmed}"
        ));
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty()
        || authority.contains('@')
        || !authority
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
    {
        return Err(format!("Invalid update URL authority: '{authority}'"));
    }
    let mut parts = authority.split(':');
    let host = parts.next().unwrap_or("").to_ascii_lowercase();
    if let Some(port) = parts.next() {
        if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) || parts.next().is_some() {
            return Err(format!("Invalid port in update URL: '{authority}'"));
        }
    }

    if ALLOWED_DOWNLOAD_HOSTS.iter().any(|&h| h == host) {
        Ok(())
    } else {
        Err(format!("Untrusted update download host rejected: '{host}'"))
    }
}

/// Strict SemVer anti-downgrade & Stable-only gate.
/// Returns `Ok(true)` ONLY when `remote` is a stable release strictly greater than `current`.
pub fn is_newer_stable_version(current: &str, remote: &str) -> Result<bool, String> {
    let cur = Version::parse(current.trim().trim_start_matches('v'))
        .map_err(|e| format!("Invalid current semver '{current}': {e}"))?;
    let rem = Version::parse(remote.trim().trim_start_matches('v'))
        .map_err(|e| format!("Invalid remote semver '{remote}': {e}"))?;

    // Stable channel ignores pre-release tags (e.g. 0.3.0-beta.1)
    if !rem.pre.is_empty() {
        return Ok(false);
    }

    Ok(rem > cur)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn ed25519_signature_accepts_valid_and_rejects_tampering() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pk = sk.verifying_key().to_bytes();
        let payload = br#"{"schemaVersion":1,"version":"0.3.0"}"#;
        let sig = sk.sign(payload);
        let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());

        assert!(verify_manifest_signature(payload, &sig_b64, &pk).is_ok());

        // Single-bit tamper in manifest JSON must be rejected
        let mut tampered = payload.to_vec();
        tampered[20] ^= 0x01;
        assert!(verify_manifest_signature(&tampered, &sig_b64, &pk).is_err());

        // Tampered signature must be rejected
        let mut bad_sig = sig.to_bytes();
        bad_sig[0] ^= 0xFF;
        let bad_b64 = base64::engine::general_purpose::STANDARD.encode(bad_sig);
        assert!(verify_manifest_signature(payload, &bad_b64, &pk).is_err());
    }

    #[test]
    fn semver_enforces_strict_anti_downgrade_and_stable_channel() {
        assert!(is_newer_stable_version("0.2.0", "0.3.0").unwrap());
        assert!(is_newer_stable_version("0.2.0", "v0.2.1").unwrap());
        assert!(!is_newer_stable_version("0.2.0", "0.2.0").unwrap());
        assert!(!is_newer_stable_version("0.2.0", "0.1.9").unwrap());
        assert!(!is_newer_stable_version("0.2.0", "0.3.0-beta.1").unwrap());
    }

    #[test]
    fn url_validator_enforces_https_and_github_hosts() {
        assert!(validate_download_url(
            "https://github.com/pqminh-4/MinClean/releases/download/v0.3.0/MinClean.exe",
            false
        )
        .is_ok());
        assert!(validate_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/foo.exe",
            false
        )
        .is_ok());
        // Real GitHub Releases 302 CDN redirect URLs contain SAS query strings with `&`, `=`, `%`, `+`
        assert!(validate_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/1497267449/asset?sp=r&sv=2018-11-09&sr=b&sig=abc%2Bdef%3D&jwt=eyJhbGciOiJIUzI1NiJ9",
            false
        )
        .is_ok());
        assert!(validate_download_url("http://github.com/pqminh-4/MinClean/a.exe", false).is_err());
        assert!(validate_download_url("https://evil.example.com/MinClean.exe", false).is_err());
        // Userinfo spoofing & dangerous metacharacters MUST be rejected!
        assert!(
            validate_download_url("https://github.com:443@evil.example/MinClean.exe", false)
                .is_err()
        );
        assert!(validate_download_url("https://github.com&evil.com/MinClean.exe", false).is_err());
        assert!(
            validate_download_url("https://github.com/pqminh-4/MinClean\"|cmd", false).is_err()
        );
        assert!(validate_download_url("https://github.com/pqminh-4/MinClean;calc", false).is_err());
    }

    #[test]
    fn embedded_public_key_parses_cleanly() {
        let pk = embedded_pubkey_bytes().unwrap();
        assert!(VerifyingKey::from_bytes(&pk).is_ok());
    }
}
