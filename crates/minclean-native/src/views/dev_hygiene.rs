use crate::app::{DevSubTab, Message, MinCleanApp};
use crate::i18n::{days_since, format_bytes, format_count};
use crate::icons;
use crate::theme::{
    self, AURORA_AMBER, AURORA_CORAL, AURORA_CYAN, AURORA_EMERALD, INTER_BOLD, INTER_MEDIUM,
    INTER_SEMIBOLD, MONO_MEDIUM, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use iced::border;
use iced::widget::{button, column, container, row, scrollable, space, text, Column};
use iced::{Alignment, Background, Border, Color, Element, Length};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;

    let mut action_row = row![].spacing(8).align_y(Alignment::Center);
    if app.arena.is_some() {
        action_row = action_row.push(
            button(
                row![
                    icons::zap(14.0, AURORA_CYAN),
                    text(l.t("Quét tức thì từ MFT", "Instant Scan from MFT"))
                        .size(12)
                        .font(INTER_SEMIBOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(theme::accent_soft_btn(AURORA_CYAN))
            .on_press_maybe((!app.dev_scanning).then_some(Message::ScanDevProjects(true))),
        );
    }
    action_row = action_row.push(
        button(
            row![
                icons::refresh(14.0, AURORA_AMBER),
                text(if app.dev_scanning {
                    l.t("Đang quét...", "Scanning...")
                } else {
                    l.t("Quét dự án Dev", "Scan Dev Projects")
                })
                .size(12)
                .font(INTER_MEDIUM),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .style(theme::ghost_pill_btn)
        .on_press_maybe((!app.dev_scanning).then_some(Message::ScanDevProjects(false))),
    );

    let header = row![
        column![
            text(l.t("Dọn Dự án Lập trình (Dev Hygiene)", "Developer Hygiene"))
                .size(18)
                .font(INTER_BOLD)
                .color(TEXT_PRIMARY),
            text(l.t(
                "Xác thực Manifest cho node_modules, target/, .next, .venv, .mypy_cache, bin/obj, Flutter, CMake & Global Caches",
                "Manifest-verified detection for node_modules, target/, .next, .venv, .mypy_cache, bin/obj, Flutter, CMake & global caches"
            ))
            .size(12.5)
            .color(TEXT_SECONDARY),
        ]
        .spacing(4),
        space::horizontal(),
        action_row,
    ]
    .align_y(Alignment::Center);

    // Horizontally scrollable Roots Pill Strip
    let mut roots_row = row![
        text(l.t("Thư mục mã nguồn:", "Workspaces:"))
            .size(12)
            .color(TEXT_SECONDARY),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    for r in &app.dev_roots {
        roots_row = roots_row.push(
            container(
                row![
                    text(r.clone()).size(11.5).font(MONO_MEDIUM).color(TEXT_PRIMARY),
                    button(text("×").size(12).color(TEXT_MUTED))
                        .padding([0, 4])
                        .style(theme::win_control_btn(true))
                        .on_press(Message::RemoveDevRoot(r.clone())),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(theme::aurora_card_style),
        );
    }

    let roots_bar = container(
        row![
            scrollable(roots_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(3).scroller_width(3),
                ))
                .width(Length::Fill)
                .style(theme::aurora_scrollable_style),
            button(
                row![
                    icons::folder(13.0, AURORA_AMBER),
                    text(l.t("+ Thêm thư mục", "+ Add Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(theme::accent_soft_btn(AURORA_AMBER))
            .on_press(Message::PickDevRoot),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10, 14])
    .style(theme::aurora_card_style);

    let filtered_artifacts: Vec<_> = app
        .dev_artifacts
        .iter()
        .filter(|a| app.dev_stale_days == 0 || days_since(a.last_touched_ts) >= app.dev_stale_days)
        .collect();

    let mut subbar = row![
        button(
            text(format!(
                "{} ({})",
                l.t("Thư mục Build Dự án", "Project Artifacts"),
                filtered_artifacts.len()
            ))
            .size(12)
            .font(INTER_MEDIUM)
        )
        .padding([7, 14])
        .style(theme::drive_pill_btn(app.dev_subtab == DevSubTab::Projects))
        .on_press(Message::SetDevSubTab(DevSubTab::Projects)),
        button(
            text(format!(
                "Global Package Caches ({})",
                app.dev_global_caches.len()
            ))
            .size(12)
            .font(INTER_MEDIUM)
        )
        .padding([7, 14])
        .style(theme::drive_pill_btn(app.dev_subtab == DevSubTab::GlobalCaches))
        .on_press(Message::SetDevSubTab(DevSubTab::GlobalCaches)),
        space::horizontal(),
        button(
            text(if app.dev_permanent {
                l.t("Chế độ: Xóa vĩnh viễn", "Mode: Permanent")
            } else {
                l.t("Chế độ: Recycle Bin", "Mode: Recycle Bin")
            })
            .size(11)
            .font(INTER_MEDIUM)
            .color(if app.dev_permanent {
                AURORA_CORAL
            } else {
                AURORA_EMERALD
            }),
        )
        .padding([5, 10])
        .style(theme::ghost_pill_btn)
        .on_press(Message::ToggleDevPermanent),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if app.dev_subtab == DevSubTab::Projects {
        for (days, vi, en) in [
            (0u64, "Tất cả", "All"),
            (7, "> 7 ngày", "> 7d"),
            (14, "> 14 ngày", "> 14d"),
            (30, "> 30 ngày", "> 30d"),
        ] {
            subbar = subbar.push(
                button(text(l.t(vi, en)).size(11.5).font(INTER_MEDIUM))
                    .padding([5, 10])
                    .style(theme::drive_pill_btn(app.dev_stale_days == days))
                    .on_press(Message::SetDevStaleDays(days)),
            );
        }
    }

    let has_selectable = match app.dev_subtab {
        DevSubTab::Projects => !filtered_artifacts.is_empty(),
        DevSubTab::GlobalCaches => app.dev_global_caches.iter().any(|c| !c.read_only_info),
    };
    if has_selectable {
        subbar = subbar.push(
            button(
                text(l.t("Chọn tất cả", "Select All"))
                    .size(11.5)
                    .font(INTER_MEDIUM),
            )
            .padding([5, 11])
            .style(theme::ghost_pill_btn)
            .on_press(Message::ToggleSelectAllDev),
        );
    }

    let (selected_count, selected_bytes) = match app.dev_subtab {
        DevSubTab::Projects => {
            let mut c = 0usize;
            let mut b = 0u64;
            for a in &filtered_artifacts {
                if app.dev_selected.contains(&a.artifact_path) {
                    c += 1;
                    b = b.saturating_add(a.size_bytes);
                }
            }
            (c, b)
        }
        DevSubTab::GlobalCaches => {
            let mut c = 0usize;
            let mut b = 0u64;
            for g in &app.dev_global_caches {
                if !g.read_only_info && app.dev_selected.contains(&g.path) {
                    c += 1;
                    b = b.saturating_add(g.size_bytes);
                }
            }
            (c, b)
        }
    };

    let list_body: Element<'_, Message> = match app.dev_subtab {
        DevSubTab::Projects => {
            if filtered_artifacts.is_empty() {
                container(
                    column![
                        icons::terminal(42.0, AURORA_AMBER),
                        text(if app.dev_scanning {
                            l.t(
                                "Đang quét các thư mục build dự án...",
                                "Scanning project build artifacts..."
                            )
                        } else {
                            l.t(
                                "Chưa tìm thấy thư mục build thừa. Thêm thư mục mã nguồn hoặc dùng \"Quét tức thì từ MFT\".",
                                "No build artifacts found yet. Add workspace folders or click \"Instant Scan from MFT\"."
                            )
                        })
                        .size(13)
                        .color(TEXT_SECONDARY),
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
                let mut col = Column::new().spacing(8);
                for art in filtered_artifacts {
                    let checked = app.dev_selected.contains(&art.artifact_path);
                    let age = days_since(art.last_touched_ts);
                    let age_txt = if age == 0 {
                        l.t("Hôm nay", "Today").to_string()
                    } else {
                        format!("{age} {}", l.t("ngày trước", "d ago"))
                    };

                    let check_box = container(if checked {
                        Element::from(icons::check(12.0, Color::from_rgb(0.02, 0.05, 0.08)))
                    } else {
                        space::horizontal().into()
                    })
                    .width(Length::Fixed(18.0))
                    .height(Length::Fixed(18.0))
                    .center_x(Length::Fixed(18.0))
                    .center_y(Length::Fixed(18.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if checked {
                            AURORA_AMBER
                        } else {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.05)
                        })),
                        border: Border {
                            color: if checked {
                                AURORA_AMBER
                            } else {
                                theme::BORDER_SOFT
                            },
                            width: 1.0,
                            radius: border::Radius::from(5.0),
                        },
                        ..Default::default()
                    });

                    // Main selectable button + SIBLING OpenInExplorer button (fixes nested button bug!)
                    let select_btn = button(
                        row![
                            check_box,
                            column![
                                row![
                                    text(art.project_name.clone())
                                        .size(13.5)
                                        .font(INTER_SEMIBOLD)
                                        .color(TEXT_PRIMARY),
                                    container(
                                        text(art.artifact_kind.clone())
                                            .size(10.5)
                                            .font(MONO_MEDIUM)
                                            .color(AURORA_AMBER)
                                    )
                                    .padding([1, 7])
                                    .style(theme::pill_badge_style(AURORA_AMBER)),
                                    container(
                                        text(art.ecosystem.clone())
                                            .size(10)
                                            .font(INTER_MEDIUM)
                                            .color(TEXT_SECONDARY)
                                    )
                                    .padding([1, 7])
                                    .style(theme::pill_badge_style(TEXT_MUTED)),
                                    row![
                                        icons::shield(11.0, AURORA_EMERALD),
                                        text(art.manifest_file.clone())
                                            .size(10.5)
                                            .font(MONO_MEDIUM)
                                            .color(AURORA_EMERALD),
                                    ]
                                    .spacing(4)
                                    .align_y(Alignment::Center),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                                text(art.artifact_path.clone())
                                    .size(11)
                                    .font(MONO_MEDIUM)
                                    .color(TEXT_MUTED),
                            ]
                            .spacing(4)
                            .width(Length::Fill),
                            column![
                                text(age_txt).size(11).color(TEXT_SECONDARY),
                                text(format!(
                                    "{} {}",
                                    format_count(art.file_count),
                                    l.t("tệp", "files")
                                ))
                                .size(10.5)
                                .font(MONO_MEDIUM)
                                .color(TEXT_MUTED),
                            ]
                            .align_x(Alignment::End)
                            .spacing(2),
                            text(format_bytes(art.size_bytes))
                                .size(14)
                                .font(MONO_MEDIUM)
                                .color(AURORA_AMBER)
                                .width(Length::Fixed(86.0)),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([12, 14])
                    .style(|_, _| button::Style {
                        background: None,
                        text_color: TEXT_PRIMARY,
                        ..Default::default()
                    })
                    .on_press(Message::ToggleDevSelect(art.artifact_path.clone()));

                    let open_btn = button(icons::external(14.0, TEXT_SECONDARY))
                        .padding(7)
                        .style(theme::win_control_btn(false))
                        .on_press(Message::OpenInExplorer(art.project_root.clone()));

                    let card = container(
                        row![select_btn, open_btn]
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
                            theme::with_alpha(AURORA_AMBER, 0.08)
                        } else {
                            theme::BG_CARD
                        })),
                        border: Border {
                            color: if checked {
                                theme::with_alpha(AURORA_AMBER, 0.45)
                            } else {
                                theme::BORDER_SUBTLE
                            },
                            width: 1.0,
                            radius: border::Radius::from(13.0),
                        },
                        ..Default::default()
                    });

                    col = col.push(card);
                }
                scrollable(col.padding([0, 4]))
                    .height(Length::Fill)
                    .style(theme::aurora_scrollable_style)
                    .into()
            }
        }
        DevSubTab::GlobalCaches => {
            if app.dev_global_caches.is_empty() {
                container(
                    column![
                        icons::check(38.0, AURORA_EMERALD),
                        text(l.t(
                            "Không phát hiện Global Package Cache nào đang chiếm dung lượng.",
                            "No global package caches occupying space detected."
                        ))
                        .size(13)
                        .color(TEXT_SECONDARY),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into()
            } else {
                let mut col = Column::new().spacing(8);
                for c in &app.dev_global_caches {
                    let checked = !c.read_only_info && app.dev_selected.contains(&c.path);
                    let note = match l {
                        crate::i18n::Lang::Vi => &c.note_vi,
                        crate::i18n::Lang::En => &c.note_en,
                    };
                    let check_el: Element<'_, Message> = if c.read_only_info {
                        icons::shield(16.0, AURORA_CYAN).into()
                    } else {
                        container(if checked {
                            Element::from(icons::check(12.0, Color::from_rgb(0.02, 0.05, 0.08)))
                        } else {
                            space::horizontal().into()
                        })
                        .width(Length::Fixed(18.0))
                        .height(Length::Fixed(18.0))
                        .center_x(Length::Fixed(18.0))
                        .center_y(Length::Fixed(18.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(if checked {
                                AURORA_AMBER
                            } else {
                                Color::from_rgba(1.0, 1.0, 1.0, 0.05)
                            })),
                            border: Border {
                                color: if checked {
                                    AURORA_AMBER
                                } else {
                                    theme::BORDER_SOFT
                                },
                                width: 1.0,
                                radius: border::Radius::from(5.0),
                            },
                            ..Default::default()
                        })
                        .into()
                    };

                    let select_btn = button(
                        row![
                            check_el,
                            column![
                                row![
                                    text(c.name.clone())
                                        .size(13.5)
                                        .font(INTER_SEMIBOLD)
                                        .color(TEXT_PRIMARY),
                                    container(
                                        text(c.ecosystem.clone())
                                            .size(10)
                                            .font(INTER_MEDIUM)
                                            .color(AURORA_CYAN)
                                    )
                                    .padding([1, 7])
                                    .style(theme::pill_badge_style(AURORA_CYAN)),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                                text(note.clone()).size(11.5).color(TEXT_SECONDARY),
                                text(c.path.clone())
                                    .size(10.5)
                                    .font(MONO_MEDIUM)
                                    .color(TEXT_MUTED),
                            ]
                            .spacing(3)
                            .width(Length::Fill),
                            column![
                                text(format_bytes(c.size_bytes))
                                    .size(14)
                                    .font(MONO_MEDIUM)
                                    .color(TEXT_PRIMARY),
                                text(format!(
                                    "{} {}",
                                    format_count(c.file_count),
                                    l.t("tệp", "files")
                                ))
                                .size(10.5)
                                .font(MONO_MEDIUM)
                                .color(TEXT_MUTED),
                            ]
                            .align_x(Alignment::End),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([12, 14])
                    .style(|_, _| button::Style {
                        background: None,
                        text_color: TEXT_PRIMARY,
                        ..Default::default()
                    })
                    .on_press_maybe(
                        (!c.read_only_info).then(|| Message::ToggleDevSelect(c.path.clone())),
                    );

                    let open_btn = button(icons::external(14.0, TEXT_SECONDARY))
                        .padding(7)
                        .style(theme::win_control_btn(false))
                        .on_press(Message::OpenInExplorer(c.path.clone()));

                    let card = container(
                        row![select_btn, open_btn]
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
                            theme::with_alpha(AURORA_AMBER, 0.08)
                        } else {
                            theme::BG_CARD
                        })),
                        border: Border {
                            color: if checked {
                                theme::with_alpha(AURORA_AMBER, 0.45)
                            } else {
                                theme::BORDER_SUBTLE
                            },
                            width: 1.0,
                            radius: border::Radius::from(13.0),
                        },
                        ..Default::default()
                    });

                    col = col.push(card);
                }
                scrollable(col.padding([0, 4]))
                    .height(Length::Fill)
                    .style(theme::aurora_scrollable_style)
                    .into()
            }
        }
    };

    let mut page = column![header, roots_bar, subbar, list_body]
        .spacing(12)
        .height(Length::Fill);

    if selected_count > 0 {
        let dock = container(
            row![
                text(format!(
                    "{} {} · {}",
                    selected_count,
                    l.t("mục đã chọn", "selected"),
                    format_bytes(selected_bytes)
                ))
                .size(12.5)
                .font(MONO_MEDIUM)
                .color(TEXT_SECONDARY),
                button(
                    row![
                        icons::sparkles(15.0, Color::from_rgb(0.02, 0.05, 0.08)),
                        text(format!(
                            "{} ({})",
                            l.t("Dọn thư mục đã chọn", "Clean Artifacts"),
                            format_bytes(selected_bytes)
                        ))
                        .size(12.5)
                        .font(INTER_BOLD),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center)
                )
                .padding([9, 20])
                .style(theme::aurora_cta_btn)
                .on_press(Message::RequestCleanDev),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .style(theme::floating_dock_style);

        page = page.push(container(dock).width(Length::Fill).center_x(Length::Fill));
    }

    page.into()
}
