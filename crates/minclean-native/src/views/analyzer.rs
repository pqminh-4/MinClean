use crate::app::{
    AnalyzerSort, AnalyzerViewMode, Message, MinCleanApp, VizMode, ANALYZER_SEARCH_ID,
};
use crate::i18n::{format_bytes, format_count, format_duration, format_unix_local};
use crate::icons;
use crate::theme::{
    self, bento_tile, category_color, cyan_graphic, cyan_text, violet_graphic, violet_text,
    DISPLAY_BOLD, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM,
};
use crate::views::components::loading_spinner;
use crate::viz::sunburst::branch_color_for_rank;
use crate::viz::{StudioSunburst, StudioTreemap};
use iced::border;
use iced::widget::{
    button, canvas, column, container, mouse_area, row, scrollable, space, text, text_input,
    Column, Id,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use minclean_core::scanner::arena::{ScanMode, FLAG_COMPRESSED, FLAG_DEV_ARTIFACT, FLAG_SPARSE};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let t = app.current_theme();
    let check_ink = if t.is_dark {
        Color::from_rgb(0.02, 0.05, 0.08)
    } else {
        Color::WHITE
    };

    if let Some(ref arena) = app.arena {
        let cur_id = app
            .current_node_id
            .min((arena.nodes.len().saturating_sub(1)) as u32);
        let breadcrumbs = arena.breadcrumbs(cur_id);
        let can_zoom_out = breadcrumbs.len() > 1;

        let matched_drive = if arena.is_drive_root() {
            app.drives
                .iter()
                .find(|d| arena.root_path.eq_ignore_ascii_case(&d.letter))
        } else {
            None
        };

        let parent_node = &arena.nodes[cur_id as usize];
        // P1 FIX: Display exact `parent_bytes` (0 B when empty!) — only use `.max(1)` for ratio division!
        let parent_bytes = parent_node.effective_size(app.use_logical);
        let parent_ratio_denom = parent_bytes.max(1);

        // === LEFT FOCAL BENTO HERO CARD: 120-TICK SUNBURST OR 2.5D CUSHION TREEMAP ===
        let viz_mapped: Element<'_, Message> = match app.viz_mode {
            VizMode::Sunburst => Element::from(
                canvas(StudioSunburst {
                    arena: arena.clone(),
                    root_id: cur_id,
                    use_logical: app.use_logical,
                    hovered_id: app.hovered_node_id,
                    lang: l,
                    drive_total_bytes: matched_drive.map(|d| d.total_bytes),
                    drive_free_bytes: matched_drive.map(|d| d.free_bytes),
                    can_zoom_out,
                    theme: t,
                })
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .map(Message::SunburstEvent),
            VizMode::Treemap => Element::from(
                canvas(StudioTreemap {
                    arena: arena.clone(),
                    root_id: cur_id,
                    use_logical: app.use_logical,
                    hovered_id: app.hovered_node_id,
                    theme: t,
                })
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .map(Message::TreemapEvent),
        };

        let is_sunburst = app.viz_mode == VizMode::Sunburst;
        let viz_switcher = container(
            row![
                button(
                    row![
                        icons::sunburst(
                            12.5,
                            if is_sunburst {
                                t.accent_text
                            } else {
                                t.text_secondary
                            }
                        ),
                        text("Sunburst").size(11.0).font(INTER_SEMIBOLD),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                )
                .padding([4, 10])
                .style(theme::drive_pill_btn(t, is_sunburst))
                .on_press(Message::SetVizMode(VizMode::Sunburst)),
                button(
                    row![
                        icons::treemap(
                            12.5,
                            if !is_sunburst {
                                t.accent_text
                            } else {
                                t.text_secondary
                            }
                        ),
                        text("2.5D Treemap").size(11.0).font(INTER_SEMIBOLD),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                )
                .padding([4, 10])
                .style(theme::drive_pill_btn(t, !is_sunburst))
                .on_press(Message::SetVizMode(VizMode::Treemap)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding(3)
        .style(theme::bento_segmented_track_style(t));

        // Top 3 Category Inset Bento Sub-Tiles inside the Left Hero Card
        let cat_labels: [(usize, &str, &str); 8] = [
            (3, "Video & Media", "Video & Media"),
            (6, "Ứng dụng", "Apps & Binaries"),
            (5, "Nén / ISO", "Archives & ISO"),
            (4, "Ảnh & 3D", "Images & Design"),
            (2, "Build / Cache", "Dev & Build"),
            (1, "Mã nguồn", "Source Code"),
            (7, "Tài liệu", "Docs & Data"),
            (8, "Khác", "Other"),
        ];
        let mut cat_ranked: Vec<(usize, &str, &str, u64)> = cat_labels
            .iter()
            .map(|&(idx, vi, en)| (idx, vi, en, arena.category_bytes[idx]))
            .filter(|x| x.3 > 0)
            .collect();
        cat_ranked.sort_unstable_by_key(|x| std::cmp::Reverse(x.3));

        let mut hero_sub_tiles = row![].spacing(10);
        for (idx, vi, en, bytes) in cat_ranked.iter().take(3) {
            let col = category_color(*idx as u8, t.is_dark);
            let dot = container(space::horizontal())
                .width(Length::Fixed(7.0))
                .height(Length::Fixed(7.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(col)),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            hero_sub_tiles = hero_sub_tiles.push(
                container(
                    column![
                        row![
                            dot,
                            text(l.t(vi, en))
                                .size(10.5)
                                .font(INTER_MEDIUM)
                                .color(t.text_secondary),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        text(format_bytes(*bytes))
                            .size(14.0)
                            .font(MONO_MEDIUM)
                            .color(t.accent_text),
                    ]
                    .spacing(4),
                )
                .width(Length::FillPortion(1))
                .padding([9, 12])
                .style(theme::bento_inset_tile_style(t)),
            );
        }

        let scan_kicker = if arena.scan_mode == ScanMode::NtfsMft {
            l.t(
                "PHÂN TÍCH Ổ ĐĨA 1 GIÂY NTFS $MFT",
                "1-SECOND NTFS $MFT STORAGE INTELLIGENCE",
            )
        } else {
            l.t(
                "PHÂN TÍCH ĐA LUỒNG WIN32 PARALLEL",
                "WIN32 PARALLEL STORAGE INTELLIGENCE",
            )
        };
        let hero_title = format!(
            "{} · {}",
            if is_sunburst {
                l.t("Sunburst 120-Vạch", "120-Tick Radial Sunburst")
            } else {
                l.t("Treemap 2.5D Cushion", "2.5D Cushion Treemap")
            },
            arena.root_path
        );

        let left_hero = container(
            column![
                row![
                    column![
                        text(scan_kicker)
                            .size(10.0)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                        text(hero_title)
                            .size(15.0)
                            .font(DISPLAY_BOLD)
                            .color(t.text_primary),
                    ]
                    .spacing(3),
                    space::horizontal(),
                    viz_switcher,
                    container(
                        text(format!(
                            "{} {} · {} {}",
                            format_count(parent_node.desc_files as u64),
                            l.t("tệp", "files"),
                            format_count(parent_node.desc_dirs as u64),
                            l.t("thư mục", "dirs")
                        ))
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text)
                    )
                    .padding([4, 9])
                    .style(theme::pill_badge_style(t, t.accent_from)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                container(viz_mapped)
                    .width(Length::Fill)
                    .height(Length::Fill),
                hero_sub_tiles,
            ]
            .spacing(10)
            .height(Length::Fill),
        )
        .width(Length::FillPortion(11))
        .height(Length::Fill)
        .padding(16)
        .style(theme::bento_hero_style(t));

        // === RIGHT COLUMN: KPI BENTO TILES + FOLDER / LARGEST FILES BREAKDOWN ===
        let scope_kpi = bento_tile(
            t,
            14,
            column![
                text(l.t("DUNG LƯỢNG PHẠM VI", "CURRENT SCOPE"))
                    .size(10.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_muted),
                text(format_bytes(parent_bytes))
                    .size(21.0)
                    .font(MONO_MEDIUM)
                    .color(t.ok_text),
                text(format!(
                    "{} · {}",
                    if arena.scan_mode == ScanMode::NtfsMft {
                        "NTFS $MFT"
                    } else {
                        "Win32 Parallel"
                    },
                    format_duration(arena.elapsed_ms)
                ))
                .size(10.5)
                .font(MONO_MEDIUM)
                .color(t.accent_text),
            ]
            .spacing(4),
        );

        let drive_kpi: Element<'_, Message> = if let Some(d) = matched_drive {
            let free_pct = (100.0 - d.used_percent).clamp(0.0, 100.0);
            let fill_p = (free_pct.round() as u16).clamp(3, 100);
            let empty_p = 100u16.saturating_sub(fill_p).max(1);
            let bar_from = if free_pct < 12.0 {
                t.danger
            } else {
                t.accent_from
            };
            let bar_to = if free_pct < 12.0 { t.warn } else { t.accent_to };
            let health_bar = container(
                row![
                    container(space::horizontal())
                        .width(Length::FillPortion(fill_p))
                        .height(Length::Fixed(5.0))
                        .style(theme::bento_progress_fill_style(bar_from, bar_to)),
                    space::horizontal().width(Length::FillPortion(empty_p)),
                ]
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fixed(5.0))
            .style(theme::progress_track_style(t));

            bento_tile(
                t,
                14,
                column![
                    row![
                        text(l.t("SỨC KHỎE Ổ ĐĨA", "DRIVE HEALTH"))
                            .size(10.0)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                        space::horizontal(),
                        text(format!(
                            "{} / {}",
                            format_bytes(d.free_bytes),
                            format_bytes(d.total_bytes)
                        ))
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_secondary),
                    ],
                    row![
                        text(format!("{free_pct:.0}%"))
                            .size(21.0)
                            .font(MONO_MEDIUM)
                            .color(t.text_primary),
                        text(l.t("trống", "free"))
                            .size(11.5)
                            .font(INTER_MEDIUM)
                            .color(t.text_secondary),
                    ]
                    .spacing(6)
                    .align_y(Alignment::End),
                    health_bar,
                ]
                .spacing(5),
            )
        } else {
            bento_tile(
                t,
                14,
                column![
                    text(l.t("THƯỚC ĐO DUNG LƯỢNG", "SIZE METRIC"))
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_muted),
                    text(if app.use_logical {
                        l.t("Logic (Gốc)", "Logical Size")
                    } else {
                        l.t("Thực tế (Đĩa)", "Allocated")
                    })
                    .size(19.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_primary),
                    text(format!(
                        "{} {} · {} {}",
                        format_count(parent_node.desc_files as u64),
                        l.t("tệp", "files"),
                        format_count(parent_node.desc_dirs as u64),
                        l.t("thư mục", "dirs")
                    ))
                    .size(10.5)
                    .color(t.text_secondary),
                ]
                .spacing(4),
            )
        };

        let right_kpis = row![
            container(scope_kpi).width(Length::FillPortion(1)),
            container(drive_kpi).width(Length::FillPortion(1)),
        ]
        .spacing(12);

        // Navigation buttons (Home + Up) + Scrollable Breadcrumbs + Rescan
        let mut crumb_row = row![].spacing(4).align_y(Alignment::Center);
        for (idx, bc) in breadcrumbs.iter().enumerate() {
            if idx > 0 {
                crumb_row = crumb_row.push(text("›").size(13).color(t.text_muted));
            }
            let is_last = idx + 1 == breadcrumbs.len();
            crumb_row = crumb_row.push(
                button(
                    text(bc.name.clone())
                        .size(12)
                        .font(if is_last {
                            INTER_SEMIBOLD
                        } else {
                            INTER_MEDIUM
                        })
                        .color(if is_last {
                            t.text_primary
                        } else {
                            t.text_secondary
                        }),
                )
                .padding([4, 8])
                .style(theme::row_hover_btn(t, is_last))
                .on_press(Message::NavigateNode(bc.id)),
            );
        }

        let top_bar = row![
            button(text("⌂").size(12.5).font(INTER_MEDIUM))
                .padding([4, 8])
                .style(theme::ghost_pill_btn(t))
                .on_press_maybe(can_zoom_out.then_some(Message::GoHomeNode)),
            button(text("↑").size(12.0).font(INTER_BOLD))
                .padding([4, 8])
                .style(theme::ghost_pill_btn(t))
                .on_press_maybe(can_zoom_out.then_some(Message::ZoomOut)),
            scrollable(crumb_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(3).scroller_width(3),
                ))
                .width(Length::Fill)
                .style(theme::scrollable_style(t)),
            button(
                row![
                    icons::refresh(12.5, t.accent_text),
                    text(l.t("Quét lại", "Rescan")).size(11).font(INTER_MEDIUM),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(theme::ghost_pill_btn(t))
            .on_press_maybe((!app.scanning).then_some(Message::RescanCurrent)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // View mode switcher (Folders | Largest Files) + Sort pills (with Asc/Desc arrow!) + Allocated/Logical
        let is_folders = app.analyzer_view_mode == AnalyzerViewMode::Folders;
        let sort_label = |base: &'static str, kind: AnalyzerSort| -> String {
            if app.analyzer_sort == kind {
                format!("{base} {}", app.analyzer_sort_dir.arrow())
            } else {
                base.to_string()
            }
        };

        let mode_and_sort_row = row![
            button(
                text(l.t("Thư mục", "Folders"))
                    .size(11.0)
                    .font(INTER_SEMIBOLD)
            )
            .padding([5, 10])
            .style(theme::drive_pill_btn(t, is_folders))
            .on_press(Message::SetAnalyzerViewMode(AnalyzerViewMode::Folders)),
            button(
                text(l.t("Tệp lớn nhất", "Largest Files"))
                    .size(11.0)
                    .font(INTER_SEMIBOLD)
            )
            .padding([5, 10])
            .style(theme::drive_pill_btn(t, !is_folders))
            .on_press(Message::SetAnalyzerViewMode(AnalyzerViewMode::LargestFiles)),
            space::horizontal(),
            button(
                text(sort_label(l.t("Dung lượng", "Size"), AnalyzerSort::Size))
                    .size(10.5)
                    .font(INTER_MEDIUM)
            )
            .padding([5, 8])
            .style(theme::drive_pill_btn(
                t,
                app.analyzer_sort == AnalyzerSort::Size
            ))
            .on_press(Message::SetAnalyzerSort(AnalyzerSort::Size)),
            button(
                text(sort_label(l.t("Tên", "Name"), AnalyzerSort::Name))
                    .size(10.5)
                    .font(INTER_MEDIUM)
            )
            .padding([5, 8])
            .style(theme::drive_pill_btn(
                t,
                app.analyzer_sort == AnalyzerSort::Name
            ))
            .on_press(Message::SetAnalyzerSort(AnalyzerSort::Name)),
            if is_folders {
                Element::from(
                    button(
                        text(sort_label(l.t("Số tệp", "Files"), AnalyzerSort::Files))
                            .size(10.5)
                            .font(INTER_MEDIUM),
                    )
                    .padding([5, 8])
                    .style(theme::drive_pill_btn(
                        t,
                        app.analyzer_sort == AnalyzerSort::Files,
                    ))
                    .on_press(Message::SetAnalyzerSort(AnalyzerSort::Files)),
                )
            } else {
                space::horizontal().width(Length::Fixed(0.0)).into()
            },
            button(
                text(if app.use_logical {
                    l.t("Gốc", "Logical")
                } else {
                    l.t("Đĩa", "Allocated")
                })
                .size(10.5)
                .font(MONO_MEDIUM),
            )
            .padding([5, 9])
            .style(theme::ghost_pill_btn(t))
            .on_press(Message::ToggleUseLogical),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        // Filter search input + clear `×` button
        let mut filter_row = row![text_input(
            l.t(
                "Lọc nhanh tệp / thư mục (Ctrl+F)...",
                "Filter files or folders (Ctrl+F)..."
            ),
            &app.analyzer_filter,
        )
        .id(Id::new(ANALYZER_SEARCH_ID))
        .on_input(Message::AnalyzerFilterChanged)
        .padding([6, 12])
        .size(12)
        .style(theme::input_style(t))
        .width(Length::Fill),]
        .spacing(6)
        .align_y(Alignment::Center);

        if !app.analyzer_filter.is_empty() {
            filter_row = filter_row.push(
                button(text("×").size(13.0).font(INTER_BOLD))
                    .padding([5, 9])
                    .style(theme::ghost_pill_btn(t))
                    .on_press(Message::AnalyzerFilterChanged(String::new())),
            );
        }

        // Cached visible rows (eliminates O(N log N) sorting on hover!)
        let visible = app.analyzer_visible_rows(arena, cur_id);
        let total_items = visible.len();
        let shown_count = total_items.min(app.analyzer_limit);
        let mut list_col = Column::new().spacing(2);

        if total_items == 0 {
            let empty_msg = if !app.analyzer_filter.trim().is_empty() {
                l.t(
                    "Không có tệp hoặc thư mục nào khớp bộ lọc.",
                    "No files or folders match your filter.",
                )
            } else {
                l.t(
                    "Thư mục này hiện đang trống.",
                    "This folder is currently empty.",
                )
            };
            list_col = list_col.push(
                container(
                    column![
                        icons::folder(32.0, t.text_muted),
                        text(empty_msg).size(12.5).color(t.text_secondary),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(32)
                .center_x(Length::Fill),
            );
        } else {
            for (rank, cid, sz) in visible.into_iter().take(app.analyzer_limit) {
                let cn = &arena.nodes[cid as usize];
                let raw_name = arena.node_name(cid);
                let display_name = if raw_name.chars().count() > 36 {
                    format!("{}…", raw_name.chars().take(35).collect::<String>())
                } else {
                    raw_name.to_string()
                };
                let is_dev = (cn.flags & FLAG_DEV_ARTIFACT) != 0;
                let is_compressed = (cn.flags & FLAG_COMPRESSED) != 0;
                let is_sparse = (cn.flags & FLAG_SPARSE) != 0;
                let dot_color = branch_color_for_rank(rank, is_dev, t);
                let frac = (sz as f32 / parent_ratio_denom as f32).clamp(0.0, 1.0);
                let is_hovered = app.hovered_node_id == Some(cid);
                let is_checked = app.analyzer_selected.contains(&cid);

                let select_cb = button(
                    container(if is_checked {
                        Element::from(icons::check(10.0, check_ink))
                    } else {
                        space::horizontal().into()
                    })
                    .width(Length::Fixed(15.0))
                    .height(Length::Fixed(15.0))
                    .center_x(Length::Fixed(15.0))
                    .center_y(Length::Fixed(15.0))
                    .style(theme::checkbox_style(
                        t,
                        is_checked,
                        t.accent_from,
                    )),
                )
                .padding([2, 2])
                .style(move |_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleAnalyzerSelect(cid));

                let dot = container(space::horizontal().width(Length::Fixed(8.0)))
                    .width(Length::Fixed(8.0))
                    .height(Length::Fixed(8.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dot_color)),
                        border: Border {
                            radius: border::Radius::from(999.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    });

                let bar_fill_portion =
                    ((frac * 1000.0).round() as u16).max(if sz > 0 { 8 } else { 0 });
                let bar_empty_portion = 1000u16.saturating_sub(bar_fill_portion).max(1);

                let micro_bar = container(
                    row![
                        container(space::horizontal())
                            .width(Length::FillPortion(bar_fill_portion.max(1)))
                            .height(Length::Fixed(3.5))
                            .style(move |_| container::Style {
                                background: Some(Background::Color(dot_color)),
                                border: Border {
                                    radius: border::Radius::from(999.0),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                        space::horizontal().width(Length::FillPortion(bar_empty_portion)),
                    ]
                    .width(Length::Fill),
                )
                .width(Length::Fill)
                .height(Length::Fixed(3.5))
                .style(theme::progress_track_style(t));

                let mut title_line = row![
                    dot,
                    text(display_name)
                        .size(12.5)
                        .font(INTER_MEDIUM)
                        .color(t.text_primary),
                ]
                .spacing(7)
                .align_y(Alignment::Center);

                if is_dev {
                    title_line = title_line.push(
                        container(text("DEV").size(8.5).font(MONO_MEDIUM).color(t.warn_text))
                            .padding([1, 5])
                            .style(theme::pill_badge_style(t, t.warn)),
                    );
                }
                if is_compressed {
                    title_line = title_line.push(
                        container(text("CMP").size(8.5).font(MONO_MEDIUM).color(t.accent_text))
                            .padding([1, 5])
                            .style(theme::pill_badge_style(t, t.accent_from)),
                    );
                }
                if is_sparse {
                    title_line = title_line.push(
                        container(text("SPR").size(8.5).font(MONO_MEDIUM).color(cyan_text(t)))
                            .padding([1, 5])
                            .style(theme::pill_badge_style(t, cyan_graphic(t))),
                    );
                }
                if cn.hardlink_count > 1 {
                    title_line = title_line.push(
                        container(
                            text(format!("×{}", cn.hardlink_count))
                                .size(8.5)
                                .font(MONO_MEDIUM)
                                .color(violet_text(t)),
                        )
                        .padding([1, 5])
                        .style(theme::pill_badge_style(t, violet_graphic(t))),
                    );
                }

                let meta_hint = if !is_folders {
                    let full = arena.full_path(cid);
                    let short_p = if full.chars().count() > 54 {
                        format!(
                            "…{}",
                            full.chars()
                                .skip(full.chars().count().saturating_sub(53))
                                .collect::<String>()
                        )
                    } else {
                        full
                    };
                    format!("{short_p} · {}", format_unix_local(cn.modified_ts))
                } else if cn.is_dir() {
                    format!(
                        "{} {} · {} {}",
                        format_count(cn.desc_files as u64),
                        l.t("tệp", "files"),
                        format_count(cn.desc_dirs as u64),
                        l.t("thư mục", "dirs")
                    )
                } else {
                    format_unix_local(cn.modified_ts)
                };

                let row_body = column![
                    row![
                        title_line,
                        space::horizontal(),
                        text(format_bytes(sz))
                            .size(12.0)
                            .font(MONO_MEDIUM)
                            .color(if is_hovered {
                                t.accent_text
                            } else {
                                t.text_primary
                            }),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        space::horizontal().width(Length::Fixed(15.0)),
                        text(meta_hint)
                            .size(9.5)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                    ],
                    row![space::horizontal().width(Length::Fixed(15.0)), micro_bar,]
                        .align_y(Alignment::Center),
                ]
                .spacing(4);

                let clickable = button(row_body)
                    .width(Length::Fill)
                    .padding([7, 8])
                    .style(theme::row_hover_btn(t, is_hovered || is_checked))
                    .on_press(if cn.is_dir() {
                        Message::NavigateNode(cid)
                    } else {
                        Message::OpenNodeContext(cid)
                    });

                let row_with_cb = row![select_cb, clickable]
                    .spacing(4)
                    .align_y(Alignment::Center);

                let interactive = mouse_area(row_with_cb)
                    .on_enter(Message::VizHover(Some(cid)))
                    .on_exit(Message::VizHover(None))
                    .on_right_press(Message::OpenNodeContext(cid));

                let divider = container(space::horizontal())
                    .width(Length::Fill)
                    .height(Length::Fixed(1.0))
                    .style(theme::subtle_divider_style(t));

                list_col = list_col.push(interactive).push(divider);
            }

            if total_items > shown_count {
                let remaining = total_items - shown_count;
                list_col = list_col.push(
                    container(
                        button(
                            text(format!(
                                "{} (+{} / {} {})",
                                l.t("Tải thêm mục", "Load More Items"),
                                remaining.min(120),
                                format_count(remaining as u64),
                                l.t("còn lại", "remaining")
                            ))
                            .size(11.5)
                            .font(INTER_MEDIUM),
                        )
                        .padding([7, 16])
                        .style(theme::ghost_pill_btn(t))
                        .on_press(Message::LoadMoreAnalyzer),
                    )
                    .width(Length::Fill)
                    .padding([10, 0])
                    .center_x(Length::Fill),
                );
            }
        }

        // Batch Multi-Select Action Bar (when user checks >= 1 item!)
        let batch_bar: Element<'_, Message> = if !app.analyzer_selected.is_empty() {
            let sel_bytes: u64 = app
                .analyzer_selected
                .iter()
                .filter_map(|&id| arena.nodes.get(id as usize))
                .map(|n| n.effective_size(app.use_logical))
                .sum();
            container(
                row![
                    text(format!(
                        "{} {} · {}",
                        app.analyzer_selected.len(),
                        l.t("đã chọn", "selected"),
                        format_bytes(sel_bytes)
                    ))
                    .size(11.0)
                    .font(MONO_MEDIUM)
                    .color(t.accent_text),
                    space::horizontal(),
                    button(text(l.t("Bỏ chọn", "Clear")).size(10.5).font(INTER_MEDIUM))
                        .padding([4, 9])
                        .style(theme::ghost_pill_btn(t))
                        .on_press(Message::ClearAnalyzerSelection),
                    button(text("Dry-Run").size(10.5).font(INTER_MEDIUM))
                        .padding([4, 9])
                        .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
                        .on_press(Message::PreviewAnalyzerBatchDryRun),
                    button(text("Recycle Bin").size(10.5).font(INTER_SEMIBOLD))
                        .padding([4, 10])
                        .style(theme::accent_soft_btn(t, t.warn, t.warn_text))
                        .on_press(Message::RequestDeleteAnalyzerBatch(false)),
                    button(
                        text(l.t("Xóa vĩnh viễn", "Permanent"))
                            .size(10.5)
                            .font(INTER_SEMIBOLD)
                    )
                    .padding([4, 10])
                    .style(theme::danger_cta_btn(t))
                    .on_press(Message::RequestDeleteAnalyzerBatch(true)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(theme::card_accent_style(t, t.accent_from))
            .into()
        } else {
            space::vertical().height(Length::Fixed(0.0)).into()
        };

        let footer_summary = row![
            text(format!(
                "{}/{} {} · {} {}",
                format_count(shown_count as u64),
                format_count(total_items as u64),
                l.t("mục", "items"),
                format_count(parent_node.desc_files as u64),
                l.t("tệp", "files")
            ))
            .size(11.0)
            .font(MONO_MEDIUM)
            .color(t.text_muted),
            space::horizontal(),
            button(
                row![
                    icons::sparkles(12.0, t.accent_text),
                    text(l.t("Dọn nhanh", "Smart Clean"))
                        .size(11.0)
                        .font(INTER_SEMIBOLD),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
            )
            .padding([4, 10])
            .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
            .on_press(Message::JumpQuickClean),
        ]
        .align_y(Alignment::Center);

        let breakdown_card = container(
            column![
                top_bar,
                mode_and_sort_row,
                filter_row,
                batch_bar,
                scrollable(list_col)
                    .height(Length::Fill)
                    .style(theme::scrollable_style(t)),
                footer_summary,
            ]
            .spacing(8)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(14)
        .style(theme::card_style(t));

        let right_stack = column![right_kpis, breakdown_card]
            .spacing(12)
            .width(Length::FillPortion(10))
            .height(Length::Fill);

        row![left_hero, right_stack]
            .spacing(14)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        // === SCANNING TELEMETRY BENTO HERO (with live phase & animated spinner) ===
        let (mode_label, phase_label, pct, status_txt) = if let Some(ref p) = app.scan_progress {
            let mode = if p.scan_mode == ScanMode::NtfsMft {
                "NTFS $MFT"
            } else {
                "Win32 Parallel"
            };
            let txt = format!(
                "{} {} · {} · {}",
                format_count(p.files_scanned),
                l.t("tệp đã đọc", "files indexed"),
                format_bytes(p.bytes_scanned),
                format_duration(p.elapsed_ms)
            );
            (mode, p.phase.clone(), p.percent.clamp(2.0, 100.0), txt)
        } else {
            let likely_mft = app.elevation.is_elevated
                && app
                    .scan_target
                    .as_deref()
                    .map(|target| target.trim().trim_end_matches('\\').len() == 2)
                    .unwrap_or(false);
            let init_txt = if likely_mft {
                l.t(
                    "Đang khởi tạo bộ đọc NTFS $MFT...",
                    "Initializing raw NTFS $MFT reader...",
                )
            } else {
                l.t(
                    "Đang khởi tạo bộ quét đa luồng Win32...",
                    "Initializing parallel Win32 scanner...",
                )
            };
            (
                if likely_mft {
                    "NTFS $MFT"
                } else {
                    "Win32 Parallel"
                },
                String::new(),
                4.0,
                init_txt.to_string(),
            )
        };

        let fill_p = (pct.round() as u16).clamp(2, 100);
        let empty_p = 100u16.saturating_sub(fill_p).max(1);
        let progress_bar = container(
            row![
                container(space::horizontal())
                    .width(Length::FillPortion(fill_p))
                    .height(Length::Fixed(6.0))
                    .style(theme::bento_progress_fill_style(t.accent_from, t.accent_to)),
                space::horizontal().width(Length::FillPortion(empty_p)),
            ]
            .width(Length::Fill),
        )
        .width(Length::Fixed(400.0))
        .height(Length::Fixed(6.0))
        .style(theme::progress_track_style(t));

        let badge_txt = if phase_label.is_empty() {
            format!("{mode_label} · {pct:.0}%")
        } else {
            format!("{mode_label} · {phase_label} · {pct:.0}%")
        };

        container(
            container(
                column![
                    loading_spinner(56.0, app.phase, t),
                    text(format!(
                        "{} {}",
                        l.t("Đang quét siêu tốc", "Scanning"),
                        app.scan_target.as_deref().unwrap_or("")
                    ))
                    .size(20)
                    .font(DISPLAY_BOLD)
                    .color(t.text_primary),
                    container(text(badge_txt).size(11).font(MONO_MEDIUM).color(t.ok_text))
                        .padding([3, 10])
                        .style(theme::pill_badge_style(t, t.ok)),
                    progress_bar,
                    text(status_txt)
                        .size(13)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text),
                    button(
                        text(l.t("Dừng quét (Esc)", "Cancel Scan (Esc)"))
                            .size(12.5)
                            .font(INTER_MEDIUM),
                    )
                    .padding([8, 18])
                    .style(theme::accent_soft_btn(t, t.danger, t.danger_text))
                    .on_press(Message::CancelScan),
                ]
                .spacing(13)
                .align_x(Alignment::Center),
            )
            .padding(28)
            .style(theme::bento_hero_style(t)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    }
}
