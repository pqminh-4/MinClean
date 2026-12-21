# MinClean v0.5 — VisionOS Spatial Bento (100% Pure Rust Native)

**1-Second NTFS `$MFT` Disk Intelligence, System/GPU Cleaner & Developer Hygiene Suite for Windows** — rendered natively on the GPU with **Iced 0.14 (`wgpu` DirectX 12)**, **Zero WebView2**, **Zero Electron**, **Zero JavaScript**.

## Highlights

- **Studio Aurora Native GPU UI**: Frameless Windows 11 rounded-corner chrome with 8-direction resize, double-click maximize, keyboard shortcuts (`Esc`, `Backspace`/`Alt+←`, `F5`), ultra-slim 62px tooltip icon rail, scrollable drive header bar, GPU-cached **Luminous Radial Sunburst** (120-tick dial + live drive/folder hub ring) & **2.5D Cushion Treemap** (with floating hover tooltips), Category Breakdown strip, pagination & sorting, and floating glass pill dock.
- **1-Second NTFS `$MFT` Scanner**: Direct Win32 IOCTL raw volume `$MFT` parser (512B USA fixup stride for both 512e and 4Kn NVMe drives, fragmented Data Runs, resident & non-resident `$ATTRIBUTE_LIST`, CompactOS `WofCompressedData` accuracy, `$BadClus`/sparse protection, hardlink deduplication) + multi-threaded Win32 `FindFirstFileExW` (`FIND_FIRST_EX_LARGE_FETCH`, UNC & real cluster size) fallback + 1-click UAC Admin elevation that preserves your active drive & settings.
- **Zero-IPC In-Place Architecture**: UI reads directly from `Arc<FileArena>` in shared RAM (<50ns lookup, ~30 MB RAM, instant in-place `mark_deleted` updates without rescanning the drive).
- **Safe Windows, Recycle Bin, GPU Shader & Multi-Profile Browser Cleaner**: Immutable Safety Kernel (`%SystemRoot%`/`System32`/`WinSxS`/`.git`/`.env`/custom user exclusions + path traversal protection), Windows Recycle Bin cleanup, NVIDIA/AMD/Intel/DirectX/Vulkan shader caches, all Chromium profiles (Chrome, Edge, Brave, Opera/GX, Vivaldi) + Firefox `cache2`, Dry-Run preview, and clear Admin permission indicators.
- **Manifest-Verified Dev Hygiene**: Detects `node_modules`, `target/`, `.next`, `.nuxt`, `.svelte-kit`, `.angular`, `.astro`, `.venv`, `.mypy_cache`, `.ruff_cache`, `.dart_tool` (Flutter), `.NET` (`bin`/`obj` for `.csproj`/`.fsproj`/`.vbproj`), CMake builds, and Global Package Caches (`npm`, `yarn`, `bun`, `cargo`, `pip`, `uv`, `nuget`, `gradle`, `maven`, `go`, read-only telemetry for `pnpm`, `Docker WSL2`, `HuggingFace`, `Ollama`).
- **4-Stage SIMD BLAKE3 Deduplicator**: Size + Early Inode Buckets → 4KB Head/Mid/Tail Pre-Hash → Full SIMD BLAKE3 (with live 4-stage progress) → Recycle Bin, Permanent Delete, or anti-TOCTOU crash-safe **NTFS Hardlink Merge**.
- **Deep Uninstaller (Win32/MSI + Microsoft Store / MSIX)**: Parallel native RGBA icon extraction (`GetObjectW` + `hbmMask`), O(depth) real folder size lookup from `FileArena`, UAC-aware `ShellExecuteExW` native uninstallation + `Remove-AppxPackage` for Store apps, confidence-scored leftover scanner with shared-publisher protection, and collision-proof automatic `.reg` backup & UAC-safe restore.
- **100% Pure-Rust Studio Aurora Installer & Uninstaller**: Custom Win32 + `tiny-skia` + `fontdue` frameless Windows 11 Split Hero installer (`minclean-setup`, Zero NSIS, Zero WebView) with Per-User (no UAC) & All-Users (`Program Files` on-demand UAC) scopes, Explorer context menu (`Scan with MinClean`), live disk space check, LZMA2 + BLAKE3 self-extracting payload, and a matching ~1 MB Studio Aurora Uninstaller.
- **Bilingual VI / EN & Persistent Settings**: Instant Vietnamese / English switching, embedded `Inter` & `JetBrains Mono` fonts, auto-saved `%LOCALAPPDATA%\MinClean\settings.json`, and full Cleanup Audit Log.

## Download

Grab the latest Windows x64 installer or portable executable from the [GitHub Releases](https://github.com/pqminh-4/MinClean/releases) page:

- **Installer**: `MinClean_0.5.0_Native_x64-setup.exe`
- **Portable**: `MinClean.exe`
- **Signed Manifest**: `latest.json` + `latest.json.sig` (Ed25519 + BLAKE3)

## Build & Run (Pure Rust)

```powershell
# Run strict Clippy check & unit tests (40/40 tests)
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -- --nocapture

# Run in development mode
cargo run -p minclean-native

# Build optimized Windows Release binaries (MinClean.exe, minclean-setup.exe, minclean-release.exe)
cargo build --release -p minclean-native -p minclean-setup -p minclean-release

# Pack 100% Pure-Rust Studio Aurora Windows Setup Installer (LZMA2 + BLAKE3)
target\release\minclean-release.exe pack --version 0.5.0 --stub target\release\minclean-setup.exe --payload target\release\MinClean.exe --out target\release\bundle\MinClean_0.5.0_Native_x64-setup.exe

# Sign a Release Locally (requires MINCLEAN_SIGNING_KEY env var)
target\release\minclean-release.exe sign --version 0.5.0 --installer target\release\bundle\MinClean_0.5.0_Native_x64-setup.exe --portable target\release\MinClean.exe --out-dir release_out
```

## Signed Auto-Update (GitHub Releases)

MinClean automatically checks `pqminh-4/MinClean` GitHub Releases every 6 hours (toggleable in Settings):
- **Cryptographic Verification**: `latest.json` is strictly verified with an embedded **Ed25519** public key (`verify_strict`), download URLs are restricted to HTTPS GitHub hosts, downgrades are blocked via `semver`, and streamed artifacts are verified with **BLAKE3** on-the-fly.
- **Smart Hybrid Apply**: Installed copies update silently via `/S /RELAUNCH` (supporting both Per-User HKCU and All-Users HKLM with automatic on-demand UAC), while standalone Portable binaries perform a crash-safe atomic `.exe` → `.exe.old` swap and clean up `.old` on restart — preserving Administrator (MFT Turbo) elevation automatically.
- **Automated Releases**: Push a matching `vX.Y.Z` tag (with `MINCLEAN_SIGNING_KEY` configured in GitHub Secrets) to trigger `.github/workflows/release.yml`.


## License

[MIT](LICENSE)
