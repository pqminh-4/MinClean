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

pub fn localize_audit_module(lang: Lang, module: &str) -> &'static str {
    match module.to_ascii_lowercase().as_str() {
        "analyzer" => lang.t("PHÂN TÍCH", "ANALYZER"),
        "cleaner" => lang.t("DỌN RÁC", "CLEANER"),
        "dev" => lang.t("DEV HYGIENE", "DEV HYGIENE"),
        "dedup" => lang.t("TRÙNG LẶP", "DEDUP"),
        "uninstaller" => lang.t("GỠ CÀI ĐẶT", "UNINSTALLER"),
        _ => lang.t("HỆ THỐNG", "SYSTEM"),
    }
}

pub fn localize_audit_action(lang: Lang, action: &str) -> &'static str {
    match action.to_ascii_lowercase().as_str() {
        "recycle_bin" => lang.t("Thùng rác", "Recycle Bin"),
        "permanent_delete" => lang.t("Xóa vĩnh viễn", "Permanent Delete"),
        "empty_recycle_bin" => lang.t("Dọn Thùng rác", "Empty Recycle Bin"),
        "hardlink" => lang.t("Hợp nhất Hardlink", "Hardlink Merge"),
        "registry_and_files" => lang.t("Tàn dư tệp & Registry", "Files & Registry"),
        _ => lang.t("Dọn dẹp", "Cleanup"),
    }
}

pub fn localized_safety_rules(lang: Lang) -> Vec<&'static str> {
    match lang {
        Lang::Vi => vec![
            "Gốc ổ đĩa & ổ mạng (C:\\, D:\\, \\\\server\\share)",
            "%SystemRoot% (Windows, System32, SysWOW64, WinSxS, Boot, Servicing, SystemApps)",
            "Program Files / Program Files (x86) / ProgramData / Users / Recovery / SVI",
            "Thư mục gốc người dùng (%USERPROFILE%, %APPDATA%, %LOCALAPPDATA%)",
            "Kho mã nguồn & Bí mật (.git, .ssh, .gnupg, .env, .env.*, id_rsa, id_ed25519)",
        ],
        Lang::En => vec![
            "Drive & network share roots (C:\\, D:\\, \\\\server\\share)",
            "%SystemRoot% (Windows, System32, SysWOW64, WinSxS, Boot, Servicing, SystemApps)",
            "Program Files / Program Files (x86) / ProgramData / Users / Recovery / SVI",
            "User profile roots (%USERPROFILE%, %APPDATA%, %LOCALAPPDATA%)",
            "VCS & Secrets (.git, .ssh, .gnupg, .env, .env.*, id_rsa, id_ed25519)",
        ],
    }
}

/// Translates common technical English errors returned by `minclean-core` into clear,
/// user-friendly Vietnamese messages when `lang == Lang::Vi` (preserving useful details).
pub fn localize_core_error(lang: Lang, raw: &str) -> String {
    if lang == Lang::En {
        return raw.to_string();
    }
    let low = raw.to_lowercase();
    if low.contains("protected drive or network share root") || low.contains("protected drive root")
    {
        return format!("Safety Kernel đã chặn xóa gốc ổ đĩa / ổ mạng: {raw}");
    }
    if low.contains("critical windows os") || low.contains("protected root windows") {
        return format!("Safety Kernel đã chặn thao tác trên vùng hệ thống Windows: {raw}");
    }
    if low.contains("user safety kernel exclusion") {
        return format!("Đã chặn bởi danh sách loại trừ bảo vệ của bạn: {raw}");
    }
    if low.contains("protected developer secret")
        || low.contains("protected secret file")
        || low.contains("contains protected item")
    {
        return format!(
            "Safety Kernel đã chặn vì chứa kho .git hoặc tệp bí mật (.env/.ssh): {raw}"
        );
    }
    if low.contains("ed25519 signature verification failed") {
        return "Xác thực chữ ký số Ed25519 thất bại — bản cập nhật đã bị từ chối để bảo vệ máy."
            .to_string();
    }
    if low.contains("blake3") && (low.contains("mismatch") || low.contains("corrupt")) {
        return "Tệp tải về không khớp mã băm BLAKE3 (có thể bị gián đoạn mạng). Hãy thử lại."
            .to_string();
    }
    if low.contains("http request failed") || low.contains("failed fetching update") {
        return format!("Không thể kết nối máy chủ cập nhật GitHub (kiểm tra mạng): {raw}");
    }
    if low.contains("elevation was cancelled") || low.contains("1223") {
        return "Yêu cầu cấp quyền Administrator (UAC) đã bị hủy.".to_string();
    }
    if low.contains("access is denied")
        || low.contains("permission denied")
        || low.contains("administrator rights may be required")
        || low.contains("os error 5")
    {
        return format!("Thiếu quyền truy cập (hãy bật quyền Administrator nếu cần): {raw}");
    }
    if low.contains("being used by another process") || low.contains("os error 32") {
        return format!("Tệp đang được ứng dụng khác sử dụng: {raw}");
    }
    if low.contains("1023 hardlink limit") {
        return "Đã đạt giới hạn 1.023 hardlink NTFS cho tệp này.".to_string();
    }
    if low.contains("same ntfs volume") {
        return "Không thể tạo Hardlink NTFS (hai tệp phải nằm trên cùng một phân vùng NTFS)."
            .to_string();
    }
    if low.contains("file contents diverged") || low.contains("file size changed") {
        return "Đã hủy gộp Hardlink vì nội dung tệp vừa thay đổi sau lúc quét.".to_string();
    }
    if low.contains("no uninstall command registered") {
        return "Ứng dụng này không có lệnh gỡ cài đặt chuẩn trong Windows Registry.".to_string();
    }
    raw.to_string()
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
        assert_eq!(Lang::Vi.toggle(), Lang::En);
        assert_eq!(Lang::Vi.t("Việt", "Eng"), "Việt");
        assert_eq!(Lang::En.t("Việt", "Eng"), "Eng");
    }
}
