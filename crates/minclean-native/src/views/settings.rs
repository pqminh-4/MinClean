use crate::app::{Message, MinCleanApp};
use crate::i18n::{
    format_bytes, format_count, format_rfc3339_local, localize_audit_action, localize_audit_module,
    localized_safety_rules, Lang,
};
use crate::icons;
use crate::theme::{self, ThemeMode, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use iced::widget::{button, column, container, row, scrollable, space, text, Column};
use iced::{Alignment, Element, Length};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let p = app.palette();
    let total_reclaimed = app.lifetime_reclaimed_bytes;

    let header = row![
        column![
            text(l.t("Nhật ký An toàn & Cài đặt", "Safety Audit & Settings"))
                .size(18)
                .font(INTER_BOLD)
                .color(p.text_primary),
            text(l.t(
                "Theo dõi dung lượng đã thu hồi, chuyển giao diện Sáng/Tối, vùng bảo vệ Safety Kernel & quản lý bản sao lưu .reg",
                "Track reclaimed space, switch Dark/Light theme, configure Safety Kernel exclusions & manage .reg backups"
            ))
            .size(12.5)
            .color(p.text_secondary),
        ]
        .spacing(4)
        .width(Length::Fill),
        space::horizontal(),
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
            .size(11)
            .font(MONO_MEDIUM)
            .color(if app.elevation.is_elevated {
                p.mint_slate
            } else {
                p.warm_amber
            })
        )
        .padding([5, 11])
        .style(theme::pill_badge_style(
            p,
            if app.elevation.is_elevated {
                p.mint_slate
            } else {
                p.warm_amber
            }
        )),
    ]
    .align_y(Alignment::Center);

    let prefs_row = row![
        container(
            column![
                row![
                    column![
                        text(l.t("Ngôn ngữ hiển thị", "Display Language"))
                            .size(13.5)
                            .font(INTER_SEMIBOLD)
                            .color(p.text_primary),
                        text(l.t(
                            "Tự động lưu vào %LOCALAPPDATA%\\MinClean\\settings.json",
                            "Auto-saved to %LOCALAPPDATA%\\MinClean\\settings.json"
                        ))
                        .size(11.0)
                        .color(p.text_secondary),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text("Tiếng Việt").size(11.5).font(INTER_MEDIUM))
                        .padding([6, 12])
                        .style(theme::drive_pill_btn(p, l == Lang::Vi))
                        .on_press(Message::SetLang(Lang::Vi)),
                    button(text("English").size(11.5).font(INTER_MEDIUM))
                        .padding([6, 12])
                        .style(theme::drive_pill_btn(p, l == Lang::En))
                        .on_press(Message::SetLang(Lang::En)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    column![
                        text(l.t("Chế độ giao diện", "Appearance Theme"))
                            .size(13.5)
                            .font(INTER_SEMIBOLD)
                            .color(p.text_primary),
                        text(l.t(
                            "Slate Charcoal Tối hoặc Warm Porcelain Sáng",
                            "Slate Charcoal Dark or Warm Porcelain Light"
                        ))
                        .size(11.0)
                        .color(p.text_secondary),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(
                        text(l.t("Hệ thống", "System"))
                            .size(11.5)
                            .font(INTER_MEDIUM)
                    )
                    .padding([6, 10])
                    .style(theme::drive_pill_btn(
                        p,
                        app.theme_mode == ThemeMode::System
                    ))
                    .on_press(Message::SetThemeMode(ThemeMode::System)),
                    button(
                        row![
                            icons::moon(12.5, p.mint_slate),
                            text(l.t("Tối", "Dark")).size(11.5).font(INTER_MEDIUM),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center)
                    )
                    .padding([6, 11])
                    .style(theme::drive_pill_btn(p, app.theme_mode == ThemeMode::Dark))
                    .on_press(Message::SetThemeMode(ThemeMode::Dark)),
                    button(
                        row![
                            icons::sun(12.5, p.warm_amber),
                            text(l.t("Sáng", "Light")).size(11.5).font(INTER_MEDIUM),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center)
                    )
                    .padding([6, 11])
                    .style(theme::drive_pill_btn(p, app.theme_mode == ThemeMode::Light))
                    .on_press(Message::SetThemeMode(ThemeMode::Light)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(12)
        )
        .width(Length::FillPortion(1))
        .padding(16)
        .style(theme::card_style(p)),
        container(
            column![
                row![
                    column![
                        text(l.t("Tổng dung lượng đã giải phóng", "Total Space Reclaimed"))
                            .size(12)
                            .color(p.text_secondary),
                        text(format_bytes(total_reclaimed))
                            .size(22)
                            .font(INTER_BOLD)
                            .color(p.mint_slate),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    container(
                        text(l.t(
                            "Thuần Rust Native · Không WebView",
                            "100% Native Rust · 0% WebView"
                        ))
                        .size(11)
                        .font(MONO_MEDIUM)
                        .color(p.sage_jade)
                    )
                    .padding([4, 10])
                    .style(theme::pill_badge_style(p, p.sage_jade)),
                ]
                .align_y(Alignment::Center),
                row![
                    text(l.t("Phím tắt nhanh:", "Shortcuts:"))
                        .size(11.0)
                        .color(p.text_muted),
                    text("Ctrl+K · Ctrl+F · Ctrl+1..6 · F5 · Esc")
                        .size(11.0)
                        .font(MONO_MEDIUM)
                        .color(p.text_secondary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(12)
        )
        .width(Length::FillPortion(1))
        .padding(16)
        .style(theme::card_style(p)),
    ]
    .spacing(12);

    // Auto-Update Card (GitHub Releases + Ed25519 + BLAKE3)
    let install_badge = if app.install_kind.is_all_users() {
        l.t("Bộ cài Native · Mọi người dùng", "Native Setup · All Users")
    } else if app.install_kind.is_nsis() {
        l.t("Bộ cài Native · Người dùng hiện tại", "Native Setup · User")
    } else {
        l.t("Bản Portable (.exe)", "Portable .exe")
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
    .style(theme::drive_pill_btn(p, app.auto_check_updates))
    .on_press(Message::ToggleAutoCheckUpdates),]
    .spacing(8)
    .align_y(Alignment::Center);

    if let Some(ref skipped) = app.skipped_version {
        update_actions = update_actions.push(
            button(
                text(format!("{} v{skipped} ×", l.t("Đã bỏ qua", "Skipped")))
                    .size(11)
                    .font(MONO_MEDIUM),
            )
            .padding([6, 10])
            .style(theme::accent_soft_btn(p, p.warm_amber))
            .on_press(Message::ClearSkippedVersion),
        );
    }

    if let Some(ref avail) = app.update_available {
        update_actions = update_actions.push(
            button(
                row![
                    icons::update_up(14.0, p.text_on_cta),
                    text(format!(
                        "{} v{}",
                        l.t("Cập nhật lên", "Update to"),
                        avail.version
                    ))
                    .size(12)
                    .font(INTER_BOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 15])
            .style(theme::primary_cta_btn(p))
            .on_press(Message::OpenUpdateModal),
        );
    }

    update_actions = update_actions.push(
        button(
            row![
                icons::refresh(13.0, p.sage_jade),
                text(if app.update_checking {
                    l.t("Đang kiểm tra...", "Checking...")
                } else {
                    l.t("Kiểm tra cập nhật ngay", "Check for Updates")
                })
                .size(12)
                .font(INTER_MEDIUM),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([7, 14])
        .style(theme::ghost_pill_btn(p))
        .on_press_maybe(
            (!app.update_checking && !app.update_downloading)
                .then_some(Message::CheckForUpdates(true)),
        ),
    );

    let update_card = container(
        column![
            row![
                icons::update_up(16.0, p.sage_jade),
                text(l.t(
                    "Cập nhật Phần mềm (Auto-Update)",
                    "Software Updates (Auto-Update)"
                ))
                .size(13.5)
                .font(INTER_SEMIBOLD)
                .color(p.text_primary),
                container(
                    text(format!("v{} · {install_badge}", env!("CARGO_PKG_VERSION")))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(p.sage_jade)
                )
                .padding([2, 8])
                .style(theme::pill_badge_style(p, p.sage_jade)),
                container(
                    text("Ed25519 + BLAKE3")
                        .size(10)
                        .font(MONO_MEDIUM)
                        .color(p.mint_slate)
                )
                .padding([2, 8])
                .style(theme::pill_badge_style(p, p.mint_slate)),
                space::horizontal(),
                text(format!(
                    "{}: {last_check_str}",
                    l.t("Kiểm tra gần nhất", "Last checked")
                ))
                .size(11)
                .font(MONO_MEDIUM)
                .color(p.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                text(l.t(
                    "Nguồn phát hành: GitHub Releases (pqminh-4/MinClean · Stable)",
                    "Release source: GitHub Releases (pqminh-4/MinClean · Stable)"
                ))
                .size(11.5)
                .color(p.text_secondary),
                space::horizontal(),
                update_actions,
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(16)
    .style(theme::card_style(p));

    // Safety Kernel Built-In Rules + Custom Exclusions Card
    let mut safety_col = Column::new().spacing(8).push(
        row![
            icons::shield(16.0, p.mint_slate),
            text(l.t(
                "Lõi Bảo vệ Bất khả xâm phạm (Safety Kernel) & Ngoại lệ Tùy chỉnh",
                "Immutable Safety Kernel & Custom Protected Folders"
            ))
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(p.text_primary),
            space::horizontal(),
            button(
                row![
                    icons::folder(13.0, p.mint_slate),
                    text(l.t("+ Thêm thư mục bảo vệ", "+ Add Protected Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([5, 11])
            .style(theme::accent_soft_btn(p, p.mint_slate))
            .on_press(Message::PickExclusionFolder),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    for rule in localized_safety_rules(l) {
        safety_col = safety_col.push(
            text(format!("• {rule}"))
                .size(11)
                .font(MONO_MEDIUM)
                .color(p.text_muted),
        );
    }

    if !app.custom_exclusions.is_empty() {
        let mut excl_col = Column::new().spacing(6);
        for dir in &app.custom_exclusions {
            excl_col = excl_col.push(
                row![
                    container(
                        text(l.t("BẢO VỆ", "PROTECTED"))
                            .size(9.5)
                            .font(MONO_MEDIUM)
                            .color(p.mint_slate)
                    )
                    .padding([1, 6])
                    .style(theme::pill_badge_style(p, p.mint_slate)),
                    text(dir.clone())
                        .size(11.5)
                        .font(MONO_MEDIUM)
                        .color(p.text_primary)
                        .width(Length::Fill),
                    button(text("×").size(13).color(p.text_muted))
                        .padding([2, 7])
                        .style(theme::win_control_btn(p, true))
                        .on_press(Message::RemoveExclusionFolder(dir.clone())),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        safety_col = safety_col.push(excl_col);
    }

    let safety_card = container(safety_col)
        .width(Length::Fill)
        .padding(16)
        .style(theme::card_style(p));

    // Registry Backups Card (with Restore & Delete .reg Backup!)
    let mut backups_col = Column::new().spacing(8).push(
        row![
            text(l.t("Bản sao lưu Registry (.reg)", "Registry Backups (.reg)"))
                .size(13.5)
                .font(INTER_SEMIBOLD)
                .color(p.text_primary),
            space::horizontal(),
            button(
                row![
                    icons::external(13.0, p.sage_jade),
                    text(l.t("Mở thư mục sao lưu", "Open Backup Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([5, 11])
            .style(theme::ghost_pill_btn(p))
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
            .size(12)
            .color(p.text_muted),
        );
    } else {
        for b in &app.reg_backups {
            backups_col = backups_col.push(
                row![
                    text(b.filename.clone())
                        .size(12)
                        .font(MONO_MEDIUM)
                        .color(p.text_primary)
                        .width(Length::Fill),
                    text(format_bytes(b.size_bytes))
                        .size(11.5)
                        .font(MONO_MEDIUM)
                        .color(p.text_muted),
                    button(
                        text(l.t("Khôi phục .reg", "Restore .reg"))
                            .size(11.5)
                            .font(INTER_MEDIUM)
                    )
                    .padding([5, 12])
                    .style(theme::accent_soft_btn(p, p.soft_violet))
                    .on_press(Message::RestoreRegBackup(b.path.clone())),
                    button(text(l.t("Xóa", "Delete")).size(11.5).font(INTER_MEDIUM))
                        .padding([5, 10])
                        .style(theme::accent_soft_btn(p, p.muted_coral))
                        .on_press(Message::RequestDeleteRegBackup(b.path.clone())),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
    }

    let backups_card = container(backups_col)
        .width(Length::Fill)
        .padding(16)
        .style(theme::card_style(p));

    // Audit Log Card (with Pagination!)
    let total_audit = app.audit_entries.len();
    let shown_audit = total_audit.min(app.audit_limit);
    let mut audit_col = Column::new().spacing(8).push(
        row![
            text(format!(
                "{} ({shown_audit}/{total_audit})",
                l.t("Nhật ký Dọn dẹp (Audit Log)", "Cleanup Audit Log")
            ))
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(p.text_primary),
            space::horizontal(),
            if !app.audit_entries.is_empty() {
                Element::from(
                    button(
                        text(l.t("Xóa nhật ký", "Clear Log"))
                            .size(11.5)
                            .font(INTER_MEDIUM),
                    )
                    .padding([5, 11])
                    .style(theme::accent_soft_btn(p, p.muted_coral))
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
            .size(12)
            .color(p.text_muted),
        );
    } else {
        for entry in app.audit_entries.iter().take(app.audit_limit) {
            let locked_txt = if entry.skipped_locked > 0 {
                format!(" · {} {}", entry.skipped_locked, l.t("khóa", "locked"))
            } else {
                String::new()
            };
            audit_col = audit_col.push(
                row![
                    container(
                        text(localize_audit_module(l, &entry.module))
                            .size(9.5)
                            .font(MONO_MEDIUM)
                            .color(p.sage_jade)
                    )
                    .padding([2, 7])
                    .style(theme::pill_badge_style(p, p.sage_jade)),
                    column![
                        text(entry.summary.clone()).size(12.5).color(p.text_primary),
                        text(format!(
                            "{} · {} · {} {}{locked_txt}",
                            format_rfc3339_local(&entry.timestamp),
                            localize_audit_action(l, &entry.action),
                            entry.items_removed,
                            l.t("mục", "items")
                        ))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(p.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    text(format!("+{}", format_bytes(entry.bytes_reclaimed)))
                        .size(12.5)
                        .font(MONO_MEDIUM)
                        .color(p.mint_slate),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        }

        if total_audit > shown_audit {
            let remaining = total_audit - shown_audit;
            audit_col = audit_col.push(
                container(
                    button(
                        text(format!(
                            "{} (+{} / {} {})",
                            l.t("Tải thêm nhật ký", "Load More Entries"),
                            remaining.min(50),
                            format_count(remaining as u64),
                            l.t("còn lại", "remaining")
                        ))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                    )
                    .padding([6, 16])
                    .style(theme::ghost_pill_btn(p))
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
        .style(theme::card_style(p));

    scrollable(
        column![
            header,
            prefs_row,
            update_card,
            safety_card,
            backups_card,
            audit_card
        ]
        .spacing(14)
        .padding([0, 4]),
    )
    .height(Length::Fill)
    .style(theme::scrollable_style(p))
    .into()
}
