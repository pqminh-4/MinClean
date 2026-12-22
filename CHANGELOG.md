# Changelog

All notable changes to **MinClean** are documented in this file.

## [0.6.0] — Power Tools, Safety Kernel Hardening & 0% Idle CPU

### Added
- **Upgraded Command Palette (`Ctrl+K`)**: Live auto-focused search input, `↑`/`↓` keyboard navigation, `Enter` execution, and full command catalog (switch tabs, scan drives/custom folder, Smart Clean, refresh Global Caches, check updates, elevate Admin, toggle VI/EN, switch all 5 Material Theme Modes, Acrylic/ClearGlass blur, pin Dock).
- **Disk Analyzer Power Features**:
  - **Largest Files** mode (`Folders` | `Largest Files` toggle) powered by `FileArena::top_largest_files`.
  - **Multi-Select Batch Delete** with Recycle Bin, Permanent Delete, and **Dry-Run Preview**.
  - **Up (`↑`)** and **Home (`⌂`)** navigation controls, Asc/Desc sort indicators, filter clear (`×`), empty filter states, and `FileNode` metadata badges (`CompactOS`, `Sparse`, `Hardlink ×N`, modified time, subfolder counts).
- **Structured Dry-Run Summary Modal**: Unified non-destructive preview for System Cleaner, Dev Hygiene, BLAKE3 Deduplicator, and Disk Analyzer.
- **Full Keyboard Shortcuts**: `Ctrl+K` (Command Palette), `Ctrl+F` (focus active search box), `Ctrl+1..6` (switch tabs), `Alt+←` / `Backspace` (zoom out), `F5` (rescan), `Enter` (confirm modal), `Esc` (dismiss modal / cancel active scan).
- **Dev Hygiene & BLAKE3 Dedup Upgrades**: Live search & ecosystem filter pills, standalone **Refresh Global Caches**, 1-click **Copy CLI** commands for read-only telemetry (Docker/WSL2/Conda/pnpm), live 4-stage dedup funnel stats (`size_candidates`, `prehash_candidates`, `groups_found`) + Cancel button in progress card.
- **Deep Uninstaller Upgrades**: **Quiet Uninstall** option when `QuietUninstallString` is present, confirmation modal with selected leftover count & total bytes before cleanup, and normalized multi-format install date sorting.
- **Settings & Audit Log Upgrades**: Delete old `.reg` backups with confirmation, Audit Log pagination ("Load More") + 1-click `.reg` backup restore shortcut, 6-hour periodic background auto-update timer, and 100% VI/EN localization.
- **Per-Monitor DPI v2 Manifest** embedded into `MinClean.exe` and automated **GitHub Actions PR CI** (`.github/workflows/ci.yml`).

### Fixed
- **Safety Kernel Hardening**: Blocks deleting any parent folder containing `.git`, `.ssh`, `.gnupg`, `.env*`, `id_rsa`, `id_ed25519`, or user Custom Protected Folders (uniformly across `RecycleBin`, `Permanent`, and `DryRun`); resolves 8.3 short paths & intermediate symlinks/junctions via `GetFinalPathNameByHandleW`; blocks symlink traversal in `clean_directory_contents`.
- **Correctness & Security**:
  - Checking Recycle Bin in System Cleaner no longer escalates other selected targets to Permanent delete; Recycle Bin executes first.
  - Registry backup/delete canonicalizes full hive names (`HKEY_LOCAL_MACHINE\...`), strictly allowlists `HKLM`/`HKCU`, blocks `Run`/`RunOnce`/`Shell Folders`, and cleans up orphaned `.reg` files on failure.
  - Auto-updater rejects `@` userinfo URL spoofing, validates every HTTP redirect hop manually, opens release URLs safely via Win32 `ShellExecuteW` (replacing `cmd /C start`), forwards custom `/D=<install_dir>`, and fences cancelled downloads with `update_gen`.
  - Fixed `$MFT` extension record VCN byte-offset mapping, sparse/CompactOS fallback size measurement via `GetCompressedFileSizeW`, and Breadth-First layout budget allocation for Treemap & Sunburst.
  - Fixed `minclean-release` LZMA2 dictionary cap (`8 MiB`) so presets `7..=9` remain 100% extractable by `minclean-setup`.
  - Eliminated Rust mutable-aliasing UB in `minclean-setup` `WindowCtx` (`RefCell` + deferred modal actions), crash-safe atomic binary swap with rollback, and dual-scope uninstaller self-detection.
- **Performance & Memory**:
  - Removed continuous 33ms idle animation timer (**0% idle CPU**); GPU-cached `OverviewSunburst`; cached Analyzer child list; moved Audit Log / `.reg` listing and settings saves off the UI thread; dropped duplicate `InstalledAppDto` icon buffers and duplicate font files (~2.9 MiB saved).

## [0.5.0] — MinDesign v3.2 VisionOS Spatial Bento

- Introduced MinDesign v3.2 Spatial Bento layout, Left Hover-Expand Floating Pill Dock, 5 Material Theme Modes, and authentic Windows 11 DWM Acrylic & ClearGlass (0-Blur) transparency via DX12 DirectComposition.
