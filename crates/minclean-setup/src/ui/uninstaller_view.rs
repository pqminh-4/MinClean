use crate::ops::config::{InstallScope, Lang};
use crate::ui::canvas::{Canvas, FontKind, RenderAssets, UiRect};
use crate::ui::theme::{self, SetupPalette};
use std::path::PathBuf;

pub const UNINSTALLER_W: u32 = 620;
pub const UNINSTALLER_H: u32 = 386;
const TOPBAR_H: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstallerHit {
    DragBar,
    ThemeToggle,
    LangToggle,
    Minimize,
    Close,
    TogglePurgeData,
    Cancel,
    ConfirmUninstall,
    Finish,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UninstallerScreen {
    Confirm,
    Removing { progress: f32 },
    Done,
    Error(String),
}

pub struct UninstallerState {
    pub install_dir: PathBuf,
    pub scope: InstallScope,
    pub version: Option<String>,
    pub purge_data: bool,
    pub needs_uac: bool,
    pub light_mode: bool,
    pub lang: Lang,
    pub screen: UninstallerScreen,
    pub hovered: Option<UninstallerHit>,
    pub focused: Option<UninstallerHit>,
    pub anim_time: f32,
}

pub fn render_uninstaller(
    canvas: &mut Canvas,
    assets: &mut RenderAssets,
    st: &UninstallerState,
) -> Vec<(UiRect, UninstallerHit)> {
    let mut hits = Vec::with_capacity(14);
    let w = UNINSTALLER_W as f32;
    let h = UNINSTALLER_H as f32;
    let l = st.lang;
    let p = SetupPalette::for_light(st.light_mode);

    canvas.clear(p.bg_root);
    canvas.fill_rounded_rect_gradient(0.0, 0.0, w, h, 0.0, p.bg_uninst_top, p.bg_panel);

    // Top bar
    hits.push((
        UiRect::new(0.0, 0.0, w - 210.0, TOPBAR_H),
        UninstallerHit::DragBar,
    ));
    canvas.fill_circle(22.0, 21.0, 3.5, p.muted_coral);
    canvas.draw_text(
        assets,
        "MINCLEAN UNINSTALLER",
        33.0,
        15.0,
        10.0,
        FontKind::Mono,
        p.text_muted,
    );

    // Theme toggle pill
    let theme_r = UiRect::new(w - 196.0, 10.0, 56.0, 22.0);
    let theme_hov = st.hovered == Some(UninstallerHit::ThemeToggle);
    canvas.fill_rounded_rect(
        theme_r.x,
        theme_r.y,
        theme_r.w,
        theme_r.h,
        11.0,
        if theme_hov {
            p.bg_card_hover
        } else {
            p.bg_card
        },
    );
    canvas.stroke_rounded_rect(
        theme_r.x,
        theme_r.y,
        theme_r.w,
        theme_r.h,
        11.0,
        1.0,
        p.border_soft,
    );
    canvas.draw_text_centered(
        assets,
        if st.light_mode { "LIGHT" } else { "DARK" },
        theme_r.x + theme_r.w * 0.5,
        theme_r.y + 5.5,
        9.5,
        FontKind::Mono,
        if theme_hov {
            p.sage_jade
        } else {
            p.text_secondary
        },
    );
    hits.push((theme_r, UninstallerHit::ThemeToggle));

    // Language toggle pill
    let lang_r = UiRect::new(w - 134.0, 10.0, 56.0, 22.0);
    let lang_hov = st.hovered == Some(UninstallerHit::LangToggle);
    canvas.fill_rounded_rect(
        lang_r.x,
        lang_r.y,
        lang_r.w,
        lang_r.h,
        11.0,
        if lang_hov { p.bg_card_hover } else { p.bg_card },
    );
    canvas.stroke_rounded_rect(
        lang_r.x,
        lang_r.y,
        lang_r.w,
        lang_r.h,
        11.0,
        1.0,
        p.border_soft,
    );
    canvas.draw_text_centered(
        assets,
        l.t("VI · EN", "EN · VI"),
        lang_r.x + lang_r.w * 0.5,
        lang_r.y + 5.5,
        10.0,
        FontKind::Mono,
        if lang_hov {
            p.sage_jade
        } else {
            p.text_secondary
        },
    );
    hits.push((lang_r, UninstallerHit::LangToggle));

    // Minimize
    let min_r = UiRect::new(w - 68.0, 7.0, 28.0, 26.0);
    let min_hov = st.hovered == Some(UninstallerHit::Minimize);
    if min_hov {
        canvas.fill_rounded_rect(min_r.x, min_r.y, min_r.w, min_r.h, 6.0, p.bg_card_hover);
    }
    canvas.draw_icon_minimize(
        min_r.x + min_r.w * 0.5,
        min_r.y + min_r.h * 0.5,
        5.0,
        if min_hov {
            p.text_primary
        } else {
            p.text_secondary
        },
    );
    hits.push((min_r, UninstallerHit::Minimize));

    // Close
    let is_busy = matches!(st.screen, UninstallerScreen::Removing { .. });
    let close_r = UiRect::new(w - 36.0, 7.0, 28.0, 26.0);
    let close_hov = !is_busy && st.hovered == Some(UninstallerHit::Close);
    if close_hov {
        canvas.fill_rounded_rect(
            close_r.x,
            close_r.y,
            close_r.w,
            close_r.h,
            6.0,
            theme::with_alpha(p.muted_coral, 195),
        );
    }
    canvas.draw_icon_close(
        close_r.x + close_r.w * 0.5,
        close_r.y + close_r.h * 0.5,
        4.5,
        if is_busy {
            p.text_muted
        } else if close_hov {
            p.text_on_cta
        } else {
            p.text_secondary
        },
    );
    if !is_busy {
        hits.push((close_r, UninstallerHit::Close));
    }

    let px = 28.0;
    let pw = w - 56.0;

    match &st.screen {
        UninstallerScreen::Confirm => {
            // App header strip
            canvas.fill_rounded_rect(px, 54.0, 48.0, 48.0, 12.0, p.bg_card);
            canvas.stroke_rounded_rect(px, 54.0, 48.0, 48.0, 12.0, 1.0, p.border_soft);
            canvas.draw_app_icon(assets, px + 6.0, 60.0, 36.0);

            canvas.draw_text(
                assets,
                l.t("Gỡ cài đặt MinClean", "Uninstall MinClean"),
                px + 62.0,
                56.0,
                19.0,
                FontKind::SemiBold,
                p.text_primary,
            );
            let sub = format!(
                "{} · {}",
                st.version
                    .as_ref()
                    .map(|v| format!("v{v}"))
                    .unwrap_or_else(|| "Pure Rust Native".to_string()),
                match st.scope {
                    InstallScope::CurrentUser => l.t("Chỉ mình tôi (HKCU)", "Current User (HKCU)"),
                    InstallScope::AllUsers => l.t("Mọi người dùng (HKLM)", "All Users (HKLM)"),
                }
            );
            canvas.draw_text(
                assets,
                &sub,
                px + 62.0,
                82.0,
                11.8,
                FontKind::Regular,
                p.text_secondary,
            );

            // Details Card
            let info_y = 120.0;
            canvas.fill_rounded_rect(px, info_y, pw, 74.0, 10.0, p.bg_card);
            canvas.stroke_rounded_rect(px, info_y, pw, 74.0, 10.0, 1.0, p.border_subtle);
            canvas.draw_top_specular_hairline(px, info_y, pw, 10.0, p.specular_top);
            canvas.draw_text(
                assets,
                l.t("THƯ MỤC SẼ GỠ BỎ", "INSTALLATION DIRECTORY"),
                px + 14.0,
                info_y + 12.0,
                9.8,
                FontKind::Mono,
                p.text_muted,
            );
            canvas.draw_text_ellipsis(
                assets,
                &st.install_dir.to_string_lossy(),
                px + 14.0,
                info_y + 30.0,
                pw - 28.0,
                11.8,
                FontKind::Mono,
                p.text_primary,
            );
            canvas.draw_text(
                assets,
                l.t(
                    "Sẽ dọn sạch ứng dụng, lối tắt Desktop/Start Menu, Menu chuột phải và Registry.",
                    "Removes application, Desktop/Start Menu shortcuts, Explorer menu & Registry.",
                ),
                px + 14.0,
                info_y + 52.0,
                11.0,
                FontKind::Regular,
                p.text_secondary,
            );

            // Optional purge user data card (OFF by default for safety)
            let opt_y = 208.0;
            let opt_r = UiRect::new(px, opt_y, pw, 66.0);
            let opt_hov = st.hovered == Some(UninstallerHit::TogglePurgeData);
            canvas.fill_rounded_rect(
                opt_r.x,
                opt_r.y,
                opt_r.w,
                opt_r.h,
                10.0,
                if opt_hov { p.bg_card_hover } else { p.bg_card },
            );
            canvas.stroke_rounded_rect(
                opt_r.x,
                opt_r.y,
                opt_r.w,
                opt_r.h,
                10.0,
                1.0,
                if st.purge_data {
                    theme::with_alpha(p.muted_coral, 125)
                } else {
                    p.border_subtle
                },
            );
            canvas.draw_text(
                assets,
                l.t(
                    "Xóa kèm toàn bộ dữ liệu cá nhân của MinClean",
                    "Also remove saved MinClean user data",
                ),
                opt_r.x + 14.0,
                opt_r.y + 14.0,
                12.5,
                FontKind::SemiBold,
                if st.purge_data {
                    p.muted_coral
                } else {
                    p.text_primary
                },
            );
            canvas.draw_text_ellipsis(
                assets,
                l.t(
                    "Gồm settings.json, nhật ký dọn rác và bản sao lưu .reg (%LOCALAPPDATA%\\MinClean)",
                    "Includes settings.json, audit logs & .reg backups (%LOCALAPPDATA%\\MinClean)",
                ),
                opt_r.x + 14.0,
                opt_r.y + 38.0,
                pw - 76.0,
                10.8,
                FontKind::Regular,
                p.text_muted,
            );
            canvas.draw_toggle_switch(
                &p,
                opt_r.x + pw - 50.0,
                opt_r.y + 23.0,
                st.purge_data,
                opt_hov,
            );
            hits.push((opt_r, UninstallerHit::TogglePurgeData));

            // Footer
            let foot_y = h - 58.0;
            let cancel_r = UiRect::new(px, foot_y, 96.0, 36.0);
            let cancel_hov = st.hovered == Some(UninstallerHit::Cancel);
            canvas.fill_rounded_rect(
                cancel_r.x,
                cancel_r.y,
                cancel_r.w,
                cancel_r.h,
                9.0,
                if cancel_hov {
                    p.bg_card_hover
                } else {
                    p.bg_card
                },
            );
            canvas.stroke_rounded_rect(
                cancel_r.x,
                cancel_r.y,
                cancel_r.w,
                cancel_r.h,
                9.0,
                1.0,
                p.border_soft,
            );
            canvas.draw_text_centered(
                assets,
                l.t("Hủy", "Cancel"),
                cancel_r.x + cancel_r.w * 0.5,
                cancel_r.y + 10.5,
                12.5,
                FontKind::SemiBold,
                p.text_secondary,
            );
            hits.push((cancel_r, UninstallerHit::Cancel));

            let del_w = 186.0;
            let del_r = UiRect::new(px + pw - del_w, foot_y, del_w, 36.0);
            let del_hov = st.hovered == Some(UninstallerHit::ConfirmUninstall);
            canvas.fill_rounded_rect_vertical_gradient(
                del_r.x,
                del_r.y,
                del_r.w,
                del_r.h,
                9.0,
                if del_hov {
                    [208, 60, 80, 255]
                } else {
                    [192, 54, 73, 255]
                },
                if del_hov {
                    [184, 48, 66, 255]
                } else {
                    [168, 42, 60, 255]
                },
            );
            canvas.draw_top_specular_hairline(del_r.x, del_r.y, del_r.w, 9.0, p.specular_top);

            let del_txt = l.t("Gỡ cài đặt", "Uninstall");
            let tw = canvas.measure_text(assets, del_txt, 13.0, FontKind::SemiBold);
            let extra = if st.needs_uac { 18.0 } else { 0.0 };
            let mut tx = del_r.x + (del_r.w - (tw + extra)) * 0.5;
            if st.needs_uac {
                canvas.draw_icon_shield(tx + 6.0, del_r.y + del_r.h * 0.5, 13.0, p.text_on_cta);
                tx += 18.0;
            }
            canvas.draw_text(
                assets,
                del_txt,
                tx,
                del_r.y + 10.5,
                13.0,
                FontKind::SemiBold,
                p.text_on_cta,
            );
            hits.push((del_r, UninstallerHit::ConfirmUninstall));
        }
        UninstallerScreen::Removing { progress } => {
            canvas.draw_text(
                assets,
                l.t("Đang gỡ cài đặt MinClean...", "Uninstalling MinClean..."),
                px,
                122.0,
                18.0,
                FontKind::SemiBold,
                p.text_primary,
            );
            canvas.draw_text(
                assets,
                l.t(
                    "Đang dọn dẹp tệp chương trình, lối tắt, Menu chuột phải Explorer và Registry...",
                    "Removing binaries, shortcuts, Explorer context menu and Registry entries...",
                ),
                px,
                154.0,
                12.0,
                FontKind::Regular,
                p.text_secondary,
            );
            canvas.draw_progress_bar(&p, px, 198.0, pw, 12.0, *progress, st.anim_time * 0.8);
        }
        UninstallerScreen::Done => {
            let cx = w * 0.5;
            canvas.fill_circle(cx, 126.0, 28.0, theme::with_alpha(p.sage_jade, 30));
            canvas.stroke_rounded_rect(
                cx - 28.0,
                98.0,
                56.0,
                56.0,
                28.0,
                1.5,
                theme::with_alpha(p.sage_jade, 145),
            );
            canvas.draw_icon_check(cx, 126.0, 22.0, p.sage_jade);

            canvas.draw_text_centered(
                assets,
                l.t("Đã gỡ cài đặt MinClean", "MinClean Uninstalled"),
                cx,
                172.0,
                19.0,
                FontKind::SemiBold,
                p.text_primary,
            );
            canvas.draw_text_centered(
                assets,
                l.t(
                    "Toàn bộ tệp ứng dụng, lối tắt và khóa hệ thống đã được dọn sạch.",
                    "All application files, shortcuts, and system entries have been removed.",
                ),
                cx,
                204.0,
                12.2,
                FontKind::Regular,
                p.text_secondary,
            );

            let done_r = UiRect::new(cx - 84.0, h - 72.0, 168.0, 36.0);
            let done_hov = st.hovered == Some(UninstallerHit::Finish);
            let (f_top, f_bot) = if done_hov {
                (p.sage_jade_hover_top, p.sage_jade_hover_bot)
            } else {
                (p.sage_jade, p.sage_jade_deep)
            };
            canvas.fill_rounded_rect_vertical_gradient(
                done_r.x, done_r.y, done_r.w, done_r.h, 9.0, f_top, f_bot,
            );
            canvas.stroke_rounded_rect(
                done_r.x,
                done_r.y,
                done_r.w,
                done_r.h,
                9.0,
                1.0,
                [255, 255, 255, 48],
            );
            canvas.draw_top_specular_hairline(done_r.x, done_r.y, done_r.w, 9.0, p.specular_top);
            canvas.draw_text_centered(
                assets,
                l.t("Hoàn tất", "Finish"),
                cx,
                done_r.y + 10.5,
                13.0,
                FontKind::SemiBold,
                p.text_on_cta,
            );
            hits.push((done_r, UninstallerHit::Finish));
        }
        UninstallerScreen::Error(err) => {
            canvas.draw_text(
                assets,
                l.t("Gỡ cài đặt gặp lỗi", "Uninstall Failed"),
                px,
                96.0,
                17.0,
                FontKind::SemiBold,
                p.muted_coral,
            );
            canvas.draw_text_wrapped(
                assets,
                err,
                px,
                134.0,
                pw,
                18.0,
                5,
                11.8,
                FontKind::Mono,
                p.text_primary,
            );
            let close_r = UiRect::new(px + pw - 120.0, h - 58.0, 120.0, 36.0);
            canvas.fill_rounded_rect(close_r.x, close_r.y, close_r.w, close_r.h, 9.0, p.bg_card);
            canvas.stroke_rounded_rect(
                close_r.x,
                close_r.y,
                close_r.w,
                close_r.h,
                9.0,
                1.0,
                p.border_soft,
            );
            canvas.draw_text_centered(
                assets,
                l.t("Đóng", "Close"),
                close_r.x + close_r.w * 0.5,
                close_r.y + 10.5,
                12.5,
                FontKind::SemiBold,
                p.text_primary,
            );
            hits.push((close_r, UninstallerHit::Close));
        }
    }

    // Keyboard Tab focus ring
    if let Some(foc) = st.focused {
        if let Some((r, _)) = hits.iter().find(|(_, h)| *h == foc) {
            canvas.stroke_rounded_rect(
                r.x - 1.5,
                r.y - 1.5,
                r.w + 3.0,
                r.h + 3.0,
                10.0,
                2.0,
                p.sage_jade,
            );
        }
    }

    canvas.stroke_rounded_rect(0.5, 0.5, w - 1.0, h - 1.0, 10.0, 1.0, p.border_soft);
    hits
}
