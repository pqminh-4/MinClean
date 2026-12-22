# MinClean v0.6 — VisionOS Spatial Bento (100% Pure Rust Native)

**1-Second NTFS `$MFT` Disk Intelligence, System/GPU Cleaner & Developer Hygiene Suite for Windows** — rendered natively on the GPU with **Iced 0.14 (`wgpu` DirectX 12)**, **Zero WebView2**, **Zero Electron**, **Zero JavaScript**.

## Highlights

- **MinDesign v3.2 VisionOS Spatial Bento UI**: Frameless Windows 11 rounded-corner chrome with Per-Monitor DPI v2 support, 8-direction resize handles, double-click maximize, true Windows 11 DWM Acrylic & ClearGlass (0-Blur) transparency, 5 Material Theme Modes (`VisionGlass`, `VisionGlassLight`, `ObsidianAurora`, `LuminousPearl`, `OpticalLite`), Left Hover-Expand Floating Pill Dock (60px → 208px with pin toggle), **0% idle CPU**, GPU-cached **120-Tick Radial Sunburst** & **2.5D Cushion Treemap**, and a searchable **Command Palette (`Ctrl+K`)**.
- **Full Keyboard Productivity**: `Ctrl+K` (Command Palette), `Ctrl+1..6` (switch tabs), `Ctrl+F` (focus search/filter), `Backspace` / `Alt+←` (zoom out), `F5` (rescan), `Enter` (confirm modal), `Esc` (dismiss modal / cancel active scan).
- **1-Second NTFS `$MFT` Scanner & Disk Analyzer**: Direct Win32 IOCTL raw volume `$MFT` parser (512B USA fixup stride for 512e/4Kn NVMe, fragmented Data Runs, resident & non-resident `$ATTRIBUTE_LIST`, CompactOS `WofCompressedData` accuracy, `$BadClus`/sparse protection, hardlink deduplication) + multi-threaded Win32 `FindFirstFileExW` fallback + **Folders | Largest Files** view modes, **Multi-Select Batch Delete**, Asc/Desc sorting, and **Dry-Run Preview Modal**.
- **Zero-IPC In-Place Architecture**: UI reads directly from `Arc<FileArena>` in shared RAM (<50ns lookup, instant in-place `mark_deleted` sync across Analyzer, Dev Hygiene, Deduplicator, and Uninstaller).
- **Immutable Safety Kernel & System/GPU Cleaner**: Blocks core Windows paths, symlinks/NTFS junctions, 8.3 short-path escapes, and any parent folder containing `.git`, `.ssh`, `.gnupg`, `.env*`, SSH private keys, or user Custom Protected Folders. Cleans Windows Temp, Recycle Bin (without escalating other targets to permanent delete), NVIDIA/AMD/Intel/DirectX/Vulkan shader caches, and all Chromium/Firefox profiles with expandable multi-path inspection and Dry-Run Preview.
- **Manifest-Verified Dev Hygiene**: Detects `node_modules`, `target/`, `.next`, `.nuxt`, `.svelte-kit`, `.angular`, `.astro`, `.venv`, `.mypy_cache`, `.ruff_cache`, `.dart_tool`, `.NET` (`bin`/`obj`), CMake builds, and Global Package Caches (`npm`, `yarn`, `bun`, `cargo`, `pip`, `uv`, `nuget`, `gradle`, `maven`, `go`, plus read-only telemetry with 1-click **Copy CLI** for `Docker WSL2`, `pnpm`, `Conda`, `HuggingFace`, `Ollama`) with search, ecosystem filters, stale-age filters, and Dry-Run Preview.
- **4-Stage SIMD BLAKE3 Deduplicator**: Size + Early Inode Buckets → 4KB Head/Mid/Tail Pre-Hash → Full SIMD BLAKE3 (with live 4-stage funnel stats & Cancel) → search filter, Dry-Run Preview, Recycle Bin, Permanent Delete, or anti-TOCTOU crash-safe same-volume **NTFS Hardlink Merge**.
- **Deep Uninstaller (Win32/MSI + Microsoft Store / MSIX)**: Parallel native RGBA icon extraction, O(depth) real folder size lookup from `FileArena`, UAC-aware native & **Quiet Uninstall**, confidence-scored leftover scanner with shared-publisher protection, confirmation modal with selected bytes, automatic `.reg` backup before Registry deletion, and 1-click `.reg` restore or delete in Settings.
- **100% Pure-Rust Studio Aurora Installer & Uninstaller**: Custom Win32 + `tiny-skia` + `fontdue` frameless installer (`minclean-setup`, Zero NSIS, Zero WebView) with Per-User & All-Users scopes, SemVer Upgrade/Repair/Downgrade detection, Explorer context menu (`Scan with MinClean`), live disk space check, LZMA2 + BLAKE3 self-extracting payload, crash-safe atomic binary swap, and matching Studio Aurora Uninstaller.
- **100% Bilingual VI / EN & Persistent Settings**: Instant Vietnamese / English switching, embedded `Inter` & `JetBrains Mono` fonts, auto-saved `%LOCALAPPDATA%\MinClean\settings.json`, and paginated Cleanup Audit Log with rotation.

