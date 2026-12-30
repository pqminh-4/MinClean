# Changelog

All notable changes to **MinClean** are documented in this file.

## [0.8.0] — Pre-Release Security Audit Remediation, WCAG 2.1 AA, Performance & Power Features

### Security & Critical Fixes (P0)
- **Live GitHub Releases OTA Fixed**: Allowed standard URL query parameters (`&`, `=`, `%`, `+`) in `validate_download_url` path/query strings while keeping strict authority/host/HTTPS enforcement, fixing 100% failure on GitHub Releases CDN `302` SAS redirects (`release-assets.githubusercontent.com`), verified with an end-to-end 302 redirect mock test.
- **Deep Uninstaller Safety Guard**: Checked `is_uninstall_success_code(code)` on exit and verified the application actually disappeared from `installed_apps` before running post-uninstall leftover scans with `just_uninstalled = true`, preventing auto-selecting live `InstallLocation` folders when native uninstallers fail or exit asynchronously.
- **Command Injection Eliminated**: Avoided passing unescaped `;` to `wt.exe -d` in `open_in_terminal` (falls back safely to PowerShell `-LiteralPath`), and eliminated `cmd.exe /C` path string interpolation in `minclean-setup` self-deletion by passing `%TEMP%` paths strictly via environment variables (`MINCLEAN_SELF_DEL` / `MINCLEAN_WAIT_PID`).

### Core Engine, Safety Kernel & Performance (P1)
- **Safety Kernel Enhancements**: Blocked UNC share roots (`\\server\share`), exempted harmless template files (`.env.example`/`.env.sample`/`.env.test`), separated `DeleteSafetyPolicy::VerifiedCacheOrArtifact` so `Cargo Git Checkouts` and `node_modules`/`.venv` clean cleanly without double tree-walks, cleared `FILE_ATTRIBUTE_READONLY` on subdirectories (fixing `GOMODCACHE` cleanup) with sample error reporting, and made `%TEMP%` 24-hour age filtering recursive via `symlink_metadata`.
- **Throughput & Footprint**: Cached `FileArena` `LargestFiles`, `Folders`, and `FileTypes` lists outside `view()`; lazy-loaded Global Package Caches instead of scanning on boot; eliminated ~2× `CreateFileW`/`GetFinalPathNameByHandleW` per file in Dedup Stage 1 via `ShallowGuardContext`; switched NTFS `$MFT` parsing to streaming base-record indexing (~50% lower peak RAM); shared a single 750ms deadline across offline network drives.
- **Vietnamese Unicode & Hardlink Edge Cases**: Switched 10 path/search comparisons from ASCII-only to full Unicode `.to_lowercase()`; fixed `merge_duplicate_via_hardlink` for Read-Only files and >220-character filenames; split User CrashDumps from Admin `Minidump`/`WER` and locked Admin-required cleaner items for Standard Users while displaying measured sizes.
- **Pure-Rust Installer & Uninstaller (`minclean-setup`)**: Matched `Uninstall.exe` to its own install directory before HKCU fallback; blocked `WM_CLOSE` (`Alt+F4`) while installing/removing; wired the `Launch MinClean after install` toggle; fixed 3-layer temp uninstaller self-deletion (0 leftover bytes in `%TEMP%`); checked UAC + awaited worker exit code in `Uninstall.exe /S`; cleaned opposite-scope installs when switching `Just Me` ↔ `All Users`; moved running-app shutdown off the UI thread; added `Tab`/`Space` keyboard focus ring.

### UX/UI Polish, Accessibility & New Features (P2–P3)
- **WCAG 2.1 AA Compliance**: Tuned Dark & Light palettes across `minclean-native`, `minclean-setup` (fixing dark text on light-mode red buttons), and `Treemap` tile contrast with automated WCAG 2.1 contrast tests (`>= 4.5:1`).
- **HiDPI, Controls & Localization**: Lowered default/min window size to `1180×700` / `920×580`, added `Length::Fill` to all 5 tab headers, adapted Sunburst hub subtitle width, disabled resize handles while maximized, fixed double-Enter execution & 18-item clipping in Command Palette (`Ctrl+K`), added `ThemeMode::System`, drag-and-drop folder scanning (`FileDropped`), `Tab`/`Shift+Tab` focus traversal, graceful `window::close_requests()` worker cancellation, confirmation modals for Quiet/Store Uninstall & `.reg` deletion, persistent `lifetime_reclaimed_bytes`, and full VI/EN localization (including core error translation).
- **New Power Features (`v0.8.0`)**: Disk Analyzer **File Types (Extensions)** breakdown tab, **CSV/JSON subtree export** (UTF-8 BOM + CSV formula escaping), Deep Uninstaller **Batch Uninstall** & **Force Remove** for orphaned entries, **Single-Instance IPC handoff** via Win32 Named Pipe, end-to-end integration tests & ACL hardening for `minclean-release`, and opt-in **SignPath OSS Authenticode** signing in `.github/workflows/release.yml`.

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
