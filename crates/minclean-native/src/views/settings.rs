use crate::app::{Message, MinCleanApp};
use crate::i18n::{format_bytes, format_rfc3339_local, Lang};
use crate::icons;
use crate::theme::{
    self, AURORA_AMBER, AURORA_CORAL, AURORA_CYAN, AURORA_EMERALD, AURORA_VIOLET, INTER_BOLD,
    INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use iced::widget::{button, column, container, row, scrollable, space, text, Column};
use iced::{Alignment, Color, Element, Length};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let total_reclaimed: u64 = app.audit_entries.iter().map(|e| e.bytes_reclaimed).sum();

    let header = row![
        column![
            text(l.t("Nhật ký An toàn & Cài đặt", "Safety Audit & Settings"))
                .size(18)
                .font(INTER_BOLD)
                .color(TEXT_PRIMARY),
            text(l.t(
                "Theo dõi dung lượng đã thu hồi, cấu hình vùng bảo vệ Safety Kernel, khôi phục .reg và lưu thiết lập tự động",
                "Track reclaimed space, configure Safety Kernel exclusions, restore .reg backups & persist settings"
            ))
            .size(12.5)
            .color(TEXT_SECONDARY),
        ]
        .spacing(4),
        space::horizontal(),
        container(
            text(format!(
                "v{} · {} · {}",
                env!("CARGO_PKG_VERSION"),
                app.elevation.username,
                if app.elevation.is_elevated {
                    "ADMIN"
                } else {
                    "STANDARD"
                }
            ))
            .size(11)
            .font(MONO_MEDIUM)
            .color(if app.elevation.is_elevated {
                AURORA_EMERALD
            } else {
                AURORA_AMBER
            })
        )
        .padding([5, 11])
        .style(theme::pill_badge_style(if app.elevation.is_elevated {
            AURORA_EMERALD
        } else {
            AURORA_AMBER
        })),
    ]
    .align_y(Alignment::Center);

    let prefs_row = row![
        container(
            row![
                column![
                    text(l.t("Ngôn ngữ hiển thị", "Display Language"))
                        .size(13.5)
                        .font(INTER_SEMIBOLD)
                        .color(TEXT_PRIMARY),
                    text(l.t(
                        "Tự động lưu vào %LOCALAPPDATA%\\MinClean\\settings.json",
                        "Auto-saved to %LOCALAPPDATA%\\MinClean\\settings.json"
                    ))
                    .size(11.5)
                    .color(TEXT_SECONDARY),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(text("Tiếng Việt").size(12).font(INTER_MEDIUM))
                    .padding([7, 14])
                    .style(theme::drive_pill_btn(l == Lang::Vi))
                    .on_press(Message::SetLang(Lang::Vi)),
                button(text("English").size(12).font(INTER_MEDIUM))
                    .padding([7, 14])
                    .style(theme::drive_pill_btn(l == Lang::En))
                    .on_press(Message::SetLang(Lang::En)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        )
        .width(Length::FillPortion(1))
        .padding(16)
        .style(theme::aurora_card_style),
        container(
            row![
                column![
                    text(l.t("Tổng dung lượng đã giải phóng", "Total Space Reclaimed"))
                        .size(12)
                        .color(TEXT_SECONDARY),
                    text(format_bytes(total_reclaimed))
                        .size(22)
                        .font(INTER_BOLD)
                        .color(AURORA_EMERALD),
                ]
                .spacing(4)
                .width(Length::Fill),
                container(
                    text("100% Native Rust · 0% WebView")
                        .size(11)
                        .font(MONO_MEDIUM)
                        .color(AURORA_CYAN)
                )
                .padding([4, 10])
                .style(theme::pill_badge_style(AURORA_CYAN)),
            ]
            .align_y(Alignment::Center)
        )
        .width(Length::FillPortion(1))
        .padding(16)
        .style(theme::aurora_card_style),
    ]
    .spacing(12);

    // Auto-Update Card (GitHub Releases + Ed25519 + BLAKE3)
    let install_badge = if app.install_kind.is_all_users() {
        "Native Setup · All Users"
    } else if app.install_kind.is_nsis() {
        "Native Setup · User"
    } else {
        "Portable .exe"
    };
    let last_check_str = if app.last_update_check_ts > 0 {
        crate::i18n::format_unix_local(app.last_update_check_ts)
    } else {
        l.t("Chưa kiểm tra", "Never checked").to_string()
    };

    let mut update_actions = row![
        button(
            text(if app.auto_check_updates {
                l.t("Tự kiểm tra mỗi 6 giờ: BẬT", "Auto-check every 6h: ON")
            } else {
                l.t("Tự kiểm tra mỗi 6 giờ: TẮT", "Auto-check every 6h: OFF")
            })
            .size(11.5)
            .font(INTER_MEDIUM)
        )
        .padding([6, 12])
        .style(theme::drive_pill_btn(app.auto_check_updates))
        .on_press(Message::ToggleAutoCheckUpdates),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if let Some(ref skipped) = app.skipped_version {
        update_actions = update_actions.push(
            button(
                text(format!(
                    "{} v{skipped} ×",
                    l.t("Đã bỏ qua", "Skipped")
                ))
                .size(11)
                .font(MONO_MEDIUM)
            )
            .padding([6, 10])
            .style(theme::accent_soft_btn(AURORA_AMBER))
            .on_press(Message::ClearSkippedVersion),
        );
    }

    if let Some(ref avail) = app.update_available {
        update_actions = update_actions.push(
            button(
                row![
                    icons::update_up(14.0, Color::from_rgb(0.02, 0.05, 0.08)),
                    text(format!(
                        "{} v{}",
                        l.t("Cập nhật lên", "Update to"),
                        avail.version
                    ))
                    .size(12)
                    .font(INTER_BOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([7, 15])
            .style(theme::aurora_cta_btn)
            .on_press(Message::OpenUpdateModal),
        );
    }

    update_actions = update_actions.push(
        button(
            row![
                icons::refresh(13.0, AURORA_CYAN),
                text(if app.update_checking {
                    l.t("Đang kiểm tra...", "Checking...")
                } else {
                    l.t("Kiểm tra cập nhật ngay", "Check for Updates")
                })
                .size(12)
                .font(INTER_MEDIUM),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        )
        .padding([7, 14])
        .style(theme::ghost_pill_btn)
        .on_press_maybe((!app.update_checking && !app.update_downloading).then_some(Message::CheckForUpdates(true))),
    );

    let update_card = container(
        column![
            row![
                icons::update_up(16.0, AURORA_CYAN),
                text(l.t("Cập nhật Phần mềm (Auto-Update)", "Software Updates (Auto-Update)"))
                    .size(13.5)
                    .font(INTER_SEMIBOLD)
                    .color(TEXT_PRIMARY),
                container(
                    text(format!("v{} · {install_badge}", env!("CARGO_PKG_VERSION")))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(AURORA_CYAN)
                )
                .padding([2, 8])
                .style(theme::pill_badge_style(AURORA_CYAN)),
                container(
                    text("Ed25519 + BLAKE3")
                        .size(10)
                        .font(MONO_MEDIUM)
                        .color(AURORA_EMERALD)
                )
                .padding([2, 8])
                .style(theme::pill_badge_style(AURORA_EMERALD)),
                space::horizontal(),
                text(format!(
                    "{}: {last_check_str}",
                    l.t("Kiểm tra gần nhất", "Last checked")
                ))
                .size(11)
                .font(MONO_MEDIUM)
                .color(TEXT_MUTED),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                text(l.t(
                    "Nguồn phát hành: GitHub Releases (pqminh-4/MinClean · Stable)",
                    "Release source: GitHub Releases (pqminh-4/MinClean · Stable)"
                ))
                .size(11.5)
                .color(TEXT_SECONDARY),
                space::horizontal(),
                update_actions,
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(16)
    .style(theme::aurora_card_style);

    // Safety Kernel Built-In Rules + Custom Exclusions Card
    let mut safety_col = Column::new().spacing(8).push(
        row![
            icons::shield(16.0, AURORA_EMERALD),
            text(l.t(
                "Lõi Bảo vệ Bất khả xâm phạm (Safety Kernel) & Ngoại lệ Tùy chỉnh",
                "Immutable Safety Kernel & Custom Protected Folders"
            ))
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(TEXT_PRIMARY),
            space::horizontal(),
            button(
                row![
                    icons::folder(13.0, AURORA_EMERALD),
                    text(l.t("+ Thêm thư mục bảo vệ", "+ Add Protected Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([5, 11])
            .style(theme::accent_soft_btn(AURORA_EMERALD))
            .on_press(Message::PickExclusionFolder),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    for rule in minclean_core::cleaner::protected_rules_summary() {
        safety_col = safety_col.push(
            text(format!("• {rule}"))
                .size(11)
                .font(MONO_MEDIUM)
                .color(TEXT_MUTED),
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
                            .color(AURORA_EMERALD)
                    )
                    .padding([1, 6])
                    .style(theme::pill_badge_style(AURORA_EMERALD)),
                    text(dir.clone())
                        .size(11.5)
                        .font(MONO_MEDIUM)
                        .color(TEXT_PRIMARY)
                        .width(Length::Fill),
                    button(text("×").size(13).color(TEXT_MUTED))
                        .padding([2, 7])
                        .style(theme::win_control_btn(true))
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
        .style(theme::aurora_card_style);

    // Registry Backups Card
    let mut backups_col = Column::new().spacing(8).push(
        row![
            text(l.t("Bản sao lưu Registry (.reg)", "Registry Backups (.reg)"))
                .size(13.5)
                .font(INTER_SEMIBOLD)
                .color(TEXT_PRIMARY),
            space::horizontal(),
            button(
                row![
                    icons::external(13.0, AURORA_CYAN),
                    text(l.t("Mở thư mục sao lưu", "Open Backup Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([5, 11])
            .style(theme::ghost_pill_btn)
            .on_press(Message::OpenBackupFolder),
        ]
        .align_y(Alignment::Center),
    );

    if app.reg_backups.is_empty() {
        backups_col = backups_col.push(
            text(l.t(
                "Chưa có bản sao lưu Registry nào.",
                "No Registry backups created yet."
            ))
            .size(12)
            .color(TEXT_MUTED),
        );
    } else {
        for b in &app.reg_backups {
            backups_col = backups_col.push(
                row![
                    text(b.filename.clone())
                        .size(12)
                        .font(MONO_MEDIUM)
                        .color(TEXT_PRIMARY)
                        .width(Length::Fill),
                    text(format_bytes(b.size_bytes))
                        .size(11.5)
                        .font(MONO_MEDIUM)
                        .color(TEXT_MUTED),
                    button(
                        text(l.t("Khôi phục .reg", "Restore .reg"))
                            .size(11.5)
                            .font(INTER_MEDIUM)
                    )
                    .padding([5, 12])
                    .style(theme::accent_soft_btn(AURORA_VIOLET))
                    .on_press(Message::RestoreRegBackup(b.path.clone())),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        }
    }

    let backups_card = container(backups_col)
        .width(Length::Fill)
        .padding(16)
        .style(theme::aurora_card_style);

    // Audit Log Card
    let mut audit_col = Column::new().spacing(8).push(
        row![
            text(format!(
                "{} ({})",
                l.t("Nhật ký Dọn dẹp (Audit Log)", "Cleanup Audit Log"),
                app.audit_entries.len()
            ))
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(TEXT_PRIMARY),
            space::horizontal(),
            if !app.audit_entries.is_empty() {
                Element::from(
                    button(
                        text(l.t("Xóa nhật ký", "Clear Log"))
                            .size(11.5)
                            .font(INTER_MEDIUM),
                    )
                    .padding([5, 11])
                    .style(theme::accent_soft_btn(AURORA_CORAL))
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
                "No cleanup actions recorded yet."
            ))
            .size(12)
            .color(TEXT_MUTED),
        );
    } else {
        for entry in app.audit_entries.iter().take(80) {
            let locked_txt = if entry.skipped_locked > 0 {
                format!(" · {} {}", entry.skipped_locked, l.t("khóa", "locked"))
            } else {
                String::new()
            };
            audit_col = audit_col.push(
                row![
                    container(
                        text(entry.module.to_uppercase())
                            .size(9.5)
                            .font(MONO_MEDIUM)
                            .color(AURORA_CYAN)
                    )
                    .padding([2, 7])
                    .style(theme::pill_badge_style(AURORA_CYAN)),
                    column![
                        text(entry.summary.clone()).size(12.5).color(TEXT_PRIMARY),
                        text(format!(
                            "{} · {} · {} {}{locked_txt}",
                            format_rfc3339_local(&entry.timestamp),
                            entry.action,
                            entry.items_removed,
                            l.t("mục", "items")
                        ))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    text(format!("+{}", format_bytes(entry.bytes_reclaimed)))
                        .size(12.5)
                        .font(MONO_MEDIUM)
                        .color(AURORA_EMERALD),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        }
    }

    let audit_card = container(audit_col)
        .width(Length::Fill)
        .padding(16)
        .style(theme::aurora_card_style);

    scrollable(
        column![header, prefs_row, update_card, safety_card, backups_card, audit_card]
            .spacing(14)
            .padding([0, 4]),
    )
    .height(Length::Fill)
    .style(theme::aurora_scrollable_style)
    .into()
}
