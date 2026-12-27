use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const SFX_MAGIC: &[u8; 8] = b"MCSFX001";
pub const SFX_TRAILER_LEN: usize = 88;
pub const SFX_DICT_SIZE: u32 = 8 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SfxTrailer {
    pub payload_offset: u64,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub payload_blake3: [u8; 32],
    pub version: String,
}

impl SfxTrailer {
    pub fn parse_from_file(path: &Path) -> io::Result<Option<Self>> {
        let mut f = File::open(path)?;
        let file_len = f.metadata()?.len();
        if file_len < SFX_TRAILER_LEN as u64 {
            return Ok(None);
        }
        f.seek(SeekFrom::End(-(SFX_TRAILER_LEN as i64)))?;
        let mut raw = [0u8; SFX_TRAILER_LEN];
        f.read_exact(&mut raw)?;

        if &raw[0..8] != SFX_MAGIC {
            return Ok(None);
        }

        let payload_offset = u64::from_le_bytes(raw[8..16].try_into().unwrap());
        let compressed_size = u64::from_le_bytes(raw[16..24].try_into().unwrap());
        let uncompressed_size = u64::from_le_bytes(raw[24..32].try_into().unwrap());
        let mut payload_blake3 = [0u8; 32];
        payload_blake3.copy_from_slice(&raw[32..64]);
        let ver_len = (raw[64] as usize).min(23);
        let version = String::from_utf8_lossy(&raw[65..65 + ver_len]).to_string();

        // Validate bounds strictly so a corrupted or truncated file never panics
        let expected_len = payload_offset
            .checked_add(compressed_size)
            .and_then(|v| v.checked_add(SFX_TRAILER_LEN as u64));
        if expected_len != Some(file_len) || payload_offset == 0 || compressed_size == 0 {
            return Ok(None);
        }

        Ok(Some(Self {
            payload_offset,
            compressed_size,
            uncompressed_size,
            payload_blake3,
            version,
        }))
    }
}

/// Extracts the LZMA2-compressed `MinClean.exe` payload from `self_exe` into `dest_path`,
/// verifying BLAKE3 integrity and exact uncompressed size on the fly.
pub fn extract_payload_verified<F>(
    self_exe: &Path,
    trailer: &SfxTrailer,
    dest_path: &Path,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(u64, u64),
{
    let mut f = File::open(self_exe).map_err(|e| format!("Cannot open installer binary: {e}"))?;
    f.seek(SeekFrom::Start(trailer.payload_offset))
        .map_err(|e| format!("Cannot seek to SFX payload: {e}"))?;

    let limited = f.take(trailer.compressed_size);
    let buf_reader = BufReader::with_capacity(128 * 1024, limited);
    let mut decoder = lzma_rust2::Lzma2Reader::new(buf_reader, SFX_DICT_SIZE, None);

    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create target directory: {e}"))?;
    }

    let out_file = File::create(dest_path)
        .map_err(|e| format!("Cannot write {}: {e}", dest_path.display()))?;
    let mut writer = BufWriter::with_capacity(256 * 1024, out_file);
    let mut hasher = blake3::Hasher::new();

    let mut written: u64 = 0;
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = decoder.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(dest_path);
            format!("LZMA2 decompression failed: {e}")
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        writer.write_all(&buf[..n]).map_err(|e| {
            let _ = fs::remove_file(dest_path);
            format!("Disk write error: {e}")
        })?;
        written = written.saturating_add(n as u64);
        on_progress(written, trailer.uncompressed_size);
    }

    writer.flush().map_err(|e| {
        let _ = fs::remove_file(dest_path);
        format!("Disk flush error: {e}")
    })?;
    drop(writer);

    if written != trailer.uncompressed_size {
        let _ = fs::remove_file(dest_path);
        return Err(format!(
            "Extracted payload size mismatch (expected {} bytes, got {} bytes)",
            trailer.uncompressed_size, written
        ));
    }

    let actual_hash = *hasher.finalize().as_bytes();
    if actual_hash != trailer.payload_blake3 {
        let _ = fs::remove_file(dest_path);
        return Err("Payload BLAKE3 integrity verification failed (file corrupted)".to_string());
    }

    Ok(())
}

/// Writes a clean, payload-free MinClean Uninstaller (`Uninstall.exe`) by copying
/// only the first `trailer.payload_offset` bytes of the running installer binary.
pub fn write_stripped_uninstaller(
    self_exe: &Path,
    trailer: &SfxTrailer,
    dest_path: &Path,
) -> Result<(), String> {
    let f = File::open(self_exe).map_err(|e| format!("Cannot open installer stub: {e}"))?;
    let mut limited = BufReader::with_capacity(128 * 1024, f.take(trailer.payload_offset));
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create target directory: {e}"))?;
    }
    let out = File::create(dest_path)
        .map_err(|e| format!("Cannot create {}: {e}", dest_path.display()))?;
    let mut writer = BufWriter::with_capacity(128 * 1024, out);
    let copied = io::copy(&mut limited, &mut writer)
        .map_err(|e| format!("Failed writing Uninstall.exe: {e}"))?;
    writer
        .flush()
        .map_err(|e| format!("Failed flushing Uninstall.exe: {e}"))?;

    if copied != trailer.payload_offset {
        let _ = fs::remove_file(dest_path);
        return Err("Incomplete Uninstall.exe stub extraction".to_string());
    }
    Ok(())
}

