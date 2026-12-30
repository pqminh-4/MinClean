# MinClean — 100% Pure Rust Native Disk Telemetry & Cleaner

**1-Second NTFS `$MFT` Disk Intelligence, System/GPU Cleaner & Developer Hygiene Suite for Windows** — rendered natively on the GPU with **Iced 0.14 (`wgpu` DirectX 12)**, **Zero WebView2**, **Zero Electron**, **Zero JavaScript**.

## Highlights

- **Calm Disk Telemetry Studio (System-Synced Dark & Warm Porcelain Light Mode, WCAG 2.1 AA)**: Frameless Windows 11 rounded-corner chrome (`WM_STYLECHANGING` guard, Per-Monitor DPI v2 manifest, dynamic DWM border/theme sync, Windows `AppsUseLightTheme` auto-sync, 8-direction resize disabled when maximized, double-click maximize), **Single-Instance IPC handoff** (Explorer `"Scan with MinClean"` routes into the existing window), drag-and-drop folder scanning, searchable **Command Palette (`Ctrl+K`)** & keyboard navigation (`Tab`/`Shift+Tab`, `Ctrl+F`, `Ctrl+1..6`, `Backspace`/`Alt+←`, `F5`, `Esc`), GPU-cached **Radial Sunburst** & **2.5D Cushion Treemap**, **Folders | Largest Files | File Types (Extensions)** views with **CSV/JSON export**, multi-select batch cleanup, and `CompactOS`/`Sparse`/`Hardlink ×N` badges.
- **1-Second NTFS `$MFT` Scanner**: Direct Win32 IOCTL raw volume `$MFT` parser (streaming base-record indexing for lower peak RAM, 512B USA fixup stride for 512e & 4Kn NVMe drives, fragmented Data Runs, resident & non-resident `$ATTRIBUTE_LIST`, CompactOS `WofCompressedData` accuracy, `$BadClus`/sparse protection, hardlink deduplication) + multi-threaded Win32 `FindFirstFileExW` (`FIND_FIRST_EX_LARGE_FETCH`, UNC & real cluster size) fallback + 1-click UAC Admin elevation.
- **Zero-IPC In-Place Architecture**: UI reads directly from `Arc<FileArena>` in shared RAM (<50ns lookup, instant in-place `mark_deleted` updates and cached views without rescanning the drive, 0% idle render loops).
- **Safe Windows, Recycle Bin, GPU Shader & Multi-Profile Browser Cleaner**: Immutable Safety Kernel (`%SystemRoot%`/`System32`/`WinSxS`/UNC share roots/`.git`/`.ssh`/`.env`/Unicode custom user exclusions + parent-dir & recursive 24h `%TEMP%` protection), isolated Recycle Bin execution, Read-Only subdirectory cleanup (`GOMODCACHE`), NVIDIA/AMD/Intel/DirectX/Vulkan shader caches, all Chromium profiles (Chrome, Edge, Brave, Opera/GX, Vivaldi) + Firefox `cache2`, structured **Dry-Run Summary modal**, and clear Admin permission locks.
- **Manifest-Verified Dev Hygiene**: Detects `node_modules`, `target/`, `.next`, `.nuxt`, `.svelte-kit`, `.angular`, `.astro`, `.venv`, `.mypy_cache`, `.ruff_cache`, `.dart_tool` (Flutter), `.NET` (`bin`/`obj` for `.csproj`/`.fsproj`/`.vbproj`), CMake builds, live Unicode search + ecosystem filter pills, and lazy-loaded Global Package Caches (`npm`, `yarn`, `bun`, `cargo`, `pip`, `uv`, `nuget`, `gradle`, `maven`, `go`, plus 1-click **Copy CLI** for `pnpm`, `Docker WSL2`, `HuggingFace`, `Ollama`).
- **4-Stage SIMD BLAKE3 Deduplicator**: Zero-handle in-RAM Stage 1 Safety Guard + Size & Early Inode Buckets → 4KB Head/Mid/Tail Pre-Hash → Full SIMD BLAKE3 → Recycle Bin, Permanent Delete, or anti-TOCTOU crash-safe **NTFS Hardlink Merge** (supporting Read-Only and long filenames).
- **Deep Uninstaller (Win32/MSI + Microsoft Store / MSIX)**: Parallel native RGBA icon extraction (`GetObjectW` + `hbmMask`), O(depth) real folder size lookup from `FileArena`, UAC-aware native, **Quiet Uninstall**, **Batch Uninstall**, **Force Remove** for orphaned entries, and `Remove-AppxPackage` for Store apps (with confirmation modals & strict exit-code + presence verification before post-uninstall leftover scans), confidence-scored leftover scanner with shared-publisher protection, and collision-proof automatic `.reg` backup, delete & UAC-safe restore.
- **100% Pure-Rust Native Installer & Uninstaller**: Custom Win32 + `tiny-skia` + `fontdue` frameless Windows 11 Split Hero installer (`minclean-setup`, Zero NSIS, Zero WebView, 0% idle CPU, Dark & Warm Porcelain Light Mode synced with Windows, `Tab`/`Space`/`Enter` keyboard navigation) with Per-User (no UAC) & All-Users (`Program Files` on-demand UAC) scopes, automatic opposite-scope cleanup, Explorer context menu (`Scan with MinClean`), live disk space check, LZMA2 (8 MiB clamped dict) + BLAKE3 self-extracting payload, crash-safe `.bak` atomic upgrade swap, and a matching ~1.9 MB Pure-Rust Uninstaller that cleans up cleanly with 0 temp leftovers.
- **Bilingual VI / EN & Persistent Settings**: Complete Vietnamese / English UI and localized error messages, embedded `Inter` & `JetBrains Mono` fonts, auto-saved `%LOCALAPPDATA%\MinClean\settings.json`, persistent lifetime reclaimed counter, and paginated Cleanup Audit Log.

