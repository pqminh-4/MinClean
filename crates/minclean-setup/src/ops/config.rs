use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Vi,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
        }
    }

    pub fn from_code(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("en") {
            Self::En
        } else {
            Self::Vi
        }
    }

    pub fn t<'a>(self, vi: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Vi => vi,
            Self::En => en,
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Vi => Self::En,
            Self::En => Self::Vi,
        }
    }
}

pub fn detect_default_lang() -> Lang {
    // 1. Respect user's saved MinClean language preference if already configured
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("MinClean").join("settings.json");
        if let Ok(raw) = std::fs::read_to_string(p) {
            if let Some(code) = serde_json::from_str::<serde_json::Value>(&raw)
                .ok()
                .and_then(|v| v.get("lang").and_then(|l| l.as_str()).map(str::to_string))
            {
                return Lang::from_code(&code);
            }
        }
    }

    // 2. Otherwise detect Windows UI / regional locale
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::{GetUserDefaultLCID, GetUserDefaultUILanguage};
        let ui_primary = unsafe { GetUserDefaultUILanguage() } & 0x3FF;
        let lcid_primary = (unsafe { GetUserDefaultLCID() } & 0x3FF) as u16;
        // 0x2A = LANG_VIETNAMESE
        if ui_primary == 0x2A || lcid_primary == 0x2A {
            Lang::Vi
        } else {
            Lang::En
        }
    }

    #[cfg(not(windows))]
    Lang::Vi
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallScope {
    CurrentUser,
    AllUsers,
}

