use crate::ops::config::{InstallOptions, InstallScope};
use crate::ops::win32_ops::{self, ExistingInstall, InstallStage};
use crate::ui::canvas::{Canvas, FontKind, RenderAssets, UiRect};
use crate::ui::theme::{
    self, AURORA_AMBER, AURORA_CORAL, AURORA_CYAN, AURORA_EMERALD, AURORA_VIOLET, BG_CARD,
    BG_CARD_HOVER, BG_HERO, BG_INPUT, BG_MIDNIGHT, BG_PANEL, BORDER_SOFT, BORDER_SUBTLE, TEXT_DARK,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub const INSTALLER_W: u32 = 760;
pub const INSTALLER_H: u32 = 486;
const HERO_W: f32 = 278.0;
const TOPBAR_H: f32 = 38.0;

/// Compares `installed` vs `target` using SemVer (falling back to lexical comparison if invalid).
pub fn compare_versions(installed: &str, target: &str) -> std::cmp::Ordering {
    let a = semver::Version::parse(installed.trim().trim_start_matches('v'));
    let b = semver::Version::parse(target.trim().trim_start_matches('v'));
    match (a, b) {
        (Ok(va), Ok(vb)) => va.cmp(&vb),
        _ => installed.trim().cmp(target.trim()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallerHit {
    DragBar,
    LangToggle,
    Minimize,
    Close,
    ScopeUser,
    ScopeAllUsers,
    BrowseDir,
    ToggleDesktop,
    ToggleStartMenu,
    ToggleContextMenu,
    ToggleLaunchAfter,
    Cancel,
    PrimaryAction,
    CloseRunningAndContinue,
    BackToReady,
    LaunchNow,
    Retry,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InstallerScreen {
    Ready,
    RunningLock,
    Installing { stage: InstallStage, progress: f32 },
    Done,
    Error(String),
}

pub struct InstallerState {
    pub version: String,
    pub payload_uncompressed_bytes: u64,
    pub existing: Option<ExistingInstall>,
    pub opts: InstallOptions,
    pub free_space_bytes: Option<u64>,
    pub needs_uac: bool,
    pub screen: InstallerScreen,
    pub hovered: Option<InstallerHit>,
    pub anim_time: f32,
}

impl InstallerState {
    pub fn refresh_disk_and_uac(&mut self) {
        self.free_space_bytes = win32_ops::query_free_space(&self.opts.install_dir);
        self.needs_uac = win32_ops::dir_requires_elevation(self.opts.scope, &self.opts.install_dir);
    }

    pub fn required_bytes(&self) -> u64 {
        // MinClean.exe + Uninstall.exe (~1.2 MB) + small headroom
        self.payload_uncompressed_bytes
            .saturating_add(2 * 1024 * 1024)
    }

    pub fn has_enough_space(&self) -> bool {
        self.free_space_bytes
            .map(|free| free >= self.required_bytes())
            .unwrap_or(true)
    }
}

pub fn render_installer(
    canvas: &mut Canvas,
    assets: &mut RenderAssets,
    st: &InstallerState,
) -> Vec<(UiRect, InstallerHit)> {
    let mut hits = Vec::with_capacity(20);
    let w = INSTALLER_W as f32;
    let h = INSTALLER_H as f32;
    let l = st.opts.lang;

    // 1. Base midnight canvas + split panel backgrounds
    canvas.clear(BG_MIDNIGHT);
    canvas.fill_rect(0.0, 0.0, HERO_W, h, BG_HERO);
    canvas.fill_rect(HERO_W, 0.0, w - HERO_W, h, BG_PANEL);

    // Subtle vertical divider between Left Hero and Right Config Panel
    canvas.fill_rect(HERO_W, 0.0, 1.0, h, BORDER_SUBTLE);

    // 2. Ambient Aurora radial glows on Left Hero column
    let pulse = (st.anim_time * 1.4).sin() * 0.5 + 0.5;
    canvas.fill_radial_glow(
        HERO_W * 0.50,
        118.0,
        155.0 + pulse * 10.0,
        AURORA_CYAN,
        (36.0 + pulse * 10.0) as u8,
    );
    canvas.fill_radial_glow(
        HERO_W * 0.25,
        180.0,
        115.0,
        AURORA_EMERALD,
        (24.0 + pulse * 8.0) as u8,
    );
    canvas.fill_radial_glow(
        HERO_W * 0.78,
        72.0,
        100.0,
        AURORA_VIOLET,
        (28.0 + pulse * 6.0) as u8,
    );

    // Subtle top accent hairline inset cleanly inside Win11 rounded corners
    canvas.fill_rounded_rect_gradient(
        12.0,
        0.0,
        w - 24.0,
        2.0,
        1.0,
        theme::with_alpha(AURORA_EMERALD, 175),
        theme::with_alpha(AURORA_CYAN, 175),
    );

    // 3. Top bar controls (draggable + VI/EN pill + Minimize + Close)
    hits.push((
        UiRect::new(0.0, 0.0, w - 148.0, TOPBAR_H),
        InstallerHit::DragBar,
    ));

    // Subtle brand status label top-left
    canvas.fill_circle(22.0, 20.0, 3.5, AURORA_EMERALD);
    canvas.draw_text(
        assets,
        "STUDIO AURORA SETUP",
        33.0,
        14.0,
        10.0,
        FontKind::Mono,
        TEXT_MUTED,
    );

    // Language toggle pill [ VI | EN ]
    let lang_rect = UiRect::new(w - 134.0, 9.0, 56.0, 22.0);
    let lang_hov = st.hovered == Some(InstallerHit::LangToggle);
    canvas.fill_rounded_rect(
        lang_rect.x,
        lang_rect.y,
        lang_rect.w,
        lang_rect.h,
        11.0,
        if lang_hov { BG_CARD_HOVER } else { BG_CARD },
    );
    canvas.stroke_rounded_rect(
        lang_rect.x,
        lang_rect.y,
        lang_rect.w,
        lang_rect.h,
        11.0,
        1.0,
        if lang_hov {
            theme::with_alpha(AURORA_CYAN, 140)
        } else {
            BORDER_SOFT
        },
    );
    canvas.draw_text_centered(
        assets,
        l.t("VI · EN", "EN · VI"),
        lang_rect.x + lang_rect.w * 0.5,
        lang_rect.y + 5.5,
        10.0,
        FontKind::Mono,
        if lang_hov {
            AURORA_CYAN
        } else {
            TEXT_SECONDARY
        },
    );
    hits.push((lang_rect, InstallerHit::LangToggle));

    // Minimize button
    let min_rect = UiRect::new(w - 68.0, 6.0, 28.0, 26.0);
    let min_hov = st.hovered == Some(InstallerHit::Minimize);
    if min_hov {
        canvas.fill_rounded_rect(
            min_rect.x,
            min_rect.y,
            min_rect.w,
            min_rect.h,
            6.0,
            BG_CARD_HOVER,
        );
    }
    canvas.draw_icon_minimize(
        min_rect.x + min_rect.w * 0.5,
        min_rect.y + min_rect.h * 0.5,
        5.0,
        if min_hov {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    hits.push((min_rect, InstallerHit::Minimize));

    // Close button (disabled while actively installing)
    let is_busy = matches!(st.screen, InstallerScreen::Installing { .. });
    let close_rect = UiRect::new(w - 36.0, 6.0, 28.0, 26.0);
    let close_hov = !is_busy && st.hovered == Some(InstallerHit::Close);
    if close_hov {
        canvas.fill_rounded_rect(
            close_rect.x,
            close_rect.y,
            close_rect.w,
            close_rect.h,
            6.0,
            theme::with_alpha(AURORA_CORAL, 195),
        );
    }
    canvas.draw_icon_close(
        close_rect.x + close_rect.w * 0.5,
        close_rect.y + close_rect.h * 0.5,
        4.5,
        if is_busy {
            TEXT_MUTED
        } else if close_hov {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    if !is_busy {
        hits.push((close_rect, InstallerHit::Close));
    }

    // 4. LEFT HERO COLUMN CONTENT
    let hero_cx = HERO_W * 0.5;
    let icon_box = 70.0;
    let icon_x = hero_cx - icon_box * 0.5;
    let icon_y = 66.0;
    canvas.fill_rounded_rect(icon_x, icon_y, icon_box, icon_box, 18.0, [15, 22, 38, 240]);
    canvas.stroke_rounded_rect(
        icon_x,
        icon_y,
        icon_box,
        icon_box,
        18.0,
        1.2,
        theme::with_alpha(AURORA_CYAN, 110),
    );
    canvas.draw_app_icon(assets, icon_x + 9.0, icon_y + 9.0, icon_box - 18.0);

    // Title + Version pill
    canvas.draw_text_centered(
        assets,
        "MinClean",
        hero_cx,
        150.0,
        24.0,
        FontKind::SemiBold,
        TEXT_PRIMARY,
    );

    let ver_label = format!("v{}", st.version);
    let ver_w = canvas.measure_text(assets, &ver_label, 11.0, FontKind::Mono) + 18.0;
    let ver_x = hero_cx - ver_w * 0.5;
    canvas.fill_rounded_rect(
        ver_x,
        182.0,
        ver_w,
        20.0,
        10.0,
        theme::with_alpha(AURORA_CYAN, 28),
    );
    canvas.stroke_rounded_rect(
        ver_x,
        182.0,
        ver_w,
        20.0,
        10.0,
        1.0,
        theme::with_alpha(AURORA_CYAN, 95),
    );
    canvas.draw_text_centered(
        assets,
        &ver_label,
        hero_cx,
        186.5,
        11.0,
        FontKind::Mono,
        AURORA_CYAN,
    );

    canvas.draw_text_centered(
        assets,
        l.t(
            "Phân tích ổ đĩa & Dọn rác Pro",
            "Disk Intelligence & Pro Cleaner",
        ),
        hero_cx,
        212.0,
        12.0,
        FontKind::Regular,
        TEXT_SECONDARY,
    );

    // Feature highlight rows
    let features: [(&str, &str, [u8; 4], u8); 3] = [
        (
            l.t("Quét ổ đĩa NTFS 1 giây", "1-Second NTFS MFT Scan"),
            l.t(
                "Đọc trực tiếp $MFT · Biểu đồ GPU",
                "Direct $MFT · GPU Sunburst",
            ),
            AURORA_CYAN,
            0,
        ),
        (
            l.t("Dọn rác & Dev Hygiene", "Safe System & Dev Cleaner"),
            l.t(
                "Windows, GPU, node_modules, target",
                "Windows, GPU, build artifacts",
            ),
            AURORA_EMERALD,
            1,
        ),
        (
            l.t("Cập nhật chữ ký số Ed25519", "Ed25519 Signed Updates"),
            l.t(
                "Xác thực BLAKE3 · Chống hạ cấp",
                "BLAKE3 verified · Anti-downgrade",
            ),
            AURORA_VIOLET,
            2,
        ),
    ];

    let mut fy = 252.0;
    for (title, sub, accent, icon_kind) in features {
        let bx = 24.0;
        canvas.fill_rounded_rect(bx, fy + 2.0, 28.0, 28.0, 8.0, theme::with_alpha(accent, 26));
        canvas.stroke_rounded_rect(
            bx,
            fy + 2.0,
            28.0,
            28.0,
            8.0,
            1.0,
            theme::with_alpha(accent, 78),
        );
        match icon_kind {
            0 => canvas.draw_icon_bolt(bx + 14.0, fy + 16.0, 12.0, accent),
            1 => canvas.draw_icon_diamond(bx + 14.0, fy + 16.0, 12.0, accent),
            _ => canvas.draw_icon_shield(bx + 14.0, fy + 16.0, 13.0, accent),
        }
        canvas.draw_text(
            assets,
            title,
            bx + 38.0,
            fy + 1.0,
            12.2,
            FontKind::SemiBold,
            TEXT_PRIMARY,
        );
        canvas.draw_text(
            assets,
            sub,
            bx + 38.0,
            fy + 18.0,
            10.5,
            FontKind::Regular,
            TEXT_MUTED,
        );
        fy += 52.0;
    }

    // Bottom Pure Rust badge
    let foot_y = h - 38.0;
    canvas.fill_rounded_rect(24.0, foot_y, HERO_W - 48.0, 24.0, 7.0, [14, 19, 32, 230]);
    canvas.stroke_rounded_rect(24.0, foot_y, HERO_W - 48.0, 24.0, 7.0, 1.0, BORDER_SUBTLE);
    canvas.draw_text_centered(
        assets,
        "Zero WebView · 100% Pure Rust",
        hero_cx,
        foot_y + 6.5,
        10.2,
        FontKind::Mono,
        TEXT_SECONDARY,
    );

    // 5. RIGHT PANEL CONTENT (by Screen State)
    let px = HERO_W + 26.0;
    let pw = w - HERO_W - 52.0;

    match &st.screen {
        InstallerScreen::Ready => {
            render_ready_panel(canvas, assets, st, px, pw, h, &mut hits);
        }
        InstallerScreen::RunningLock => {
            render_running_lock_panel(canvas, assets, st, px, pw, h, &mut hits);
        }
        InstallerScreen::Installing { stage, progress } => {
            render_installing_panel(canvas, assets, st, *stage, *progress, px, pw);
        }
        InstallerScreen::Done => {
            render_done_panel(canvas, assets, st, px, pw, h, &mut hits);
        }
        InstallerScreen::Error(err) => {
            render_error_panel(canvas, assets, st, err, px, pw, h, &mut hits);
        }
    }

    // Crisp outer border across entire window
    canvas.stroke_rounded_rect(0.5, 0.5, w - 1.0, h - 1.0, 10.0, 1.0, BORDER_SOFT);
    hits
}

fn render_ready_panel(
    canvas: &mut Canvas,
    assets: &mut RenderAssets,
    st: &InstallerState,
    px: f32,
    pw: f32,
    h: f32,
    hits: &mut Vec<(UiRect, InstallerHit)>,
) {
    let l = st.opts.lang;
    let mut y = TOPBAR_H + 6.0;

    // Detected existing install banner (Update / Repair mode)
    if let Some(ref ex) = st.existing {
        let banner_h = 30.0;
        canvas.fill_rounded_rect(
            px,
            y,
            pw,
            banner_h,
            8.0,
            theme::with_alpha(AURORA_EMERALD, 24),
        );
        canvas.stroke_rounded_rect(
            px,
            y,
            pw,
            banner_h,
            8.0,
            1.0,
            theme::with_alpha(AURORA_EMERALD, 90),
        );
        canvas.fill_circle(px + 13.0, y + banner_h * 0.5, 3.5, AURORA_EMERALD);
        let msg = match &ex.version {
            Some(old_v) => match compare_versions(old_v, &st.version) {
                std::cmp::Ordering::Equal => format!(
                    "{} v{old_v} — {}",
                    l.t("Đã cài đặt MinClean", "MinClean"),
                    l.t("Sửa chữa / Cài lại", "Repair / Reinstall")
                ),
                std::cmp::Ordering::Less => format!(
                    "{} v{old_v} → v{} ({})",
                    l.t("Phát hiện", "Detected"),
                    st.version,
                    l.t("Cập nhật", "Update")
                ),
                std::cmp::Ordering::Greater => format!(
                    "{} v{old_v} → v{} ({})",
                    l.t("Cảnh báo hạ cấp", "Downgrade warning"),
                    st.version,
                    l.t("Bản cũ hơn", "Older version")
                ),
            },
            None => l
                .t(
                    "Đã phát hiện bản MinClean sẵn có — Sẵn sàng cập nhật",
                    "Existing MinClean installation detected — Ready to update",
                )
                .to_string(),
        };
        canvas.draw_text_ellipsis(
            assets,
            &msg,
            px + 24.0,
            y + 8.5,
            pw - 32.0,
            11.2,
            FontKind::SemiBold,
            AURORA_EMERALD,
        );
        y += banner_h + 12.0;
    } else {
        canvas.draw_text(
            assets,
            l.t("Thiết lập cài đặt", "Installation Setup"),
            px,
            y,
            16.5,
            FontKind::SemiBold,
            TEXT_PRIMARY,
        );
        y += 28.0;
    }

    // Section 1: Install Scope segmented control
    canvas.draw_text(
        assets,
        l.t("PHẠM VI CÀI ĐẶT", "INSTALL SCOPE"),
        px,
        y,
        10.0,
        FontKind::Mono,
        TEXT_MUTED,
    );
    y += 16.0;

    let seg_h = 36.0;
    canvas.fill_rounded_rect(px, y, pw, seg_h, 9.0, BG_INPUT);
    canvas.stroke_rounded_rect(px, y, pw, seg_h, 9.0, 1.0, BORDER_SUBTLE);

    let half_w = (pw - 6.0) * 0.5;
    let user_r = UiRect::new(px + 3.0, y + 3.0, half_w, seg_h - 6.0);
    let all_r = UiRect::new(px + 3.0 + half_w, y + 3.0, half_w, seg_h - 6.0);

    let user_active = st.opts.scope == InstallScope::CurrentUser;
    let user_hov = st.hovered == Some(InstallerHit::ScopeUser);
    if user_active {
        canvas.fill_rounded_rect(
            user_r.x,
            user_r.y,
            user_r.w,
            user_r.h,
            7.0,
            theme::with_alpha(AURORA_CYAN, 36),
        );
        canvas.stroke_rounded_rect(
            user_r.x,
            user_r.y,
            user_r.w,
            user_r.h,
            7.0,
            1.0,
            theme::with_alpha(AURORA_CYAN, 130),
        );
    } else if user_hov {
        canvas.fill_rounded_rect(user_r.x, user_r.y, user_r.w, user_r.h, 7.0, BG_CARD_HOVER);
    }
    canvas.draw_text_centered(
        assets,
        l.t("Chỉ mình tôi (Không UAC)", "Just Me (No UAC)"),
        user_r.x + user_r.w * 0.5,
        user_r.y + 8.5,
        11.8,
        if user_active {
            FontKind::SemiBold
        } else {
            FontKind::Regular
        },
        if user_active {
            AURORA_CYAN
        } else {
            TEXT_SECONDARY
        },
    );
    hits.push((user_r, InstallerHit::ScopeUser));

    let all_active = st.opts.scope == InstallScope::AllUsers;
    let all_hov = st.hovered == Some(InstallerHit::ScopeAllUsers);
    if all_active {
        canvas.fill_rounded_rect(
            all_r.x,
            all_r.y,
            all_r.w,
            all_r.h,
            7.0,
            theme::with_alpha(AURORA_AMBER, 34),
        );
        canvas.stroke_rounded_rect(
            all_r.x,
            all_r.y,
            all_r.w,
            all_r.h,
            7.0,
            1.0,
            theme::with_alpha(AURORA_AMBER, 135),
        );
    } else if all_hov {
        canvas.fill_rounded_rect(all_r.x, all_r.y, all_r.w, all_r.h, 7.0, BG_CARD_HOVER);
    }
    let all_txt = l.t("Mọi người dùng (UAC)", "All Users (UAC)");
    let all_tw = canvas.measure_text(
        assets,
        all_txt,
        11.8,
        if all_active {
            FontKind::SemiBold
        } else {
            FontKind::Regular
        },
    );
    let icon_start = all_r.x + (all_r.w - (all_tw + 16.0)) * 0.5;
    canvas.draw_icon_shield(
        icon_start + 5.0,
        all_r.y + all_r.h * 0.5,
        11.5,
        if all_active { AURORA_AMBER } else { TEXT_MUTED },
    );
    canvas.draw_text(
        assets,
        all_txt,
        icon_start + 15.0,
        all_r.y + 8.5,
        11.8,
        if all_active {
            FontKind::SemiBold
        } else {
            FontKind::Regular
        },
        if all_active {
            AURORA_AMBER
        } else {
            TEXT_SECONDARY
        },
    );
    hits.push((all_r, InstallerHit::ScopeAllUsers));

    y += seg_h + 14.0;

    // Section 2: Install Directory Box + Browse Button + Free Space telemetry
    canvas.draw_text(
        assets,
        l.t("THƯ MỤC CÀI ĐẶT", "INSTALL DIRECTORY"),
        px,
        y,
        10.0,
        FontKind::Mono,
        TEXT_MUTED,
    );
    y += 16.0;

    let browse_w = 88.0;
    let input_w = pw - browse_w - 8.0;
    let input_h = 34.0;

    canvas.fill_rounded_rect(px, y, input_w, input_h, 8.0, BG_INPUT);
    canvas.stroke_rounded_rect(px, y, input_w, input_h, 8.0, 1.0, BORDER_SOFT);
    let dir_str = st.opts.install_dir.to_string_lossy();
    canvas.draw_text_ellipsis(
        assets,
        &dir_str,
        px + 11.0,
        y + 10.5,
        input_w - 22.0,
        11.2,
        FontKind::Mono,
        TEXT_PRIMARY,
    );

    let browse_r = UiRect::new(px + input_w + 8.0, y, browse_w, input_h);
    let browse_hov = st.hovered == Some(InstallerHit::BrowseDir);
    canvas.fill_rounded_rect(
        browse_r.x,
        browse_r.y,
        browse_r.w,
        browse_r.h,
        8.0,
        if browse_hov { BG_CARD_HOVER } else { BG_CARD },
    );
    canvas.stroke_rounded_rect(
        browse_r.x,
        browse_r.y,
        browse_r.w,
        browse_r.h,
        8.0,
        1.0,
        if browse_hov {
            theme::with_alpha(AURORA_CYAN, 130)
        } else {
            BORDER_SOFT
        },
    );
    canvas.draw_icon_folder(
        browse_r.x + 17.0,
        browse_r.y + browse_r.h * 0.5,
        12.0,
        if browse_hov {
            AURORA_CYAN
        } else {
            TEXT_SECONDARY
        },
    );
    canvas.draw_text(
        assets,
        l.t("Chọn...", "Browse"),
        browse_r.x + 29.0,
        browse_r.y + 10.0,
        11.8,
        FontKind::SemiBold,
        if browse_hov {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    hits.push((browse_r, InstallerHit::BrowseDir));

    y += input_h + 6.0;

    let req_str = win32_ops::format_size_short(st.required_bytes());
    let space_str = match st.free_space_bytes {
        Some(free) => format!(
            "{} {} · {} {}",
            l.t("Cần", "Required"),
            req_str,
            l.t("Còn trống", "Available"),
            win32_ops::format_size_short(free)
        ),
        None => format!("{} {}", l.t("Cần khoảng", "Requires approx."), req_str),
    };
    let space_color = if st.has_enough_space() {
        TEXT_MUTED
    } else {
        AURORA_CORAL
    };
    canvas.draw_text(
        assets,
        &space_str,
        px + 2.0,
        y,
        10.8,
        FontKind::Regular,
        space_color,
    );

    y += 22.0;

    // Section 3: Integration Toggles Glass Card
    canvas.draw_text(
        assets,
        l.t("TÙY CHỌN TÍCH HỢP WINDOWS", "WINDOWS INTEGRATION"),
        px,
        y,
        10.0,
        FontKind::Mono,
        TEXT_MUTED,
    );
    y += 16.0;

    let toggles: [(&str, bool, InstallerHit); 4] = [
        (
            l.t(
                "Tạo lối tắt trên màn hình Desktop",
                "Create Desktop shortcut",
            ),
            st.opts.desktop_shortcut,
            InstallerHit::ToggleDesktop,
        ),
        (
            l.t(
                "Tạo lối tắt trong Start Menu",
                "Create Start Menu shortcuts",
            ),
            st.opts.start_menu_shortcut,
            InstallerHit::ToggleStartMenu,
        ),
        (
            l.t(
                "Menu chuột phải Explorer (\"Quét bằng MinClean\")",
                "Explorer context menu (\"Scan with MinClean\")",
            ),
            st.opts.context_menu,
            InstallerHit::ToggleContextMenu,
        ),
        (
            l.t(
                "Khởi chạy MinClean sau khi cài đặt",
                "Launch MinClean after setup",
            ),
            st.opts.launch_after,
            InstallerHit::ToggleLaunchAfter,
        ),
    ];

    let row_h = 37.0;
    let card_h = row_h * toggles.len() as f32;
    canvas.fill_rounded_rect(px, y, pw, card_h, 10.0, BG_CARD);
    canvas.stroke_rounded_rect(px, y, pw, card_h, 10.0, 1.0, BORDER_SUBTLE);

    for (idx, (label, is_on, hit_id)) in toggles.into_iter().enumerate() {
        let ry = y + idx as f32 * row_h;
        let row_rect = UiRect::new(px, ry, pw, row_h);
        let hov = st.hovered == Some(hit_id);
        if hov {
            canvas.fill_rounded_rect(
                px + 2.0,
                ry + 2.0,
                pw - 4.0,
                row_h - 4.0,
                7.0,
                BG_CARD_HOVER,
            );
        }
        if idx > 0 {
            canvas.fill_rect(px + 12.0, ry, pw - 24.0, 1.0, BORDER_SUBTLE);
        }
        canvas.draw_text_ellipsis(
            assets,
            label,
            px + 14.0,
            ry + 11.5,
            pw - 70.0,
            12.2,
            FontKind::Regular,
            if is_on || hov {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
        );
        canvas.draw_toggle_switch(px + pw - 50.0, ry + 8.5, is_on, hov);
        hits.push((row_rect, hit_id));
    }

    // Footer Action Bar
    let foot_y = h - 54.0;
    let cancel_r = UiRect::new(px, foot_y, 84.0, 36.0);
    let cancel_hov = st.hovered == Some(InstallerHit::Cancel);
    canvas.fill_rounded_rect(
        cancel_r.x,
        cancel_r.y,
        cancel_r.w,
        cancel_r.h,
        9.0,
        if cancel_hov { BG_CARD_HOVER } else { BG_CARD },
    );
    canvas.stroke_rounded_rect(
        cancel_r.x,
        cancel_r.y,
        cancel_r.w,
        cancel_r.h,
        9.0,
        1.0,
        BORDER_SOFT,
    );
    canvas.draw_text_centered(
        assets,
        l.t("Hủy", "Cancel"),
        cancel_r.x + cancel_r.w * 0.5,
        cancel_r.y + 10.5,
        12.5,
        FontKind::SemiBold,
        if cancel_hov {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    hits.push((cancel_r, InstallerHit::Cancel));

    let cta_w = 196.0;
    let cta_r = UiRect::new(px + pw - cta_w, foot_y, cta_w, 36.0);
    let cta_enabled = st.has_enough_space();
    let cta_hov = cta_enabled && st.hovered == Some(InstallerHit::PrimaryAction);

    if cta_enabled {
        canvas.fill_radial_glow(
            cta_r.x + cta_r.w * 0.5,
            cta_r.y + cta_r.h * 0.5,
            92.0,
            AURORA_EMERALD,
            if cta_hov { 64 } else { 38 },
        );
        let c0 = if cta_hov {
            [52, 232, 175, 255]
        } else {
            AURORA_EMERALD
        };
        let c1 = if cta_hov {
            [74, 215, 255, 255]
        } else {
            AURORA_CYAN
        };
        canvas.fill_rounded_rect_gradient(cta_r.x, cta_r.y, cta_r.w, cta_r.h, 9.0, c0, c1);
    } else {
        canvas.fill_rounded_rect(cta_r.x, cta_r.y, cta_r.w, cta_r.h, 9.0, BG_CARD);
        canvas.stroke_rounded_rect(cta_r.x, cta_r.y, cta_r.w, cta_r.h, 9.0, 1.0, BORDER_SUBTLE);
    }

    let cta_label = match st.existing.as_ref().and_then(|e| e.version.as_deref()) {
        Some(old_v) => match compare_versions(old_v, &st.version) {
            std::cmp::Ordering::Equal => l.t("Cài lại / Sửa chữa", "Repair / Reinstall"),
            std::cmp::Ordering::Less => l.t("Cập nhật ngay", "Update Now"),
            std::cmp::Ordering::Greater => l.t("Cài đặt bản cũ", "Install Older"),
        },
        None if st.existing.is_some() => l.t("Cập nhật ngay", "Update Now"),
        None => l.t("Cài đặt ngay", "Install Now"),
    };
    let text_c = if cta_enabled { TEXT_DARK } else { TEXT_MUTED };
    let tw = canvas.measure_text(assets, cta_label, 13.0, FontKind::SemiBold);
    let extra = if st.needs_uac { 34.0 } else { 18.0 };
    let start_x = cta_r.x + (cta_r.w - (tw + extra)) * 0.5;
    let mut tx = start_x;
    if st.needs_uac {
        canvas.draw_icon_shield(tx + 6.0, cta_r.y + cta_r.h * 0.5, 13.0, text_c);
        tx += 18.0;
    }
    canvas.draw_text(
        assets,
        cta_label,
        tx,
        cta_r.y + 10.5,
        13.0,
        FontKind::SemiBold,
        text_c,
    );
    canvas.draw_icon_arrow_right(tx + tw + 11.0, cta_r.y + cta_r.h * 0.5, 11.0, text_c);
    if cta_enabled {
        hits.push((cta_r, InstallerHit::PrimaryAction));
    }
}

fn render_running_lock_panel(
    canvas: &mut Canvas,
    assets: &mut RenderAssets,
    st: &InstallerState,
    px: f32,
    pw: f32,
    h: f32,
    hits: &mut Vec<(UiRect, InstallerHit)>,
) {
    let l = st.opts.lang;
    let card_y = 112.0;
    let card_h = 205.0;

    canvas.fill_radial_glow(px + pw * 0.5, card_y + 42.0, 110.0, AURORA_AMBER, 34);
    canvas.fill_rounded_rect(px, card_y, pw, card_h, 12.0, BG_CARD);
    canvas.stroke_rounded_rect(
        px,
        card_y,
        pw,
        card_h,
        12.0,
        1.0,
        theme::with_alpha(AURORA_AMBER, 110),
    );

    canvas.fill_circle(
        px + 34.0,
        card_y + 38.0,
        16.0,
        theme::with_alpha(AURORA_AMBER, 34),
    );
    canvas.draw_text_centered(
        assets,
        "!",
        px + 34.0,
        card_y + 28.0,
        17.0,
        FontKind::SemiBold,
        AURORA_AMBER,
    );

    canvas.draw_text(
        assets,
        l.t("MinClean đang chạy", "MinClean is currently running"),
        px + 62.0,
        card_y + 24.0,
        15.5,
        FontKind::SemiBold,
        TEXT_PRIMARY,
    );
    canvas.draw_text(
        assets,
        l.t(
            "Cần đóng ứng dụng trước khi cập nhật tệp",
            "Close running app before updating files",
        ),
        px + 62.0,
        card_y + 46.0,
        11.5,
        FontKind::Regular,
        TEXT_SECONDARY,
    );

    canvas.draw_text_wrapped(
        assets,
        l.t(
            "Một phiên bản MinClean.exe tại thư mục đích đang hoạt động nên tệp đang bị Windows khóa. Bấm nút bên dưới để đóng MinClean êm ái và tự động tiếp tục cài đặt.",
            "An active MinClean.exe instance in the target directory is currently locking the executable. Click below to close MinClean gracefully and continue setup automatically.",
        ),
        px + 20.0,
        card_y + 82.0,
        pw - 40.0,
        19.0,
        4,
        12.2,
        FontKind::Regular,
        TEXT_SECONDARY,
    );

    let foot_y = h - 54.0;
    let back_r = UiRect::new(px, foot_y, 108.0, 36.0);
    let back_hov = st.hovered == Some(InstallerHit::BackToReady);
    canvas.fill_rounded_rect(
        back_r.x,
        back_r.y,
        back_r.w,
        back_r.h,
        9.0,
        if back_hov { BG_CARD_HOVER } else { BG_CARD },
    );
    canvas.stroke_rounded_rect(
        back_r.x,
        back_r.y,
        back_r.w,
        back_r.h,
        9.0,
        1.0,
        BORDER_SOFT,
    );
    canvas.draw_text_centered(
        assets,
        l.t("Quay lại", "Back"),
        back_r.x + back_r.w * 0.5,
        back_r.y + 10.5,
        12.5,
        FontKind::SemiBold,
        TEXT_SECONDARY,
    );
    hits.push((back_r, InstallerHit::BackToReady));

    let close_cta = UiRect::new(px + pw - 238.0, foot_y, 238.0, 36.0);
    let cta_hov = st.hovered == Some(InstallerHit::CloseRunningAndContinue);
    canvas.fill_rounded_rect_gradient(
        close_cta.x,
        close_cta.y,
        close_cta.w,
        close_cta.h,
        9.0,
        if cta_hov {
            [255, 192, 85, 255]
        } else {
            AURORA_AMBER
        },
        AURORA_EMERALD,
    );
    canvas.draw_text_centered(
        assets,
        l.t("Đóng MinClean và tiếp tục", "Close MinClean & Continue"),
        close_cta.x + close_cta.w * 0.5,
        close_cta.y + 10.5,
        12.5,
        FontKind::SemiBold,
        TEXT_DARK,
    );
    hits.push((close_cta, InstallerHit::CloseRunningAndContinue));
}

fn render_installing_panel(
    canvas: &mut Canvas,
    assets: &mut RenderAssets,
    st: &InstallerState,
    stage: InstallStage,
    progress: f32,
    px: f32,
    pw: f32,
) {
    let l = st.opts.lang;
    let y = 84.0;

    canvas.draw_text(
        assets,
        l.t("Đang cài đặt MinClean...", "Installing MinClean..."),
        px,
        y,
        18.0,
        FontKind::SemiBold,
        TEXT_PRIMARY,
    );

    let pct_str = format!("{}%", (progress.clamp(0.0, 1.0) * 100.0).round() as u32);
    let pct_w = canvas.measure_text(assets, &pct_str, 18.0, FontKind::Mono);
    canvas.draw_text(
        assets,
        &pct_str,
        px + pw - pct_w,
        y + 1.0,
        18.0,
        FontKind::Mono,
        AURORA_CYAN,
    );

    canvas.draw_text_ellipsis(
        assets,
        &st.opts.install_dir.to_string_lossy(),
        px,
        y + 28.0,
        pw,
        11.2,
        FontKind::Mono,
        TEXT_MUTED,
    );

    canvas.draw_progress_bar(px, y + 58.0, pw, 12.0, progress, st.anim_time * 0.75);

    // 4-step live checklist card
    let card_y = y + 92.0;
    let steps = [
        (
            InstallStage::Extracting,
            l.t(
                "Giải nén MinClean.exe (LZMA2) & xác thực BLAKE3",
                "Extracting MinClean.exe (LZMA2) & verifying BLAKE3",
            ),
        ),
        (
            InstallStage::WritingFiles,
            l.t(
                "Cài đặt chương trình & Studio Aurora Uninstaller",
                "Installing application & Studio Aurora Uninstaller",
            ),
        ),
        (
            InstallStage::RegisteringWindows,
            l.t(
                "Đăng ký Apps & Features, lối tắt & Menu chuột phải",
                "Registering Apps & Features, shortcuts & context menu",
            ),
        ),
        (
            InstallStage::SyncingSettings,
            l.t(
                "Đồng bộ tùy chọn ngôn ngữ & hoàn tất",
                "Synchronizing language preferences & finalizing",
            ),
        ),
    ];

    let row_h = 44.0;
    let card_h = row_h * steps.len() as f32;
    canvas.fill_rounded_rect(px, card_y, pw, card_h, 12.0, BG_CARD);
    canvas.stroke_rounded_rect(px, card_y, pw, card_h, 12.0, 1.0, BORDER_SUBTLE);

    let stage_rank = |s: InstallStage| -> u8 {
        match s {
            InstallStage::Extracting => 0,
            InstallStage::WritingFiles => 1,
            InstallStage::RegisteringWindows => 2,
            InstallStage::SyncingSettings => 3,
            InstallStage::Finished => 4,
        }
    };
    let cur_rank = stage_rank(stage);

    for (idx, (step_stage, label)) in steps.into_iter().enumerate() {
        let ry = card_y + idx as f32 * row_h;
        if idx > 0 {
            canvas.fill_rect(px + 14.0, ry, pw - 28.0, 1.0, BORDER_SUBTLE);
        }
        let r = stage_rank(step_stage);
        let cx = px + 24.0;
        let cy = ry + row_h * 0.5;
        let txt_col = if cur_rank > r {
            canvas.fill_circle(cx, cy, 9.0, theme::with_alpha(AURORA_EMERALD, 36));
            canvas.draw_icon_check(cx, cy, 9.0, AURORA_EMERALD);
            TEXT_PRIMARY
        } else if cur_rank == r {
            let pulse = (st.anim_time * 4.0).sin() * 0.5 + 0.5;
            canvas.fill_radial_glow(cx, cy, 14.0, AURORA_CYAN, (45.0 + pulse * 40.0) as u8);
            canvas.fill_circle(cx, cy, 5.0, AURORA_CYAN);
            TEXT_PRIMARY
        } else {
            canvas.fill_circle(cx, cy, 4.0, [52, 62, 84, 255]);
            TEXT_MUTED
        };
        canvas.draw_text_ellipsis(
            assets,
            label,
            px + 44.0,
            ry + 14.5,
            pw - 56.0,
            12.2,
            if cur_rank == r {
                FontKind::SemiBold
            } else {
                FontKind::Regular
            },
            txt_col,
        );
    }
}

fn render_done_panel(
    canvas: &mut Canvas,
    assets: &mut RenderAssets,
    st: &InstallerState,
    px: f32,
    pw: f32,
    h: f32,
    hits: &mut Vec<(UiRect, InstallerHit)>,
) {
    let l = st.opts.lang;
    let cx = px + pw * 0.5;

    canvas.fill_radial_glow(cx, 126.0, 95.0, AURORA_EMERALD, 52);
    canvas.fill_circle(cx, 126.0, 30.0, theme::with_alpha(AURORA_EMERALD, 34));
    canvas.stroke_rounded_rect(
        cx - 30.0,
        96.0,
        60.0,
        60.0,
        30.0,
        1.5,
        theme::with_alpha(AURORA_EMERALD, 160),
    );
    canvas.draw_icon_check(cx, 126.0, 24.0, AURORA_EMERALD);

    canvas.draw_text_centered(
        assets,
        l.t("Cài đặt thành công!", "Installation Complete!"),
        cx,
        172.0,
        20.0,
        FontKind::SemiBold,
        TEXT_PRIMARY,
    );
    canvas.draw_text_centered(
        assets,
        l.t(
            "MinClean Studio Aurora đã sẵn sàng sử dụng trên máy của bạn.",
            "MinClean Studio Aurora is ready to launch on your PC.",
        ),
        cx,
        202.0,
        12.2,
        FontKind::Regular,
        TEXT_SECONDARY,
    );

    // Summary Card
    let card_y = 238.0;
    let card_h = 122.0;
    canvas.fill_rounded_rect(px, card_y, pw, card_h, 12.0, BG_CARD);
    canvas.stroke_rounded_rect(px, card_y, pw, card_h, 12.0, 1.0, BORDER_SUBTLE);

    let rows = [
        (l.t("Phiên bản", "Version"), format!("v{}", st.version)),
        (
            l.t("Phạm vi", "Scope"),
            match st.opts.scope {
                InstallScope::CurrentUser => l.t("Chỉ mình tôi (HKCU)", "Current User (HKCU)"),
                InstallScope::AllUsers => l.t("Mọi người dùng (HKLM)", "All Users (HKLM)"),
            }
            .to_string(),
        ),
        (
            l.t("Thư mục", "Location"),
            st.opts.install_dir.to_string_lossy().into_owned(),
        ),
    ];

    for (idx, (k, v)) in rows.into_iter().enumerate() {
        let ry = card_y + idx as f32 * 40.0;
        if idx > 0 {
            canvas.fill_rect(px + 14.0, ry, pw - 28.0, 1.0, BORDER_SUBTLE);
        }
        canvas.draw_text(
            assets,
            k,
            px + 16.0,
            ry + 13.0,
            11.8,
            FontKind::Regular,
            TEXT_MUTED,
        );
        canvas.draw_text_ellipsis(
            assets,
            &v,
            px + 110.0,
            ry + 13.0,
            pw - 126.0,
            11.8,
            FontKind::Mono,
            TEXT_PRIMARY,
        );
    }

    // Footer buttons
    let foot_y = h - 54.0;
    let close_r = UiRect::new(px, foot_y, 96.0, 36.0);
    let close_hov = st.hovered == Some(InstallerHit::Close);
    canvas.fill_rounded_rect(
        close_r.x,
        close_r.y,
        close_r.w,
        close_r.h,
        9.0,
        if close_hov { BG_CARD_HOVER } else { BG_CARD },
    );
    canvas.stroke_rounded_rect(
        close_r.x,
        close_r.y,
        close_r.w,
        close_r.h,
        9.0,
        1.0,
        BORDER_SOFT,
    );
    canvas.draw_text_centered(
        assets,
        l.t("Đóng", "Close"),
        close_r.x + close_r.w * 0.5,
        close_r.y + 10.5,
        12.5,
        FontKind::SemiBold,
        TEXT_SECONDARY,
    );
    hits.push((close_r, InstallerHit::Close));

    let launch_r = UiRect::new(px + pw - 208.0, foot_y, 208.0, 36.0);
    let launch_hov = st.hovered == Some(InstallerHit::LaunchNow);
    canvas.fill_radial_glow(
        launch_r.x + launch_r.w * 0.5,
        launch_r.y + launch_r.h * 0.5,
        96.0,
        AURORA_EMERALD,
        if launch_hov { 66 } else { 42 },
    );
    canvas.fill_rounded_rect_gradient(
        launch_r.x,
        launch_r.y,
        launch_r.w,
        launch_r.h,
        9.0,
        AURORA_EMERALD,
        AURORA_CYAN,
    );
    canvas.draw_text_centered(
        assets,
        l.t("Mở MinClean ngay →", "Launch MinClean →"),
        launch_r.x + launch_r.w * 0.5,
        launch_r.y + 10.5,
        13.0,
        FontKind::SemiBold,
        TEXT_DARK,
    );
    hits.push((launch_r, InstallerHit::LaunchNow));
}

#[allow(clippy::too_many_arguments)]
fn render_error_panel(
    canvas: &mut Canvas,
    assets: &mut RenderAssets,
    st: &InstallerState,
    err: &str,
    px: f32,
    pw: f32,
    h: f32,
    hits: &mut Vec<(UiRect, InstallerHit)>,
) {
    let l = st.opts.lang;
    let card_y = 112.0;
    let card_h = 200.0;

    canvas.fill_radial_glow(px + pw * 0.5, card_y + 42.0, 110.0, AURORA_CORAL, 34);
    canvas.fill_rounded_rect(px, card_y, pw, card_h, 12.0, BG_CARD);
    canvas.stroke_rounded_rect(
        px,
        card_y,
        pw,
        card_h,
        12.0,
        1.0,
        theme::with_alpha(AURORA_CORAL, 125),
    );

    canvas.fill_circle(
        px + 34.0,
        card_y + 38.0,
        16.0,
        theme::with_alpha(AURORA_CORAL, 36),
    );
    canvas.draw_icon_close(px + 34.0, card_y + 38.0, 6.0, AURORA_CORAL);

    canvas.draw_text(
        assets,
        l.t("Cài đặt không thành công", "Installation Failed"),
        px + 62.0,
        card_y + 24.0,
        15.5,
        FontKind::SemiBold,
        AURORA_CORAL,
    );
    canvas.draw_text(
        assets,
        l.t(
            "Chi tiết lỗi được ghi nhận bên dưới:",
            "Error details recorded below:",
        ),
        px + 62.0,
        card_y + 46.0,
        11.5,
        FontKind::Regular,
        TEXT_SECONDARY,
    );

    canvas.draw_text_wrapped(
        assets,
        err,
        px + 20.0,
        card_y + 82.0,
        pw - 40.0,
        18.0,
        5,
        11.5,
        FontKind::Mono,
        TEXT_PRIMARY,
    );

    let foot_y = h - 54.0;
    let close_r = UiRect::new(px, foot_y, 96.0, 36.0);
    let close_hov = st.hovered == Some(InstallerHit::Close);
    canvas.fill_rounded_rect(
        close_r.x,
        close_r.y,
        close_r.w,
        close_r.h,
        9.0,
        if close_hov { BG_CARD_HOVER } else { BG_CARD },
    );
    canvas.stroke_rounded_rect(
        close_r.x,
        close_r.y,
        close_r.w,
        close_r.h,
        9.0,
        1.0,
        BORDER_SOFT,
    );
    canvas.draw_text_centered(
        assets,
        l.t("Đóng", "Close"),
        close_r.x + close_r.w * 0.5,
        close_r.y + 10.5,
        12.5,
        FontKind::SemiBold,
        TEXT_SECONDARY,
    );
    hits.push((close_r, InstallerHit::Close));

    let retry_r = UiRect::new(px + pw - 148.0, foot_y, 148.0, 36.0);
    let retry_hov = st.hovered == Some(InstallerHit::Retry);
    canvas.fill_rounded_rect(
        retry_r.x,
        retry_r.y,
        retry_r.w,
        retry_r.h,
        9.0,
        if retry_hov {
            theme::with_alpha(AURORA_CYAN, 52)
        } else {
            theme::with_alpha(AURORA_CYAN, 32)
        },
    );
    canvas.stroke_rounded_rect(
        retry_r.x,
        retry_r.y,
        retry_r.w,
        retry_r.h,
        9.0,
        1.0,
        theme::with_alpha(AURORA_CYAN, 150),
    );
    canvas.draw_text_centered(
        assets,
        l.t("Thử lại", "Try Again"),
        retry_r.x + retry_r.w * 0.5,
        retry_r.y + 10.5,
        12.5,
        FontKind::SemiBold,
        AURORA_CYAN,
    );
    hits.push((retry_r, InstallerHit::Retry));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn compare_versions_handles_upgrade_repair_and_downgrade() {
        assert_eq!(compare_versions("0.4.0", "0.5.0"), Ordering::Less);
        assert_eq!(compare_versions("v0.5.0", "0.5.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.6.0", "0.5.0"), Ordering::Greater);
        assert_eq!(compare_versions("0.10.0", "0.5.0"), Ordering::Greater);
        assert_eq!(compare_versions("0.9.9", "0.10.0"), Ordering::Less);
    }
}
