use chrono::{DateTime, Local, TimeZone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Vi,
    En,
}

impl Lang {
    pub fn from_code(code: &str) -> Self {
        if code.eq_ignore_ascii_case("en") {
            Self::En
        } else {
            Self::Vi
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Vi => Self::En,
            Self::En => Self::Vi,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Vi => "VI",
            Self::En => "EN",
        }
    }

    pub fn t(self, vi: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Vi => vi,
            Self::En => en,
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes == 0 {
        return "0 B".to_string();
    }
    let mut val = bytes as f64;
    let mut i = 0usize;
    while val >= 1024.0 && i < UNITS.len() - 1 {
        val /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else if val >= 100.0 {
        format!("{val:.0} {}", UNITS[i])
    } else {
        format!("{val:.1} {}", UNITS[i])
    }
}

pub fn format_duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else {
        format!("{:.2}s", ms as f64 / 1000.0)
    }
}

pub fn format_count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn days_since(unix_secs: i64) -> u64 {
    if unix_secs <= 0 {
        return 0;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    now.saturating_sub(unix_secs).max(0) as u64 / 86_400
}

pub fn format_unix_local(unix_secs: i64) -> String {
    if unix_secs <= 0 {
        return "—".to_string();
    }
    Local
        .timestamp_opt(unix_secs, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "—".to_string())
}

pub fn format_rfc3339_local(iso: &str) -> String {
    DateTime::parse_from_rfc3339(iso)
        .map(|dt| {
            dt.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| iso.chars().take(19).collect::<String>().replace('T', " "))
}

pub fn format_install_date(raw: &str) -> String {
    let s = raw.trim();
    if s.len() == 8 && s.chars().all(|c| c.is_ascii_digit()) {
        format!("{}-{}-{}", &s[0..4], &s[4..6], &s[6..8])
    } else {
        s.to_string()
    }
}

/// Normalizes mixed Windows Uninstall registry date formats (`YYYYMMDD`, `YYYY-MM-DD`,
/// `MM/DD/YYYY`, `DD/MM/YYYY`, `YYYY/MM/DD`) into a comparable `YYYYMMDD` key for sorting.
pub fn normalize_install_date_sort_key(raw: &str) -> String {
    let s = raw.trim();
    if s.len() == 8 && s.chars().all(|c| c.is_ascii_digit()) {
        return s.to_string();
    }
    let sep = if s.contains('-') {
        '-'
    } else if s.contains('/') {
        '/'
    } else if s.contains('.') {
        '.'
    } else {
        return String::new();
    };
    let parts: Vec<&str> = s.split(sep).map(str::trim).collect();
    if parts.len() != 3
        || !parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        return String::new();
    }
    if parts[0].len() == 4 {
        // YYYY-MM-DD or YYYY/MM/DD
        let y: u32 = parts[0].parse().unwrap_or(0);
        let m: u32 = parts[1].parse().unwrap_or(0);
        let d: u32 = parts[2].parse().unwrap_or(0);
        if (1980..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
            return format!("{y:04}{m:02}{d:02}");
        }
    } else if parts[2].len() == 4 {
        // MM/DD/YYYY (Windows default) or DD/MM/YYYY (when first part > 12)
        let a: u32 = parts[0].parse().unwrap_or(0);
        let b: u32 = parts[1].parse().unwrap_or(0);
        let y: u32 = parts[2].parse().unwrap_or(0);
        let (m, d) = if a > 12 && b <= 12 { (b, a) } else { (a, b) };
        if (1980..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
            return format!("{y:04}{m:02}{d:02}");
        }
    }
    String::new()
}

pub fn localized_protected_rules(lang: Lang) -> Vec<&'static str> {
    match lang {
        Lang::Vi => vec![
            "Gốc ổ đĩa (C:\\, D:\\, ...) & các thư mục cốt lõi Windows (System32, SysWOW64, WinSxS, Boot, Servicing)",
            "C:\\Program Files, C:\\Program Files (x86), C:\\ProgramData, C:\\Users & thư mục gốc tài khoản",
            "Kho mã nguồn Git (.git), khóa bảo mật SSH/GPG (.ssh, .gnupg, id_rsa, id_ed25519) & tệp bí mật (.env, .env.*)",
            "Chặn xóa bất kỳ thư mục cha nào có chứa tệp bí mật, kho .git hoặc thư mục Ngoại lệ Tùy chỉnh bên trong",
            "Bỏ qua toàn bộ liên kết tượng trưng (Symlink / NTFS Junction) khi duyệt để ngăn xóa nhầm ngoài vùng",
        ],
        Lang::En => vec![
            "Drive roots (C:\\, D:\\, ...) & core Windows folders (System32, SysWOW64, WinSxS, Boot, Servicing)",
            "C:\\Program Files, C:\\Program Files (x86), C:\\ProgramData, C:\\Users & user profile root",
            "Git repositories (.git), SSH/GPG keys (.ssh, .gnupg, id_rsa, id_ed25519) & secret files (.env, .env.*)",
            "Blocks deleting any parent folder containing protected secrets, .git repos, or Custom Protected Folders",
            "Skips all Symbolic Links and NTFS Junctions during traversal to prevent cross-directory escapes",
        ],
    }
}

pub fn localized_audit_action(action: &str, lang: Lang) -> &'static str {
    match action {
        "recycle_bin" => lang.t("Thùng rác (Recycle Bin)", "Recycle Bin"),
        "permanent_delete" => lang.t("Xóa vĩnh viễn", "Permanent Delete"),
        "hardlink" => lang.t("Gộp NTFS Hardlink", "NTFS Hardlink Merge"),
        "registry_and_files" => lang.t("Registry (.reg) & Tệp", "Registry (.reg) & Files"),
        "dry_run" => lang.t("Mô phỏng (Dry-Run)", "Dry-Run Preview"),
        _ => lang.t("Dọn dẹp hệ thống", "System Cleanup"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes_durations_dates_and_lang_cleanly() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(format_duration(840), "840ms");
        assert_eq!(format_duration(1250), "1.25s");
        assert_eq!(format_count(1_234_567), "1,234,567");
        assert_eq!(format_install_date("20260315"), "2026-03-15");
        assert_eq!(normalize_install_date_sort_key("20260315"), "20260315");
        assert_eq!(normalize_install_date_sort_key("03/15/2026"), "20260315");
        assert_eq!(normalize_install_date_sort_key("15/03/2026"), "20260315");
        assert_eq!(normalize_install_date_sort_key("2026-03-15"), "20260315");
        assert_eq!(normalize_install_date_sort_key("invalid"), "");
        assert_eq!(Lang::Vi.toggle(), Lang::En);
        assert_eq!(Lang::Vi.t("Việt", "Eng"), "Việt");
        assert_eq!(Lang::En.t("Việt", "Eng"), "Eng");
    }
}
