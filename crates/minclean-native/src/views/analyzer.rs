use crate::app::{AnalyzerSort, Message, MinCleanApp, NavTab, VizMode};
use crate::i18n::{format_bytes, format_count, format_duration};
use crate::icons;
use crate::theme::{
    self, bento_tile, category_color, cyan_graphic, cyan_text, violet_graphic, violet_text,
    DISPLAY_BOLD, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM,
};
use crate::viz::sunburst::branch_color_for_rank;
use crate::viz::{OverviewRing, OverviewSunburst, StudioSunburst, StudioTreemap};
use iced::border;
use iced::widget::{
    button, canvas, column, container, mouse_area, row, scrollable, space, text, text_input, Column,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use minclean_core::cleaner::CleanerCategory;
use minclean_core::scanner::arena::{ScanMode, FLAG_DEV_ARTIFACT};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let t = app.current_theme();

    if let Some(ref arena) = app.arena {
        let cur_id = app
            .current_node_id
            .min((arena.nodes.len().saturating_sub(1)) as u32);
        let breadcrumbs = arena.breadcrumbs(cur_id);
        let can_zoom_out = breadcrumbs.len() > 1;

        // Only attach full drive total/free capacity when scanning an actual drive root (not a subfolder!)
        let matched_drive = if arena.is_drive_root() {
            app.drives
                .iter()
                .find(|d| arena.root_path.eq_ignore_ascii_case(&d.letter))
        } else {
            None
        };

        let parent_node = &arena.nodes[cur_id as usize];
        let parent_total = parent_node.effective_size(app.use_logical).max(1);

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
                            "{} {}",
                            format_count(parent_node.desc_files as u64),
                            l.t("tệp", "files")
                        ))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text)
                    )
                    .padding([4, 10])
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

        // === RIGHT COLUMN: KPI BENTO TILES + FOLDER BREAKDOWN BENTO CARD ===
        let scope_kpi = bento_tile(
            t,
            14,
            column![
                text(l.t("DUNG LƯỢNG PHẠM VI", "CURRENT SCOPE"))
                    .size(10.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_muted),
                text(format_bytes(parent_total))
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
            let bar_to = if free_pct < 12.0 {
                t.warn
            } else {
                t.accent_to
            };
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
                        "{} {}",
                        format_count(parent_node.desc_files as u64),
                        l.t("tệp được lập chỉ mục", "indexed files")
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

        // Scrollable breadcrumb strip + Refresh button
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
        .spacing(8)
        .align_y(Alignment::Center);

        // Filter input + Sort pills + Allocated/Logical switch
        let controls_row = row![
            text_input(
                l.t("Lọc nhanh tệp / thư mục...", "Filter files or folders..."),
                &app.analyzer_filter,
            )
            .on_input(Message::AnalyzerFilterChanged)
            .padding([7, 12])
            .size(12)
            .style(theme::input_style(t))
            .width(Length::Fill),
            button(text(l.t("Dung lượng", "Size")).size(11).font(INTER_MEDIUM))
                .padding([6, 9])
                .style(theme::drive_pill_btn(
                    t,
                    app.analyzer_sort == AnalyzerSort::Size
                ))
                .on_press(Message::SetAnalyzerSort(AnalyzerSort::Size)),
            button(text(l.t("Tên", "Name")).size(11).font(INTER_MEDIUM))
                .padding([6, 9])
                .style(theme::drive_pill_btn(
                    t,
                    app.analyzer_sort == AnalyzerSort::Name
                ))
                .on_press(Message::SetAnalyzerSort(AnalyzerSort::Name)),
            button(text(l.t("Số tệp", "Files")).size(11).font(INTER_MEDIUM))
                .padding([6, 9])
                .style(theme::drive_pill_btn(
                    t,
                    app.analyzer_sort == AnalyzerSort::Files
                ))
                .on_press(Message::SetAnalyzerSort(AnalyzerSort::Files)),
            button(
                text(if app.use_logical {
                    l.t("Gốc", "Logical")
                } else {
                    l.t("Đĩa", "Allocated")
                })
                .size(11)
                .font(MONO_MEDIUM),
            )
            .padding([6, 10])
            .style(theme::ghost_pill_btn(t))
            .on_press(Message::ToggleUseLogical),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Preserve original size-descending rank so dot colors ALWAYS match Sunburst wedges!
        let children = arena.children_of(cur_id);
        let mut ranked: Vec<(u32, u64)> = children
            .iter()
            .copied()
            .filter_map(|cid| {
                let cn = arena.nodes.get(cid as usize)?;
                if cn.is_deleted() {
                    return None;
                }
                Some((cid, cn.effective_size(app.use_logical)))
            })
            .collect();
        if app.use_logical {
            ranked.sort_unstable_by_key(|&(_, sz)| std::cmp::Reverse(sz));
        }

        let filter_lower = app.analyzer_filter.trim().to_ascii_lowercase();
        let mut visible: Vec<(usize, u32, u64)> = ranked
            .into_iter()
            .enumerate()
            .filter(|&(_, (cid, _))| {
                filter_lower.is_empty()
                    || arena
                        .node_name(cid)
                        .to_ascii_lowercase()
                        .contains(&filter_lower)
            })
            .map(|(rank, (cid, sz))| (rank, cid, sz))
            .collect();

        match app.analyzer_sort {
            AnalyzerSort::Size => {}
            AnalyzerSort::Name => {
                visible.sort_unstable_by(|a, b| {
                    arena
                        .node_name(a.1)
                        .to_ascii_lowercase()
                        .cmp(&arena.node_name(b.1).to_ascii_lowercase())
                });
            }
            AnalyzerSort::Files => {
                visible.sort_unstable_by_key(|a| {
                    let n = &arena.nodes[a.1 as usize];
                    std::cmp::Reverse(if n.is_dir() { n.desc_files } else { 1 })
                });
            }
        }

        let total_items = visible.len();
        let shown_count = total_items.min(app.analyzer_limit);
        let mut list_col = Column::new().spacing(2);

        for (rank, cid, sz) in visible.into_iter().take(app.analyzer_limit) {
            let cn = &arena.nodes[cid as usize];
            let raw_name = arena.node_name(cid);
            let display_name = if raw_name.chars().count() > 38 {
                format!("{}…", raw_name.chars().take(37).collect::<String>())
            } else {
                raw_name.to_string()
            };
            let is_dev = (cn.flags & FLAG_DEV_ARTIFACT) != 0;
            let dot_color = branch_color_for_rank(rank, is_dev, t);
            let frac = (sz as f32 / parent_total as f32).clamp(0.0, 1.0);
            let is_hovered = app.hovered_node_id == Some(cid);

            let dot = container(space::horizontal().width(Length::Fixed(8.5)))
                .width(Length::Fixed(8.5))
                .height(Length::Fixed(8.5))
                .style(move |_| container::Style {
                    background: Some(Background::Color(dot_color)),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });

            let bar_fill_portion = ((frac * 1000.0).round() as u16).max(if sz > 0 { 8 } else { 0 });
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
            .spacing(9)
            .align_y(Alignment::Center);

            if is_dev {
                title_line = title_line.push(
                    container(
                        text("DEV")
                            .size(9.0)
                            .font(MONO_MEDIUM)
                            .color(t.warn_text),
                    )
                    .padding([1, 5])
                    .style(theme::pill_badge_style(t, t.warn)),
                );
            }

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
                    space::horizontal().width(Length::Fixed(17.5)),
                    micro_bar,
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(6);

            let clickable = button(row_body)
                .width(Length::Fill)
                .padding([8, 10])
                .style(theme::row_hover_btn(t, is_hovered))
                .on_press(if cn.is_dir() {
                    Message::NavigateNode(cid)
                } else {
                    Message::OpenNodeContext(cid)
                });

            let interactive = mouse_area(clickable)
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
                controls_row,
                scrollable(list_col)
                    .height(Length::Fill)
                    .style(theme::scrollable_style(t)),
                footer_summary,
            ]
            .spacing(9)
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
    } else if app.scanning {
        // Scanning Telemetry Bento Hero with accurate mode label & Mint Cleanse gradient progress bar
        let (mode_label, pct, status_txt) = if let Some(ref p) = app.scan_progress {
            let mode = if p.scan_mode == ScanMode::NtfsMft {
                "NTFS $MFT"
            } else {
                "Win32 Parallel"
            };
            let txt = format!(
                "{mode} · {} {} · {} · {}",
                format_count(p.files_scanned),
                l.t("tệp đã đọc", "files indexed"),
                format_bytes(p.bytes_scanned),
                format_duration(p.elapsed_ms)
            );
            (mode, p.percent.clamp(2.0, 100.0), txt)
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

        container(
            container(
                column![
                    icons::brand_orb(64.0),
                    text(format!(
                        "{} {}",
                        l.t("Đang quét siêu tốc", "Scanning"),
                        app.scan_target.as_deref().unwrap_or("")
                    ))
                    .size(20)
                    .font(DISPLAY_BOLD)
                    .color(t.text_primary),
                    container(
                        text(format!("{mode_label} · {pct:.0}%"))
                            .size(11)
                            .font(MONO_MEDIUM)
                            .color(t.ok_text)
                    )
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
    } else {
        // === HOME SPATIAL BENTO COMMAND DECK (OPTION 1 — MATCHING minclean_01_bento.png) ===
        let mut win_bytes = 0u64;
        let mut gpu_bytes = 0u64;
        let mut browser_bytes = 0u64;
        let mut cleaner_files = 0u64;
        for target in &app.cleaner_targets {
            cleaner_files = cleaner_files.saturating_add(target.file_count);
            match target.category {
                CleanerCategory::Windows => win_bytes = win_bytes.saturating_add(target.size_bytes),
                CleanerCategory::GpuShader => {
                    gpu_bytes = gpu_bytes.saturating_add(target.size_bytes)
                }
                CleanerCategory::AppBrowser => {
                    browser_bytes = browser_bytes.saturating_add(target.size_bytes)
                }
            }
        }
        let dev_cache_bytes: u64 = app.dev_global_caches.iter().map(|c| c.size_bytes).sum();
        let dev_cache_files: u64 = app.dev_global_caches.iter().map(|c| c.file_count).sum();
        let total_reclaim = win_bytes
            .saturating_add(gpu_bytes)
            .saturating_add(browser_bytes)
            .saturating_add(dev_cache_bytes);
        let total_cache_files = cleaner_files.saturating_add(dev_cache_files);

        let primary_drive = app
            .drives
            .iter()
            .find(|d| d.is_system_drive)
            .or_else(|| app.drives.first());

        let primary_drive_title = primary_drive
            .map(|d| {
                format!(
                    "{}\\ {}",
                    d.letter,
                    crate::app::format_media_label(d.media_type)
                )
            })
            .unwrap_or_else(|| l.t("Ổ đĩa hệ thống", "System Volume").to_string());

        let ring_max = dev_cache_bytes
            .max(win_bytes)
            .max(gpu_bytes)
            .max(browser_bytes)
            .max(1);
        let scale_ring = |b: u64| -> f32 {
            if b == 0 {
                0.0
            } else {
                (0.20 + 0.64 * (b as f64 / ring_max as f64) as f32).clamp(0.16, 0.84)
            }
        };

        let rings = if total_reclaim > 0 {
            vec![
                OverviewRing {
                    fraction: scale_ring(dev_cache_bytes),
                    start_turn: 0.03,
                    color: t.accent_to, // #34D399 Emerald
                },
                OverviewRing {
                    fraction: scale_ring(win_bytes),
                    start_turn: 0.16,
                    color: t.accent_from, // #14B8A6 Mint
                },
                OverviewRing {
                    fraction: scale_ring(gpu_bytes),
                    start_turn: 0.52,
                    color: cyan_graphic(t), // #38BDF8 Sky
                },
                OverviewRing {
                    fraction: scale_ring(browser_bytes),
                    start_turn: 0.68,
                    color: Color::from_rgb(0.176, 0.831, 0.749),
                },
            ]
        } else if let Some(d) = primary_drive {
            let used_f = (d.used_percent / 100.0).clamp(0.08, 0.94);
            vec![
                OverviewRing {
                    fraction: used_f,
                    start_turn: 0.0,
                    color: t.accent_from,
                },
                OverviewRing {
                    fraction: (1.0 - used_f).clamp(0.08, 0.92),
                    start_turn: used_f + 0.03,
                    color: t.accent_to,
                },
                OverviewRing {
                    fraction: 0.48,
                    start_turn: 0.25,
                    color: cyan_graphic(t),
                },
            ]
        } else {
            vec![
                OverviewRing {
                    fraction: 0.68,
                    start_turn: 0.0,
                    color: t.accent_from,
                },
                OverviewRing {
                    fraction: 0.44,
                    start_turn: 0.35,
                    color: t.accent_to,
                },
            ]
        };

        let (center_val, center_lbl, center_meta) = if total_reclaim > 0 {
            (
                format_bytes(total_reclaim),
                l.t("CÓ THỂ DỌN", "RECLAIMABLE").to_string(),
                primary_drive.map(|d| {
                    format!(
                        "{} {} {}",
                        l.t("Nhấn quét", "Click to scan"),
                        d.letter,
                        crate::app::format_media_label(d.media_type)
                    )
                }),
            )
        } else if let Some(d) = primary_drive {
            (
                format_bytes(d.used_bytes),
                format!("{} {}", d.letter, l.t("ĐÃ DÙNG", "USED")),
                Some(format!(
                    "{} {}",
                    format_bytes(d.free_bytes),
                    l.t("trống", "free")
                )),
            )
        } else {
            (
                "0 B".to_string(),
                l.t("SẴN SÀNG", "READY").to_string(),
                None,
            )
        };

        let sunburst_hero = canvas(OverviewSunburst {
            rings,
            center_value: center_val,
            center_label: center_lbl,
            center_meta,
            theme: t,
            on_press: primary_drive.map(|d| Message::StartScan(d.root_path.clone())),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        // Bottom 3 Inset Bento Sub-Tiles inside the Left Focal Hero Card
        let hero_sub_tiles = row![
            button(
                column![
                    text(l.t("Cache Dev", "Dev Caches"))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                        .color(t.text_secondary),
                    text(format_bytes(dev_cache_bytes))
                        .size(14.5)
                        .font(MONO_MEDIUM)
                        .color(t.ok_text),
                ]
                .spacing(4)
            )
            .width(Length::FillPortion(1))
            .padding([10, 12])
            .style(theme::bento_inset_btn_style(t, t.ok))
            .on_press(Message::SetTab(NavTab::Dev)),
            button(
                column![
                    text(l.t("Windows Temp", "Windows Temp"))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                        .color(t.text_secondary),
                    text(format_bytes(win_bytes))
                        .size(14.5)
                        .font(MONO_MEDIUM)
                        .color(cyan_text(t)),
                ]
                .spacing(4)
            )
            .width(Length::FillPortion(1))
            .padding([10, 12])
            .style(theme::bento_inset_btn_style(t, cyan_graphic(t)))
            .on_press(Message::JumpQuickClean),
            button(
                column![
                    text(l.t("Trình duyệt & GPU", "Browser & Shader"))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                        .color(t.text_secondary),
                    text(format_bytes(gpu_bytes.saturating_add(browser_bytes)))
                        .size(14.5)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text),
                ]
                .spacing(4)
            )
            .width(Length::FillPortion(1))
            .padding([10, 12])
            .style(theme::bento_inset_btn_style(t, t.accent_from))
            .on_press(Message::JumpQuickClean),
        ]
        .spacing(10);

        let left_hero = container(
            column![
                row![
                    column![
                        text(l.t(
                            "PHÂN TÍCH Ổ ĐĨA 1 GIÂY NTFS $MFT",
                            "1-SECOND NTFS $MFT STORAGE INTELLIGENCE"
                        ))
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_muted),
                        text(format!(
                            "{} · {primary_drive_title}",
                            l.t("Sunburst 120-Vạch", "120-Tick Radial Sunburst")
                        ))
                        .size(15.5)
                        .font(DISPLAY_BOLD)
                        .color(t.text_primary),
                    ]
                    .spacing(3),
                    space::horizontal(),
                    container(
                        text(if total_cache_files > 0 {
                            format!(
                                "{} {}",
                                format_count(total_cache_files),
                                l.t("tệp cache", "cache files")
                            )
                        } else if app.elevation.is_elevated {
                            "MFT 1s Ready".to_string()
                        } else {
                            format!("{} {}", app.drives.len(), l.t("ổ đĩa", "drives"))
                        })
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text)
                    )
                    .padding([4, 10])
                    .style(theme::pill_badge_style(t, t.accent_from)),
                ]
                .align_y(Alignment::Center),
                container(sunburst_hero)
                    .width(Length::Fill)
                    .height(Length::Fill),
                hero_sub_tiles,
            ]
            .spacing(12)
            .height(Length::Fill),
        )
        .width(Length::FillPortion(11))
        .height(Length::Fill)
        .padding(18)
        .style(theme::bento_hero_style(t));

        // === RIGHT COLUMN: KPI BENTO ROW + SMART CLEAN CATEGORIES & DRIVES + SAFETY CTA ===
        let reclaim_kpi = button(
            column![
                text(l.t("CÓ THỂ GIẢI PHÓNG", "RECLAIMABLE NOW"))
                    .size(10.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_muted),
                text(format_bytes(total_reclaim))
                    .size(24.0)
                    .font(MONO_MEDIUM)
                    .color(t.ok_text),
                text(if app.cleaner_scanning {
                    l.t("Đang quét cache an toàn...", "Scanning safe caches...")
                        .to_string()
                } else {
                    format!(
                        "{} {}",
                        format_count(total_cache_files),
                        l.t("tệp cache an toàn", "safe cache artifacts")
                    )
                })
                .size(11.0)
                .color(t.text_secondary),
            ]
            .spacing(5),
        )
        .width(Length::FillPortion(1))
        .padding(15)
        .style(theme::drive_card_btn_style(t))
        .on_press(Message::JumpQuickClean);

        let drive_health_kpi: Element<'_, Message> = if let Some(d) = primary_drive {
            let free_pct = (100.0 - d.used_percent).clamp(0.0, 100.0);
            let fill_p = (free_pct.round() as u16).clamp(3, 100);
            let empty_p = 100u16.saturating_sub(fill_p).max(1);
            let bar_from = if free_pct < 12.0 {
                t.danger
            } else {
                t.accent_from
            };
            let bar_to = if free_pct < 12.0 {
                t.warn
            } else {
                t.accent_to
            };
            let health_bar = container(
                row![
                    container(space::horizontal())
                        .width(Length::FillPortion(fill_p))
                        .height(Length::Fixed(5.5))
                        .style(theme::bento_progress_fill_style(bar_from, bar_to)),
                    space::horizontal().width(Length::FillPortion(empty_p)),
                ]
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fixed(5.5))
            .style(theme::progress_track_style(t));

            bento_tile(
                t,
                15,
                column![
                    row![
                        text(l.t("SỨC KHỎE Ổ ĐĨA", "DRIVE HEALTH"))
                            .size(10.0)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                        space::horizontal(),
                        text(format!("{} · {}", d.letter, format_bytes(d.free_bytes)))
                            .size(10.5)
                            .font(MONO_MEDIUM)
                            .color(t.accent_text),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text(format!("{free_pct:.0}%"))
                            .size(24.0)
                            .font(MONO_MEDIUM)
                            .color(t.text_primary),
                        text(l.t("trống", "free"))
                            .size(12.5)
                            .font(INTER_MEDIUM)
                            .color(t.text_secondary),
                    ]
                    .spacing(7)
                    .align_y(Alignment::End),
                    health_bar,
                ]
                .spacing(6),
            )
        } else {
            bento_tile(
                t,
                15,
                column![
                    text(l.t("SỨC KHỎE Ổ ĐĨA", "DRIVE HEALTH"))
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_muted),
                    text(l.t("Đang quét...", "Probing..."))
                        .size(18.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_secondary),
                ]
                .spacing(5),
            )
        };

        let kpi_row = row![
            reclaim_kpi,
            container(drive_health_kpi).width(Length::FillPortion(1)),
        ]
        .spacing(12);

        // Middle Modular Bento Card: Smart Clean Categories (Recycle Safe) + 1-Click $MFT Drive Selector
        let cat_max = dev_cache_bytes
            .max(win_bytes)
            .max(gpu_bytes)
            .max(browser_bytes)
            .max(1);

        let category_row_tile = |title: String,
                                 bytes: u64,
                                 bar_from: Color,
                                 bar_to: Color,
                                 val_col: Color,
                                 msg: Message|
         -> Element<'_, Message> {
            let ratio = (bytes as f64 / cat_max as f64).clamp(0.0, 1.0) as f32;
            let fill_p = if bytes > 0 {
                ((ratio * 1000.0).round() as u16).max(24)
            } else {
                0
            };
            let empty_p = 1000u16.saturating_sub(fill_p).max(1);
            let bar = container(if fill_p > 0 {
                row![
                    container(space::horizontal())
                        .width(Length::FillPortion(fill_p))
                        .height(Length::Fixed(5.0))
                        .style(theme::bento_progress_fill_style(bar_from, bar_to)),
                    space::horizontal().width(Length::FillPortion(empty_p)),
                ]
                .width(Length::Fill)
            } else {
                row![space::horizontal().width(Length::Fill)]
            })
            .width(Length::Fill)
            .height(Length::Fixed(5.0))
            .style(theme::progress_track_style(t));

            button(
                column![
                    row![
                        text(title)
                            .size(12.0)
                            .font(INTER_SEMIBOLD)
                            .color(t.text_primary),
                        space::horizontal(),
                        text(format_bytes(bytes))
                            .size(12.0)
                            .font(MONO_MEDIUM)
                            .color(val_col),
                    ]
                    .align_y(Alignment::Center),
                    bar,
                ]
                .spacing(7),
            )
            .width(Length::Fill)
            .padding([10, 12])
            .style(theme::bento_inset_btn_style(t, bar_from))
            .on_press(msg)
            .into()
        };

        let mut mid_col = Column::new().spacing(8).push(
            row![
                text(l.t(
                    "DANH MỤC DỌN DẸP (RECYCLE SAFE)",
                    "CLEANUP CATEGORIES (RECYCLE SAFE)"
                ))
                .size(10.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
                space::horizontal(),
                button(
                    row![
                        icons::dedup(11.5, violet_text(t)),
                        text(l.t("Radar Trùng Lặp", "Duplicate Radar"))
                            .size(10.5)
                            .font(INTER_MEDIUM),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                )
                .padding([3, 9])
                .style(theme::accent_soft_btn(t, violet_graphic(t), violet_text(t)))
                .on_press(Message::SetTab(NavTab::Dedup)),
            ]
            .align_y(Alignment::Center),
        );

        mid_col = mid_col
            .push(category_row_tile(
                l.t(
                    "Dev Hygiene (Rust / Cargo & Node Global Caches)",
                    "Dev Hygiene (Rust / Cargo & Node Global Caches)",
                )
                .to_string(),
                dev_cache_bytes,
                t.accent_from,
                t.accent_to,
                t.ok_text,
                Message::SetTab(NavTab::Dev),
            ))
            .push(category_row_tile(
                l.t("Windows Temp & Update Cache", "Windows Temp & Update Cache").to_string(),
                win_bytes,
                t.accent_from,
                cyan_graphic(t),
                cyan_text(t),
                Message::JumpQuickClean,
            ))
            .push(category_row_tile(
                l.t("GPU DirectX / NVIDIA / AMD Shaders", "GPU DirectX / NVIDIA / AMD Shaders")
                    .to_string(),
                gpu_bytes,
                cyan_graphic(t),
                t.accent_to,
                t.accent_text,
                Message::JumpQuickClean,
            ))
            .push(category_row_tile(
                l.t("Chromium & Edge Browser Caches", "Chromium & Edge Browser Caches").to_string(),
                browser_bytes,
                t.accent_from,
                t.accent_to,
                t.accent_text,
                Message::JumpQuickClean,
            ));

        // 1-Click Storage Volumes Bento Strip inside the right card
        mid_col = mid_col.push(
            row![
                text(l.t(
                    "QUÉT PHÂN VÙNG 1 GIÂY ($MFT)",
                    "1-SECOND STORAGE VOLUMES ($MFT)"
                ))
                .size(10.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
                space::horizontal(),
                button(
                    row![
                        icons::folder(12.0, t.accent_text),
                        text(l.t("Chọn thư mục...", "Custom Folder..."))
                            .size(10.5)
                            .font(INTER_MEDIUM),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                )
                .padding([3, 9])
                .style(theme::ghost_pill_btn(t))
                .on_press(Message::PickScanFolder),
            ]
            .padding([6, 0])
            .align_y(Alignment::Center),
        );

        if app.drives_loading && app.drives.is_empty() {
            mid_col = mid_col.push(
                text(l.t(
                    "Đang nhận diện các phân vùng ổ đĩa...",
                    "Detecting storage volumes...",
                ))
                .size(12.0)
                .color(t.text_muted),
            );
        } else {
            for chunk in app.drives.chunks(2) {
                let mut r = row![].spacing(8);
                for d in chunk {
                    let pct = d.used_percent.clamp(0.0, 100.0);
                    let fill_p = (pct as u16).max(3);
                    let empty_p = 100u16.saturating_sub(fill_p).max(1);
                    let bar_from = if pct > 88.0 {
                        t.danger
                    } else {
                        t.accent_from
                    };
                    let bar_to = if pct > 88.0 { t.warn } else { cyan_graphic(t) };
                    let pct_txt_col = if pct > 88.0 {
                        t.danger_text
                    } else {
                        t.accent_text
                    };
                    let vol_card = button(
                        column![
                            row![
                                icons::drive(14.0, cyan_graphic(t)),
                                text(format!(
                                    "{} {}",
                                    d.letter,
                                    if d.label.is_empty() {
                                        "Local Disk"
                                    } else {
                                        &d.label
                                    }
                                ))
                                .size(12.0)
                                .font(INTER_SEMIBOLD)
                                .color(t.text_primary),
                                space::horizontal(),
                                text(format!("{pct:.0}%"))
                                    .size(11.0)
                                    .font(MONO_MEDIUM)
                                    .color(pct_txt_col),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                            container(
                                row![
                                    container(space::horizontal())
                                        .width(Length::FillPortion(fill_p))
                                        .height(Length::Fixed(4.0))
                                        .style(theme::bento_progress_fill_style(bar_from, bar_to)),
                                    space::horizontal().width(Length::FillPortion(empty_p)),
                                ]
                                .width(Length::Fill)
                            )
                            .width(Length::Fill)
                            .height(Length::Fixed(4.0))
                            .style(theme::progress_track_style(t)),
                            row![
                                text(format!(
                                    "{} · {}",
                                    d.file_system,
                                    crate::app::format_media_label(d.media_type)
                                ))
                                .size(10.0)
                                .font(MONO_MEDIUM)
                                .color(t.text_muted),
                                space::horizontal(),
                                text(format!(
                                    "{} {}",
                                    format_bytes(d.free_bytes),
                                    l.t("trống", "free")
                                ))
                                .size(10.5)
                                .font(MONO_MEDIUM)
                                .color(t.ok_text),
                            ],
                        ]
                        .spacing(6),
                    )
                    .width(Length::FillPortion(1))
                    .padding([10, 12])
                    .style(theme::bento_inset_btn_style(t, t.accent_from))
                    .on_press(Message::StartScan(d.root_path.clone()));

                    r = r.push(vol_card);
                }
                mid_col = mid_col.push(r);
            }
        }

        let categories_card = container(
            scrollable(mid_col.padding([0, 4]))
                .height(Length::Fill)
                .style(theme::scrollable_style(t)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16)
        .style(theme::card_style(t));

        // Bottom Modular Safety Kernel + Smart Clean Action Bento Card
        let mut action_btns = row![].spacing(8).align_y(Alignment::Center);
        if let Some(d) = primary_drive {
            action_btns = action_btns.push(
                button(
                    row![
                        icons::zap(13.0, t.accent_text),
                        text(format!("{} {}", l.t("Quét", "Scan"), d.letter))
                            .size(11.5)
                            .font(INTER_SEMIBOLD),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([9, 13])
                .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
                .on_press(Message::StartScan(d.root_path.clone())),
            );
        }
        action_btns = action_btns.push(
            button(
                row![
                    icons::sparkles(14.5, t.text_on_accent),
                    text(if total_reclaim > 0 {
                        format!(
                            "{} {}",
                            l.t("Dọn Thông Minh", "Smart Clean"),
                            format_bytes(total_reclaim)
                        )
                    } else {
                        l.t("Mở Dọn Rác", "Smart Clean").to_string()
                    })
                    .size(12.0)
                    .font(INTER_BOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([9, 18])
            .style(theme::cta_btn(t))
            .on_press(Message::JumpQuickClean),
        );

        let safety_cta_card = container(
            row![
                column![
                    row![
                        icons::shield(14.0, t.ok_text),
                        text(l.t(
                            "Lõi Bảo vệ Safety Kernel đang bật",
                            "Immutable Safety Kernel Active"
                        ))
                        .size(12.5)
                        .font(INTER_SEMIBOLD)
                        .color(t.text_primary),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(l.t(
                        "System32, repo Git & tài liệu cá nhân được bảo vệ tuyệt đối",
                        "System32, Git repos & user docs strictly whitelisted"
                    ))
                    .size(10.5)
                    .color(t.text_secondary),
                ]
                .spacing(3)
                .width(Length::Fill),
                action_btns,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([12, 16])
        .style(theme::bento_safety_card_style(t));

        let right_stack = column![kpi_row, categories_card, safety_cta_card]
            .spacing(12)
            .width(Length::FillPortion(10))
            .height(Length::Fill);

        row![left_hero, right_stack]
            .spacing(14)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}
