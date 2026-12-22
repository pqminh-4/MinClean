use crate::app::{Message, MinCleanApp};
use crate::i18n::{
    format_bytes, format_rfc3339_local, localized_audit_action, localized_protected_rules, Lang,
};
use crate::icons;
use crate::theme::{
    self, bento_tile, violet_graphic, violet_text, DISPLAY_BOLD, INTER_BOLD, INTER_MEDIUM,
    INTER_SEMIBOLD, MONO_MEDIUM,
};
use iced::widget::{button, column, container, row, scrollable, slider, space, text, Column};
use iced::{Alignment, Element, Length};
use minstudio_ui::theme::glass_slider_style;
use minstudio_ui::{BackdropBlurMode, BackdropStatus, GlassSettings, StudioTheme, ThemeMode};

/// Shared live Glass Clarity & Menu Frost control suite used inside `views/settings.rs`.
pub fn glass_controls_section(app: &MinCleanApp, t: StudioTheme) -> Element<'_, Message> {
    let l = app.lang;
    let is_vi = l == Lang::Vi;
    let frost_pct = (app.glass.backdrop_frost * 100.0).round() as u32;
    let menu_pct = (app.glass.menu_expanded_frost * 100.0).round() as u32;

    let clear_preset = GlassSettings::clear();
    let balanced_preset = GlassSettings::balanced();
    let frosted_preset = GlassSettings::frosted();

    // P1 FIX: Include `menu_expanded_frost` in preset active detection!
    let matches_preset = |p: GlassSettings| -> bool {
        (app.glass.backdrop_frost - p.backdrop_frost).abs() < 0.03
            && (app.glass.menu_expanded_frost - p.menu_expanded_frost).abs() < 0.03
            && app.glass.blur_mode == p.blur_mode
    };
    let is_clear = matches_preset(clear_preset);
    let is_balanced = matches_preset(balanced_preset);
    let is_frosted = matches_preset(frosted_preset);

    let glass_effective =
        app.theme_mode.is_translucent() && !matches!(app.backdrop, BackdropStatus::OpaqueFallback);

    // 5 Theme Modes row
    let mut modes_row = row![].spacing(6).align_y(Alignment::Center);
    for m in ThemeMode::ALL {
        modes_row = modes_row.push(
            button(text(m.short_label()).size(11.5).font(INTER_SEMIBOLD))
                .padding([6, 11])
                .style(theme::drive_pill_btn(t, app.theme_mode == m))
                .on_press(Message::SetThemeMode(m)),
        );
    }

    // 3 Glass Presets row
    let presets_row = row![
        button(
            text(l.t("Siêu trong", "Ultra Clear"))
                .size(11.5)
                .font(INTER_SEMIBOLD)
        )
        .padding([6, 13])
        .style(theme::drive_pill_btn(t, glass_effective && is_clear))
        .on_press_maybe(glass_effective.then_some(Message::SetGlassPreset(clear_preset))),
        button(
            text(l.t("Cân bằng", "Balanced"))
                .size(11.5)
                .font(INTER_SEMIBOLD)
        )
        .padding([6, 13])
        .style(theme::drive_pill_btn(t, glass_effective && is_balanced))
        .on_press_maybe(glass_effective.then_some(Message::SetGlassPreset(balanced_preset))),
        button(
            text(l.t("Mờ sâu", "Deep Frosted"))
                .size(11.5)
                .font(INTER_SEMIBOLD)
        )
        .padding([6, 13])
        .style(theme::drive_pill_btn(t, glass_effective && is_frosted))
        .on_press_maybe(glass_effective.then_some(Message::SetGlassPreset(frosted_preset))),
        space::horizontal(),
        button(
            text(if app.dock.pinned {
                l.t("Ghim Dock trái: BẬT", "Pin Left Dock: ON")
            } else {
                l.t("Ghim Dock trái: TẮT", "Pin Left Dock: OFF")
            })
            .size(11.0)
            .font(INTER_MEDIUM)
        )
        .padding([6, 11])
        .style(theme::drive_pill_btn(t, app.dock.pinned))
        .on_press(Message::ToggleDockPin),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let blur_row = row![
        button(
            text(if is_vi {
                BackdropBlurMode::Win11Acrylic.label_vi()
            } else {
                BackdropBlurMode::Win11Acrylic.label_en()
            })
            .size(11.5)
            .font(INTER_MEDIUM)
        )
        .padding([6, 12])
        .style(theme::drive_pill_btn(
            t,
            glass_effective && app.glass.blur_mode == BackdropBlurMode::Win11Acrylic
        ))
        .on_press_maybe(
            glass_effective.then_some(Message::SetBlurMode(BackdropBlurMode::Win11Acrylic))
        ),
        button(
            text(if is_vi {
                BackdropBlurMode::ClearGlass.label_vi()
            } else {
                BackdropBlurMode::ClearGlass.label_en()
            })
            .size(11.5)
            .font(INTER_MEDIUM)
        )
        .padding([6, 12])
        .style(theme::drive_pill_btn(
            t,
            glass_effective && app.glass.blur_mode == BackdropBlurMode::ClearGlass
        ))
        .on_press_maybe(
            glass_effective.then_some(Message::SetBlurMode(BackdropBlurMode::ClearGlass))
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut controls = column![
        column![
            text(l.t("5 Chế độ Vật liệu Giao diện:", "5 Material Theme Modes:"))
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(t.text_secondary),
            modes_row,
        ]
        .spacing(6),
        column![
            text(l.t("Cấu hình nhanh (Presets):", "Quick Glass Presets:"))
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(t.text_secondary),
            presets_row,
        ]
        .spacing(6),
    ]
    .spacing(12);

    if !glass_effective {
        let note = if !app.theme_mode.is_translucent() {
            l.t(
                "Chế độ hiện tại sử dụng nền đặc (Opaque) — chọn VisionOS Glass Dark hoặc Light để bật tùy chỉnh kính mờ xuyên thấu DWM.",
                "Current mode uses an opaque backdrop — select VisionOS Glass Dark or Light to enable live DWM transparency controls.",
            )
        } else {
            l.t(
                "Windows DWM hoặc trình kết xuất đồ họa hiện đang chạy chế độ dự phòng Nền đặc (Opaque Fallback).",
                "Windows DWM or renderer is currently using Opaque Fallback; transparency controls are paused.",
            )
        };
        controls = controls.push(
            container(text(note).size(11.5).color(t.text_secondary))
                .width(Length::Fill)
                .padding([8, 12])
                .style(theme::bento_inset_tile_style(t)),
        );
    } else {
        let backdrop_slider = column![
            row![
                text(l.t(
                    "Độ mờ nền (0–100%, thấp = thấy rõ màn hình & app phía sau)",
                    "Backdrop Frost (0–100%, lower = clearer desktop & windows behind)"
                ))
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(t.text_primary),
                space::horizontal(),
                text(format!("{frost_pct}%"))
                    .size(11.5)
                    .font(MONO_MEDIUM)
                    .color(t.accent_text),
            ]
            .align_y(Alignment::Center),
            slider(
                0.0..=1.0,
                app.glass.backdrop_frost,
                Message::SetBackdropFrost
            )
            .step(0.01_f32)
            .on_release(Message::PersistSettings)
            .style(glass_slider_style(t)),
        ]
        .spacing(5);

        let menu_slider = column![
            row![
                text(l.t(
                    "Độ mờ đục Menu & Hộp thoại (65–98%, cao = chữ rõ nét hơn)",
                    "Expanded Menu & Modal Frost (65–98%, higher = crisper labels)"
                ))
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(t.text_primary),
                space::horizontal(),
                text(format!("{menu_pct}%"))
                    .size(11.5)
                    .font(MONO_MEDIUM)
                    .color(t.accent_text),
            ]
            .align_y(Alignment::Center),
            slider(
                0.65..=0.98,
                app.glass.menu_expanded_frost,
                Message::SetMenuExpandedFrost
            )
            .step(0.01_f32)
            .on_release(Message::PersistSettings)
            .style(glass_slider_style(t)),
        ]
        .spacing(5);

        controls = controls
            .push(
                column![
                    text(l.t(
                        "Kiểu làm mờ xuyên thấu Windows (DWM):",
                        "Windows See-Through Backdrop Mode (DWM):"
                    ))
                    .size(11.5)
                    .font(INTER_MEDIUM)
                    .color(t.text_secondary),
                    blur_row,
                ]
                .spacing(6),
            )
            .push(backdrop_slider)
            .push(menu_slider);
    }

    controls.into()
}

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let is_vi = l == Lang::Vi;
    let t = app.current_theme();
    let total_reclaimed: u64 = app.audit_entries.iter().map(|e| e.bytes_reclaimed).sum();

    let preset_label = match l {
        Lang::Vi => theme::LAYOUT_PRESET.label_vi(),
        Lang::En => theme::LAYOUT_PRESET.label_en(),
    };

    let header_card = container(
        row![
            column![
                text(l.t(
                    "MINDESIGN v3.2 · BENTO KHÔNG GIAN & AN TOÀN HỆ THỐNG",
                    "MINDESIGN v3.2 · SPATIAL BENTO & SYSTEM SAFETY"
                ))
                .size(10.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
                text(l.t("Nhật ký An toàn & Cài đặt", "Safety Audit & Settings"))
                    .size(16.5)
                    .font(DISPLAY_BOLD)
                    .color(t.text_primary),
                text(l.t(
                    "Tùy chỉnh Kính mờ VisionOS, theo dõi dung lượng đã thu hồi, bảo vệ Safety Kernel & sao lưu .reg",
                    "Tune VisionOS Glass Clarity, track reclaimed space, manage Safety Kernel exclusions & .reg backups"
                ))
                .size(11.5)
                .color(t.text_secondary),
            ]
            .spacing(3)
            .width(Length::Fill),
            container(
                text(format!("{preset_label} · v3.2"))
                    .size(10.5)
                    .font(MONO_MEDIUM)
                    .color(t.accent_text)
            )
            .padding([5, 10])
            .style(theme::pill_badge_style(t, t.accent_from)),
            container(
                text(format!(
                    "v{} · {} · {}",
                    env!("CARGO_PKG_VERSION"),
                    app.elevation.username,
                    if app.elevation.is_elevated {
                        l.t("QUẢN TRỊ", "ADMIN")
                    } else {
                        l.t("TIÊU CHUẨN", "STANDARD")
                    }
                ))
                .size(10.5)
                .font(MONO_MEDIUM)
                .color(if app.elevation.is_elevated {
                    t.ok_text
                } else {
                    t.warn_text
                })
            )
            .padding([5, 11])
            .style(theme::pill_badge_style(
                t,
                if app.elevation.is_elevated {
                    t.ok
                } else {
                    t.warn
                }
            )),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(16)
    .style(theme::bento_hero_style(t));

    let prefs_row = row![
        container(bento_tile(
            t,
            16,
            row![
                column![
                    text(l.t("NGÔN NGỮ HIỂN THỊ", "DISPLAY LANGUAGE"))
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_muted),
                    text(l.t("Song ngữ Việt / Anh", "Bilingual VI / EN"))
                        .size(14.0)
                        .font(INTER_SEMIBOLD)
                        .color(t.text_primary),
                    text(l.t(
                        "Tự động lưu vào %LOCALAPPDATA%\\MinClean\\settings.json",
                        "Auto-saved to %LOCALAPPDATA%\\MinClean\\settings.json"
                    ))
                    .size(11.0)
                    .color(t.text_secondary),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(text("Tiếng Việt").size(11.5).font(INTER_MEDIUM))
                    .padding([7, 13])
                    .style(theme::drive_pill_btn(t, l == Lang::Vi))
                    .on_press(Message::SetLang(Lang::Vi)),
                button(text("English").size(11.5).font(INTER_MEDIUM))
                    .padding([7, 13])
                    .style(theme::drive_pill_btn(t, l == Lang::En))
                    .on_press(Message::SetLang(Lang::En)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        ))
        .width(Length::FillPortion(1)),
        container(bento_tile(
            t,
            16,
            row![
                column![
                    text(l.t("TỔNG DUNG LƯỢNG ĐÃ GIẢI PHÓNG", "TOTAL SPACE RECLAIMED"))
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_muted),
                    text(format_bytes(total_reclaimed))
                        .size(23.0)
                        .font(MONO_MEDIUM)
                        .color(t.ok_text),
                ]
                .spacing(4)
                .width(Length::Fill),
                container(
                    text("100% Native Rust · MinDesign v3.2")
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text)
                )
                .padding([4, 10])
                .style(theme::pill_badge_style(t, t.accent_from)),
            ]
            .align_y(Alignment::Center)
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(12);

    // Glass Clarity Card
    let dwm_active = app.backdrop.is_translucent_active();
    let glass_card = container(
        column![
            row![
                icons::settings(15.5, t.accent_text),
                text(l.t(
                    "Cài đặt Kính mờ (Glass Clarity & Menu Frost)",
                    "Glass Clarity & Menu Frost Settings"
                ))
                .size(13.5)
                .font(INTER_SEMIBOLD)
                .color(t.text_primary),
                container(
                    text("Mint Cleanse v3.2 · Spatial Bento")
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text)
                )
                .padding([2, 8])
                .style(theme::pill_badge_style(t, t.accent_from)),
                space::horizontal(),
                container(
                    text(app.backdrop.label_localized(is_vi))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(if dwm_active { t.ok_text } else { t.text_muted })
                )
                .padding([3, 9])
                .style(theme::pill_badge_style(
                    t,
                    if dwm_active { t.ok } else { t.text_muted }
                )),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            glass_controls_section(app, t),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .padding(16)
    .style(theme::bento_hero_style(t));

    // Auto-Update Bento Card (P1 FIX: responsive 2-row layout, 100% localized)
    let install_badge = if app.install_kind.is_all_users() {
        l.t("Bộ cài Hệ thống (All Users)", "Native Setup · All Users")
    } else if app.install_kind.is_nsis() {
        l.t("Bộ cài Người dùng (User)", "Native Setup · User")
    } else {
        l.t("Bản Portable .exe", "Portable .exe")
    };
    let last_check_str = if app.last_update_check_ts > 0 {
        crate::i18n::format_unix_local(app.last_update_check_ts)
    } else {
        l.t("Chưa kiểm tra", "Never checked").to_string()
    };

    let mut update_actions = row![button(
        text(if app.auto_check_updates {
            l.t("Tự kiểm tra mỗi 6 giờ: BẬT", "Auto-check every 6h: ON")
        } else {
            l.t("Tự kiểm tra mỗi 6 giờ: TẮT", "Auto-check every 6h: OFF")
        })
        .size(11.5)
        .font(INTER_MEDIUM)
    )
    .padding([6, 12])
    .style(theme::drive_pill_btn(t, app.auto_check_updates))
    .on_press(Message::ToggleAutoCheckUpdates),]
    .spacing(8)
    .align_y(Alignment::Center);

    if let Some(ref skipped) = app.skipped_version {
        update_actions = update_actions.push(
            button(
                text(format!("{} v{skipped} ×", l.t("Đã bỏ qua", "Skipped")))
                    .size(11.0)
                    .font(MONO_MEDIUM),
            )
            .padding([6, 10])
            .style(theme::accent_soft_btn(t, t.warn, t.warn_text))
            .on_press(Message::ClearSkippedVersion),
        );
    }

    update_actions = update_actions.push(space::horizontal());

    if let Some(ref avail) = app.update_available {
        update_actions = update_actions.push(
            button(
                row![
                    icons::update_up(14.0, t.text_on_accent),
                    text(format!(
                        "{} v{}",
                        l.t("Cập nhật lên", "Update to"),
                        avail.version
                    ))
                    .size(12.0)
                    .font(INTER_BOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 15])
            .style(theme::cta_btn(t))
            .on_press(Message::OpenUpdateModal),
        );
    }

    update_actions = update_actions.push(
        button(
            row![
                icons::refresh(13.0, t.accent_text),
                text(if app.update_checking {
                    l.t("Đang kiểm tra...", "Checking...")
                } else {
                    l.t("Kiểm tra cập nhật ngay", "Check for Updates")
                })
                .size(12.0)
                .font(INTER_MEDIUM),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([7, 14])
        .style(theme::ghost_pill_btn(t))
        .on_press_maybe(
            (!app.update_checking && !app.update_downloading)
                .then_some(Message::CheckForUpdates(true)),
        ),
    );

    let update_card = container(
        column![
            row![
                icons::update_up(16.0, t.accent_text),
                text(l.t(
                    "Cập nhật Phần mềm (Auto-Update)",
                    "Software Updates (Auto-Update)"
                ))
                .size(13.5)
                .font(INTER_SEMIBOLD)
                .color(t.text_primary),
                container(
                    text(format!("v{} · {install_badge}", env!("CARGO_PKG_VERSION")))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text)
                )
                .padding([2, 8])
                .style(theme::pill_badge_style(t, t.accent_from)),
                container(
                    text("Ed25519 + BLAKE3")
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.ok_text)
                )
                .padding([2, 8])
                .style(theme::pill_badge_style(t, t.ok)),
                space::horizontal(),
                text(format!(
                    "{}: {last_check_str}",
                    l.t("Kiểm tra gần nhất", "Last checked")
                ))
                .size(11.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(l.t(
                "Nguồn phát hành: GitHub Releases (pqminh-4/MinClean · Ổn định)",
                "Release source: GitHub Releases (pqminh-4/MinClean · Stable)"
            ))
            .size(11.5)
            .color(t.text_secondary),
            update_actions,
        ]
        .spacing(9),
    )
    .width(Length::Fill)
    .padding(16)
    .style(theme::card_style(t));

    // Safety Kernel Built-In Rules (100% VI/EN) + Custom Exclusions Bento Card
    let mut safety_col = Column::new().spacing(8).push(
        row![
            icons::shield(16.0, t.ok_text),
            text(l.t(
                "Lõi Bảo vệ Bất khả xâm phạm (Safety Kernel) & Ngoại lệ Tùy chỉnh",
                "Immutable Safety Kernel & Custom Protected Folders"
            ))
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(t.text_primary),
            space::horizontal(),
            button(
                row![
                    icons::folder(13.0, t.ok_text),
                    text(l.t("+ Thêm thư mục bảo vệ", "+ Add Protected Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([5, 11])
            .style(theme::accent_soft_btn(t, t.ok, t.ok_text))
            .on_press(Message::PickExclusionFolder),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    for rule in localized_protected_rules(l) {
        safety_col = safety_col.push(
            text(format!("• {rule}"))
                .size(11.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
        );
    }

    if !app.custom_exclusions.is_empty() {
        let mut excl_col = Column::new().spacing(6);
        for dir in &app.custom_exclusions {
            excl_col = excl_col.push(
                container(
                    row![
                        container(
                            text(l.t("BẢO VỆ", "PROTECTED"))
                                .size(9.5)
                                .font(MONO_MEDIUM)
                                .color(t.ok_text)
                        )
                        .padding([1, 6])
                        .style(theme::pill_badge_style(t, t.ok)),
                        text(dir.clone())
                            .size(11.5)
                            .font(MONO_MEDIUM)
                            .color(t.text_primary)
                            .width(Length::Fill),
                        button(text("×").size(13.0).color(t.text_muted))
                            .padding([2, 7])
                            .style(theme::icon_action_btn(t, true))
                            .on_press(Message::RemoveExclusionFolder(dir.clone())),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .style(theme::bento_inset_tile_style(t)),
            );
        }
        safety_col = safety_col.push(excl_col);
    }

    let safety_card = container(safety_col)
        .width(Length::Fill)
        .padding(16)
        .style(theme::bento_safety_card_style(t));

    // Registry Backups Bento Card (with P3 Delete .reg Backup button!)
    let v_gfx = violet_graphic(t);
    let v_txt = violet_text(t);
    let mut backups_col = Column::new().spacing(8).push(
        row![
            text(format!(
                "{} ({})",
                l.t("Bản sao lưu Registry (.reg)", "Registry Backups (.reg)"),
                app.reg_backups.len()
            ))
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(t.text_primary),
            space::horizontal(),
            button(
                row![
                    icons::external(13.0, t.accent_text),
                    text(l.t("Mở thư mục sao lưu", "Open Backup Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([5, 11])
            .style(theme::ghost_pill_btn(t))
            .on_press(Message::OpenBackupFolder),
        ]
        .align_y(Alignment::Center),
    );

    if app.reg_backups.is_empty() {
        backups_col = backups_col.push(
            text(l.t(
                "Chưa có bản sao lưu Registry nào.",
                "No Registry backups created yet.",
            ))
            .size(12.0)
            .color(t.text_muted),
        );
    } else {
        for b in &app.reg_backups {
            backups_col = backups_col.push(
                container(
                    row![
                        text(b.filename.clone())
                            .size(12.0)
                            .font(MONO_MEDIUM)
                            .color(t.text_primary)
                            .width(Length::Fill),
                        text(format_bytes(b.size_bytes))
                            .size(11.5)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                        button(
                            text(l.t("Khôi phục .reg", "Restore .reg"))
                                .size(11.5)
                                .font(INTER_MEDIUM)
                        )
                        .padding([5, 12])
                        .style(theme::accent_soft_btn(t, v_gfx, v_txt))
                        .on_press(Message::RestoreRegBackup(b.path.clone())),
                        button(icons::uninstall(13.0, t.danger_text))
                            .padding(6)
                            .style(theme::icon_action_btn(t, true))
                            .on_press(Message::RequestDeleteRegBackup(
                                b.path.clone(),
                                b.filename.clone(),
                            )),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([7, 10])
                .style(theme::bento_inset_tile_style(t)),
            );
        }
    }

    let backups_card = container(backups_col)
        .width(Length::Fill)
        .padding(16)
        .style(theme::card_style(t));

    // Audit Log Bento Card (with Show More pagination + backup_path quick restore!)
    let shown_audit = app.audit_entries.len().min(app.audit_limit);
    let mut audit_col = Column::new().spacing(8).push(
        row![
            text(format!(
                "{} ({}/{})",
                l.t("Nhật ký Dọn dẹp (Audit Log)", "Cleanup Audit Log"),
                shown_audit,
                app.audit_entries.len()
            ))
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(t.text_primary),
            space::horizontal(),
            if !app.audit_entries.is_empty() {
                Element::from(
                    button(
                        text(l.t("Xóa nhật ký", "Clear Log"))
                            .size(11.5)
                            .font(INTER_MEDIUM),
                    )
                    .padding([5, 11])
                    .style(theme::accent_soft_btn(t, t.danger, t.danger_text))
                    .on_press(Message::RequestClearAuditLog),
                )
            } else {
                space::horizontal().width(Length::Fixed(0.0)).into()
            },
        ]
        .align_y(Alignment::Center),
    );

    if app.audit_entries.is_empty() {
        audit_col = audit_col.push(
            text(l.t(
                "Chưa có thao tác dọn dẹp nào được ghi nhận.",
                "No cleanup actions recorded yet.",
            ))
            .size(12.0)
            .color(t.text_muted),
        );
    } else {
        for entry in app.audit_entries.iter().take(app.audit_limit) {
            let locked_txt = if entry.skipped_locked > 0 {
                format!(" · {} {}", entry.skipped_locked, l.t("khóa", "locked"))
            } else {
                String::new()
            };
            let backup_btn: Element<'_, Message> = if let Some(ref bp) = entry.backup_path {
                button(text(".reg").size(10.0).font(MONO_MEDIUM))
                    .padding([3, 8])
                    .style(theme::accent_soft_btn(t, v_gfx, v_txt))
                    .on_press(Message::RestoreRegBackup(bp.clone()))
                    .into()
            } else {
                space::horizontal().width(Length::Fixed(0.0)).into()
            };
            audit_col = audit_col.push(
                container(
                    row![
                        container(
                            text(entry.module.to_uppercase())
                                .size(9.5)
                                .font(MONO_MEDIUM)
                                .color(t.accent_text)
                        )
                        .padding([2, 7])
                        .style(theme::pill_badge_style(t, t.accent_from)),
                        column![
                            text(entry.summary.clone()).size(12.0).color(t.text_primary),
                            text(format!(
                                "{} · {} · {} {}{locked_txt}",
                                format_rfc3339_local(&entry.timestamp),
                                localized_audit_action(&entry.action, l),
                                entry.items_removed,
                                l.t("mục", "items")
                            ))
                            .size(10.5)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        backup_btn,
                        text(format!("+{}", format_bytes(entry.bytes_reclaimed)))
                            .size(12.5)
                            .font(MONO_MEDIUM)
                            .color(t.ok_text),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([7, 10])
                .style(theme::bento_inset_tile_style(t)),
            );
        }

        if app.audit_entries.len() > shown_audit {
            let rem = app.audit_entries.len() - shown_audit;
            audit_col = audit_col.push(
                container(
                    button(
                        text(format!(
                            "{} (+{} / {} {})",
                            l.t("Xem thêm nhật ký", "Load More Entries"),
                            rem.min(120),
                            rem,
                            l.t("còn lại", "remaining")
                        ))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                    )
                    .padding([6, 16])
                    .style(theme::ghost_pill_btn(t))
                    .on_press(Message::LoadMoreAudit),
                )
                .width(Length::Fill)
                .padding([6, 0])
                .center_x(Length::Fill),
            );
        }
    }

    let audit_card = container(audit_col)
        .width(Length::Fill)
        .padding(16)
        .style(theme::card_style(t));

    scrollable(
        column![
            header_card,
            prefs_row,
            glass_card,
            update_card,
            safety_card,
            backups_card,
            audit_card
        ]
        .spacing(12)
        .padding([0, 4]),
    )
    .height(Length::Fill)
    .style(theme::scrollable_style(t))
    .into()
}
