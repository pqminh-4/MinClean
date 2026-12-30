#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ops;
mod sfx;
mod ui;

use ops::config::{detect_default_lang, parse_cli_args, CliAction, InstallOptions, InstallScope};
use ops::win32_ops;
use sfx::SfxTrailer;
use ui::installer_view::{InstallerScreen, InstallerState};
use ui::uninstaller_view::{UninstallerScreen, UninstallerState};

fn main() {
    let self_exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => std::process::exit(1),
    };
    let trailer = SfxTrailer::parse_from_file(&self_exe).ok().flatten();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let default_lang = detect_default_lang();
    let action = parse_cli_args(&args, trailer.is_some(), default_lang);

    match action {
        CliAction::InstallSilent {
            scope_override,
            dir_override,
            relaunch,
        } => {
            let Some(trailer) = trailer else {
                std::process::exit(2);
            };
            let existing = win32_ops::detect_existing_install(scope_override);
            let scope = scope_override
                .or_else(|| existing.as_ref().map(|e| e.scope))
                .unwrap_or(InstallScope::CurrentUser);
            let install_dir = dir_override
                .or_else(|| existing.as_ref().map(|e| e.install_dir.clone()))
                .unwrap_or_else(|| scope.default_install_dir());

            let opts = InstallOptions {
                scope,
                install_dir: install_dir.clone(),
                desktop_shortcut: existing
                    .as_ref()
                    .map(|e| e.desktop_shortcut)
                    .unwrap_or(true),
                start_menu_shortcut: existing
                    .as_ref()
                    .map(|e| e.start_menu_shortcut)
                    .unwrap_or(true),
                context_menu: existing.as_ref().map(|e| e.context_menu).unwrap_or(true),
                launch_after: relaunch,
                lang: default_lang,
            };

            match win32_ops::execute_install(&self_exe, &trailer, &opts, true, |_| {}) {
                Ok(()) => {
                    if relaunch {
                        let _ = win32_ops::launch_installed_app(&install_dir);
                    }
                    std::process::exit(0);
                }
                Err(_) => std::process::exit(1),
            }
        }
        CliAction::InstallGui {
            auto_start,
            prefill,
        } => {
            let Some(trailer) = trailer else {
                std::process::exit(2);
            };
            let existing = win32_ops::detect_existing_install(None);
            let opts = if let Some(p) = prefill {
                if auto_start {
                    p
                } else if let Some(ref ex) = existing {
                    InstallOptions {
                        scope: ex.scope,
                        install_dir: ex.install_dir.clone(),
                        desktop_shortcut: ex.desktop_shortcut,
                        start_menu_shortcut: ex.start_menu_shortcut,
                        context_menu: ex.context_menu,
                        launch_after: true,
                        lang: p.lang,
                    }
                } else {
                    p
                }
            } else if let Some(ref ex) = existing {
                InstallOptions {
                    scope: ex.scope,
                    install_dir: ex.install_dir.clone(),
                    desktop_shortcut: ex.desktop_shortcut,
                    start_menu_shortcut: ex.start_menu_shortcut,
                    context_menu: ex.context_menu,
                    launch_after: true,
                    lang: default_lang,
                }
            } else {
                InstallOptions::defaults(default_lang)
            };

            let mut state = InstallerState {
                version: trailer.version.clone(),
                payload_uncompressed_bytes: trailer.uncompressed_size,
                existing,
                opts,
                free_space_bytes: None,
                needs_uac: false,
                light_mode: win32_ops::detect_windows_light_theme(),
                screen: InstallerScreen::Ready,
                hovered: None,
                focused: None,
                auto_launched: false,
                anim_time: 0.0,
            };
            state.refresh_disk_and_uac();

            #[cfg(windows)]
            ui::window::launch_installer_window(self_exe, trailer, state, auto_start);
        }
        CliAction::UninstallSilent { purge_data } => {
            let existing = win32_ops::detect_existing_install_for_uninstaller(&self_exe);
            let scope = existing
                .as_ref()
                .map(|e| e.scope)
                .unwrap_or(InstallScope::CurrentUser);
            let install_dir = existing
                .as_ref()
                .map(|e| e.install_dir.clone())
                .unwrap_or_else(|| scope.default_install_dir());

            if win32_ops::dir_requires_elevation(scope, &install_dir) {
                // Silent uninstall of an All-Users / protected install requires elevation (ERROR_ACCESS_DENIED = 5)
                std::process::exit(5);
            }

            match win32_ops::spawn_self_deleting_uninstall_worker(
                &install_dir,
                scope,
                purge_data,
                true,
                default_lang,
            ) {
                Ok(mut child) => {
                    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(1);
                    std::process::exit(code);
                }
                Err(_) => std::process::exit(1),
            }
        }
        CliAction::UninstallWorker {
            install_dir,
            scope,
            purge_data,
            silent,
            lang,
        } => {
            if silent {
                let res = win32_ops::execute_uninstall_worker(&install_dir, scope, purge_data);
                win32_ops::schedule_temp_self_delete_on_exit();
                match res {
                    Ok(()) => std::process::exit(0),
                    Err(_) => std::process::exit(1),
                }
            } else {
                let state = UninstallerState {
                    install_dir,
                    scope,
                    version: None,
                    purge_data,
                    needs_uac: false,
                    light_mode: win32_ops::detect_windows_light_theme(),
                    lang,
                    screen: UninstallerScreen::Removing { progress: 0.1 },
                    hovered: None,
                    focused: None,
                    anim_time: 0.0,
                };
                #[cfg(windows)]
                ui::window::launch_uninstaller_window(state, true, true);
            }
        }
        CliAction::UninstallGui {
            auto_start,
            purge_data,
            lang_override,
        } => {
            let existing = win32_ops::detect_existing_install_for_uninstaller(&self_exe);
            let scope = existing
                .as_ref()
                .map(|e| e.scope)
                .unwrap_or(InstallScope::CurrentUser);
            let install_dir = existing
                .as_ref()
                .map(|e| e.install_dir.clone())
                .unwrap_or_else(|| scope.default_install_dir());
            let version = existing.and_then(|e| e.version);
            let needs_uac = win32_ops::dir_requires_elevation(scope, &install_dir);

            let state = UninstallerState {
                install_dir,
                scope,
                version,
                purge_data,
                needs_uac,
                light_mode: win32_ops::detect_windows_light_theme(),
                lang: lang_override.unwrap_or(default_lang),
                screen: UninstallerScreen::Confirm,
                hovered: None,
                focused: None,
                anim_time: 0.0,
            };
            #[cfg(windows)]
            ui::window::launch_uninstaller_window(state, false, auto_start);
        }
    }
}
