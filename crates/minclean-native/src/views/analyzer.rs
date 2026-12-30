use crate::app::{
    AnalyzerSort, AnalyzerViewMode, Message, MinCleanApp, VizMode, ANALYZER_SEARCH_ID,
};
use crate::i18n::{format_bytes, format_count, format_duration};
use crate::icons;
use crate::theme::{self, with_alpha, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use crate::viz::sunburst::branch_color_for_rank;
use crate::viz::{StudioSunburst, StudioTreemap};
use iced::border;
use iced::widget::{
    button, canvas, column, container, mouse_area, row, scrollable, space, text, text_input,
    Column, Id,
};
use iced::{Alignment, Background, Border, Element, Length};
use minclean_core::scanner::arena::{ScanMode, FLAG_COMPRESSED, FLAG_DEV_ARTIFACT, FLAG_SPARSE};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let p = app.palette();

    let main_area: Element<'_, Message> = if let Some(ref arena) = app.arena {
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

        // === LEFT/CENTER HERO VISUALIZATION (SUNBURST OR TREEMAP) ===
        let viz_mapped: Element<'_, Message> = match app.viz_mode {
            VizMode::Sunburst => Element::from(
                canvas(StudioSunburst {
                    arena: arena.clone(),
                    root_id: cur_id,
                    use_logical: app.use_logical,
                    hovered_id: app.hovered_node_id,
                    lang: l,
                    palette: p,
                    drive_total_bytes: matched_drive.map(|d| d.total_bytes),
                    drive_free_bytes: matched_drive.map(|d| d.free_bytes),
                    can_zoom_out,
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
                    palette: p,
                })
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .map(Message::TreemapEvent),
        };

        // === RIGHT PANEL: AIRY TELEMETRY FOLDER / LARGEST FILES BREAKDOWN ===
        let parent_node = &arena.nodes[cur_id as usize];
        let parent_total = parent_node.effective_size(app.use_logical).max(1);

        let mut crumb_row = row![].spacing(4).align_y(Alignment::Center);
        for (idx, bc) in breadcrumbs.iter().enumerate() {
            if idx > 0 {
                crumb_row = crumb_row.push(text("›").size(13).color(p.text_muted));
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
                            p.text_primary
                        } else {
                            p.text_secondary
                        }),
                )
                .padding([4, 8])
                .style(theme::row_hover_btn(p, is_last))
                .on_press(Message::NavigateNode(bc.id)),
            );
        }

        let top_bar = row![
            scrollable(crumb_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(3).scroller_width(3),
                ))
                .width(Length::Fill)
                .style(theme::scrollable_style(p)),
            button(
                text(l.t("Thư mục", "Folders"))
                    .size(11)
                    .font(INTER_SEMIBOLD),
            )
            .padding([5, 9])
            .style(theme::drive_pill_btn(
                p,
                app.analyzer_view_mode == AnalyzerViewMode::Folders,
            ))
            .on_press(Message::SetAnalyzerViewMode(AnalyzerViewMode::Folders)),
            button(
                text(l.t("Tệp lớn nhất", "Largest Files"))
                    .size(11)
                    .font(INTER_SEMIBOLD),
            )
            .padding([5, 9])
            .style(theme::drive_pill_btn(
                p,
                app.analyzer_view_mode == AnalyzerViewMode::LargestFiles,
            ))
            .on_press(Message::SetAnalyzerViewMode(AnalyzerViewMode::LargestFiles)),
            button(
                text(l.t("Đuôi tệp", "File Types"))
                    .size(11)
                    .font(INTER_SEMIBOLD),
            )
            .padding([5, 9])
            .style(theme::drive_pill_btn(
                p,
                app.analyzer_view_mode == AnalyzerViewMode::FileTypes,
            ))
            .on_press(Message::SetAnalyzerViewMode(AnalyzerViewMode::FileTypes)),
            button(text("CSV").size(10.5).font(MONO_MEDIUM))
                .padding([5, 8])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::ExportAnalyzerReport(true)),
            button(text("JSON").size(10.5).font(MONO_MEDIUM))
                .padding([5, 8])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::ExportAnalyzerReport(false)),
            button(
                row![
                    icons::refresh(12.5, p.sage_jade),
                    text(l.t("Quét lại", "Rescan")).size(11).font(INTER_MEDIUM),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(theme::ghost_pill_btn(p))
            .on_press_maybe((!app.scanning).then_some(Message::RescanCurrent)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut controls_row = row![text_input(
            l.t(
                "Lọc nhanh tệp / thư mục... (Ctrl+F)",
                "Filter files or folders... (Ctrl+F)"
            ),
            &app.analyzer_filter,
        )
        .id(Id::new(ANALYZER_SEARCH_ID))
        .on_input(Message::AnalyzerFilterChanged)
        .padding([7, 12])
        .size(12)
        .style(theme::input_style(p))
        .width(Length::Fill),]
        .spacing(6)
        .align_y(Alignment::Center);

        if app.analyzer_view_mode == AnalyzerViewMode::Folders {
            controls_row = controls_row
                .push(
                    button(text(l.t("Dung lượng", "Size")).size(11).font(INTER_MEDIUM))
                        .padding([7, 9])
                        .style(theme::drive_pill_btn(
                            p,
                            app.analyzer_sort == AnalyzerSort::Size,
                        ))
                        .on_press(Message::SetAnalyzerSort(AnalyzerSort::Size)),
                )
                .push(
                    button(text(l.t("Tên", "Name")).size(11).font(INTER_MEDIUM))
                        .padding([7, 9])
                        .style(theme::drive_pill_btn(
                            p,
                            app.analyzer_sort == AnalyzerSort::Name,
                        ))
                        .on_press(Message::SetAnalyzerSort(AnalyzerSort::Name)),
                )
                .push(
                    button(text(l.t("Số tệp", "Files")).size(11).font(INTER_MEDIUM))
                        .padding([7, 9])
                        .style(theme::drive_pill_btn(
                            p,
                            app.analyzer_sort == AnalyzerSort::Files,
                        ))
                        .on_press(Message::SetAnalyzerSort(AnalyzerSort::Files)),
                );
        }

        controls_row = controls_row.push(
            button(
                text(if app.use_logical {
                    l.t("Gốc", "Logical")
                } else {
                    l.t("Đĩa", "Allocated")
                })
                .size(11)
                .font(MONO_MEDIUM),
            )
            .padding([7, 10])
            .style(theme::ghost_pill_btn(p))
            .on_press(Message::ToggleUseLogical),
        );

        let filter_lower = app.analyzer_filter.trim().to_lowercase();
        let (total_items, shown_count, list_col) = if app.analyzer_view_mode
            == AnalyzerViewMode::FileTypes
        {
            let exts: Vec<_> = app
                .cached_extension_stats
                .iter()
                .filter(|st| {
                    filter_lower.is_empty() || st.extension.to_lowercase().contains(&filter_lower)
                })
                .collect();
            let total_ext = exts.len();
            let shown_ext = total_ext.min(app.analyzer_limit);
            let mut ext_col = Column::new().spacing(4);

            for st in exts.into_iter().take(app.analyzer_limit) {
                let pct = (st.total_bytes as f64 / parent_total as f64 * 100.0).clamp(0.0, 100.0);
                let accent = p.category_color(st.category);
                let bar_fill = (pct.round() as u16).max(1);
                let bar_empty = 100u16.saturating_sub(bar_fill).max(1);
                let ext_label = if st.extension == "(no ext)" {
                    l.t("(không đuôi)", "(no ext)").to_string()
                } else {
                    st.extension.clone()
                };
                ext_col = ext_col.push(
                    container(
                        column![
                            row![
                                container(text(ext_label).size(12).font(MONO_MEDIUM).color(accent))
                                    .padding([2, 8])
                                    .style(theme::pill_badge_style(p, accent)),
                                text(format!(
                                    "{} {}",
                                    format_count(st.file_count),
                                    l.t("tệp", "files")
                                ))
                                .size(11.5)
                                .font(MONO_MEDIUM)
                                .color(p.text_muted)
                                .width(Length::Fill),
                                text(format_bytes(st.total_bytes))
                                    .size(12.5)
                                    .font(MONO_MEDIUM)
                                    .color(p.text_primary),
                                text(format!("{pct:.1}%"))
                                    .size(11)
                                    .font(MONO_MEDIUM)
                                    .color(p.text_secondary)
                                    .width(Length::Fixed(48.0)),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                            row![
                                container(space::horizontal())
                                    .width(Length::FillPortion(bar_fill))
                                    .height(Length::Fixed(4.0))
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(accent)),
                                        border: Border {
                                            radius: border::Radius::from(999.0),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    }),
                                container(space::horizontal())
                                    .width(Length::FillPortion(bar_empty))
                                    .height(Length::Fixed(4.0))
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(p.bg_track)),
                                        border: Border {
                                            radius: border::Radius::from(999.0),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    }),
                            ],
                        ]
                        .spacing(6),
                    )
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(theme::card_style(p)),
                );
            }
            if total_ext > shown_ext {
                ext_col = ext_col.push(
                    button(
                        text(format!(
                            "{} (+{})",
                            l.t("Tải thêm đuôi tệp", "Load more extensions"),
                            total_ext - shown_ext
                        ))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                    )
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(theme::ghost_pill_btn(p))
                    .on_press(Message::LoadMoreAnalyzer),
                );
            }
            (total_ext, shown_ext, ext_col)
        } else {
            let visible: Vec<(usize, u32, u64)> = match app.analyzer_view_mode {
                AnalyzerViewMode::Folders => app
                    .cached_folders_order
                    .iter()
                    .copied()
                    .filter(|&(_, cid, _)| {
                        filter_lower.is_empty()
                            || arena.node_name(cid).to_lowercase().contains(&filter_lower)
                    })
                    .collect(),
                AnalyzerViewMode::LargestFiles => app
                    .cached_largest_files
                    .iter()
                    .copied()
                    .enumerate()
                    .filter_map(|(rank, fid)| {
                        let n = arena.nodes.get(fid as usize)?;
                        if n.is_deleted() {
                            return None;
                        }
                        if !filter_lower.is_empty() {
                            let name_match =
                                arena.node_name(fid).to_lowercase().contains(&filter_lower);
                            let path_match =
                                arena.full_path(fid).to_lowercase().contains(&filter_lower);
                            if !name_match && !path_match {
                                return None;
                            }
                        }
                        Some((rank, fid, n.effective_size(app.use_logical)))
                    })
                    .collect(),
                AnalyzerViewMode::FileTypes => Vec::new(),
            };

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
                let is_compressed = (cn.flags & FLAG_COMPRESSED) != 0;
                let is_sparse = (cn.flags & FLAG_SPARSE) != 0;
                let hl_count = cn.hardlink_count;
                let dot_color = if app.analyzer_view_mode == AnalyzerViewMode::LargestFiles {
                    p.category_color(cn.category)
                } else {
                    branch_color_for_rank(p, rank, is_dev)
                };
                let frac = (sz as f32 / parent_total as f32).clamp(0.0, 1.0);
                let is_hovered = app.hovered_node_id == Some(cid);
                let is_selected = app.analyzer_selected.contains(&cid);

                let check_box = button(
                    container(if is_selected {
                        Element::from(icons::check(10.5, p.text_on_cta))
                    } else {
                        space::horizontal().into()
                    })
                    .width(Length::Fixed(16.0))
                    .height(Length::Fixed(16.0))
                    .center_x(Length::Fixed(16.0))
                    .center_y(Length::Fixed(16.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if is_selected {
                            p.sage_jade
                        } else {
                            p.bg_pill_idle
                        })),
                        border: Border {
                            color: if is_selected {
                                p.sage_jade
                            } else {
                                p.border_soft
                            },
                            width: 1.0,
                            radius: border::Radius::from(4.5),
                        },
                        ..Default::default()
                    }),
                )
                .padding([6, 4])
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleAnalyzerSelect(cid));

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
                .style(move |_| container::Style {
                    background: Some(Background::Color(p.bg_track)),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });

                let mut title_line = row![
                    dot,
                    text(display_name)
                        .size(13.0)
                        .font(INTER_MEDIUM)
                        .color(p.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                if is_dev {
                    title_line = title_line.push(
                        container(text("DEV").size(9.0).font(MONO_MEDIUM).color(p.warm_amber))
                            .padding([1, 5])
                            .style(theme::pill_badge_style(p, p.warm_amber)),
                    );
                }
                if is_compressed {
                    title_line = title_line.push(
                        container(
                            text("CompactOS")
                                .size(9.0)
                                .font(MONO_MEDIUM)
                                .color(p.mint_slate),
                        )
                        .padding([1, 5])
                        .style(theme::pill_badge_style(p, p.mint_slate)),
                    );
                }
                if is_sparse {
                    title_line = title_line.push(
                        container(
                            text("Sparse")
                                .size(9.0)
                                .font(MONO_MEDIUM)
                                .color(p.steel_blue),
                        )
                        .padding([1, 5])
                        .style(theme::pill_badge_style(p, p.steel_blue)),
                    );
                }
                if hl_count > 1 {
                    title_line = title_line.push(
                        container(
                            text(format!("Hardlink ×{hl_count}"))
                                .size(9.0)
                                .font(MONO_MEDIUM)
                                .color(p.soft_violet),
                        )
                        .padding([1, 5])
                        .style(theme::pill_badge_style(p, p.soft_violet)),
                    );
                }

                let mut row_body = column![row![
                    title_line,
                    space::horizontal(),
                    text(format_bytes(sz))
                        .size(12.5)
                        .font(MONO_MEDIUM)
                        .color(if is_hovered {
                            p.sage_jade
                        } else {
                            p.text_primary
                        }),
                ]
                .align_y(Alignment::Center),]
                .spacing(5);

                if app.analyzer_view_mode == AnalyzerViewMode::LargestFiles {
                    let full_p = arena.full_path(cid);
                    let short_p = if full_p.chars().count() > 64 {
                        format!(
                            "…{}",
                            full_p
                                .chars()
                                .skip(full_p.chars().count().saturating_sub(63))
                                .collect::<String>()
                        )
                    } else {
                        full_p
                    };
                    row_body = row_body.push(
                        row![
                            space::horizontal().width(Length::Fixed(16.0)),
                            text(short_p)
                                .size(10.0)
                                .font(MONO_MEDIUM)
                                .color(p.text_muted),
                        ]
                        .align_y(Alignment::Center),
                    );
                }

                row_body = row_body.push(
                    row![space::horizontal().width(Length::Fixed(16.0)), micro_bar,]
                        .align_y(Alignment::Center),
                );

                let clickable = button(row_body)
                    .width(Length::Fill)
                    .padding([8, 10])
                    .style(theme::row_hover_btn(p, is_hovered || is_selected))
                    .on_press(if cn.is_dir() {
                        Message::NavigateNode(cid)
                    } else {
                        Message::OpenNodeContext(cid)
                    });

                let interactive = mouse_area(
                    row![check_box, clickable]
                        .spacing(4)
                        .align_y(Alignment::Center),
                )
                .on_enter(Message::VizHover(Some(cid)))
                .on_exit(Message::VizHover(None))
                .on_right_press(Message::OpenNodeContext(cid));

                let divider = container(space::horizontal())
                    .width(Length::Fill)
                    .height(Length::Fixed(1.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(p.divider)),
                        ..Default::default()
                    });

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
                        .style(theme::ghost_pill_btn(p))
                        .on_press(Message::LoadMoreAnalyzer),
                    )
                    .width(Length::Fill)
                    .padding([10, 0])
                    .center_x(Length::Fill),
                );
            }
            (total_items, shown_count, list_col)
        };

        // Category Breakdown Strip
        let cat_labels: [(usize, &str, &str); 8] = [
            (3, "Video", "Video"),
            (6, "Ứng dụng", "Apps"),
            (5, "Nén/ISO", "Archives"),
            (4, "Ảnh/3D", "Images"),
            (2, "Build/Log", "Build"),
            (1, "Mã nguồn", "Code"),
            (7, "Tài liệu", "Docs"),
            (8, "Khác", "Other"),
        ];
        let mut cat_ranked: Vec<(usize, &str, &str, u64)> = cat_labels
            .iter()
            .map(|&(idx, vi, en)| (idx, vi, en, arena.category_bytes[idx]))
            .filter(|x| x.3 > 0)
            .collect();
        cat_ranked.sort_unstable_by_key(|x| std::cmp::Reverse(x.3));

        let mut cat_pills = row![].spacing(8).align_y(Alignment::Center);
        for (idx, vi, en, bytes) in cat_ranked.into_iter().take(5) {
            let col = p.category_color(idx as u8);
            let dot = container(space::horizontal())
                .width(Length::Fixed(6.5))
                .height(Length::Fixed(6.5))
                .style(move |_| container::Style {
                    background: Some(Background::Color(col)),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            cat_pills = cat_pills.push(
                row![
                    dot,
                    text(l.t(vi, en)).size(10.5).color(p.text_secondary),
                    text(format_bytes(bytes))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(p.text_primary),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            );
        }

        let footer_summary = column![
            scrollable(cat_pills)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(2).scroller_width(2),
                ))
                .style(theme::scrollable_style(p)),
            row![
                text(format!(
                    "{}/{} {} · {} {}",
                    format_count(shown_count as u64),
                    format_count(total_items as u64),
                    l.t("mục", "items"),
                    format_count(parent_node.desc_files as u64),
                    l.t("tệp", "files")
                ))
                .size(11.5)
                .font(MONO_MEDIUM)
                .color(p.text_muted),
                space::horizontal(),
                text(format!(
                    "{} · {}",
                    if arena.scan_mode == ScanMode::NtfsMft {
                        "NTFS $MFT"
                    } else {
                        "Win32 Parallel"
                    },
                    format_duration(arena.elapsed_ms)
                ))
                .size(11.5)
                .font(MONO_MEDIUM)
                .color(p.mint_slate),
            ],
        ]
        .spacing(6)
        .padding([4, 4]);

        let mut right_panel = column![
            top_bar,
            controls_row,
            scrollable(list_col)
                .height(Length::Fill)
                .style(theme::scrollable_style(p)),
        ]
        .spacing(10)
        .width(Length::FillPortion(9))
        .height(Length::Fill);

        // Batch selection action bar (Multi-Select + Dry-Run + Batch Delete)
        if !app.analyzer_selected.is_empty() {
            let sel_bytes: u64 = app
                .analyzer_selected
                .iter()
                .filter_map(|&nid| arena.nodes.get(nid as usize))
                .filter(|n| !n.is_deleted())
                .map(|n| n.effective_size(app.use_logical))
                .sum();
            let batch_bar = container(
                row![
                    text(format!(
                        "{} {} · {}",
                        app.analyzer_selected.len(),
                        l.t("đã chọn", "selected"),
                        format_bytes(sel_bytes)
                    ))
                    .size(11.5)
                    .font(MONO_MEDIUM)
                    .color(p.text_primary)
                    .width(Length::Fill),
                    button(
                        text(if app.analyzer_permanent {
                            l.t("Vĩnh viễn", "Permanent")
                        } else {
                            l.t("Thùng rác", "Recycle Bin")
                        })
                        .size(10.5)
                        .font(INTER_MEDIUM)
                        .color(if app.analyzer_permanent {
                            p.muted_coral
                        } else {
                            p.mint_slate
                        }),
                    )
                    .padding([5, 8])
                    .style(theme::ghost_pill_btn(p))
                    .on_press(Message::ToggleAnalyzerPermanent),
                    button(
                        text(l.t("Dry-Run", "Dry-Run"))
                            .size(10.5)
                            .font(INTER_MEDIUM)
                    )
                    .padding([5, 8])
                    .style(theme::ghost_pill_btn(p))
                    .on_press(Message::PreviewAnalyzerSelection),
                    button(text(l.t("Xóa", "Delete")).size(11).font(INTER_SEMIBOLD),)
                        .padding([5, 10])
                        .style(theme::danger_cta_btn(p))
                        .on_press(Message::RequestDeleteSelectedNodes),
                    button(icons::close(12.0, p.text_secondary))
                        .padding(5)
                        .style(theme::win_control_btn(p, false))
                        .on_press(Message::ClearAnalyzerSelection),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(theme::card_accent(p, p.sage_jade));

            right_panel = right_panel.push(batch_bar);
        }

        right_panel = right_panel.push(footer_summary);

        row![
            container(viz_mapped)
                .width(Length::FillPortion(11))
                .height(Length::Fill)
                .padding([4, 8]),
            right_panel,
        ]
        .spacing(24)
        .height(Length::Fill)
        .into()
    } else if app.scanning {
        let (mode_label, pct, status_txt) = if let Some(ref prog) = app.scan_progress {
            let mode = if prog.scan_mode == ScanMode::NtfsMft {
                "NTFS $MFT"
            } else {
                "Win32 Parallel"
            };
            let txt = format!(
                "{mode} · {} {} · {} · {}",
                format_count(prog.files_scanned),
                l.t("tệp đã đọc", "files indexed"),
                format_bytes(prog.bytes_scanned),
                format_duration(prog.elapsed_ms)
            );
            (mode, prog.percent.clamp(2.0, 100.0), txt)
        } else {
            let likely_mft = app.elevation.is_elevated
                && app
                    .scan_target
                    .as_deref()
                    .map(|t| t.trim().trim_end_matches('\\').len() == 2)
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
                    .style(move |_| container::Style {
                        background: Some(Background::Color(p.sage_jade)),
                        border: Border {
                            radius: border::Radius::from(999.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                space::horizontal().width(Length::FillPortion(empty_p)),
            ]
            .width(Length::Fill),
        )
        .width(Length::Fixed(380.0))
        .height(Length::Fixed(6.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_track)),
            border: Border {
                radius: border::Radius::from(999.0),
                ..Default::default()
            },
            ..Default::default()
        });

        container(
            column![
                icons::brand_orb(64.0),
                text(format!(
                    "{} {}",
                    l.t("Đang quét siêu tốc", "Scanning"),
                    app.scan_target.as_deref().unwrap_or("")
                ))
                .size(20)
                .font(INTER_BOLD)
                .color(p.text_primary),
                container(
                    text(format!("{mode_label} · {pct:.0}%"))
                        .size(11)
                        .font(MONO_MEDIUM)
                        .color(p.mint_slate)
                )
                .padding([3, 10])
                .style(theme::pill_badge_style(p, p.mint_slate)),
                progress_bar,
                text(status_txt)
                    .size(13)
                    .font(MONO_MEDIUM)
                    .color(p.sage_jade),
                button(
                    text(l.t("Dừng quét (Esc)", "Cancel Scan (Esc)"))
                        .size(12.5)
                        .font(INTER_MEDIUM),
                )
                .padding([8, 18])
                .style(theme::accent_soft_btn(p, p.muted_coral))
                .on_press(Message::CancelScan),
            ]
            .spacing(13)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    } else {
        let mut drive_grid = Column::new().spacing(12);
        if app.drives_loading && app.drives.is_empty() {
            drive_grid = drive_grid.push(
                text(l.t(
                    "Đang nhận diện các phân vùng ổ đĩa...",
                    "Detecting storage volumes...",
                ))
                .size(12.5)
                .color(p.text_muted),
            );
        } else {
            for chunk in app.drives.chunks(4) {
                let mut r = row![].spacing(14);
                for d in chunk {
                    let pct = d.used_percent.clamp(0.0, 100.0);
                    let fill_p = (pct as u16).max(2);
                    let empty_p = 100u16.saturating_sub(fill_p).max(1);
                    let bar_col = if pct > 88.0 {
                        p.muted_coral
                    } else {
                        p.sage_jade
                    };
                    let card = button(
                        column![
                            row![
                                icons::drive(18.0, p.sage_jade),
                                text(format!(
                                    "{}  {}",
                                    d.letter,
                                    if d.label.is_empty() {
                                        l.t("Ổ đĩa cục bộ", "Local Disk")
                                    } else {
                                        &d.label
                                    }
                                ))
                                .size(14)
                                .font(INTER_SEMIBOLD)
                                .color(p.text_primary),
                                space::horizontal(),
                                text(format!("{pct:.0}%"))
                                    .size(12)
                                    .font(MONO_MEDIUM)
                                    .color(bar_col),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                            text(format!(
                                "{} · {}{}",
                                d.file_system,
                                crate::app::format_media_label(d.media_type),
                                if d.is_ntfs && app.elevation.is_elevated {
                                    " · MFT 1s"
                                } else {
                                    ""
                                }
                            ))
                            .size(11)
                            .font(MONO_MEDIUM)
                            .color(p.text_muted),
                            container(row![
                                container(space::horizontal())
                                    .width(Length::FillPortion(fill_p))
                                    .height(Length::Fixed(4.0))
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(bar_col)),
                                        border: Border {
                                            radius: border::Radius::from(999.0),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    }),
                                space::horizontal().width(Length::FillPortion(empty_p)),
                            ])
                            .width(Length::Fill)
                            .height(Length::Fixed(4.0))
                            .style(move |_| container::Style {
                                background: Some(Background::Color(p.bg_track)),
                                border: Border {
                                    radius: border::Radius::from(999.0),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                            row![
                                text(format!(
                                    "{} / {}",
                                    format_bytes(d.used_bytes),
                                    format_bytes(d.total_bytes)
                                ))
                                .size(11.5)
                                .font(MONO_MEDIUM)
                                .color(p.text_secondary),
                                space::horizontal(),
                                text(format!(
                                    "{} {}",
                                    format_bytes(d.free_bytes),
                                    l.t("trống", "free")
                                ))
                                .size(11.5)
                                .font(MONO_MEDIUM)
                                .color(p.mint_slate),
                            ],
                        ]
                        .spacing(10),
                    )
                    .width(Length::FillPortion(1))
                    .padding(16)
                    .style(move |_, status| {
                        let h = matches!(status, button::Status::Hovered | button::Status::Pressed);
                        button::Style {
                            background: Some(Background::Color(if h {
                                p.bg_card_hover
                            } else {
                                p.bg_card
                            })),
                            border: Border {
                                color: if h {
                                    with_alpha(p.sage_jade, 0.50)
                                } else {
                                    p.border_subtle
                                },
                                width: 1.0,
                                radius: border::Radius::from(14.0),
                            },
                            ..Default::default()
                        }
                    })
                    .on_press(Message::StartScan(d.root_path.clone()));

                    r = r.push(card);
                }
                drive_grid = drive_grid.push(r);
            }
        }

        container(
            column![
                icons::brand_orb(72.0),
                text(l.t("Phân tích Ổ đĩa 1 Giây", "1-Second Disk Intelligence"))
                    .size(22)
                    .font(INTER_BOLD)
                    .color(p.text_primary),
                text(if app.elevation.is_elevated {
                    l.t(
                        "Chế độ MFT Turbo (Admin) đã sẵn sàng — nhấn vào phân vùng bất kỳ để quét trực tiếp NTFS $MFT.",
                        "MFT Turbo (Admin) ready — select any NTFS drive below for 1-second raw $MFT analysis."
                    )
                } else {
                    l.t(
                        "Chọn phân vùng để quét đa luồng Win32, hoặc bật MFT Turbo (Admin) ở góc trên để đạt tốc độ 1–2 giây.",
                        "Select a drive for parallel Win32 scanning, or enable MFT Turbo (Admin) above for 1-second raw $MFT."
                    )
                })
                .size(13)
                .color(p.text_secondary),
                container(drive_grid).max_width(1020.0).padding([12, 0]),
                button(
                    row![
                        icons::folder(15.0, p.sage_jade),
                        text(l.t("Hoặc chọn thư mục bất kỳ...", "Or scan a custom folder..."))
                            .size(12.5)
                            .font(INTER_MEDIUM),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                )
                .padding([9, 18])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::PickScanFolder),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    };

    // === FLOATING BOTTOM PILL DOCK ===
    let quick_reclaim_bytes: u64 = app.cleaner_targets.iter().map(|t| t.size_bytes).sum();
    let quick_clean_label = if quick_reclaim_bytes > 0 {
        format!(
            "{}  {}",
            l.t("Dọn nhanh", "Quick Clean"),
            format_bytes(quick_reclaim_bytes)
        )
    } else {
        l.t("Dọn nhanh hệ thống", "Quick Clean").to_string()
    };

    let dock = container(
        row![
            button(
                row![
                    icons::sunburst(
                        15.0,
                        if app.viz_mode == VizMode::Sunburst {
                            p.sage_jade
                        } else {
                            p.text_secondary
                        }
                    ),
                    text("Sunburst").size(12.5).font(INTER_MEDIUM),
                ]
                .spacing(7)
                .align_y(Alignment::Center)
            )
            .padding([8, 16])
            .style(theme::drive_pill_btn(p, app.viz_mode == VizMode::Sunburst))
            .on_press(Message::SetVizMode(VizMode::Sunburst)),
            button(
                row![
                    icons::treemap(
                        15.0,
                        if app.viz_mode == VizMode::Treemap {
                            p.sage_jade
                        } else {
                            p.text_secondary
                        }
                    ),
                    text("Treemap").size(12.5).font(INTER_MEDIUM),
                ]
                .spacing(7)
                .align_y(Alignment::Center)
            )
            .padding([8, 16])
            .style(theme::drive_pill_btn(p, app.viz_mode == VizMode::Treemap))
            .on_press(Message::SetVizMode(VizMode::Treemap)),
            container(space::horizontal())
                .width(Length::Fixed(1.0))
                .height(Length::Fixed(22.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(p.border_soft)),
                    ..Default::default()
                }),
            button(
                row![
                    icons::sparkles(15.0, p.text_on_cta),
                    text(quick_clean_label).size(12.5).font(INTER_BOLD),
                ]
                .spacing(7)
                .align_y(Alignment::Center)
            )
            .padding([9, 20])
            .style(theme::primary_cta_btn(p))
            .on_press(Message::JumpQuickClean),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([7, 10])
    .style(theme::floating_dock_style(p));

    column![
        main_area,
        container(dock)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .padding([6, 0]),
    ]
    .spacing(6)
    .height(Length::Fill)
    .into()
}
