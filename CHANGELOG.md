# Changelog

All notable changes to **MinClean** are documented in this file.

## [0.7.0] — Calm Disk Telemetry Studio (Sequoia Craft), Warm Porcelain Light Mode & Deep Safety Audit

### Added
- **Calm Disk Telemetry Studio UI**: Complete decoupled native `Iced 0.14` redesign in **Slate Charcoal (`#111514`) + Sage Jade (`#22A374`/`#19875F`) + Mint Slate (`#4F7B78`)** with `1px` top specular hairlines, Forest Jade Satin primary actions, 5 semantic muted navigation icons, and Frame-0 synchronous `MinLogo v2.0` RGBA rendering across `minclean-native`, `minclean-setup`, and PE icons.
- **Warm Porcelain Light Mode**: Full first-class light palette (`#F4F2EC` + Forest Sage `#17855D`) across all views, GPU-cached `Sunburst` and `Treemap` charts, and `minclean-setup` installer/uninstaller (auto-synced with Windows `AppsUseLightTheme` + manual `DARK`/`LIGHT` toggle and dynamic DWM border/titlebar theme sync).
- **Power Tools Wired to UI**:
  - Searchable **Command Palette (`Ctrl+K`)** with keyboard navigation (`↑`/`↓`/`Enter`/`Esc`) and global shortcuts (`Ctrl+F`, `Ctrl+1..6`, `Alt+←`/`Backspace`, `F5`).
  - **Disk Analyzer**: `Folders | Largest Files` switcher (`FileArena::top_largest_files`), multi-select batch delete with Recycle Bin/Permanent/Dry-Run bar, and `CompactOS`, `Sparse`, `Hardlink ×N`, `DEV` metadata badges.
  - **Structured Dry-Run Summary Modal**: Non-destructive preview dialog with direct **Proceed to Clean** CTA for System Cleaner and Analyzer batch cleanup.
  - **Deep Uninstaller**: Per-app **Quiet Uninstall** button (`QuietUninstallString`) and individual `.reg` backup deletion (`delete_reg_backup`) in Settings.
  - **Dev Hygiene & Dedup & Settings**: Live Dev Hygiene text filter + dynamic ecosystem pills + 1-click **Copy CLI** for global caches; live 4-stage BLAKE3 Dedup funnel stats + Cancel button; paginated Audit Log (**Load More +50**); and periodic 6-hour background auto-update check.
- **Win11 Frameless Guard & CI**: Idempotent `WM_STYLECHANGING` Win32 subclass guard in `minclean-native`, Per-Monitor DPI v2 manifest, `.github/workflows/ci.yml` (`fmt`, `clippy -D warnings`, `test`), and Clippy/fmt gates in `release.yml`.

### Fixed
- **Critical Cleaner Safety Bug**: Isolating Recycle Bin (`win_recycle_bin`) from other selected targets so checking Recycle Bin alongside Temp/Cache never escalates Temp/Cache into `DeleteMode::Permanent`.
- **SFX Installer & Win32 Hardening**: Clamped `minclean-release` & `minclean-setup` LZMA2 dictionary size to `8 MiB` for presets `7..=9`; eliminated `&mut WindowCtx` mutable-aliasing UB in `minclean-setup` `wnd_proc` via `RefCell` + deferred Win32/COM commands; added crash-safe `.bak` atomic binary swap with retry & rollback; gated `WM_TIMER` to active install/uninstall animation (**0% idle CPU**).
- **Updater & Settings Integrity**: Added `update_gen` race guard for cancelled OTA downloads; replaced `cmd.exe /C start` with `minclean_core::platform::open_url_safe`; persisted `dedup_permanent` and preserved all extended `AppSettings` fields across saves.
- **Architecture & Hygiene**: Modularized monolithic `app.rs` (3,380 lines) into 10 focused submodules under `crates/minclean-native/src/app/`, zero external UI vendor dependencies, zero Clippy warnings, and zero dead-code markers.

## [0.6.0] — Power Tools, Safety Kernel Hardening & 0% Idle CPU

### Added
- **Upgraded Command Palette (`Ctrl+K`)**: Live auto-focused search input, `↑`/`↓` keyboard navigation, `Enter` execution, and full command catalog.
- **Disk Analyzer Power Features**: **Largest Files** mode (`FileArena::top_largest_files`), **Multi-Select Batch Delete**, **Dry-Run Preview**, and `FileNode` metadata badges (`CompactOS`, `Sparse`, `Hardlink ×N`).
- **Safety Kernel Hardening**: Blocks deleting any parent folder containing `.git`, `.ssh`, `.gnupg`, `.env*`, `id_rsa`, `id_ed25519`, or Custom Protected Folders; resolves 8.3 short paths & intermediate symlinks via `GetFinalPathNameByHandleW`; enforces strict HTTPS redirect & Ed25519 + BLAKE3 validation.

## [0.5.0] — Spatial Bento & DirectComposition Glass

- Introduced Spatial Bento layout, Floating Pill Dock, Material Theme Modes, and Windows 11 DWM transparency via DX12 DirectComposition.