/// Decompresses an embedded LZMA2 asset (such as compressed bundled fonts).
pub fn decompress_embedded_lzma2(compressed: &[u8]) -> Vec<u8> {
    let mut reader = lzma_rust2::Lzma2Reader::new(compressed, SFX_DICT_SIZE, None);
    let mut out = Vec::with_capacity(compressed.len() * 3);
    reader
        .read_to_end(&mut out)
        .expect("Embedded LZMA2 asset decompression failed");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_fake_sfx_with_preset(
        stub: &[u8],
        payload: &[u8],
        version: &str,
        preset: u32,
    ) -> Vec<u8> {
        let mut compressed = Vec::new();
        {
            let mut lzma_opts = lzma_rust2::LzmaOptions::with_preset(preset);
            lzma_opts.dict_size = lzma_opts.dict_size.min(SFX_DICT_SIZE);
            let opts = lzma_rust2::Lzma2Options {
                lzma_options: lzma_opts,
                ..Default::default()
            };
            let mut w = lzma_rust2::Lzma2Writer::new(&mut compressed, opts);
            w.write_all(payload).unwrap();
            w.finish().unwrap();
        }
        let hash = *blake3::hash(payload).as_bytes();
        let mut trailer = [0u8; SFX_TRAILER_LEN];
        trailer[0..8].copy_from_slice(SFX_MAGIC);
        trailer[8..16].copy_from_slice(&(stub.len() as u64).to_le_bytes());
        trailer[16..24].copy_from_slice(&(compressed.len() as u64).to_le_bytes());
        trailer[24..32].copy_from_slice(&(payload.len() as u64).to_le_bytes());
        trailer[32..64].copy_from_slice(&hash);
        trailer[64] = version.len() as u8;
        trailer[65..65 + version.len()].copy_from_slice(version.as_bytes());

        let mut out = Vec::new();
        out.extend_from_slice(stub);
        out.extend_from_slice(&compressed);
        out.extend_from_slice(&trailer);
        out
    }

    fn build_fake_sfx(stub: &[u8], payload: &[u8], version: &str) -> Vec<u8> {
        build_fake_sfx_with_preset(stub, payload, version, 2)
    }

    #[test]
    fn sfx_roundtrip_extracts_verified_payload_and_clean_uninstaller() {
        let tmp = tempfile::tempdir().unwrap();
        let stub = b"MZ_FAKE_MINCLEAN_SETUP_STUB_HEADER_BYTES";
        let payload: Vec<u8> = (0..128 * 1024).map(|i| (i % 251) as u8).collect();
        let sfx_bytes = build_fake_sfx(stub, &payload, "0.4.0");
        let sfx_path = tmp.path().join("MinClean_0.4.0_Native_x64-setup.exe");
        fs::write(&sfx_path, &sfx_bytes).unwrap();

        let trailer = SfxTrailer::parse_from_file(&sfx_path)
            .unwrap()
            .expect("valid trailer");
        assert_eq!(trailer.version, "0.4.0");
        assert_eq!(trailer.payload_offset, stub.len() as u64);
        assert_eq!(trailer.uncompressed_size, payload.len() as u64);

        let extracted = tmp.path().join("MinClean.exe");
        let mut last_done = 0u64;
        extract_payload_verified(&sfx_path, &trailer, &extracted, |done, _tot| {
            last_done = done;
        })
        .unwrap();
        assert_eq!(last_done, payload.len() as u64);
        assert_eq!(fs::read(&extracted).unwrap(), payload);

        let uninst = tmp.path().join("Uninstall.exe");
        write_stripped_uninstaller(&sfx_path, &trailer, &uninst).unwrap();
        assert_eq!(fs::read(&uninst).unwrap(), stub);
        assert!(SfxTrailer::parse_from_file(&uninst).unwrap().is_none());
    }

    #[test]
    fn sfx_rejects_corrupted_blake3_and_deletes_output() {
        let tmp = tempfile::tempdir().unwrap();
        let stub = b"MZ_FAKE_STUB";
        let payload = b"Valid MinClean Payload Content 1234567890";
        let mut sfx_bytes = build_fake_sfx(stub, payload, "0.4.0");
        // Flip one byte in the stored BLAKE3 hash inside the trailer
        let hash_byte_idx = sfx_bytes.len() - SFX_TRAILER_LEN + 32;
        sfx_bytes[hash_byte_idx] ^= 0xFF;

        let sfx_path = tmp.path().join("tampered-setup.exe");
        fs::write(&sfx_path, &sfx_bytes).unwrap();
        let trailer = SfxTrailer::parse_from_file(&sfx_path).unwrap().unwrap();
        let extracted = tmp.path().join("MinClean.exe");
        let err = extract_payload_verified(&sfx_path, &trailer, &extracted, |_, _| {}).unwrap_err();
        assert!(err.contains("BLAKE3"));
        assert!(!extracted.exists());
    }

    #[test]
    fn sfx_roundtrip_preset_9_with_clamped_dict_size() {
        let tmp = tempfile::tempdir().unwrap();
        let stub = b"MZ_FAKE_STUB_P9";
        let payload: Vec<u8> = (0..64 * 1024).map(|i| ((i * 31) % 251) as u8).collect();
        let sfx_bytes = build_fake_sfx_with_preset(stub, &payload, "0.6.0", 9);
        let sfx_path = tmp.path().join("preset9-setup.exe");
        fs::write(&sfx_path, &sfx_bytes).unwrap();

        let trailer = SfxTrailer::parse_from_file(&sfx_path).unwrap().unwrap();
        let extracted = tmp.path().join("MinClean.exe");
        extract_payload_verified(&sfx_path, &trailer, &extracted, |_, _| {}).unwrap();
        assert_eq!(fs::read(&extracted).unwrap(), payload);
    }
}