## Download

Grab the latest Windows x64 installer or portable executable from the [GitHub Releases](https://github.com/pqminh-4/MinClean/releases) page:

- **Installer**: `MinClean_0.8.0_Native_x64-setup.exe`
- **Portable**: `MinClean.exe`
- **Signed Manifest**: `latest.json` + `latest.json.sig` (Ed25519 + BLAKE3)

## Build & Run (Pure Rust)

```powershell
# Run format check, strict Clippy & full workspace tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -- --nocapture

# Run in development mode
cargo run -p minclean-native

# Build optimized Windows Release binaries (MinClean.exe, minclean-setup.exe, minclean-release.exe)
cargo build --release -p minclean-native -p minclean-setup -p minclean-release

# Pack 100% Pure-Rust Native Windows Setup Installer (LZMA2 + BLAKE3)
target\release\minclean-release.exe pack --version 0.8.0 --stub target\release\minclean-setup.exe --payload target\release\MinClean.exe --out target\release\bundle\MinClean_0.8.0_Native_x64-setup.exe

# Sign a Release Locally (requires MINCLEAN_SIGNING_KEY env var)
target\release\minclean-release.exe sign --version 0.8.0 --installer target\release\bundle\MinClean_0.8.0_Native_x64-setup.exe --portable target\release\MinClean.exe --out-dir release_out
```

## Signed Auto-Update & SignPath OSS Authenticode

MinClean automatically checks `pqminh-4/MinClean` GitHub Releases every 6 hours (toggleable in Settings):
- **Cryptographic Verification**: `latest.json` is strictly verified with an embedded **Ed25519** public key (`verify_strict`), download URLs and GitHub CDN `302` redirects are restricted to HTTPS GitHub hosts, downgrades are blocked via `semver`, and streamed artifacts are verified with **BLAKE3** on-the-fly.
- **Smart Hybrid Apply**: Installed copies update silently via `/S /RELAUNCH` (supporting both Per-User HKCU and All-Users HKLM with automatic on-demand UAC), while standalone Portable binaries perform a crash-safe atomic `.exe` → `.exe.old` swap and clean up `.old` on restart — preserving Administrator (MFT Turbo) elevation automatically.
- **SignPath OSS Authenticode (Optional CI Integration)**: `.github/workflows/release.yml` automatically submits `MinClean.exe` (pre-pack) and `MinClean_<ver>_Native_x64-setup.exe` (post-pack, pre-Ed25519 manifest hashing) to **SignPath** when `SIGNPATH_API_TOKEN` and `SIGNPATH_ORGANIZATION_ID` are configured in GitHub Repository Secrets (optional Repository Variables: `SIGNPATH_PROJECT_SLUG`, `SIGNPATH_SIGNING_POLICY_SLUG`).
- **Automated Releases**: Push a matching `vX.Y.Z` tag (with `MINCLEAN_SIGNING_KEY` configured in GitHub Secrets) to trigger `.github/workflows/release.yml`.

## License

[MIT](LICENSE)
