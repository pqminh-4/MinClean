use crate::app::{KeepPolicy, Message, MinCleanApp, DEDUP_SEARCH_ID};
use crate::i18n::{format_bytes, format_count, format_duration, format_unix_local};
use crate::icons;
use crate::theme::{
    self, bento_tile, cyan_text, violet_graphic, violet_text, DISPLAY_BOLD, INTER_BOLD,
    INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM,
};
use crate::views::components::loading_spinner;
use iced::border;
use iced::widget::{
    button, column, container, row, scrollable, space, text, text_input, Column, Id,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use minstudio_ui::StudioTheme;

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let t = app.current_theme();
    let v_gfx = violet_graphic(t);
    let v_txt = violet_text(t);

    let mut size_pills = row![].spacing(5).align_y(Alignment::Center);
    for (kb, label) in [
        (10u64, "≥10KB"),
        (100, "≥100KB"),
        (1024, "≥1MB"),
        (10240, "≥10MB"),
    ] {
        size_pills = size_pills.push(
            button(text(label).size(10.5).font(MONO_MEDIUM))
                .padding([5, 9])
                .style(theme::drive_pill_btn(t, app.dedup_min_kb == kb))
                .on_press(Message::SetDedupMinKb(kb)),
        );
    }

    let scan_btn: Element<'_, Message> = if app.dedup_scanning {
        button(
            text(l.t("Dừng quét (Esc)", "Stop (Esc)"))
                .size(12.0)
                .font(INTER_SEMIBOLD),
        )
        .padding([8, 16])
        .style(theme::accent_soft_btn(t, t.danger, t.danger_text))
        .on_press(Message::CancelDedup)
        .into()
    } else {
        button(
            row![
                icons::zap(13.5, t.text_on_accent),
                text(l.t("Bắt đầu quét BLAKE3", "Start BLAKE3 Scan"))
                    .size(12.0)
                    .font(INTER_BOLD),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding([8, 18])
        .style(theme::cta_btn(t))
        .on_press_maybe((!app.dedup_roots.is_empty()).then_some(Message::StartDedup))
        .into()
    };

    let header_card = container(
        row![
            column![
                text(l.t(
                    "RADAR TRÙNG LẶP 4 TẦNG SIMD BLAKE3",
                    "4-STAGE SIMD BLAKE3 DUPLICATE RADAR"
                ))
                .size(10.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
                text(l.t("Tìm File Trùng Lặp BLAKE3", "BLAKE3 Duplicate Finder"))
                    .size(16.5)
                    .font(DISPLAY_BOLD)
                    .color(t.text_primary),
                text(l.t(
                    "Lọc kích thước & Inode → Pre-Hash 4KB → Băm SIMD BLAKE3 → Recycle Bin / NTFS Hardlink",
                    "Size & Inode Buckets → 4KB Pre-Hash → Full SIMD BLAKE3 → Recycle Bin / NTFS Hardlink"
                ))
                .size(11.5)
                .color(t.text_secondary),
            ]
            .spacing(3)
            .width(Length::Fill),
            size_pills,
            scan_btn,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(16)
    .style(theme::bento_hero_style(t));

    // Scrollable Target Folders Bar
    let mut roots_row = row![text(l.t("Thư mục quét:", "Target Folders:"))
        .size(11.5)
        .font(INTER_MEDIUM)
        .color(t.text_secondary),]
    .spacing(8)
    .align_y(Alignment::Center);

    for r in &app.dedup_roots {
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
                        .on_press(Message::RemoveDedupRoot(r.clone())),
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
                    icons::folder(13.0, v_txt),
                    text(l.t("+ Thêm thư mục", "+ Add Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(theme::accent_soft_btn(t, v_gfx, v_txt))
            .on_press(Message::PickDedupRoot),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 14])
    .style(theme::card_style(t));

    let mut page = column![header_card, roots_bar]
        .spacing(12)
        .height(Length::Fill);

    if let Some(ref res) = app.dedup_result {
        let funnel = row![
            funnel_card(
                t,
                l.t("1. LỌC KÍCH THƯỚC", "1. SIZE BUCKETS"),
                format!(
                    "{} / {}",
                    format_count(res.size_candidates),
                    format_count(res.files_scanned)
                ),
                cyan_text(t)
            ),
            funnel_card(
                t,
                l.t("2. PRE-HASH 4KB", "2. 4KB PRE-HASH"),
                format_count(res.prehash_candidates),
                v_txt
            ),
            funnel_card(
                t,
                l.t("3. BĂM BLAKE3", "3. FULL BLAKE3"),
                format_duration(res.elapsed_ms),
                t.ok_text
            ),
            funnel_card(
                t,
                l.t("4. LÃNG PHÍ", "4. WASTED SPACE"),
                format_bytes(res.total_wasted_bytes),
                t.warn_text
            ),
        ]
        .spacing(12);
        page = page.push(funnel);

        if !res.groups.is_empty() {
            let (sel_paths, sel_bytes, hl_pairs, hl_bytes) = app.compute_dedup_selection();
            let filtered_groups = app.filtered_dedup_groups();

            // P1 FIX: Split policy & action rows so buttons NEVER overflow horizontally at 1040×660!
            let mut search_box = row![text_input(
                l.t(
                    "Lọc tệp / đường dẫn / hash (Ctrl+F)...",
                    "Filter file, path or hash (Ctrl+F)..."
                ),
                &app.dedup_search,
            )
            .id(Id::new(DEDUP_SEARCH_ID))
            .on_input(Message::SetDedupSearch)
            .padding([5, 11])
            .size(11.5)
            .style(theme::input_style(t))
            .width(Length::Fill),]
            .spacing(5)
            .align_y(Alignment::Center);
            if !app.dedup_search.is_empty() {
                search_box = search_box.push(
                    button(text("×").size(12.0).font(INTER_BOLD))
                        .padding([4, 8])
                        .style(theme::ghost_pill_btn(t))
                        .on_press(Message::SetDedupSearch(String::new())),
                );
            }

            let policy_row = row![
                search_box,
                button(
                    text(l.t("Giữ mới nhất", "Keep Newest"))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                )
                .padding([5, 10])
                .style(theme::drive_pill_btn(
                    t,
                    app.dedup_policy == KeepPolicy::Newest
                ))
                .on_press(Message::SetDedupPolicy(KeepPolicy::Newest)),
                button(
                    text(l.t("Giữ cũ nhất", "Keep Oldest"))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                )
                .padding([5, 10])
                .style(theme::drive_pill_btn(
                    t,
                    app.dedup_policy == KeepPolicy::Oldest
                ))
                .on_press(Message::SetDedupPolicy(KeepPolicy::Oldest)),
                button(
                    text(l.t("Ngắn nhất", "Shortest"))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                )
                .padding([5, 10])
                .style(theme::drive_pill_btn(
                    t,
                    app.dedup_policy == KeepPolicy::Shortest
                ))
                .on_press(Message::SetDedupPolicy(KeepPolicy::Shortest)),
                button(
                    text(if app.dedup_permanent {
                        l.t("Xóa: Vĩnh viễn", "Delete: Permanent")
                    } else {
                        l.t("Xóa: Recycle Bin", "Delete: Recycle Bin")
                    })
                    .size(11.0)
                    .font(INTER_MEDIUM)
                    .color(if app.dedup_permanent {
                        t.danger_text
                    } else {
                        t.ok_text
                    }),
                )
                .padding([5, 10])
                .style(theme::ghost_pill_btn(t))
                .on_press(Message::ToggleDedupPermanent),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let action_row = row![
                text(format!(
                    "{} {} · {} {} ({})",
                    filtered_groups.len(),
                    l.t("nhóm hiển thị", "groups shown"),
                    sel_paths.len(),
                    l.t("tệp sẽ xử lý", "selected"),
                    format_bytes(sel_bytes)
                ))
                .size(11.0)
                .font(MONO_MEDIUM)
                .color(t.text_secondary),
                space::horizontal(),
                if !sel_paths.is_empty() {
                    Element::from(
                        button(
                            text(l.t("Xem trước Dry-Run", "Dry-Run Preview"))
                                .size(11.0)
                                .font(INTER_SEMIBOLD),
                        )
                        .padding([6, 11])
                        .style(theme::ghost_pill_btn(t))
                        .on_press(Message::PreviewDedupTrash),
                    )
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                },
                if !hl_pairs.is_empty() {
                    Element::from(
                        button(
                            row![
                                icons::link(13.5, t.accent_text),
                                text(format!(
                                    "{} ({} · {})",
                                    l.t("Gộp Hardlink", "Hardlink Merge"),
                                    hl_pairs.len(),
                                    format_bytes(hl_bytes)
                                ))
                                .size(11.0)
                                .font(INTER_SEMIBOLD),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .padding([6, 12])
                        .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
                        .on_press(Message::RequestDedupHardlink),
                    )
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                },
                if !sel_paths.is_empty() {
                    Element::from(
                        button(
                            row![
                                icons::uninstall(13.5, Color::WHITE),
                                text(format!(
                                    "{} ({})",
                                    l.t("Xóa bản thừa", "Remove Duplicates"),
                                    format_bytes(sel_bytes)
                                ))
                                .size(11.0)
                                .font(INTER_SEMIBOLD),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .padding([6, 13])
                        .style(theme::danger_cta_btn(t))
                        .on_press(Message::RequestDedupTrash),
                    )
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                },
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let policy_bar = container(column![policy_row, action_row].spacing(8))
                .width(Length::Fill)
                .padding([9, 13])
                .style(theme::bento_safety_card_style(t));

            page = page.push(policy_bar);

            let total_groups = filtered_groups.len();
            let shown_groups = total_groups.min(app.dedup_limit);

            if total_groups == 0 {
                page = page.push(
                    container(
                        container(
                            text(l.t(
                                "Không có nhóm trùng lặp nào khớp từ khóa tìm kiếm.",
                                "No duplicate groups match your filter.",
                            ))
                            .size(13.0)
                            .color(t.text_secondary),
                        )
                        .padding(24)
                        .style(theme::card_style(t)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
                );
            } else {
                let mut groups_col = Column::new().spacing(10);
                for g in filtered_groups.into_iter().take(app.dedup_limit) {
                    let g_header = row![
                        container(
                            text(format!("BLAKE3: {}…", &g.hash[..14.min(g.hash.len())]))
                                .size(10.0)
                                .font(MONO_MEDIUM)
                                .color(v_txt)
                        )
                        .padding([2, 8])
                        .style(theme::pill_badge_style(t, v_gfx)),
                        text(g.files.first().map(|f| f.name.as_str()).unwrap_or(""))
                            .size(13.0)
                            .font(INTER_SEMIBOLD)
                            .color(t.text_primary),
                        text(format!(
                            "({}× {})",
                            g.files.len(),
                            format_bytes(g.file_size)
                        ))
                        .size(11.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_muted),
                        space::horizontal(),
                        text(format!("-{}", format_bytes(g.wasted_bytes)))
                            .size(12.5)
                            .font(MONO_MEDIUM)
                            .color(t.warn_text),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center);

                    let mut files_col = Column::new().spacing(5);
                    for f in &g.files {
                        let remove = app.dedup_remove_set.contains(&f.path);
                        let badge_bg = if remove { t.danger } else { t.ok };
                        let badge_fg = if remove { t.danger_text } else { t.ok_text };

                        let toggle_btn = button(
                            row![
                                container(
                                    text(if remove {
                                        l.t("XÓA / GỘP", "REMOVE")
                                    } else {
                                        l.t("GIỮ LẠI", "KEEP")
                                    })
                                    .size(9.5)
                                    .font(MONO_MEDIUM)
                                    .color(badge_fg)
                                )
                                .padding([2, 7])
                                .style(theme::pill_badge_style(t, badge_bg)),
                                text(f.path.clone())
                                    .size(11.5)
                                    .font(MONO_MEDIUM)
                                    .color(if remove {
                                        t.text_secondary
                                    } else {
                                        t.text_primary
                                    })
                                    .width(Length::Fill),
                                text(format_unix_local(f.modified_ts))
                                    .size(10.5)
                                    .font(MONO_MEDIUM)
                                    .color(t.text_muted),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(move |_, _| button::Style {
                            background: None,
                            text_color: t.text_primary,
                            ..Default::default()
                        })
                        .on_press(Message::ToggleDedupRemove(g.hash.clone(), f.path.clone()));

                        let open_btn = button(icons::external(13.0, t.text_muted))
                            .padding(5)
                            .style(theme::icon_action_btn(t, false))
                            .on_press(Message::OpenInExplorer(f.path.clone()));

                        let row_alpha = if t.is_dark { 0.08 } else { 0.09 };
                        let file_row = container(
                            row![toggle_btn, open_btn]
                                .spacing(4)
                                .padding(Padding {
                                    top: 0.0,
                                    right: 6.0,
                                    bottom: 0.0,
                                    left: 0.0,
                                })
                                .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(theme::with_alpha(
                                badge_bg, row_alpha,
                            ))),
                            border: Border {
                                color: theme::with_alpha(badge_bg, 0.24),
                                width: 1.0,
                                radius: border::Radius::from(11.0),
                            },
                            ..Default::default()
                        });

                        files_col = files_col.push(file_row);
                    }

                    let group_card = container(column![g_header, files_col].spacing(10))
                        .width(Length::Fill)
                        .padding(14)
                        .style(theme::card_style(t));
                    groups_col = groups_col.push(group_card);
                }

                if total_groups > shown_groups {
                    let rem = total_groups - shown_groups;
                    groups_col = groups_col.push(
                        container(
                            button(
                                text(format!(
                                    "{} (+{} / {} {})",
                                    l.t("Tải thêm nhóm trùng lặp", "Load More Duplicate Groups"),
                                    rem.min(120),
                                    format_count(rem as u64),
                                    l.t("nhóm còn lại", "remaining")
                                ))
                                .size(12.0)
                                .font(INTER_MEDIUM),
                            )
                            .padding([8, 18])
                            .style(theme::ghost_pill_btn(t))
                            .on_press(Message::LoadMoreDedup),
                        )
                        .width(Length::Fill)
                        .padding([8, 0])
                        .center_x(Length::Fill),
                    );
                }

                page = page.push(
                    scrollable(groups_col.padding([0, 4]))
                        .height(Length::Fill)
                        .style(theme::scrollable_style(t)),
                );
            }
        } else {
            page = page.push(
                container(
                    container(
                        column![
                            icons::check(38.0, t.ok),
                            text(l.t(
                                "Không tìm thấy tệp trùng lặp nào!",
                                "Zero duplicate files found!"
                            ))
                            .size(14.0)
                            .font(INTER_SEMIBOLD)
                            .color(t.ok_text),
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
                .center_y(Length::Fill),
            );
        }
    } else if app.dedup_scanning {
        let (stage_label, detail_txt, stats_line, pct) = if let Some(ref p) = app.dedup_progress {
            let lbl = match p.stage {
                1 => l.t(
                    "Tầng 1/4: Thu thập tệp & Lọc Inode",
                    "Stage 1/4: Collecting Files & Inodes",
                ),
                2 => l.t(
                    "Tầng 2/4: Pre-Hash 4KB Đầu/Giữa/Cuối",
                    "Stage 2/4: 4KB Head/Mid/Tail Pre-Hash",
                ),
                3 => l.t(
                    "Tầng 3/4: Băm toàn bộ SIMD BLAKE3",
                    "Stage 3/4: Full SIMD BLAKE3 Hashing",
                ),
                _ => l.t(
                    "Tầng 4/4: Tổng hợp nhóm trùng lặp",
                    "Stage 4/4: Assembling Groups",
                ),
            };
            let progress_pct = if p.files_total > 0 {
                let stage_base = match p.stage {
                    1 => 5.0,
                    2 => 25.0,
                    3 => 55.0,
                    _ => 95.0,
                };
                let stage_span = match p.stage {
                    2 => 30.0,
                    3 => 40.0,
                    _ => 5.0,
                };
                (stage_base + (p.files_processed as f32 / p.files_total as f32) * stage_span)
                    .clamp(5.0, 99.0)
            } else {
                15.0
            };
            let det = if p.files_total > 0 {
                format!(
                    "{} / {} {} · {}",
                    format_count(p.files_processed),
                    format_count(p.files_total),
                    l.t("ứng viên", "candidates"),
                    format_duration(p.elapsed_ms)
                )
            } else {
                format!(
                    "{} {} · {}",
                    format_count(p.files_processed),
                    l.t("tệp đã duyệt", "files scanned"),
                    format_duration(p.elapsed_ms)
                )
            };
            let stats = format!(
                "{}: {} · {}: {} · {}: {}",
                l.t("Cùng kích thước", "Size matches"),
                format_count(p.size_candidates),
                l.t("Pre-Hash", "Pre-Hash"),
                format_count(p.prehash_candidates),
                l.t("Nhóm trùng", "Groups"),
                format_count(p.groups_found),
            );
            (lbl, det, stats, progress_pct)
        } else {
            (
                l.t(
                    "Đang khởi tạo Pipeline BLAKE3 SIMD 4 tầng...",
                    "Initializing 4-Stage SIMD BLAKE3 Pipeline...",
                ),
                String::new(),
                String::new(),
                6.0,
            )
        };

        let fill_p = (pct.round() as u16).clamp(2, 100);
        let empty_p = 100u16.saturating_sub(fill_p).max(1);
        let bar = container(
            row![
                container(space::horizontal())
                    .width(Length::FillPortion(fill_p))
                    .height(Length::Fixed(6.0))
                    .style(theme::bento_progress_fill_style(v_gfx, t.accent_from)),
                space::horizontal().width(Length::FillPortion(empty_p)),
            ]
            .width(Length::Fill),
        )
        .width(Length::Fixed(380.0))
        .height(Length::Fixed(6.0))
        .style(theme::progress_track_style(t));

        let mut progress_col = column![
            loading_spinner(52.0, app.phase, t),
            text(stage_label)
                .size(16.0)
                .font(INTER_SEMIBOLD)
                .color(v_txt),
            bar,
            text(detail_txt)
                .size(12.5)
                .font(MONO_MEDIUM)
                .color(t.accent_text),
        ]
        .spacing(10)
        .align_x(Alignment::Center);

        if !stats_line.is_empty() {
            progress_col = progress_col.push(
                text(stats_line)
                    .size(11.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_secondary),
            );
        }

        progress_col = progress_col.push(
            button(
                text(l.t("Dừng quét (Esc)", "Cancel Scan (Esc)"))
                    .size(12.0)
                    .font(INTER_MEDIUM),
            )
            .padding([7, 18])
            .style(theme::accent_soft_btn(t, t.danger, t.danger_text))
            .on_press(Message::CancelDedup),
        );

        page = page.push(
            container(
                container(progress_col)
                    .padding(26)
                    .style(theme::bento_hero_style(t)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        );
    } else {
        page = page.push(
            container(
                container(
                    column![
                        icons::dedup(42.0, v_gfx),
                        text(l.t(
                            "Thêm một hoặc nhiều thư mục rồi nhấn Bắt đầu quét BLAKE3",
                            "Add one or more folders and click Start BLAKE3 Scan"
                        ))
                        .size(13.5)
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
            .center_y(Length::Fill),
        );
    }

    page.into()
}

fn funnel_card<'a>(
    t: StudioTheme,
    title: &'static str,
    value: String,
    accent: Color,
) -> Element<'a, Message> {
    container(bento_tile(
        t,
        14,
        column![
            text(title).size(10.0).font(MONO_MEDIUM).color(t.text_muted),
            text(value).size(18.0).font(MONO_MEDIUM).color(accent),
        ]
        .spacing(4),
    ))
    .width(Length::FillPortion(1))
    .into()
}
