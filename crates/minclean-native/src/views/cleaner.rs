use crate::app::{Message, MinCleanApp};
use crate::i18n::{format_bytes, format_count};
use crate::icons;
use crate::theme::{self, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use iced::border;
use iced::widget::{button, column, container, row, scrollable, space, text, Column};
use iced::{Alignment, Background, Border, Element, Length};
use minclean_core::cleaner::{CleanerCategory, SafetyLevel};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let p = app.palette();

    let total_reclaim: u64 = app.cleaner_targets.iter().map(|t| t.size_bytes).sum();
    let selected_bytes: u64 = app
        .cleaner_targets
        .iter()
        .filter(|t| app.cleaner_selected.contains(&t.id) && t.size_bytes > 0 && !t.access_denied)
        .map(|t| t.size_bytes)
        .sum();
    let selected_count = app
        .cleaner_targets
        .iter()
        .filter(|t| app.cleaner_selected.contains(&t.id) && t.size_bytes > 0 && !t.access_denied)
        .count();

    let header = row![
        column![
            text(l.t("Dọn rác Hệ thống, GPU & Ứng dụng", "System, GPU & App Cleaner"))
                .size(18)
                .font(INTER_BOLD)
                .color(p.text_primary),
            text(l.t(
                "Quét an toàn cache Windows, Thùng rác, Shader GPU (NVIDIA/AMD/Intel/DirectX) & mọi Profile trình duyệt",
                "Safely reclaim Windows caches, Recycle Bin, GPU Shaders & all browser profiles"
            ))
            .size(12.5)
            .color(p.text_secondary),
        ]
        .spacing(4)
        .width(Length::Fill),
        space::horizontal(),
        if !app.cleaner_targets.is_empty() {
            Element::from(
                button(
                    text(l.t("Chọn tất cả", "Select All"))
                        .size(12)
                        .font(INTER_MEDIUM),
                )
                .padding([8, 14])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::ToggleSelectAllCleaner),
            )
        } else {
            space::horizontal().width(Length::Fixed(0.0)).into()
        },
        button(
            row![
                icons::refresh(14.0, p.sage_jade),
                text(if app.cleaner_scanning {
                    l.t("Đang quét...", "Scanning...")
                } else {
                    l.t("Quét rác ngay", "Scan Now")
                })
                .size(12.5)
                .font(INTER_MEDIUM),
            ]
            .spacing(7)
            .align_y(Alignment::Center)
        )
        .padding([9, 16])
        .style(theme::ghost_pill_btn(p))
        .on_press_maybe((!app.cleaner_scanning).then_some(Message::ScanSystemJunk)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let summary_row = row![
        container(
            column![
                text(l.t("Có thể giải phóng", "Reclaimable Space"))
                    .size(11.5)
                    .color(p.text_secondary),
                text(format_bytes(total_reclaim))
                    .size(22)
                    .font(INTER_BOLD)
                    .color(p.mint_slate),
            ]
            .spacing(4)
        )
        .width(Length::FillPortion(1))
        .padding(16)
        .style(theme::card_style(p)),
        container(
            column![
                text(l.t("Đã chọn dọn", "Selected to Clean"))
                    .size(11.5)
                    .color(p.text_secondary),
                text(format_bytes(selected_bytes))
                    .size(22)
                    .font(INTER_BOLD)
                    .color(p.sage_jade),
            ]
            .spacing(4)
        )
        .width(Length::FillPortion(1))
        .padding(16)
        .style(theme::card_style(p)),
        container(
            column![
                row![
                    icons::shield(
                        14.0,
                        if app.cleaner_permanent {
                            p.muted_coral
                        } else {
                            p.mint_slate
                        }
                    ),
                    text(if app.cleaner_permanent {
                        l.t("Xóa vĩnh viễn", "Permanent Delete")
                    } else {
                        l.t("Mặc định vào Recycle Bin", "Safe Recycle Bin")
                    })
                    .size(12)
                    .font(INTER_SEMIBOLD)
                    .color(if app.cleaner_permanent {
                        p.muted_coral
                    } else {
                        p.mint_slate
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                button(
                    text(if app.cleaner_permanent {
                        l.t("Đổi sang Recycle Bin", "Switch to Recycle Bin")
                    } else {
                        l.t("Bật Xóa vĩnh viễn", "Switch to Permanent")
                    })
                    .size(11.5)
                    .font(INTER_MEDIUM)
                )
                .padding([5, 11])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::ToggleCleanerPermanent),
            ]
            .spacing(8)
        )
        .width(Length::FillPortion(1))
        .padding(16)
        .style(theme::card_style(p)),
    ]
    .spacing(12);

    let gpu_notice = container(
        row![
            icons::sparkles(14.0, p.sage_jade),
            text(l.t(
                "Dọn GPU Shader Cache hoàn toàn an toàn; game có thể biên dịch lại shader nhẹ ở lần mở đầu tiên.",
                "Clearing GPU shader caches is safe; games may briefly recompile shaders on next launch."
            ))
            .size(12)
            .color(p.text_secondary),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10, 14])
    .style(theme::card_accent(p, p.sage_jade));

    let body: Element<'_, Message> = if app.cleaner_targets.is_empty() {
        container(
            column![
                icons::sparkles(42.0, p.mint_slate),
                text(if app.cleaner_scanning {
                    l.t(
                        "Đang quét cache Windows, GPU Shader & các trình duyệt...",
                        "Scanning Windows, GPU Shader & browser caches...",
                    )
                } else {
                    l.t(
                        "Nhấn \"Quét rác ngay\" để kiểm tra cache Windows & GPU Shader",
                        "Click \"Scan Now\" to inspect Windows & GPU Shader caches",
                    )
                })
                .size(13.5)
                .color(p.text_secondary),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    } else {
        let mut sections = Column::new().spacing(18);
        for (cat, label_vi, label_en, accent) in [
            (
                CleanerCategory::Windows,
                "HỆ THỐNG WINDOWS",
                "WINDOWS SYSTEM",
                p.sage_jade,
            ),
            (
                CleanerCategory::GpuShader,
                "GPU SHADER CACHES",
                "GPU SHADER CACHES",
                p.mint_slate,
            ),
            (
                CleanerCategory::AppBrowser,
                "TRÌNH DUYỆT & ỨNG DỤNG DEV",
                "BROWSERS & DEV APPS",
                p.soft_violet,
            ),
        ] {
            let group: Vec<_> = app
                .cleaner_targets
                .iter()
                .filter(|x| x.category == cat)
                .collect();
            if group.is_empty() {
                continue;
            }
            let mut sec_col = Column::new().spacing(8).push(
                text(l.t(label_vi, label_en))
                    .size(11)
                    .font(INTER_BOLD)
                    .color(accent),
            );
            for item in group {
                let checked = app.cleaner_selected.contains(&item.id)
                    && item.size_bytes > 0
                    && !item.access_denied;
                let check_box = container(if checked {
                    Element::from(icons::check(12.0, p.text_on_cta))
                } else {
                    space::horizontal().into()
                })
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0))
                .center_x(Length::Fixed(18.0))
                .center_y(Length::Fixed(18.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(if checked {
                        p.sage_jade
                    } else {
                        p.bg_pill_idle
                    })),
                    border: Border {
                        color: if checked { p.sage_jade } else { p.border_soft },
                        width: 1.0,
                        radius: border::Radius::from(5.0),
                    },
                    ..Default::default()
                });

                let name = match l {
                    crate::i18n::Lang::Vi => &item.name_vi,
                    crate::i18n::Lang::En => &item.name_en,
                };
                let desc = match l {
                    crate::i18n::Lang::Vi => &item.description_vi,
                    crate::i18n::Lang::En => &item.description_en,
                };

                let is_empty_item = item.size_bytes == 0 && !item.access_denied;
                let mut badges = row![text(name.clone()).size(13.5).font(INTER_SEMIBOLD).color(
                    if is_empty_item {
                        p.text_muted
                    } else {
                        p.text_primary
                    }
                )]
                .spacing(8)
                .align_y(Alignment::Center);

                if is_empty_item {
                    badges = badges.push(
                        container(
                            text(l.t("TRỐNG", "EMPTY"))
                                .size(9.5)
                                .font(MONO_MEDIUM)
                                .color(p.text_muted),
                        )
                        .padding([1, 6])
                        .style(theme::pill_badge_style(p, p.text_muted)),
                    );
                }

                if item.requires_admin {
                    badges = badges.push(
                        container(
                            text("ADMIN")
                                .size(9.5)
                                .font(MONO_MEDIUM)
                                .color(p.warm_amber),
                        )
                        .padding([1, 6])
                        .style(theme::pill_badge_style(p, p.warm_amber)),
                    );
                }
                if item.safety == SafetyLevel::Caution {
                    badges = badges.push(
                        container(
                            text(l.t("CẨN TRỌNG", "CAUTION"))
                                .size(9.5)
                                .font(MONO_MEDIUM)
                                .color(p.muted_coral),
                        )
                        .padding([1, 6])
                        .style(theme::pill_badge_style(p, p.muted_coral)),
                    );
                }

                let size_col: Element<'_, Message> = if item.access_denied {
                    column![
                        text(if item.size_bytes > 0 {
                            format!(
                                "{} · {}",
                                format_bytes(item.size_bytes),
                                l.t("Cần Admin", "Needs Admin")
                            )
                        } else {
                            l.t("Cần Admin", "Needs Admin").to_string()
                        })
                        .size(12.5)
                        .font(INTER_SEMIBOLD)
                        .color(p.warm_amber),
                        text(l.t("Bấm Nâng quyền để dọn", "Elevate to clean"))
                            .size(10)
                            .color(p.text_muted),
                    ]
                    .align_x(Alignment::End)
                    .spacing(2)
                    .into()
                } else {
                    column![
                        text(format_bytes(item.size_bytes))
                            .size(14)
                            .font(MONO_MEDIUM)
                            .color(if item.size_bytes > 0 {
                                p.text_primary
                            } else {
                                p.text_muted
                            }),
                        text(format!(
                            "{} {}",
                            format_count(item.file_count),
                            l.t("tệp", "files")
                        ))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(p.text_muted),
                    ]
                    .align_x(Alignment::End)
                    .spacing(2)
                    .into()
                };

                let select_btn = button(
                    row![
                        check_box,
                        column![
                            badges,
                            text(desc.clone()).size(11.5).color(if is_empty_item {
                                p.text_muted
                            } else {
                                p.text_secondary
                            }),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        size_col,
                    ]
                    .spacing(14)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([12, 14])
                .style(move |_, _| button::Style {
                    background: None,
                    text_color: p.text_primary,
                    ..Default::default()
                })
                .on_press_maybe(
                    (item.size_bytes > 0 && !item.access_denied)
                        .then(|| Message::ToggleCleanerTarget(item.id.clone())),
                );

                let trailing_action: Element<'_, Message> = if item.access_denied {
                    button(
                        text(l.t("Nâng quyền", "Elevate"))
                            .size(11)
                            .font(INTER_MEDIUM),
                    )
                    .padding([6, 10])
                    .style(theme::accent_soft_btn(p, p.warm_amber))
                    .on_press(Message::TriggerElevate)
                    .into()
                } else if let Some(first_path) = item.paths.first() {
                    button(icons::external(14.0, p.text_secondary))
                        .padding(7)
                        .style(theme::win_control_btn(p, false))
                        .on_press(Message::OpenInExplorer(first_path.clone()))
                        .into()
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                };

                let card = container(
                    row![select_btn, trailing_action]
                        .spacing(6)
                        .padding(iced::Padding {
                            top: 0.0,
                            right: 10.0,
                            bottom: 0.0,
                            left: 0.0,
                        })
                        .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(if checked {
                        theme::with_alpha(p.sage_jade, if p.is_dark { 0.09 } else { 0.08 })
                    } else {
                        p.bg_card
                    })),
                    border: Border {
                        color: if checked {
                            theme::with_alpha(p.sage_jade, 0.44)
                        } else {
                            p.border_subtle
                        },
                        width: 1.0,
                        radius: border::Radius::from(13.0),
                    },
                    ..Default::default()
                });

                sec_col = sec_col.push(card);
            }
            sections = sections.push(sec_col);
        }

        scrollable(sections.padding([0, 4]))
            .height(Length::Fill)
            .style(theme::scrollable_style(p))
            .into()
    };

    let mut page = column![header, summary_row, gpu_notice, body]
        .spacing(14)
        .height(Length::Fill);

    if selected_count > 0 {
        let dock = container(
            row![
                text(format!(
                    "{} {} · {}",
                    selected_count,
                    l.t("nhóm đã chọn", "groups selected"),
                    format_bytes(selected_bytes)
                ))
                .size(12.5)
                .font(MONO_MEDIUM)
                .color(p.text_secondary),
                button(
                    text(l.t("Xem trước (Dry-Run)", "Dry-Run Preview"))
                        .size(12)
                        .font(INTER_MEDIUM)
                )
                .padding([8, 14])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::PreviewCleanSystem),
                button(
                    row![
                        icons::sparkles(15.0, p.text_on_cta),
                        text(format!(
                            "{} ({})",
                            l.t("Dọn mục đã chọn", "Clean Selected"),
                            format_bytes(selected_bytes)
                        ))
                        .size(12.5)
                        .font(INTER_BOLD),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center)
                )
                .padding([9, 20])
                .style(theme::primary_cta_btn(p))
                .on_press(Message::RequestCleanSystem),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .style(theme::floating_dock_style(p));

        page = page.push(container(dock).width(Length::Fill).center_x(Length::Fill));
    }

    page.into()
}
