use crate::app::{Message, MinCleanApp, SortDir, UninstFilter, UninstSort, UNINST_SEARCH_ID};
use crate::i18n::{format_bytes, format_install_date, normalize_install_date_sort_key};
use crate::icons;
use crate::theme::{
    self, cyan_text, violet_graphic, violet_text, DISPLAY_BOLD, INTER_BOLD, INTER_MEDIUM,
    INTER_SEMIBOLD, MONO_MEDIUM,
};
use crate::views::components::loading_spinner;
use iced::border;
use iced::widget::{
    button, column, container, image, mouse_area, opaque, row, scrollable, space, text, text_input,
    Column, Id,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use minclean_core::uninstaller::{LeftoverConfidence, LeftoverKind};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let t = app.current_theme();

    let store_count = app
        .installed_apps
        .iter()
        .filter(|i| i.app.is_store_app)
        .count();
    let win32_count = app.installed_apps.len().saturating_sub(store_count);

    let sort_label = |base: &'static str, kind: UninstSort| -> String {
        if app.uninst_sort == kind {
            format!("{base} {}", app.uninst_sort_dir.arrow())
        } else {
            base.to_string()
        }
    };

    let mut search_group = row![text_input(
        l.t(
            "Tìm ứng dụng hoặc hãng (Ctrl+F)...",
            "Search apps or publishers (Ctrl+F)..."
        ),
        &app.uninst_search,
    )
    .id(Id::new(UNINST_SEARCH_ID))
    .on_input(Message::UninstSearchChanged)
    .padding([7, 12])
    .size(12.0)
    .style(theme::input_style(t))
    .width(Length::Fixed(240.0)),]
    .spacing(5)
    .align_y(Alignment::Center);

    if !app.uninst_search.is_empty() {
        search_group = search_group.push(
            button(text("×").size(12.0).font(INTER_BOLD))
                .padding([6, 9])
                .style(theme::ghost_pill_btn(t))
                .on_press(Message::UninstSearchChanged(String::new())),
        );
    }

    let header_card = container(
        column![
            row![
                column![
                    text(l.t(
                        "WIN32/MSI & MICROSOFT STORE (MSIX) · SAO LƯU .REG TỰ ĐỘNG",
                        "WIN32/MSI & MICROSOFT STORE (MSIX) · AUTOMATIC .REG BACKUP"
                    ))
                    .size(10.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_muted),
                    row![
                        text(l.t("Gỡ Cài Đặt Sạch Tàn Dư", "Deep Uninstaller"))
                            .size(16.5)
                            .font(DISPLAY_BOLD)
                            .color(t.text_primary),
                        container(
                            text(format!(
                                "{} {}",
                                app.installed_apps.len(),
                                l.t("ứng dụng", "apps")
                            ))
                            .size(10.5)
                            .font(MONO_MEDIUM)
                            .color(t.accent_text)
                        )
                        .padding([2, 9])
                        .style(theme::pill_badge_style(t, t.accent_from)),
                        if app.uninst_leftover_scanning {
                            Element::from(
                                row![
                                    loading_spinner(15.0, app.phase, t),
                                    text(l.t("Đang quét tàn dư...", "Scanning leftovers..."))
                                        .size(10.5)
                                        .font(MONO_MEDIUM)
                                        .color(t.accent_text),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                        } else {
                            space::horizontal().width(Length::Fixed(0.0)).into()
                        },
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                ]
                .spacing(3)
                .width(Length::Fill),
                search_group,
                button(
                    row![
                        icons::refresh(13.5, t.accent_text),
                        text(if app.uninst_loading {
                            l.t("Đang tải...", "Loading...")
                        } else {
                            l.t("Tải lại", "Refresh")
                        })
                        .size(11.5)
                        .font(INTER_MEDIUM),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                )
                .padding([7, 13])
                .style(theme::ghost_pill_btn(t))
                .on_press_maybe((!app.uninst_loading).then_some(Message::RefreshInstalledApps)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                button(
                    text(format!(
                        "{} ({})",
                        l.t("Tất cả", "All"),
                        app.installed_apps.len()
                    ))
                    .size(11.0)
                    .font(INTER_MEDIUM)
                )
                .padding([5, 11])
                .style(theme::drive_pill_btn(
                    t,
                    app.uninst_filter == UninstFilter::All
                ))
                .on_press(Message::SetUninstFilter(UninstFilter::All)),
                button(
                    text(format!("Win32 / MSI ({win32_count})"))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                )
                .padding([5, 11])
                .style(theme::drive_pill_btn(
                    t,
                    app.uninst_filter == UninstFilter::Win32
                ))
                .on_press(Message::SetUninstFilter(UninstFilter::Win32)),
                button(
                    text(format!("Microsoft Store ({store_count})"))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                )
                .padding([5, 11])
                .style(theme::drive_pill_btn(
                    t,
                    app.uninst_filter == UninstFilter::Store
                ))
                .on_press(Message::SetUninstFilter(UninstFilter::Store)),
                space::horizontal(),
                text(l.t("Sắp xếp:", "Sort:"))
                    .size(11.0)
                    .color(t.text_muted),
                button(
                    text(sort_label(l.t("Dung lượng", "Size"), UninstSort::Size))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                )
                .padding([5, 10])
                .style(theme::drive_pill_btn(
                    t,
                    app.uninst_sort == UninstSort::Size
                ))
                .on_press(Message::SetUninstSort(UninstSort::Size)),
                button(
                    text(sort_label(l.t("Tên", "Name"), UninstSort::Name))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                )
                .padding([5, 10])
                .style(theme::drive_pill_btn(
                    t,
                    app.uninst_sort == UninstSort::Name
                ))
                .on_press(Message::SetUninstSort(UninstSort::Name)),
                button(
                    text(sort_label(
                        l.t("Ngày cài", "Install Date"),
                        UninstSort::Date
                    ))
                    .size(11.0)
                    .font(INTER_MEDIUM)
                )
                .padding([5, 10])
                .style(theme::drive_pill_btn(
                    t,
                    app.uninst_sort == UninstSort::Date
                ))
                .on_press(Message::SetUninstSort(UninstSort::Date)),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .padding(16)
    .style(theme::bento_hero_style(t));

    let body: Element<'_, Message> = if app.uninst_loading && app.installed_apps.is_empty() {
        container(
            container(
                column![
                    loading_spinner(48.0, app.phase, t),
                    text(l.t(
                        "Đang lập chỉ mục ứng dụng Win32 & Microsoft Store...",
                        "Indexing installed Win32 & Microsoft Store applications..."
                    ))
                    .size(14.0)
                    .font(INTER_MEDIUM)
                    .color(t.text_secondary),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .padding(28)
            .style(theme::card_style(t)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    } else {
        let q = app.uninst_search.trim().to_ascii_lowercase();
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
                    || item.app.display_name.to_ascii_lowercase().contains(&q)
                    || item.app.publisher.to_ascii_lowercase().contains(&q)
            })
            .collect();

        let asc = app.uninst_sort_dir == SortDir::Asc;
        match app.uninst_sort {
            UninstSort::Size => filtered.sort_by(|a, b| {
                let ord = b
                    .app
                    .estimated_size_bytes
                    .cmp(&a.app.estimated_size_bytes)
                    .then_with(|| {
                        a.app
                            .display_name
                            .to_ascii_lowercase()
                            .cmp(&b.app.display_name.to_ascii_lowercase())
                    });
                if asc {
                    ord.reverse()
                } else {
                    ord
                }
            }),
            UninstSort::Name => filtered.sort_by(|a, b| {
                let ord = a
                    .app
                    .display_name
                    .to_ascii_lowercase()
                    .cmp(&b.app.display_name.to_ascii_lowercase());
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            }),
            // P1 FIX: Normalize mixed YYYYMMDD / MM/DD/YYYY / YYYY-MM-DD formats before comparing!
            UninstSort::Date => filtered.sort_by(|a, b| {
                let ka = normalize_install_date_sort_key(&a.app.install_date);
                let kb = normalize_install_date_sort_key(&b.app.install_date);
                let ord = kb.cmp(&ka);
                if asc {
                    ord.reverse()
                } else {
                    ord
                }
            }),
        }

        if filtered.is_empty() {
            container(
                container(
                    column![
                        icons::uninstall(38.0, t.text_muted),
                        text(l.t(
                            "Không tìm thấy ứng dụng phù hợp với bộ lọc hiện tại.",
                            "No applications match the current search or filter."
                        ))
                        .size(13.0)
                        .color(t.text_secondary),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .padding(28)
                .style(theme::card_style(t)),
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
                    icons::sparkles(16.0, t.accent_text).into()
                } else {
                    icons::uninstall(16.0, t.text_muted).into()
                };

                let icon_box = container(icon_el)
                    .width(Length::Fixed(36.0))
                    .height(Length::Fixed(36.0))
                    .center_x(Length::Fixed(36.0))
                    .center_y(Length::Fixed(36.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(t.surface_inset)),
                        border: Border {
                            color: t.border_hairline,
                            width: 1.0,
                            radius: border::Radius::from(11.0),
                        },
                        ..Default::default()
                    });

                let mut meta_row = row![text(item.app.display_name.clone())
                    .size(13.0)
                    .font(INTER_SEMIBOLD)
                    .color(t.text_primary)]
                .spacing(8)
                .align_y(Alignment::Center);

                if !item.app.version.is_empty() {
                    meta_row = meta_row.push(
                        container(
                            text(format!("v{}", item.app.version))
                                .size(10.0)
                                .font(MONO_MEDIUM)
                                .color(t.text_secondary),
                        )
                        .padding([1, 6])
                        .style(theme::pill_badge_style(t, t.text_muted)),
                    );
                }

                let (hive_bg, hive_fg) = if item.app.is_store_app {
                    (t.accent_lobe3, cyan_text(t))
                } else {
                    (t.text_muted, t.text_secondary)
                };
                meta_row = meta_row.push(
                    container(
                        text(item.app.hive.clone())
                            .size(9.5)
                            .font(MONO_MEDIUM)
                            .color(hive_fg),
                    )
                    .padding([1, 6])
                    .style(theme::pill_badge_style(t, hive_bg)),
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

                let size_txt = if item.app.estimated_size_bytes > 0 {
                    format_bytes(item.app.estimated_size_bytes)
                } else {
                    "—".to_string()
                };

                let open_loc_el: Element<'_, Message> = if !item.app.install_location.is_empty() {
                    button(icons::external(13.5, t.text_secondary))
                        .padding(6)
                        .style(theme::icon_action_btn(t, false))
                        .on_press(Message::OpenInExplorer(item.app.install_location.clone()))
                        .into()
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                };

                // P3: Quiet Uninstall button when `quiet_uninstall_string` is available
                let quiet_btn: Element<'_, Message> =
                    if !item.app.quiet_uninstall_string.is_empty() && !item.app.is_store_app {
                        button(
                            text(l.t("Gỡ im lặng", "Quiet"))
                                .size(10.5)
                                .font(INTER_MEDIUM),
                        )
                        .padding([6, 10])
                        .style(theme::ghost_pill_btn(t))
                        .on_press_maybe(
                            app.uninst_busy_id
                                .is_none()
                                .then(|| Message::LaunchAppUninstall(item.app.id.clone(), true)),
                        )
                        .into()
                    } else {
                        space::horizontal().width(Length::Fixed(0.0)).into()
                    };

                let card = container(
                    row![
                        icon_box,
                        column![meta_row, text(sub).size(11.0).color(t.text_muted)]
                            .spacing(3)
                            .width(Length::Fill),
                        text(size_txt)
                            .size(12.5)
                            .font(MONO_MEDIUM)
                            .color(t.accent_text)
                            .width(Length::Fixed(80.0)),
                        open_loc_el,
                        button(
                            text(l.t("Quét tàn dư", "Leftovers"))
                                .size(11.0)
                                .font(INTER_MEDIUM)
                        )
                        .padding([6, 11])
                        .style(theme::ghost_pill_btn(t))
                        .on_press_maybe(
                            (!app.uninst_leftover_scanning)
                                .then(|| Message::ScanAppLeftovers(item.app.id.clone(), false))
                        ),
                        quiet_btn,
                        button(
                            row![
                                icons::uninstall(13.0, t.danger_text),
                                text(if is_busy {
                                    l.t("Đang gỡ...", "Removing...")
                                } else {
                                    l.t("Gỡ cài đặt", "Uninstall")
                                })
                                .size(11.0)
                                .font(INTER_SEMIBOLD),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center)
                        )
                        .padding([6, 12])
                        .style(theme::accent_soft_btn(t, t.danger, t.danger_text))
                        .on_press_maybe(
                            app.uninst_busy_id
                                .is_none()
                                .then(|| Message::LaunchAppUninstall(item.app.id.clone(), false))
                        ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([11, 14])
                .style(theme::card_style(t));

                rows_col = rows_col.push(card);
            }

            scrollable(rows_col.padding([0, 4]))
                .height(Length::Fill)
                .style(theme::scrollable_style(t))
                .into()
        }
    };

    column![header_card, body]
        .spacing(12)
        .height(Length::Fill)
        .into()
}

pub fn leftover_modal(app: &MinCleanApp) -> Option<Element<'_, Message>> {
    let report = app.leftover_report.as_ref()?;
    let l = app.lang;
    let t = app.current_theme();

    let mut list_col = Column::new().spacing(8);
    if report.items.is_empty() {
        list_col = list_col.push(
            container(
                text(l.t(
                    "Không phát hiện tàn dư tệp hay Registry nào còn sót lại!",
                    "No leftover files or Registry keys detected!",
                ))
                .size(13.0)
                .color(t.ok_text),
            )
            .width(Length::Fill)
            .padding(24)
            .center_x(Length::Fill),
        );
    } else {
        for item in &report.items {
            let checked = app.leftover_selected.contains(&item.id);
            let (conf_bg, conf_fg) = match item.confidence {
                LeftoverConfidence::High => (t.ok, t.ok_text),
                LeftoverConfidence::Medium => (t.warn, t.warn_text),
                LeftoverConfidence::Low => (t.text_muted, t.text_secondary),
            };
            let conf_label = match item.confidence {
                LeftoverConfidence::High => l.t("Tin cậy Cao", "High Confidence"),
                LeftoverConfidence::Medium => l.t("Trung bình (Xem kỹ)", "Medium (Review)"),
                LeftoverConfidence::Low => l.t("Thấp", "Low"),
            };
            let (kind_str, kind_bg, kind_fg) = match item.kind {
                LeftoverKind::Registry => ("REG", violet_graphic(t), violet_text(t)),
                LeftoverKind::Folder => ("DIR", t.accent_lobe3, cyan_text(t)),
                LeftoverKind::File => ("FILE", t.warn, t.warn_text),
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
            .style(theme::checkbox_style(t, checked, t.danger));

            let size_label = match item.kind {
                LeftoverKind::Registry => "REG".to_string(),
                LeftoverKind::Folder | LeftoverKind::File => format_bytes(item.size_bytes),
            };

            let row_btn = button(
                row![
                    check_box,
                    column![
                        row![
                            container(text(kind_str).size(9.5).font(MONO_MEDIUM).color(kind_fg))
                                .padding([1, 6])
                                .style(theme::pill_badge_style(t, kind_bg)),
                            container(
                                text(conf_label)
                                    .size(10.0)
                                    .font(INTER_MEDIUM)
                                    .color(conf_fg)
                            )
                            .padding([1, 7])
                            .style(theme::pill_badge_style(t, conf_bg)),
                            text(reason.clone()).size(11.5).color(t.text_secondary),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(item.path.clone())
                            .size(11.0)
                            .font(MONO_MEDIUM)
                            .color(t.text_primary),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    text(size_label)
                        .size(12.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_secondary),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(theme::selectable_row_btn_style(t, checked, t.danger))
            .on_press(Message::ToggleLeftoverSelect(item.id.clone()));

            list_col = list_col.push(row_btn);
        }
    }

    let sel_cnt = app.leftover_selected.len();
    let sel_bytes: u64 = report
        .items
        .iter()
        .filter(|i| {
            app.leftover_selected.contains(&i.id) && !matches!(i.kind, LeftoverKind::Registry)
        })
        .map(|i| i.size_bytes)
        .sum();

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
                        .size(16.0)
                        .font(DISPLAY_BOLD)
                        .color(t.text_primary),
                        row![
                            icons::shield(13.0, t.ok_text),
                            text(l.t(
                                "Tự động xuất bản sao lưu .reg riêng biệt trước khi xóa từng khóa Registry",
                                "Automatically exports a unique .reg backup before deleting each Registry key"
                            ))
                            .size(11.5)
                            .color(t.ok_text),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(4),
                    space::horizontal(),
                    button(icons::close(15.0, t.text_secondary))
                        .padding(6)
                        .style(theme::icon_action_btn(t, false))
                        .on_press(Message::CloseLeftoverModal),
                ]
                .align_y(Alignment::Center),
                if report.publisher_protected {
                    Element::from(
                        container(
                            row![
                                icons::shield(13.0, t.accent_text),
                                text(l.t(
                                    "Thư mục hãng dùng chung đã được bảo vệ tự động (còn ứng dụng khác cùng hãng).",
                                    "Shared vendor directory protected automatically (other apps from same publisher remain)."
                                ))
                                .size(11.5)
                                .color(t.accent_text),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([8, 12])
                        .style(theme::card_accent_style(t, t.accent_from)),
                    )
                } else {
                    space::vertical().height(Length::Fixed(0.0)).into()
                },
                scrollable(list_col)
                    .height(Length::Fixed(340.0))
                    .style(theme::scrollable_style(t)),
                row![
                    if !report.items.is_empty() {
                        Element::from(
                            button(
                                text(if sel_cnt == report.items.len() {
                                    l.t("Bỏ chọn tất cả", "Deselect All")
                                } else {
                                    l.t("Chọn tất cả", "Select All")
                                })
                                .size(12.0)
                                .font(INTER_MEDIUM),
                            )
                            .padding([7, 14])
                            .style(theme::ghost_pill_btn(t))
                            .on_press(Message::ToggleSelectAllLeftovers),
                        )
                    } else {
                        space::horizontal().width(Length::Fixed(0.0)).into()
                    },
                    space::horizontal(),
                    button(text(l.t("Đóng", "Close")).size(12.5).font(INTER_MEDIUM))
                        .padding([8, 16])
                        .style(theme::ghost_pill_btn(t))
                        .on_press(Message::CloseLeftoverModal),
                    if sel_cnt > 0 {
                        let clean_lbl = if sel_bytes > 0 {
                            format!(
                                "{} ({sel_cnt} · {})",
                                l.t("Dọn tàn dư đã chọn", "Clean Selected Leftovers"),
                                format_bytes(sel_bytes)
                            )
                        } else {
                            format!(
                                "{} ({sel_cnt})",
                                l.t("Dọn tàn dư đã chọn", "Clean Selected Leftovers")
                            )
                        };
                        Element::from(
                            button(text(clean_lbl).size(12.5).font(INTER_SEMIBOLD))
                                .padding([8, 18])
                                .style(theme::danger_cta_btn(t))
                                .on_press(Message::RequestCleanLeftovers),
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
        .style(theme::modal_card_style(t)),
    );

    Some(opaque(
        mouse_area(
            container(modal)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(theme::modal_backdrop_style(t)),
        )
        .on_press(Message::CloseLeftoverModal),
    ))
}
