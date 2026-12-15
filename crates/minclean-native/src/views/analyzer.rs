use crate::app::{AnalyzerSort, Message, MinCleanApp, VizMode};
use crate::i18n::{format_bytes, format_count, format_duration};
use crate::icons;
use crate::theme::{
    self, category_color, with_alpha, AURORA_AMBER, AURORA_CYAN, AURORA_EMERALD, INTER_BOLD,
    INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::viz::sunburst::branch_color_for_rank;
use crate::viz::{StudioSunburst, StudioTreemap};
use iced::border;
use iced::widget::{
    button, canvas, column, container, mouse_area, row, scrollable, space, text, text_input, Column,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use minclean_core::scanner::arena::{ScanMode, FLAG_DEV_ARTIFACT};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;

    let main_area: Element<'_, Message> = if let Some(ref arena) = app.arena {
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

        // === LEFT/CENTER HERO VISUALIZATION (SUNBURST OR TREEMAP) ===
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
                })
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .map(Message::TreemapEvent),
        };

        // === RIGHT PANEL: AIRY STUDIO AURORA FOLDER BREAKDOWN ===
        let parent_node = &arena.nodes[cur_id as usize];
        let parent_total = parent_node.effective_size(app.use_logical).max(1);

        // Scrollable breadcrumb strip + Refresh button
        let mut crumb_row = row![].spacing(4).align_y(Alignment::Center);
        for (idx, bc) in breadcrumbs.iter().enumerate() {
            if idx > 0 {
                crumb_row = crumb_row.push(text("›").size(13).color(TEXT_MUTED));
            }
            let is_last = idx + 1 == breadcrumbs.len();
            crumb_row = crumb_row.push(
                button(
                    text(bc.name.clone())
                        .size(12)
                        .font(if is_last { INTER_SEMIBOLD } else { INTER_MEDIUM })
                        .color(if is_last { TEXT_PRIMARY } else { TEXT_SECONDARY }),
                )
                .padding([4, 8])
                .style(theme::row_hover_btn(is_last))
                .on_press(Message::NavigateNode(bc.id)),
            );
        }

        let top_bar = row![
            scrollable(crumb_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(3).scroller_width(3),
                ))
                .width(Length::Fill)
                .style(theme::aurora_scrollable_style),
            button(
                row![
                    icons::refresh(12.5, AURORA_CYAN),
                    text(l.t("Quét lại", "Rescan")).size(11).font(INTER_MEDIUM),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(theme::ghost_pill_btn)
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
            .style(theme::aurora_input_style)
            .width(Length::Fill),
            button(text(l.t("Dung lượng", "Size")).size(11).font(INTER_MEDIUM))
                .padding([7, 9])
                .style(theme::drive_pill_btn(app.analyzer_sort == AnalyzerSort::Size))
                .on_press(Message::SetAnalyzerSort(AnalyzerSort::Size)),
            button(text(l.t("Tên", "Name")).size(11).font(INTER_MEDIUM))
                .padding([7, 9])
                .style(theme::drive_pill_btn(app.analyzer_sort == AnalyzerSort::Name))
                .on_press(Message::SetAnalyzerSort(AnalyzerSort::Name)),
            button(text(l.t("Số tệp", "Files")).size(11).font(INTER_MEDIUM))
                .padding([7, 9])
                .style(theme::drive_pill_btn(app.analyzer_sort == AnalyzerSort::Files))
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
            .padding([7, 10])
            .style(theme::ghost_pill_btn)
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
            let display_name = if raw_name.chars().count() > 42 {
                format!("{}…", raw_name.chars().take(41).collect::<String>())
            } else {
                raw_name.to_string()
            };
            let is_dev = (cn.flags & FLAG_DEV_ARTIFACT) != 0;
            let dot_color = branch_color_for_rank(rank, is_dev);
            let frac = (sz as f32 / parent_total as f32).clamp(0.0, 1.0);
            let is_hovered = app.hovered_node_id == Some(cid);

            let dot = container(space::horizontal().width(Length::Fixed(9.0)))
                .width(Length::Fixed(9.0))
                .height(Length::Fixed(9.0))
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
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.065))),
                border: Border {
                    radius: border::Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            });

            let mut title_line = row![
                dot,
                text(display_name)
                    .size(13.5)
                    .font(INTER_MEDIUM)
                    .color(if is_hovered {
                        TEXT_PRIMARY
                    } else {
                        Color::from_rgb(0.90, 0.92, 0.96)
                    }),
            ]
            .spacing(10)
            .align_y(Alignment::Center);

            if is_dev {
                title_line = title_line.push(
                    container(
                        text("DEV")
                            .size(9.5)
                            .font(MONO_MEDIUM)
                            .color(AURORA_AMBER),
                    )
                    .padding([1, 6])
                    .style(theme::pill_badge_style(AURORA_AMBER)),
                );
            }

            let row_body = column![
                row![
                    title_line,
                    space::horizontal(),
                    text(format_bytes(sz))
                        .size(13)
                        .font(MONO_MEDIUM)
                        .color(if is_hovered { AURORA_CYAN } else { TEXT_PRIMARY }),
                ]
                .align_y(Alignment::Center),
                row![
                    space::horizontal().width(Length::Fixed(19.0)),
                    micro_bar,
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(7);

            let clickable = button(row_body)
                .width(Length::Fill)
                .padding([10, 12])
                .style(theme::row_hover_btn(is_hovered))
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
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.045))),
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
                    .style(theme::ghost_pill_btn)
                    .on_press(Message::LoadMoreAnalyzer),
                )
                .width(Length::Fill)
                .padding([10, 0])
                .center_x(Length::Fill),
            );
        }

        // Compact Category Breakdown Strip (computed in FileArena::category_bytes!)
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
            let col = category_color(idx as u8);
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
                    text(l.t(vi, en)).size(10.5).color(TEXT_SECONDARY),
                    text(format_bytes(bytes))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(TEXT_PRIMARY),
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
                .style(theme::aurora_scrollable_style),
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
                .color(TEXT_MUTED),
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
                .color(AURORA_EMERALD),
            ],
        ]
        .spacing(6)
        .padding([4, 4]);

        let right_panel = column![
            top_bar,
            controls_row,
            scrollable(list_col)
                .height(Length::Fill)
                .style(theme::aurora_scrollable_style),
            footer_summary,
        ]
        .spacing(10)
        .width(Length::FillPortion(9))
        .height(Length::Fill);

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
        // Scanning Telemetry Hero with accurate mode label & live progress bar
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
            (if likely_mft { "NTFS $MFT" } else { "Win32 Parallel" }, 4.0, init_txt.to_string())
        };

        let fill_p = (pct.round() as u16).clamp(2, 100);
        let empty_p = 100u16.saturating_sub(fill_p).max(1);
        let progress_bar = container(
            row![
                container(space::horizontal())
                    .width(Length::FillPortion(fill_p))
                    .height(Length::Fixed(6.0))
                    .style(|_| container::Style {
                        background: Some(Background::Color(AURORA_CYAN)),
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
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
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
                .color(TEXT_PRIMARY),
                container(text(format!("{mode_label} · {pct:.0}%")).size(11).font(MONO_MEDIUM).color(AURORA_EMERALD))
                    .padding([3, 10])
                    .style(theme::pill_badge_style(AURORA_EMERALD)),
                progress_bar,
                text(status_txt).size(13).font(MONO_MEDIUM).color(AURORA_CYAN),
                button(
                    text(l.t("Dừng quét (Esc)", "Cancel Scan (Esc)"))
                        .size(12.5)
                        .font(INTER_MEDIUM),
                )
                .padding([8, 18])
                .style(theme::accent_soft_btn(theme::AURORA_CORAL))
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
        // Welcome Hero State — ALL drives arranged cleanly in rows of up to 4 cards
        let mut drive_grid = Column::new().spacing(12);
        if app.drives_loading && app.drives.is_empty() {
            drive_grid = drive_grid.push(
                text(l.t("Đang nhận diện các phân vùng ổ đĩa...", "Detecting storage volumes..."))
                    .size(12.5)
                    .color(TEXT_MUTED),
            );
        } else {
            for chunk in app.drives.chunks(4) {
                let mut r = row![].spacing(14);
                for d in chunk {
                    let pct = d.used_percent.clamp(0.0, 100.0);
                    let fill_p = (pct as u16).max(2);
                    let empty_p = 100u16.saturating_sub(fill_p).max(1);
                    let bar_col = if pct > 88.0 {
                        theme::AURORA_CORAL
                    } else {
                        AURORA_CYAN
                    };
                    let card = button(
                        column![
                            row![
                                icons::drive(18.0, AURORA_CYAN),
                                text(format!(
                                    "{}  {}",
                                    d.letter,
                                    if d.label.is_empty() { "Local Disk" } else { &d.label }
                                ))
                                .size(14)
                                .font(INTER_SEMIBOLD)
                                .color(TEXT_PRIMARY),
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
                            .color(TEXT_MUTED),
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
                            .style(|_| container::Style {
                                background: Some(Background::Color(Color::from_rgba(
                                    1.0, 1.0, 1.0, 0.08
                                ))),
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
                                .color(TEXT_SECONDARY),
                                space::horizontal(),
                                text(format!(
                                    "{} {}",
                                    format_bytes(d.free_bytes),
                                    l.t("trống", "free")
                                ))
                                .size(11.5)
                                .font(MONO_MEDIUM)
                                .color(AURORA_EMERALD),
                            ],
                        ]
                        .spacing(10),
                    )
                    .width(Length::FillPortion(1))
                    .padding(16)
                    .style(|_, status| {
                        let h = matches!(status, button::Status::Hovered | button::Status::Pressed);
                        button::Style {
                            background: Some(Background::Color(if h {
                                theme::BG_CARD_HOVER
                            } else {
                                theme::BG_CARD
                            })),
                            border: Border {
                                color: if h {
                                    with_alpha(AURORA_CYAN, 0.50)
                                } else {
                                    theme::BORDER_SUBTLE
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
                text(l.t(
                    "Phân tích Ổ đĩa 1 Giây — Studio Aurora",
                    "1-Second Disk Intelligence — Studio Aurora"
                ))
                .size(22)
                .font(INTER_BOLD)
                .color(TEXT_PRIMARY),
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
                .color(TEXT_SECONDARY),
                container(drive_grid).max_width(1020.0).padding([12, 0]),
                button(
                    row![
                        icons::folder(15.0, AURORA_CYAN),
                        text(l.t("Hoặc chọn thư mục bất kỳ...", "Or scan a custom folder..."))
                            .size(12.5)
                            .font(INTER_MEDIUM),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                )
                .padding([9, 18])
                .style(theme::ghost_pill_btn)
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

    // === SIGNATURE STUDIO AURORA FLOATING BOTTOM PILL DOCK ===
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
                            AURORA_CYAN
                        } else {
                            TEXT_SECONDARY
                        }
                    ),
                    text("Sunburst").size(12.5).font(INTER_MEDIUM),
                ]
                .spacing(7)
                .align_y(Alignment::Center)
            )
            .padding([8, 16])
            .style(theme::drive_pill_btn(app.viz_mode == VizMode::Sunburst))
            .on_press(Message::SetVizMode(VizMode::Sunburst)),
            button(
                row![
                    icons::treemap(
                        15.0,
                        if app.viz_mode == VizMode::Treemap {
                            AURORA_CYAN
                        } else {
                            TEXT_SECONDARY
                        }
                    ),
                    text("Treemap").size(12.5).font(INTER_MEDIUM),
                ]
                .spacing(7)
                .align_y(Alignment::Center)
            )
            .padding([8, 16])
            .style(theme::drive_pill_btn(app.viz_mode == VizMode::Treemap))
            .on_press(Message::SetVizMode(VizMode::Treemap)),
            container(space::horizontal())
                .width(Length::Fixed(1.0))
                .height(Length::Fixed(22.0))
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.12))),
                    ..Default::default()
                }),
            button(
                row![
                    icons::sparkles(15.0, Color::from_rgb(0.02, 0.05, 0.08)),
                    text(quick_clean_label).size(12.5).font(INTER_BOLD),
                ]
                .spacing(7)
                .align_y(Alignment::Center)
            )
            .padding([9, 20])
            .style(theme::aurora_cta_btn)
            .on_press(Message::JumpQuickClean),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([7, 10])
    .style(theme::floating_dock_style);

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