impl InstallScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CurrentUser => "user",
            Self::AllUsers => "machine",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("machine") || s.eq_ignore_ascii_case("all-users") {
            Self::AllUsers
        } else {
            Self::CurrentUser
        }
    }

    pub fn default_install_dir(self) -> PathBuf {
        match self {
            Self::CurrentUser => std::env::var_os("LOCALAPPDATA")
                .map(|v| PathBuf::from(v).join("MinCleanApp"))
                .unwrap_or_else(|| PathBuf::from(r"C:\MinCleanApp")),
            Self::AllUsers => std::env::var_os("ProgramFiles")
                .map(|v| PathBuf::from(v).join("MinClean"))
                .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\MinClean")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOptions {
    pub scope: InstallScope,
    pub install_dir: PathBuf,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
    pub context_menu: bool,
    pub launch_after: bool,
    pub lang: Lang,
}

impl InstallOptions {
    pub fn defaults(lang: Lang) -> Self {
        Self {
            scope: InstallScope::CurrentUser,
            install_dir: InstallScope::CurrentUser.default_install_dir(),
            desktop_shortcut: true,
            start_menu_shortcut: true,
            context_menu: true,
            launch_after: true,
            lang,
        }
    }

    /// Serializes all interactive choices into CLI arguments for on-demand UAC relaunch.
    pub fn to_elevated_args(&self) -> Vec<String> {
        vec![
            "--elevated-install".to_string(),
            "--scope".to_string(),
            self.scope.as_str().to_string(),
            "--dir".to_string(),
            self.install_dir.to_string_lossy().into_owned(),
            "--desktop".to_string(),
            if self.desktop_shortcut { "1" } else { "0" }.to_string(),
            "--startmenu".to_string(),
            if self.start_menu_shortcut { "1" } else { "0" }.to_string(),
            "--context-menu".to_string(),
            if self.context_menu { "1" } else { "0" }.to_string(),
            "--launch".to_string(),
            if self.launch_after { "1" } else { "0" }.to_string(),
            "--lang".to_string(),
            self.lang.code().to_string(),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    InstallGui {
        auto_start: bool,
        prefill: Option<InstallOptions>,
    },
    InstallSilent {
        scope_override: Option<InstallScope>,
        dir_override: Option<PathBuf>,
        relaunch: bool,
    },
    UninstallGui {
        auto_start: bool,
        purge_data: bool,
        lang_override: Option<Lang>,
    },
    UninstallSilent {
        purge_data: bool,
    },
    UninstallWorker {
        install_dir: PathBuf,
        scope: InstallScope,
        purge_data: bool,
        silent: bool,
        lang: Lang,
    },
}

fn parse_bool_flag(v: &str) -> bool {
    matches!(v, "1" | "true" | "yes" | "on")
}

/// Parses CLI arguments supporting NSIS-compatible flags (`/S`, `/RELAUNCH`, `/D=...`,
/// `/ALLUSERS`, `/CURRENTUSER`) plus internal elevated/uninstaller handoff flags.
pub fn parse_cli_args(args: &[String], has_payload: bool, default_lang: Lang) -> CliAction {
    let mut silent = false;
    let mut relaunch = false;
    let mut scope_override: Option<InstallScope> = None;
    let mut dir_override: Option<PathBuf> = None;
    let mut force_uninstall = false;
    let mut elevated_install = false;
    let mut elevated_uninstall = false;
    let mut uninstall_worker = false;
    let mut desktop = true;
    let mut startmenu = true;
    let mut context_menu = true;
    let mut launch = true;
    let mut purge_data = false;
    let mut lang_override: Option<Lang> = None;

    let mut i = 0;
    while i < args.len() {
        let raw = args[i].as_str();
        let upper = raw.to_ascii_uppercase();

        if upper == "/S" || raw == "--silent" {
            silent = true;
            i += 1;
            continue;
        }
        if upper == "/RELAUNCH" || raw == "--relaunch" {
            relaunch = true;
            i += 1;
            continue;
        }
        if upper == "/ALLUSERS" {
            scope_override = Some(InstallScope::AllUsers);
            i += 1;
            continue;
        }
        if upper == "/CURRENTUSER" {
            scope_override = Some(InstallScope::CurrentUser);
            i += 1;
            continue;
        }
        if upper.starts_with("/D=") {
            // NSIS /D= accepts the remainder of the argument (or remaining tokens if unquoted)
            let p = raw[3..].trim().trim_matches('"');
            if !p.is_empty() {
                dir_override = Some(PathBuf::from(p));
            }
            i += 1;
            continue;
        }

        match raw {
            "--uninstall" => {
                force_uninstall = true;
                i += 1;
            }
            "--elevated-install" => {
                elevated_install = true;
                i += 1;
            }
            "--elevated-uninstall" => {
                elevated_uninstall = true;
                force_uninstall = true;
                i += 1;
            }
            "--uninstall-worker" => {
                uninstall_worker = true;
                i += 1;
            }
            "--scope" => {
                if let Some(v) = args.get(i + 1) {
                    scope_override = Some(InstallScope::from_str(v));
                }
                i += 2;
            }
            "--dir" => {
                if let Some(v) = args.get(i + 1) {
                    let p = v.trim().trim_matches('"');
                    if !p.is_empty() {
                        dir_override = Some(PathBuf::from(p));
                    }
                }
                i += 2;
            }
            "--desktop" => {
                if let Some(v) = args.get(i + 1) {
                    desktop = parse_bool_flag(v);
                }
                i += 2;
            }
            "--startmenu" => {
                if let Some(v) = args.get(i + 1) {
                    startmenu = parse_bool_flag(v);
                }
                i += 2;
            }
            "--context-menu" => {
                if let Some(v) = args.get(i + 1) {
                    context_menu = parse_bool_flag(v);
                }
                i += 2;
            }
            "--launch" => {
                if let Some(v) = args.get(i + 1) {
                    launch = parse_bool_flag(v);
                }
                i += 2;
            }
            "--purge-data" => {
                if let Some(v) = args.get(i + 1) {
                    purge_data = parse_bool_flag(v);
                }
                i += 2;
            }
            "--lang" => {
                if let Some(v) = args.get(i + 1) {
                    lang_override = Some(Lang::from_code(v));
                }
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    if uninstall_worker {
        let scope = scope_override.unwrap_or(InstallScope::CurrentUser);
        let install_dir = dir_override.unwrap_or_else(|| scope.default_install_dir());
        return CliAction::UninstallWorker {
            install_dir,
            scope,
            purge_data,
            silent,
            lang: lang_override.unwrap_or(default_lang),
        };
    }

    if !has_payload || force_uninstall {
        if silent {
            return CliAction::UninstallSilent { purge_data };
        }
        return CliAction::UninstallGui {
            auto_start: elevated_uninstall,
            purge_data,
            lang_override,
        };
    }

    if silent {
        return CliAction::InstallSilent {
            scope_override,
            dir_override,
            relaunch,
        };
    }

    if elevated_install {
        let scope = scope_override.unwrap_or(InstallScope::AllUsers);
        let install_dir = dir_override.unwrap_or_else(|| scope.default_install_dir());
        return CliAction::InstallGui {
            auto_start: true,
            prefill: Some(InstallOptions {
                scope,
                install_dir,
                desktop_shortcut: desktop,
                start_menu_shortcut: startmenu,
                context_menu,
                launch_after: launch,
                lang: lang_override.unwrap_or(default_lang),
            }),
        };
    }

    CliAction::InstallGui {
        auto_start: false,
        prefill: lang_override.map(InstallOptions::defaults),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nsis_compatible_silent_auto_update_flags() {
        let args = vec![
            "/S".into(),
            "/RELAUNCH".into(),
            "/ALLUSERS".into(),
            r"/D=C:\Custom Apps\MinClean".into(),
        ];
        let act = parse_cli_args(&args, true, Lang::Vi);
        assert_eq!(
            act,
            CliAction::InstallSilent {
                scope_override: Some(InstallScope::AllUsers),
                dir_override: Some(PathBuf::from(r"C:\Custom Apps\MinClean")),
                relaunch: true,
            }
        );
    }

    #[test]
    fn roundtrips_elevated_install_handoff_flags() {
        let opts = InstallOptions {
            scope: InstallScope::AllUsers,
            install_dir: PathBuf::from(r"C:\Program Files\MinClean"),
            desktop_shortcut: false,
            start_menu_shortcut: true,
            context_menu: true,
            launch_after: false,
            lang: Lang::En,
        };
        let args = opts.to_elevated_args();
        let act = parse_cli_args(&args, true, Lang::Vi);
        assert_eq!(
            act,
            CliAction::InstallGui {
                auto_start: true,
                prefill: Some(opts),
            }
        );
    }

    #[test]
    fn uninstaller_mode_detects_missing_payload_and_silent_flag() {
        assert_eq!(
            parse_cli_args(&[], false, Lang::Vi),
            CliAction::UninstallGui {
                auto_start: false,
                purge_data: false,
                lang_override: None,
            }
        );
        assert_eq!(
            parse_cli_args(&["/S".into()], false, Lang::Vi),
            CliAction::UninstallSilent { purge_data: false }
        );
    }
}
