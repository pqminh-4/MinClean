use crate::app::{Message, MinCleanApp, UninstFilter, UninstSort, UNINST_SEARCH_ID};
use crate::i18n::{format_bytes, format_install_date};
use crate::icons;
use crate::theme::{self, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use iced::border;
use iced::widget::{
    button, column, container, image, mouse_area, opaque, row, scrollable, space, text, text_input,
    Column, Id,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use minclean_core::uninstaller::{LeftoverConfidence, LeftoverKind};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let p = app.palette();

    let store_count = app
        .installed_apps
        .iter()
        .filter(|i| i.app.is_store_app)
        .count();
    let win32_count = app.installed_apps.len().saturating_sub(store_count);

    let header = row![
        column![
            row![
                text(l.t("Gỡ Cài Đặt Sạch Tàn Dư", "Deep Uninstaller"))
                    .size(18)
                    .font(INTER_BOLD)
                    .color(p.text_primary),
                container(
                    text(format!(
                        "{} {}",
                        app.installed_apps.len(),
                        l.t("ứng dụng", "apps")
                    ))
                    .size(11)
                    .font(MONO_MEDIUM)
                    .color(p.text_secondary)
                )
                .padding([2, 9])
                .style(theme::pill_badge_style(p, p.text_muted)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            text(l.t(
                "Hỗ trợ Win32/MSI, Microsoft Store (MSIX) & Quiet Uninstall, quét tàn dư theo điểm tin cậy & sao lưu .reg tự động",
                "Supports Win32/MSI, Microsoft Store (MSIX) & Quiet Uninstall, confidence-scored leftover scan & automatic .reg backups"
            ))
            .size(12.5)
            .color(p.text_secondary),
        ]
        .spacing(4)
        .width(Length::Fill),
        space::horizontal(),
        text_input(
            l.t(
                "Tìm ứng dụng hoặc hãng... (Ctrl+F)",
                "Search apps or publishers... (Ctrl+F)"
            ),
            &app.uninst_search,
        )
        .id(Id::new(UNINST_SEARCH_ID))
        .on_input(Message::UninstSearchChanged)
        .padding([8, 12])
        .size(12)
        .style(theme::input_style(p))
        .width(Length::Fixed(240.0)),
        button(
            row![
                icons::refresh(14.0, p.sage_jade),
                text(if app.uninst_loading {
                    l.t("Đang tải...", "Loading...")
                } else {
                    l.t("Tải lại", "Refresh")
                })
                .size(12)
                .font(INTER_MEDIUM),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        )
        .padding([8, 14])
        .style(theme::ghost_pill_btn(p))
        .on_press_maybe((!app.uninst_loading).then_some(Message::RefreshInstalledApps)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let toolbar = row![
        button(
            text(format!(
                "{} ({})",
                l.t("Tất cả", "All"),
                app.installed_apps.len()
            ))
            .size(11.5)
            .font(INTER_MEDIUM)
        )
        .padding([5, 11])
        .style(theme::drive_pill_btn(
            p,
            app.uninst_filter == UninstFilter::All
        ))
        .on_press(Message::SetUninstFilter(UninstFilter::All)),
        button(
            text(format!("Win32 / MSI ({win32_count})"))
                .size(11.5)
                .font(INTER_MEDIUM)
        )
        .padding([5, 11])
        .style(theme::drive_pill_btn(
            p,
            app.uninst_filter == UninstFilter::Win32
        ))
        .on_press(Message::SetUninstFilter(UninstFilter::Win32)),
        button(
            text(format!("Microsoft Store ({store_count})"))
                .size(11.5)
                .font(INTER_MEDIUM)
        )
        .padding([5, 11])
        .style(theme::drive_pill_btn(
            p,
            app.uninst_filter == UninstFilter::Store
        ))
        .on_press(Message::SetUninstFilter(UninstFilter::Store)),
        space::horizontal(),
        text(l.t("Sắp xếp:", "Sort:"))
            .size(11.5)
            .color(p.text_muted),
        button(
            text(l.t("Dung lượng", "Size"))
                .size(11.5)
                .font(INTER_MEDIUM)
        )
        .padding([5, 10])
        .style(theme::drive_pill_btn(
            p,
            app.uninst_sort == UninstSort::Size
        ))
        .on_press(Message::SetUninstSort(UninstSort::Size)),
        button(text(l.t("Tên A-Z", "Name")).size(11.5).font(INTER_MEDIUM))
            .padding([5, 10])
            .style(theme::drive_pill_btn(
                p,
                app.uninst_sort == UninstSort::Name
            ))
            .on_press(Message::SetUninstSort(UninstSort::Name)),
        button(
            text(l.t("Ngày cài", "Install Date"))
                .size(11.5)
                .font(INTER_MEDIUM)
        )
        .padding([5, 10])
        .style(theme::drive_pill_btn(
            p,
            app.uninst_sort == UninstSort::Date
        ))
        .on_press(Message::SetUninstSort(UninstSort::Date)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let body: Element<'_, Message> = if app.uninst_loading && app.installed_apps.is_empty() {
        container(
            column![
                icons::brand_orb(52.0),
                text(l.t(
                    "Đang lập chỉ mục ứng dụng Win32 & Microsoft Store...",
                    "Indexing installed Win32 & Microsoft Store applications..."
                ))
                .size(14)
                .font(INTER_MEDIUM)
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
        let q = app.uninst_search.trim().to_lowercase();
        let mut filtered: Vec<_> = app
            .installed_apps
            .iter()
            .filter(|item| {
                let pass_filter = match app.uninst_filter {
                    UninstFilter::All => true,
                    UninstFilter::Win32 => !item.app.is_store_app,
                    UninstFilter::Store => item.app.is_store_app,
                };
                if !pass_filter {
                    return false;
                }
                q.is_empty()
                    || item.app.display_name.to_lowercase().contains(&q)
                    || item.app.publisher.to_lowercase().contains(&q)
            })
            .collect();

        match app.uninst_sort {
            UninstSort::Size => filtered.sort_by(|a, b| {
                b.app
                    .estimated_size_bytes
                    .cmp(&a.app.estimated_size_bytes)
                    .then_with(|| {
                        a.app
                            .display_name
                            .to_lowercase()
                            .cmp(&b.app.display_name.to_lowercase())
                    })
            }),
            UninstSort::Name => filtered.sort_by(|a, b| {
                a.app
                    .display_name
                    .to_lowercase()
                    .cmp(&b.app.display_name.to_lowercase())
            }),
            UninstSort::Date => {
                filtered.sort_by(|a, b| b.app.install_date.cmp(&a.app.install_date))
            }
        }

        if filtered.is_empty() {
            container(
                column![
                    icons::uninstall(38.0, p.text_muted),
                    text(l.t(
                        "Không tìm thấy ứng dụng phù hợp với bộ lọc hiện tại.",
                        "No applications match the current search or filter."
                    ))
                    .size(13)
                    .color(p.text_secondary),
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
            let mut rows_col = Column::new().spacing(8);

            for item in filtered {
                let is_busy = app.uninst_busy_id.as_deref() == Some(item.app.id.as_str());
                let icon_el: Element<'_, Message> = if let Some(ref handle) = item.icon_handle {
                    image(handle.clone())
                        .width(Length::Fixed(26.0))
                        .height(Length::Fixed(26.0))
                        .into()
                } else if item.app.is_store_app {
                    icons::sparkles(16.0, p.sage_jade).into()
                } else {
                    icons::uninstall(16.0, p.text_muted).into()
                };

                let icon_box = container(icon_el)
                    .width(Length::Fixed(36.0))
                    .height(Length::Fixed(36.0))
                    .center_x(Length::Fixed(36.0))
                    .center_y(Length::Fixed(36.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(p.bg_pill_idle)),
                        border: Border {
                            color: p.border_subtle,
                            width: 1.0,
                            radius: border::Radius::from(10.0),
                        },
                        ..Default::default()
                    });

                let mut meta_row = row![text(item.app.display_name.clone())
                    .size(13.5)
                    .font(INTER_SEMIBOLD)
                    .color(p.text_primary)]
                .spacing(8)
                .align_y(Alignment::Center);

                if !item.app.version.is_empty() {
                    meta_row = meta_row.push(
                        container(
                            text(format!("v{}", item.app.version))
                                .size(10)
                                .font(MONO_MEDIUM)
                                .color(p.text_secondary),
                        )
                        .padding([1, 6])
                        .style(theme::pill_badge_style(p, p.text_muted)),
                    );
                }

                let hive_col = if item.app.is_store_app {
                    p.sage_jade
                } else {
                    p.text_muted
                };
                meta_row = meta_row.push(
                    container(
                        text(item.app.hive.clone())
                            .size(9.5)
                            .font(MONO_MEDIUM)
                            .color(hive_col),
                    )
                    .padding([1, 6])
                    .style(theme::pill_badge_style(p, hive_col)),
                );

                let mut sub_parts: Vec<String> = Vec::new();
                if !item.app.publisher.is_empty() {
                    sub_parts.push(item.app.publisher.clone());
                }
                let formatted_date = format_install_date(&item.app.install_date);
                if !formatted_date.is_empty() {
                    sub_parts.push(formatted_date);
                }
                if !item.app.install_location.is_empty() {
                    sub_parts.push(item.app.install_location.clone());
                }
                let sub = if sub_parts.is_empty() {
                    l.t("Ứng dụng Windows", "Windows Application").to_string()
                } else {
                    sub_parts.join(" · ")
                };

                let batch_checked = app.uninst_batch_selected.contains(&item.app.id);
                let batch_box = button(
                    container(if batch_checked {
                        Element::from(icons::check(11.0, p.text_on_cta))
                    } else {
                        space::horizontal().into()
                    })
                    .width(Length::Fixed(16.0))
                    .height(Length::Fixed(16.0))
                    .center_x(Length::Fixed(16.0))
                    .center_y(Length::Fixed(16.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if batch_checked {
                            p.sage_jade
                        } else {
                            p.bg_pill_idle
                        })),
                        border: Border {
                            color: if batch_checked {
                                p.sage_jade
                            } else {
                                p.border_soft
                            },
                            width: 1.0,
                            radius: border::Radius::from(4.0),
                        },
                        ..Default::default()
                    }),
                )
                .padding(2)
                .style(move |_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleUninstBatchSelect(item.app.id.clone()));

                let is_orphaned = minclean_core::uninstaller::is_app_orphaned(&item.app);
                let force_btn: Element<'_, Message> = if is_orphaned {
                    button(
                        text(l.t("Gỡ cưỡng bức", "Force Remove"))
                            .size(11)
                            .font(INTER_MEDIUM),
                    )
                    .padding([6, 10])
                    .style(theme::accent_soft_btn(p, p.soft_violet))
                    .on_press(Message::ForceUninstallApp(item.app.clone()))
                    .into()
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                };

                let size_txt = if item.app.estimated_size_bytes > 0 {
                    format_bytes(item.app.estimated_size_bytes)
                } else {
                    "—".to_string()
                };

                let open_loc_el: Element<'_, Message> = if !item.app.install_location.is_empty() {
                    button(icons::external(13.5, p.text_secondary))
                        .padding(6)
                        .style(theme::win_control_btn(p, false))
                        .on_press(Message::OpenInExplorer(item.app.install_location.clone()))
                        .into()
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                };

                let quiet_btn: Element<'_, Message> =
                    if !item.app.quiet_uninstall_string.trim().is_empty() {
                        button(text(l.t("Gỡ im lặng", "Quiet")).size(11).font(INTER_MEDIUM))
                            .padding([6, 10])
                            .style(theme::accent_soft_btn(p, p.warm_amber))
                            .on_press_maybe(
                                app.uninst_busy_id
                                    .is_none()
                                    .then(|| Message::RequestUninstallApp(item.app.clone(), true)),
                            )
                            .into()
                    } else {
                        space::horizontal().width(Length::Fixed(0.0)).into()
                    };

                let card = container(
                    row![
                        batch_box,
                        icon_box,
                        column![meta_row, text(sub).size(11).color(p.text_muted),]
                            .spacing(3)
                            .width(Length::Fill),
                        text(size_txt)
                            .size(12.5)
                            .font(MONO_MEDIUM)
                            .color(p.text_secondary)
                            .width(Length::Fixed(82.0)),
                        open_loc_el,
                        force_btn,
                        button(
                            text(l.t("Quét tàn dư", "Leftovers"))
                                .size(11.5)
                                .font(INTER_MEDIUM)
                        )
                        .padding([6, 12])
                        .style(theme::ghost_pill_btn(p))
                        .on_press_maybe(
                            (!app.uninst_leftover_scanning)
                                .then(|| Message::ScanAppLeftovers(item.app.clone(), false))
                        ),
                        quiet_btn,
                        button(
                            row![
                                icons::uninstall(13.0, p.muted_coral),
                                text(if is_busy {
                                    l.t("Đang gỡ...", "Removing...")
                                } else {
                                    l.t("Gỡ cài đặt", "Uninstall")
                                })
                                .size(11.5)
                                .font(INTER_SEMIBOLD),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center)
                        )
                        .padding([6, 12])
                        .style(theme::accent_soft_btn(p, p.muted_coral))
                        .on_press_maybe(
                            app.uninst_busy_id
                                .is_none()
                                .then(|| Message::RequestUninstallApp(item.app.clone(), false))
                        ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([11, 14])
                .style(theme::card_style(p));

                rows_col = rows_col.push(card);
            }

            let list_el = scrollable(rows_col.padding([0, 4]))
                .height(Length::Fill)
                .style(theme::scrollable_style(p));

            if app.uninst_batch_selected.is_empty() {
                list_el.into()
            } else {
                let batch_bar = container(
                    row![
                        text(format!(
                            "{} {}",
                            app.uninst_batch_selected.len(),
                            l.t(
                                "ứng dụng đã chọn để gỡ hàng loạt",
                                "apps selected for batch uninstall"
                            )
                        ))
                        .size(12.5)
                        .font(INTER_MEDIUM)
                        .color(p.text_primary)
                        .width(Length::Fill),
                        button(text(l.t("Bỏ chọn", "Clear")).size(11.5).font(INTER_MEDIUM))
                            .padding([6, 12])
                            .style(theme::ghost_pill_btn(p))
                            .on_press(Message::ClearUninstBatchSelect),
                        button(
                            text(l.t("Gỡ hàng loạt đã chọn", "Batch Uninstall Selected"))
                                .size(12)
                                .font(INTER_BOLD)
                        )
                        .padding([7, 16])
                        .style(theme::danger_cta_btn(p))
                        .on_press_maybe(
                            app.uninst_busy_id
                                .is_none()
                                .then_some(Message::RequestBatchUninstall)
                        ),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([10, 14])
                .style(theme::card_accent(p, p.muted_coral));

                column![list_el, batch_bar]
                    .spacing(10)
                    .height(Length::Fill)
                    .into()
            }
        }
    };

    column![header, toolbar, body]
        .spacing(12)
        .height(Length::Fill)
        .into()
}

pub fn leftover_modal(app: &MinCleanApp) -> Option<Element<'_, Message>> {
    let report = app.leftover_report.as_ref()?;
    let l = app.lang;
    let p = app.palette();

    let mut list_col = Column::new().spacing(8);
    if report.items.is_empty() {
        list_col = list_col.push(
            container(
                text(l.t(
                    "Không phát hiện tàn dư tệp hay Registry nào còn sót lại!",
                    "No leftover files or Registry keys detected!",
                ))
                .size(13)
                .color(p.mint_slate),
            )
            .width(Length::Fill)
            .padding(24)
            .center_x(Length::Fill),
        );
    } else {
        for item in &report.items {
            let checked = app.leftover_selected.contains(&item.id);
            let conf_col = match item.confidence {
                LeftoverConfidence::High => p.mint_slate,
                LeftoverConfidence::Medium => p.warm_amber,
                LeftoverConfidence::Low => p.text_muted,
            };
            let conf_label = match item.confidence {
                LeftoverConfidence::High => l.t("Tin cậy Cao", "High Confidence"),
                LeftoverConfidence::Medium => l.t("Trung bình (Xem kỹ)", "Medium (Review)"),
                LeftoverConfidence::Low => l.t("Thấp", "Low"),
            };
            let kind_badge = match item.kind {
                LeftoverKind::Registry => ("REG", p.soft_violet),
                LeftoverKind::Folder => ("DIR", p.sage_jade),
                LeftoverKind::File => ("FILE", p.warm_amber),
            };
            let reason = match l {
                crate::i18n::Lang::Vi => &item.reason_vi,
                crate::i18n::Lang::En => &item.reason_en,
            };

            let check_box = container(if checked {
                Element::from(icons::check(12.0, Color::WHITE))
            } else {
                space::horizontal().into()
            })
            .width(Length::Fixed(18.0))
            .height(Length::Fixed(18.0))
            .center_x(Length::Fixed(18.0))
            .center_y(Length::Fixed(18.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(if checked {
                    p.muted_coral
                } else {
                    p.bg_pill_idle
                })),
                border: Border {
                    color: if checked {
                        p.muted_coral
                    } else {
                        p.border_soft
                    },
                    width: 1.0,
                    radius: border::Radius::from(5.0),
                },
                ..Default::default()
            });

            let size_label = match item.kind {
                LeftoverKind::Registry => "REG".to_string(),
                LeftoverKind::Folder | LeftoverKind::File => format_bytes(item.size_bytes),
            };

            let row_btn = button(
                row![
                    check_box,
                    column![
                        row![
                            container(
                                text(kind_badge.0)
                                    .size(9.5)
                                    .font(MONO_MEDIUM)
                                    .color(kind_badge.1)
                            )
                            .padding([1, 6])
                            .style(theme::pill_badge_style(p, kind_badge.1)),
                            container(text(conf_label).size(10).font(INTER_MEDIUM).color(conf_col))
                                .padding([1, 7])
                                .style(theme::pill_badge_style(p, conf_col)),
                            text(reason.clone()).size(11.5).color(p.text_secondary),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(item.path.clone())
                            .size(11)
                            .font(MONO_MEDIUM)
                            .color(p.text_primary),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    text(size_label)
                        .size(12)
                        .font(MONO_MEDIUM)
                        .color(p.text_secondary),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(move |_, _| button::Style {
                background: Some(Background::Color(if checked {
                    theme::with_alpha(p.muted_coral, 0.08)
                } else {
                    p.bg_card
                })),
                border: Border {
                    color: if checked {
                        theme::with_alpha(p.muted_coral, 0.40)
                    } else {
                        p.border_subtle
                    },
                    width: 1.0,
                    radius: border::Radius::from(12.0),
                },
                ..Default::default()
            })
            .on_press(Message::ToggleLeftoverSelect(item.id.clone()));

            list_col = list_col.push(row_btn);
        }
    }

    let sel_cnt = app.leftover_selected.len();
    let modal = opaque(
        container(
            column![
                row![
                    column![
                        text(format!(
                            "{} — {}",
                            l.t("Kiểm tra Tàn dư", "Leftover Inspector"),
                            report.app_name
                        ))
                        .size(16)
                        .font(INTER_BOLD)
                        .color(p.text_primary),
                        row![
                            icons::shield(13.0, p.mint_slate),
                            text(l.t(
                                "Tự động xuất bản sao lưu .reg riêng biệt trước khi xóa từng khóa Registry",
                                "Automatically exports a unique .reg backup before deleting each Registry key"
                            ))
                            .size(11.5)
                            .color(p.mint_slate),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(4),
                    space::horizontal(),
                    button(icons::close(15.0, p.text_secondary))
                        .padding(6)
                        .style(theme::win_control_btn(p, false))
                        .on_press(Message::CloseLeftoverModal),
                ]
                .align_y(Alignment::Center),
                if report.publisher_protected {
                    Element::from(
                        container(
                            row![
                                icons::shield(13.0, p.sage_jade),
                                text(l.t(
                                    "Thư mục hãng dùng chung đã được bảo vệ tự động (còn ứng dụng khác cùng hãng).",
                                    "Shared vendor directory protected automatically (other apps from same publisher remain)."
                                ))
                                .size(11.5)
                                .color(p.sage_jade),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([8, 12])
                        .style(theme::card_accent(p, p.sage_jade)),
                    )
                } else {
                    space::vertical().height(Length::Fixed(0.0)).into()
                },
                scrollable(list_col)
                    .height(Length::Fixed(340.0))
                    .style(theme::scrollable_style(p)),
                row![
                    if !report.items.is_empty() {
                        Element::from(
                            button(
                                text(if sel_cnt == report.items.len() {
                                    l.t("Bỏ chọn tất cả", "Deselect All")
                                } else {
                                    l.t("Chọn tất cả", "Select All")
                                })
                                .size(12)
                                .font(INTER_MEDIUM),
                            )
                            .padding([7, 14])
                            .style(theme::ghost_pill_btn(p))
                            .on_press(Message::ToggleSelectAllLeftovers),
                        )
                    } else {
                        space::horizontal().width(Length::Fixed(0.0)).into()
                    },
                    space::horizontal(),
                    button(text(l.t("Đóng", "Close")).size(12.5).font(INTER_MEDIUM))
                        .padding([8, 16])
                        .style(theme::ghost_pill_btn(p))
                        .on_press(Message::CloseLeftoverModal),
                    if sel_cnt > 0 {
                        Element::from(
                            button(
                                text(format!(
                                    "{} ({sel_cnt})",
                                    l.t("Dọn tàn dư đã chọn", "Clean Selected Leftovers")
                                ))
                                .size(12.5)
                                .font(INTER_SEMIBOLD),
                            )
                            .padding([8, 18])
                            .style(theme::danger_cta_btn(p))
                            .on_press(Message::ExecuteLeftoverClean),
                        )
                    } else {
                        space::horizontal().width(Length::Fixed(0.0)).into()
                    },
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(14),
        )
        .max_width(740.0)
        .padding(22)
        .style(theme::modal_card_style(p)),
    );

    Some(opaque(
        mouse_area(
            container(modal)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(theme::modal_backdrop_style(p)),
        )
        .on_press(Message::CloseLeftoverModal),
    ))
}