## Download

Grab the latest Windows x64 installer or portable executable from the [GitHub Releases](https://github.com/pqminh-4/MinClean/releases) page:

- **Installer**: `MinClean_0.6.0_Native_x64-setup.exe`
- **Portable**: `MinClean.exe`
- **Signed Manifest**: `latest.json` + `latest.json.sig` (Ed25519 + BLAKE3)

## Build & Verify (Pure Rust)

```powershell
# Format check, strict Clippy & full test suite (workspace + vendored MinDesign UI)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p minstudio-tokens -p minstudio-ui --all-targets -- -D warnings
cargo test --workspace -- --nocapture
cargo test -p minstudio-tokens -p minstudio-ui -- --nocapture

# Run in development mode
cargo run -p minclean-native

# Build optimized Windows Release binaries (MinClean.exe, minclean-setup.exe, minclean-release.exe)
cargo build --release -p minclean-native -p minclean-setup -p minclean-release

# Pack 100% Pure-Rust Studio Aurora Windows Setup Installer (LZMA2 + BLAKE3)
target\release\minclean-release.exe pack --version 0.6.0 --stub target\release\minclean-setup.exe --payload target\release\MinClean.exe --out target\release\bundle\MinClean_0.6.0_Native_x64-setup.exe

# Sign a Release Locally (requires MINCLEAN_SIGNING_KEY env var)
target\release\minclean-release.exe sign --version 0.6.0 --installer target\release\bundle\MinClean_0.6.0_Native_x64-setup.exe --portable target\release\MinClean.exe --out-dir release_out
```

## Signed Auto-Update (GitHub Releases)

MinClean automatically checks `pqminh-4/MinClean` GitHub Releases on startup and every 6 hours (toggleable in Settings):
- **Cryptographic Verification**: `latest.json` is strictly verified with an embedded **Ed25519** public key (`verify_strict`), every download URL and HTTP redirect hop is restricted to HTTPS GitHub hosts (blocking userinfo spoofing), downgrades are blocked via `semver`, and streamed artifacts are verified with **BLAKE3** on-the-fly.
- **Smart Hybrid Apply**: Installed copies update silently via `/S /RELAUNCH /D=<install_dir>` (supporting both Per-User HKCU and All-Users HKLM with automatic on-demand UAC), while standalone Portable binaries perform a crash-safe atomic `.exe` → `.exe.old` swap with rollback on relaunch failure — preserving Administrator (MFT Turbo) elevation automatically.
- **Automated CI & Releases**: `.github/workflows/ci.yml` validates formatting, Clippy, all tests, and SFX pack/sign/verify smoke checks on every push/PR; pushing a matching `vX.Y.Z` tag triggers `.github/workflows/release.yml`.

## License

[MIT](LICENSE)
