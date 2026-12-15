# MinClean v0.2 — Studio Aurora (100% Pure Rust Native)

**1-Second NTFS `$MFT` Disk Intelligence, System/GPU Cleaner & Developer Hygiene Suite for Windows** — rendered natively on the GPU with **Iced 0.14 (`wgpu` DirectX 12)**, **Zero WebView2**, **Zero Electron**, **Zero JavaScript**.

## Highlights

- **Studio Aurora Native GPU UI**: Frameless Windows 11 rounded-corner chrome with 8-direction resize, double-click maximize, keyboard shortcuts (`Esc`, `Backspace`/`Alt+←`, `F5`), ultra-slim 62px tooltip icon rail, scrollable drive header bar, GPU-cached **Luminous Radial Sunburst** (120-tick dial + live drive/folder hub ring) & **2.5D Cushion Treemap** (with floating hover tooltips), Category Breakdown strip, pagination & sorting, and floating glass pill dock.
- **1-Second NTFS `$MFT` Scanner**: Direct Win32 IOCTL raw volume `$MFT` parser (512B USA fixup stride for both 512e and 4Kn NVMe drives, fragmented Data Runs, resident & non-resident `$ATTRIBUTE_LIST`, CompactOS `WofCompressedData` accuracy, `$BadClus`/sparse protection, hardlink deduplication) + multi-threaded Win32 `FindFirstFileExW` (`FIND_FIRST_EX_LARGE_FETCH`, UNC & real cluster size) fallback + 1-click UAC Admin elevation that preserves your active drive & settings.
- **Zero-IPC In-Place Architecture**: UI reads directly from `Arc<FileArena>` in shared RAM (<50ns lookup, ~30 MB RAM, instant in-place `mark_deleted` updates without rescanning the drive).
- **Safe Windows, Recycle Bin, GPU Shader & Multi-Profile Browser Cleaner**: Immutable Safety Kernel (`%SystemRoot%`/`System32`/`WinSxS`/`.git`/`.env`/custom user exclusions + path traversal protection), Windows Recycle Bin cleanup, NVIDIA/AMD/Intel/DirectX/Vulkan shader caches, all Chromium profiles (Chrome, Edge, Brave, Opera/GX, Vivaldi) + Firefox `cache2`, Dry-Run preview, and clear Admin permission indicators.
- **Manifest-Verified Dev Hygiene**: Detects `node_modules`, `target/`, `.next`, `.nuxt`, `.svelte-kit`, `.angular`, `.astro`, `.venv`, `.mypy_cache`, `.ruff_cache`, `.dart_tool` (Flutter), `.NET` (`bin`/`obj` for `.csproj`/`.fsproj`/`.vbproj`), CMake builds, and Global Package Caches (`npm`, `yarn`, `bun`, `cargo`, `pip`, `uv`, `nuget`, `gradle`, `maven`, `go`, read-only telemetry for `pnpm`, `Docker WSL2`, `HuggingFace`, `Ollama`).
- **4-Stage SIMD BLAKE3 Deduplicator**: Size + Early Inode Buckets → 4KB Head/Mid/Tail Pre-Hash → Full SIMD BLAKE3 (with live 4-stage progress) → Recycle Bin, Permanent Delete, or anti-TOCTOU crash-safe **NTFS Hardlink Merge**.
- **Deep Uninstaller (Win32/MSI + Microsoft Store / MSIX)**: Parallel native RGBA icon extraction (`GetObjectW` + `hbmMask`), O(depth) real folder size lookup from `FileArena`, UAC-aware `ShellExecuteExW` native uninstallation + `Remove-AppxPackage` for Store apps, confidence-scored leftover scanner with shared-publisher protection, and collision-proof automatic `.reg` backup & UAC-safe restore.
- **Bilingual VI / EN & Persistent Settings**: Instant Vietnamese / English switching, embedded `Inter` & `JetBrains Mono` fonts, auto-saved `%LOCALAPPDATA%\MinClean\settings.json`, and full Cleanup Audit Log.

## Download

Grab the latest Windows x64 installer or portable executable from the [GitHub Releases](https://github.com/pqminh-4/MinClean/releases) page:

- **Installer**: `MinClean_0.2.0_Native_x64-setup.exe`
- **Portable**: `MinClean_0.2.0_Native_x64-portable.exe`
- **Checksums**: `SHA256SUMS.txt`

## Build & Run (Pure Rust)

```powershell
# Run strict Clippy check & unit tests (26/26 tests)
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -- --nocapture

# Run in development mode
cargo run -p minclean-native

# Build optimized Windows Release binary (target/release/MinClean.exe)
cargo build --release -p minclean-native

# Build Windows NSIS Setup Installer
& "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe" installer\minclean.nsi
```

## License

[MIT](LICENSE)
