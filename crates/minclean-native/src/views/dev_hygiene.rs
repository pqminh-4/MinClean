use crate::app::{DevSubTab, Message, MinCleanApp, DEV_SEARCH_ID};
use crate::i18n::{days_since, format_bytes, format_count};
use crate::icons;
use crate::theme::{
    self, bento_tile, cyan_text, DISPLAY_BOLD, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD,
    MONO_MEDIUM,
};
use crate::views::components::suggested_cli_for_readonly_cache;
use iced::widget::{
    button, column, container, row, scrollable, space, text, text_input, Column, Id,
};
use iced::{Alignment, Color, Element, Length, Padding};
use std::collections::BTreeSet;

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let t = app.current_theme();
    let check_ink = if t.is_dark {
        Color::from_rgb(0.02, 0.05, 0.08)
    } else {
        Color::WHITE
    };

    let filtered_artifacts = app.filtered_dev_artifacts();
    let filtered_caches = app.filtered_dev_global_caches();

    // P1 FIX: Count ONLY genuinely cleanable targets for GlobalCaches KPI so count & bytes always match!
    let cleanable_caches_count = filtered_caches.iter().filter(|c| !c.read_only_info).count();
    let visible_total_bytes: u64 = match app.dev_subtab {
        DevSubTab::Projects => filtered_artifacts.iter().map(|a| a.size_bytes).sum(),
        DevSubTab::GlobalCaches => filtered_caches
            .iter()
            .filter(|c| !c.read_only_info)
            .map(|c| c.size_bytes)
            .sum(),
    };
    let visible_cleanable_count = match app.dev_subtab {
        DevSubTab::Projects => filtered_artifacts.len(),
        DevSubTab::GlobalCaches => cleanable_caches_count,
    };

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
            for g in &filtered_caches {
                if !g.read_only_info && app.dev_selected.contains(&g.path) {
                    c += 1;
                    b = b.saturating_add(g.size_bytes);
                }
            }
            (c, b)
        }
    };
    let all_selected = visible_cleanable_count > 0 && selected_count == visible_cleanable_count;

    // Collect distinct ecosystems for filter pills
    let ecosystems: Vec<String> = {
        let mut set = BTreeSet::new();
        match app.dev_subtab {
            DevSubTab::Projects => {
                for a in &app.dev_artifacts {
                    set.insert(a.ecosystem.clone());
                }
            }
            DevSubTab::GlobalCaches => {
                for c in &app.dev_global_caches {
                    set.insert(c.ecosystem.clone());
                }
            }
        }
        set.into_iter().collect()
    };

    let mut action_row = row![].spacing(8).align_y(Alignment::Center);
    if app.dev_subtab == DevSubTab::GlobalCaches {
        action_row = action_row.push(
            button(
                row![
                    icons::refresh(13.5, t.accent_text),
                    text(if app.dev_global_scanning {
                        l.t("Đang làm mới...", "Refreshing...")
                    } else {
                        l.t("Quét lại Global Caches", "Refresh Global Caches")
                    })
                    .size(11.5)
                    .font(INTER_SEMIBOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 13])
            .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
            .on_press_maybe((!app.dev_global_scanning).then_some(Message::RefreshGlobalDevCaches)),
        );
    } else {
        if app.arena.is_some() {
            action_row = action_row.push(
                button(
                    row![
                        icons::zap(13.5, t.accent_text),
                        text(l.t("Quét từ MFT", "MFT Scan"))
                            .size(11.5)
                            .font(INTER_SEMIBOLD),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([7, 12])
                .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
                .on_press_maybe((!app.dev_scanning).then_some(Message::ScanDevProjects(true))),
            );
        }
        action_row = action_row.push(
            button(
                row![
                    icons::refresh(13.5, t.warn_text),
                    text(if app.dev_scanning {
                        l.t("Đang quét...", "Scanning...")
                    } else {
                        l.t("Quét dự án Dev", "Scan Dev Projects")
                    })
                    .size(11.5)
                    .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 12])
            .style(theme::ghost_pill_btn(t))
            .on_press_maybe((!app.dev_scanning).then_some(Message::ScanDevProjects(false))),
        );
    }

    let hero_header = container(
        row![
            column![
                text(l.t(
                    "XÁC THỰC MANIFEST DỰ ÁN LẬP TRÌNH",
                    "MANIFEST-VERIFIED DEVELOPER HYGIENE"
                ))
                .size(10.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
                text(l.t("Dọn Dự án Lập trình (Dev Hygiene)", "Developer Hygiene"))
                    .size(16.5)
                    .font(DISPLAY_BOLD)
                    .color(t.text_primary),
                text(l.t(
                    "node_modules, target/, .next, .venv, .mypy_cache, bin/obj, Flutter, CMake & Global Caches",
                    "node_modules, target/, .next, .venv, .mypy_cache, bin/obj, Flutter, CMake & global caches"
                ))
                .size(11.5)
                .color(t.text_secondary),
            ]
            .spacing(3)
            .width(Length::Fill),
            action_row,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::FillPortion(14))
    .padding(16)
    .style(theme::bento_hero_style(t));

    let kpi_tile = container(bento_tile(
        t,
        14,
        column![
            text(l.t("CÓ THỂ THU HỒI (DEV)", "DEV RECLAIMABLE"))
                .size(10.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
            text(format_bytes(visible_total_bytes))
                .size(22.0)
                .font(MONO_MEDIUM)
                .color(t.warn_text),
            text(format!(
                "{} {} · {} {}",
                visible_cleanable_count,
                l.t("mục dọn được", "cleanable"),
                selected_count,
                l.t("đã chọn", "selected")
            ))
            .size(10.5)
            .font(MONO_MEDIUM)
            .color(t.text_secondary),
        ]
        .spacing(4),
    ))
    .width(Length::FillPortion(6));

    let top_bento_row = row![hero_header, kpi_tile].spacing(12);

    // Horizontally scrollable Workspaces Bento Card
    let mut roots_row = row![text(l.t("Thư mục mã nguồn:", "Workspaces:"))
        .size(11.5)
        .font(INTER_MEDIUM)
        .color(t.text_secondary),]
    .spacing(8)
    .align_y(Alignment::Center);

    for r in &app.dev_roots {
        roots_row = roots_row.push(
            container(
                row![
                    text(r.clone())
                        .size(11.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_primary),
                    button(text("×").size(12).color(t.text_muted))
                        .padding([0, 4])
                        .style(theme::icon_action_btn(t, true))
                        .on_press(Message::RemoveDevRoot(r.clone())),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(theme::bento_inset_tile_style(t)),
        );
    }

    let roots_bar = container(
        row![
            scrollable(roots_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(3).scroller_width(3),
                ))
                .width(Length::Fill)
                .style(theme::scrollable_style(t)),
            button(
                row![
                    icons::folder(13.0, t.warn_text),
                    text(l.t("+ Thêm thư mục", "+ Add Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(theme::accent_soft_btn(t, t.warn, t.warn_text))
            .on_press(Message::PickDevRoot),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 14])
    .style(theme::card_style(t));

    // P1 FIX: Split Subbar into 2 clean non-overflowing rows at 1040×660!
    let mut subbar_top = row![
        button(
            text(format!(
                "{} ({})",
                l.t("Thư mục Build Dự án", "Project Artifacts"),
                filtered_artifacts.len()
            ))
            .size(11.5)
            .font(INTER_SEMIBOLD)
        )
        .padding([6, 12])
        .style(theme::drive_pill_btn(
            t,
            app.dev_subtab == DevSubTab::Projects
        ))
        .on_press(Message::SetDevSubTab(DevSubTab::Projects)),
        button(
            text(format!(
                "{} ({})",
                l.t("Cache Gói Toàn cục", "Global Package Caches"),
                filtered_caches.len()
            ))
            .size(11.5)
            .font(INTER_SEMIBOLD)
        )
        .padding([6, 12])
        .style(theme::drive_pill_btn(
            t,
            app.dev_subtab == DevSubTab::GlobalCaches
        ))
        .on_press(Message::SetDevSubTab(DevSubTab::GlobalCaches)),
        space::horizontal(),
        button(
            text(if app.dev_permanent {
                l.t("Chế độ: Xóa vĩnh viễn", "Mode: Permanent")
            } else {
                l.t("Chế độ: Recycle Bin", "Mode: Recycle Bin")
            })
            .size(11.0)
            .font(INTER_MEDIUM)
            .color(if app.dev_permanent {
                t.danger_text
            } else {
                t.ok_text
            }),
        )
        .padding([5, 10])
        .style(theme::ghost_pill_btn(t))
        .on_press(Message::ToggleDevPermanent),
    ]
    .spacing(7)
    .align_y(Alignment::Center);

    if visible_cleanable_count > 0 {
        subbar_top = subbar_top.push(
            button(
                text(if all_selected {
                    l.t("Bỏ chọn tất cả", "Deselect All")
                } else {
                    l.t("Chọn tất cả", "Select All")
                })
                .size(11.0)
                .font(INTER_MEDIUM),
            )
            .padding([5, 11])
            .style(theme::ghost_pill_btn(t))
            .on_press(Message::ToggleSelectAllDev),
        );
    }

    // Row 2: Search input + Stale days (for Projects) + Ecosystem pills
    let mut filter_pills = row![].spacing(5).align_y(Alignment::Center);
    if app.dev_subtab == DevSubTab::Projects {
        for (days, vi, en) in [
            (0u64, "Mọi tuổi", "All Ages"),
            (7, "> 7 ngày", "> 7d"),
            (14, "> 14 ngày", "> 14d"),
            (30, "> 30 ngày", "> 30d"),
        ] {
            filter_pills = filter_pills.push(
                button(text(l.t(vi, en)).size(10.5).font(INTER_MEDIUM))
                    .padding([4, 8])
                    .style(theme::drive_pill_btn(t, app.dev_stale_days == days))
                    .on_press(Message::SetDevStaleDays(days)),
            );
        }
    }
    if ecosystems.len() > 1 {
        filter_pills = filter_pills.push(
            button(text(l.t("Mọi hệ", "All Eco")).size(10.5).font(INTER_MEDIUM))
                .padding([4, 8])
                .style(theme::drive_pill_btn(t, app.dev_eco_filter.is_none()))
                .on_press(Message::SetDevEcoFilter(None)),
        );
        for eco in ecosystems {
            let active = app.dev_eco_filter.as_deref() == Some(eco.as_str());
            filter_pills = filter_pills.push(
                button(text(eco.clone()).size(10.5).font(INTER_MEDIUM))
                    .padding([4, 8])
                    .style(theme::drive_pill_btn(t, active))
                    .on_press(Message::SetDevEcoFilter(if active {
                        None
                    } else {
                        Some(eco)
                    })),
            );
        }
    }

    let mut search_bar = row![text_input(
        l.t(
            "Lọc tên dự án, đường dẫn hoặc hệ sinh thái (Ctrl+F)...",
            "Filter projects, paths or ecosystems (Ctrl+F)..."
        ),
        &app.dev_search,
    )
    .id(Id::new(DEV_SEARCH_ID))
    .on_input(Message::SetDevSearch)
    .padding([5, 11])
    .size(11.5)
    .style(theme::input_style(t))
    .width(Length::Fixed(270.0)),]
    .spacing(6)
    .align_y(Alignment::Center);

    if !app.dev_search.is_empty() {
        search_bar = search_bar.push(
            button(text("×").size(12.0).font(INTER_BOLD))
                .padding([4, 8])
                .style(theme::ghost_pill_btn(t))
                .on_press(Message::SetDevSearch(String::new())),
        );
    }

    let subbar_bottom = row![
        search_bar,
        scrollable(filter_pills)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(2).scroller_width(2),
            ))
            .width(Length::Fill)
            .style(theme::scrollable_style(t)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let subbar = container(column![subbar_top, subbar_bottom].spacing(8))
        .width(Length::Fill)
        .padding([8, 12])
        .style(theme::card_style(t));

    // Main List Body
    let list_body: Element<'_, Message> = match app.dev_subtab {
        DevSubTab::Projects => {
            if filtered_artifacts.is_empty() {
                container(
                    container(
                        column![
                            icons::terminal(40.0, t.warn),
                            text(if app.dev_scanning {
                                l.t(
                                    "Đang quét các thư mục build dự án...",
                                    "Scanning project build artifacts..."
                                )
                            } else if !app.dev_artifacts.is_empty() {
                                l.t(
                                    "Không có thư mục build nào khớp bộ lọc hiện tại.",
                                    "No build artifacts match the current search/filter."
                                )
                            } else {
                                l.t(
                                    "Chưa tìm thấy thư mục build thừa. Thêm thư mục mã nguồn hoặc dùng \"Quét từ MFT\".",
                                    "No build artifacts found yet. Add workspace folders or click \"MFT Scan\"."
                                )
                            })
                            .size(13.0)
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
                let max_sz = filtered_artifacts
                    .iter()
                    .map(|a| a.size_bytes)
                    .max()
                    .unwrap_or(1)
                    .max(1);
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
                        Element::from(icons::check(11.5, check_ink))
                    } else {
                        space::horizontal().into()
                    })
                    .width(Length::Fixed(18.0))
                    .height(Length::Fixed(18.0))
                    .center_x(Length::Fixed(18.0))
                    .center_y(Length::Fixed(18.0))
                    .style(theme::checkbox_style(t, checked, t.warn));

                    let ratio = (art.size_bytes as f64 / max_sz as f64).clamp(0.0, 1.0) as f32;
                    let fill_p = ((ratio * 1000.0).round() as u16).max(20);
                    let empty_p = 1000u16.saturating_sub(fill_p).max(1);
                    let weight_bar = container(
                        row![
                            container(space::horizontal())
                                .width(Length::FillPortion(fill_p))
                                .height(Length::Fixed(4.0))
                                .style(theme::bento_progress_fill_style(t.warn, t.accent_from)),
                            space::horizontal().width(Length::FillPortion(empty_p)),
                        ]
                        .width(Length::Fill),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(4.0))
                    .style(theme::progress_track_style(t));

                    let select_btn = button(
                        column![
                            row![
                                check_box,
                                column![
                                    row![
                                        text(art.project_name.clone())
                                            .size(13.0)
                                            .font(INTER_SEMIBOLD)
                                            .color(t.text_primary),
                                        container(
                                            text(art.artifact_kind.clone())
                                                .size(10.0)
                                                .font(MONO_MEDIUM)
                                                .color(t.warn_text)
                                        )
                                        .padding([1, 7])
                                        .style(theme::pill_badge_style(t, t.warn)),
                                        container(
                                            text(art.ecosystem.clone())
                                                .size(10.0)
                                                .font(INTER_MEDIUM)
                                                .color(t.text_secondary)
                                        )
                                        .padding([1, 7])
                                        .style(theme::pill_badge_style(t, t.text_muted)),
                                        row![
                                            icons::shield(11.0, t.ok_text),
                                            text(art.manifest_file.clone())
                                                .size(10.0)
                                                .font(MONO_MEDIUM)
                                                .color(t.ok_text),
                                        ]
                                        .spacing(4)
                                        .align_y(Alignment::Center),
                                    ]
                                    .spacing(7)
                                    .align_y(Alignment::Center),
                                    text(art.artifact_path.clone())
                                        .size(10.5)
                                        .font(MONO_MEDIUM)
                                        .color(t.text_muted),
                                ]
                                .spacing(3)
                                .width(Length::Fill),
                                column![
                                    text(age_txt).size(10.5).color(t.text_secondary),
                                    text(format!(
                                        "{} {}",
                                        format_count(art.file_count),
                                        l.t("tệp", "files")
                                    ))
                                    .size(10.0)
                                    .font(MONO_MEDIUM)
                                    .color(t.text_muted),
                                ]
                                .align_x(Alignment::End)
                                .spacing(2),
                                text(format_bytes(art.size_bytes))
                                    .size(13.5)
                                    .font(MONO_MEDIUM)
                                    .color(t.warn_text)
                                    .width(Length::Fixed(86.0)),
                            ]
                            .spacing(12)
                            .align_y(Alignment::Center),
                            weight_bar,
                        ]
                        .spacing(7),
                    )
                    .width(Length::Fill)
                    .padding([11, 14])
                    .style(move |_, _| button::Style {
                        background: None,
                        text_color: t.text_primary,
                        ..Default::default()
                    })
                    .on_press(Message::ToggleDevSelect(art.artifact_path.clone()));

                    let open_btn = button(icons::external(14.0, t.text_secondary))
                        .padding(7)
                        .style(theme::icon_action_btn(t, false))
                        .on_press(Message::OpenInExplorer(art.project_root.clone()));

                    let card = container(
                        row![select_btn, open_btn]
                            .spacing(6)
                            .padding(Padding {
                                top: 0.0,
                                right: 10.0,
                                bottom: 0.0,
                                left: 0.0,
                            })
                            .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .style(theme::selectable_card_style(t, checked, t.warn));

                    col = col.push(card);
                }
                scrollable(col.padding([0, 4]))
                    .height(Length::Fill)
                    .style(theme::scrollable_style(t))
                    .into()
            }
        }
        DevSubTab::GlobalCaches => {
            if filtered_caches.is_empty() {
                container(
                    container(
                        column![
                            icons::check(38.0, t.ok),
                            text(if !app.dev_global_caches.is_empty() {
                                l.t(
                                    "Không có Global Cache nào khớp bộ lọc hiện tại.",
                                    "No global caches match the current search/filter."
                                )
                            } else {
                                l.t(
                                    "Không phát hiện Global Package Cache nào đang chiếm dung lượng.",
                                    "No global package caches occupying space detected."
                                )
                            })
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
                let max_sz = filtered_caches
                    .iter()
                    .map(|c| c.size_bytes)
                    .max()
                    .unwrap_or(1)
                    .max(1);
                let mut col = Column::new().spacing(8);
                for c in filtered_caches {
                    let checked = !c.read_only_info && app.dev_selected.contains(&c.path);
                    let note = match l {
                        crate::i18n::Lang::Vi => &c.note_vi,
                        crate::i18n::Lang::En => &c.note_en,
                    };
                    let check_el: Element<'_, Message> = if c.read_only_info {
                        icons::shield(16.0, t.accent_text).into()
                    } else {
                        container(if checked {
                            Element::from(icons::check(11.5, check_ink))
                        } else {
                            space::horizontal().into()
                        })
                        .width(Length::Fixed(18.0))
                        .height(Length::Fixed(18.0))
                        .center_x(Length::Fixed(18.0))
                        .center_y(Length::Fixed(18.0))
                        .style(theme::checkbox_style(t, checked, t.warn))
                        .into()
                    };

                    let ratio = (c.size_bytes as f64 / max_sz as f64).clamp(0.0, 1.0) as f32;
                    let fill_p = if c.size_bytes > 0 {
                        ((ratio * 1000.0).round() as u16).max(20)
                    } else {
                        0
                    };
                    let empty_p = 1000u16.saturating_sub(fill_p).max(1);
                    let weight_bar = container(if fill_p > 0 {
                        row![
                            container(space::horizontal())
                                .width(Length::FillPortion(fill_p))
                                .height(Length::Fixed(4.0))
                                .style(theme::bento_progress_fill_style(
                                    t.accent_from,
                                    t.accent_to
                                )),
                            space::horizontal().width(Length::FillPortion(empty_p)),
                        ]
                        .width(Length::Fill)
                    } else {
                        row![space::horizontal().width(Length::Fill)]
                    })
                    .width(Length::Fill)
                    .height(Length::Fixed(4.0))
                    .style(theme::progress_track_style(t));

                    let mut title_row = row![
                        text(c.name.clone())
                            .size(13.0)
                            .font(INTER_SEMIBOLD)
                            .color(t.text_primary),
                        container(
                            text(c.ecosystem.clone())
                                .size(10.0)
                                .font(INTER_MEDIUM)
                                .color(cyan_text(t))
                        )
                        .padding([1, 7])
                        .style(theme::pill_badge_style(t, t.accent_lobe3)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center);

                    if c.read_only_info {
                        title_row = title_row.push(
                            container(
                                text(l.t("CHỈ XEM / CLI", "TELEMETRY ONLY"))
                                    .size(9.0)
                                    .font(MONO_MEDIUM)
                                    .color(t.text_secondary),
                            )
                            .padding([1, 6])
                            .style(theme::pill_badge_style(t, t.text_muted)),
                        );
                    }

                    let select_btn = button(
                        column![
                            row![
                                check_el,
                                column![
                                    title_row,
                                    text(note.clone()).size(11.0).color(t.text_secondary),
                                    text(c.path.clone())
                                        .size(10.5)
                                        .font(MONO_MEDIUM)
                                        .color(t.text_muted),
                                ]
                                .spacing(3)
                                .width(Length::Fill),
                                column![
                                    text(format_bytes(c.size_bytes))
                                        .size(13.5)
                                        .font(MONO_MEDIUM)
                                        .color(if c.read_only_info {
                                            t.text_secondary
                                        } else {
                                            t.ok_text
                                        }),
                                    text(format!(
                                        "{} {}",
                                        format_count(c.file_count),
                                        l.t("tệp", "files")
                                    ))
                                    .size(10.0)
                                    .font(MONO_MEDIUM)
                                    .color(t.text_muted),
                                ]
                                .align_x(Alignment::End),
                            ]
                            .spacing(12)
                            .align_y(Alignment::Center),
                            weight_bar,
                        ]
                        .spacing(7),
                    )
                    .width(Length::Fill)
                    .padding([11, 14])
                    .style(move |_, _| button::Style {
                        background: None,
                        text_color: t.text_primary,
                        ..Default::default()
                    })
                    .on_press_maybe(
                        (!c.read_only_info).then(|| Message::ToggleDevSelect(c.path.clone())),
                    );

                    // P3: Copy CLI command button for read-only Docker / WSL2 / Conda telemetry
                    let cli_btn: Element<'_, Message> = if c.read_only_info {
                        if let Some(cmd) = suggested_cli_for_readonly_cache(&c.id, &c.name, &c.path)
                        {
                            button(
                                text(l.t("Chép lệnh CLI", "Copy CLI"))
                                    .size(10.5)
                                    .font(MONO_MEDIUM),
                            )
                            .padding([6, 10])
                            .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
                            .on_press(Message::CopyCliCommand(cmd.to_string()))
                            .into()
                        } else {
                            space::horizontal().width(Length::Fixed(0.0)).into()
                        }
                    } else {
                        space::horizontal().width(Length::Fixed(0.0)).into()
                    };

                    let open_btn = button(icons::external(14.0, t.text_secondary))
                        .padding(7)
                        .style(theme::icon_action_btn(t, false))
                        .on_press(Message::OpenInExplorer(c.path.clone()));

                    let card = container(
                        row![select_btn, cli_btn, open_btn]
                            .spacing(6)
                            .padding(Padding {
                                top: 0.0,
                                right: 10.0,
                                bottom: 0.0,
                                left: 0.0,
                            })
                            .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .style(theme::selectable_card_style(t, checked, t.warn));

                    col = col.push(card);
                }
                scrollable(col.padding([0, 4]))
                    .height(Length::Fill)
                    .style(theme::scrollable_style(t))
                    .into()
            }
        }
    };

    let mut page = column![top_bento_row, roots_bar, subbar, list_body]
        .spacing(12)
        .height(Length::Fill);

    if selected_count > 0 {
        let action_bar = container(
            row![
                icons::shield(14.0, t.ok_text),
                text(format!(
                    "{} {} · {}",
                    selected_count,
                    l.t("mục đã chọn", "selected"),
                    format_bytes(selected_bytes)
                ))
                .size(12.0)
                .font(MONO_MEDIUM)
                .color(t.text_primary),
                space::horizontal(),
                button(
                    text(l.t("Xem trước Dry-Run", "Dry-Run Preview"))
                        .size(11.5)
                        .font(INTER_SEMIBOLD)
                )
                .padding([8, 14])
                .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
                .on_press(Message::PreviewCleanDev),
                button(
                    row![
                        icons::sparkles(
                            14.5,
                            if app.dev_permanent {
                                Color::WHITE
                            } else {
                                t.text_on_accent
                            }
                        ),
                        text(format!(
                            "{} ({})",
                            l.t("Dọn thư mục đã chọn", "Clean Artifacts"),
                            format_bytes(selected_bytes)
                        ))
                        .size(12.0)
                        .font(INTER_BOLD),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center)
                )
                .padding([9, 20])
                .style(move |th, st| {
                    if app.dev_permanent {
                        theme::danger_cta_btn(t)(th, st)
                    } else {
                        theme::cta_btn(t)(th, st)
                    }
                })
                .on_press(Message::RequestCleanDev),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 16])
        .style(theme::bento_safety_card_style(t));

        page = page.push(action_bar);
    }

    page.into()
}
