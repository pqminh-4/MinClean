use crate::app::{KeepPolicy, Message, MinCleanApp};
use crate::i18n::{format_bytes, format_count, format_duration, format_unix_local};
use crate::icons;
use crate::theme::{self, Palette, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use iced::border;
use iced::widget::{button, column, container, row, scrollable, space, text, Column};
use iced::{Alignment, Background, Border, Color, Element, Length};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let p = app.palette();

    let mut size_pills = row![].spacing(6).align_y(Alignment::Center);
    for (kb, label) in [
        (10u64, "≥10KB"),
        (100, "≥100KB"),
        (1024, "≥1MB"),
        (10240, "≥10MB"),
    ] {
        size_pills = size_pills.push(
            button(text(label).size(11).font(MONO_MEDIUM))
                .padding([6, 10])
                .style(theme::drive_pill_btn(p, app.dedup_min_kb == kb))
                .on_press(Message::SetDedupMinKb(kb)),
        );
    }

    let scan_btn: Element<'_, Message> = if app.dedup_scanning {
        button(
            text(l.t("Dừng quét (Esc)", "Stop (Esc)"))
                .size(12.5)
                .font(INTER_SEMIBOLD),
        )
        .padding([8, 16])
        .style(theme::accent_soft_btn(p, p.muted_coral))
        .on_press(Message::CancelDedup)
        .into()
    } else {
        button(
            row![
                icons::zap(14.0, p.text_on_cta),
                text(l.t("Bắt đầu quét BLAKE3", "Start BLAKE3 Scan"))
                    .size(12.5)
                    .font(INTER_BOLD),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding([8, 18])
        .style(theme::primary_cta_btn(p))
        .on_press_maybe((!app.dedup_roots.is_empty()).then_some(Message::StartDedup))
        .into()
    };

    let header = row![
        column![
            text(l.t("Tìm File Trùng Lặp BLAKE3", "BLAKE3 Duplicate Finder"))
                .size(18)
                .font(INTER_BOLD)
                .color(p.text_primary),
            text(l.t(
                "Pipeline 4 tầng: Lọc kích thước & Inode → Pre-Hash 4KB → Băm SIMD BLAKE3 → Recycle Bin / NTFS Hardlink",
                "4-stage funnel: Size & Inode Buckets → 4KB Pre-Hash → Full SIMD BLAKE3 → Recycle Bin / NTFS Hardlink"
            ))
            .size(12.5)
            .color(p.text_secondary),
        ]
        .spacing(4)
        .width(Length::Fill),
        space::horizontal(),
        size_pills,
        scan_btn,
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut roots_row = row![text(l.t("Thư mục quét:", "Target Folders:"))
        .size(12)
        .color(p.text_secondary),]
    .spacing(8)
    .align_y(Alignment::Center);

    for r in &app.dedup_roots {
        roots_row = roots_row.push(
            container(
                row![
                    text(r.clone())
                        .size(11.5)
                        .font(MONO_MEDIUM)
                        .color(p.text_primary),
                    button(text("×").size(12).color(p.text_muted))
                        .padding([0, 4])
                        .style(theme::win_control_btn(p, true))
                        .on_press(Message::RemoveDedupRoot(r.clone())),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(theme::card_style(p)),
        );
    }

    let roots_bar = container(
        row![
            scrollable(roots_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(3).scroller_width(3),
                ))
                .width(Length::Fill)
                .style(theme::scrollable_style(p)),
            button(
                row![
                    icons::folder(13.0, p.soft_violet),
                    text(l.t("+ Thêm thư mục", "+ Add Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(theme::accent_soft_btn(p, p.soft_violet))
            .on_press(Message::PickDedupRoot),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10, 14])
    .style(theme::card_style(p));

    let mut page = column![header, roots_bar].spacing(12).height(Length::Fill);

    if let Some(ref res) = app.dedup_result {
        let funnel = row![
            funnel_card(
                p,
                l.t("1. Lọc kích thước", "1. Size Buckets"),
                format!(
                    "{} / {}",
                    format_count(res.size_candidates),
                    format_count(res.files_scanned)
                ),
                p.sage_jade
            ),
            funnel_card(
                p,
                l.t("2. Pre-Hash 4KB", "2. 4KB Pre-Hash"),
                format_count(res.prehash_candidates),
                p.soft_violet
            ),
            funnel_card(
                p,
                l.t("3. Băm BLAKE3", "3. Full BLAKE3"),
                format_duration(res.elapsed_ms),
                p.mint_slate
            ),
            funnel_card(
                p,
                l.t("4. Lãng phí", "4. Wasted Space"),
                format_bytes(res.total_wasted_bytes),
                p.warm_amber
            ),
        ]
        .spacing(10);
        page = page.push(funnel);

        if !res.groups.is_empty() {
            let (sel_paths, sel_bytes, hl_pairs, hl_bytes) = app.compute_dedup_selection();

            let policy_bar = row![
                button(
                    text(l.t("Giữ mới nhất", "Keep Newest"))
                        .size(11.5)
                        .font(INTER_MEDIUM)
                )
                .padding([6, 11])
                .style(theme::drive_pill_btn(
                    p,
                    app.dedup_policy == KeepPolicy::Newest
                ))
                .on_press(Message::SetDedupPolicy(KeepPolicy::Newest)),
                button(
                    text(l.t("Giữ cũ nhất", "Keep Oldest"))
                        .size(11.5)
                        .font(INTER_MEDIUM)
                )
                .padding([6, 11])
                .style(theme::drive_pill_btn(
                    p,
                    app.dedup_policy == KeepPolicy::Oldest
                ))
                .on_press(Message::SetDedupPolicy(KeepPolicy::Oldest)),
                button(
                    text(l.t("Đường dẫn ngắn nhất", "Shortest Path"))
                        .size(11.5)
                        .font(INTER_MEDIUM)
                )
                .padding([6, 11])
                .style(theme::drive_pill_btn(
                    p,
                    app.dedup_policy == KeepPolicy::Shortest
                ))
                .on_press(Message::SetDedupPolicy(KeepPolicy::Shortest)),
                button(
                    text(if app.dedup_permanent {
                        l.t("Xóa: Vĩnh viễn", "Delete: Permanent")
                    } else {
                        l.t("Xóa: Recycle Bin", "Delete: Recycle Bin")
                    })
                    .size(11)
                    .font(INTER_MEDIUM)
                    .color(if app.dedup_permanent {
                        p.muted_coral
                    } else {
                        p.mint_slate
                    }),
                )
                .padding([6, 10])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::ToggleDedupPermanent),
                space::horizontal(),
                if !hl_pairs.is_empty() {
                    Element::from(
                        button(
                            row![
                                icons::link(14.0, p.sage_jade),
                                text(format!(
                                    "{} ({} · {})",
                                    l.t("Gộp Hardlink", "Hardlink Merge"),
                                    hl_pairs.len(),
                                    format_bytes(hl_bytes)
                                ))
                                .size(11.5)
                                .font(INTER_SEMIBOLD),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .padding([7, 13])
                        .style(theme::accent_soft_btn(p, p.sage_jade))
                        .on_press(Message::RequestDedupHardlink),
                    )
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                },
                if !sel_paths.is_empty() {
                    Element::from(
                        button(
                            row![
                                icons::uninstall(14.0, Color::WHITE),
                                text(format!(
                                    "{} ({})",
                                    l.t("Xóa bản thừa", "Remove Duplicates"),
                                    format_bytes(sel_bytes)
                                ))
                                .size(11.5)
                                .font(INTER_SEMIBOLD),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .padding([7, 13])
                        .style(theme::danger_cta_btn(p))
                        .on_press(Message::RequestDedupTrash),
                    )
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                },
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            page = page.push(policy_bar);

            let total_groups = res.groups.len();
            let shown_groups = total_groups.min(app.dedup_limit);

            let mut groups_col = Column::new().spacing(10);
            for g in res.groups.iter().take(app.dedup_limit) {
                let g_header = row![
                    container(
                        text(format!("BLAKE3: {}…", &g.hash[..14.min(g.hash.len())]))
                            .size(10.5)
                            .font(MONO_MEDIUM)
                            .color(p.soft_violet)
                    )
                    .padding([2, 8])
                    .style(theme::pill_badge_style(p, p.soft_violet)),
                    text(g.files.first().map(|f| f.name.as_str()).unwrap_or(""))
                        .size(13)
                        .font(INTER_SEMIBOLD)
                        .color(p.text_primary),
                    text(format!(
                        "({}× {})",
                        g.files.len(),
                        format_bytes(g.file_size)
                    ))
                    .size(11.5)
                    .font(MONO_MEDIUM)
                    .color(p.text_muted),
                    space::horizontal(),
                    text(format!("-{}", format_bytes(g.wasted_bytes)))
                        .size(12.5)
                        .font(MONO_MEDIUM)
                        .color(p.warm_amber),
                ]
                .spacing(10)
                .align_y(Alignment::Center);

                let mut files_col = Column::new().spacing(4);
                for f in &g.files {
                    let remove = app.dedup_remove_set.contains(&f.path);
                    let badge_col = if remove { p.muted_coral } else { p.mint_slate };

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
                                .color(badge_col)
                            )
                            .padding([2, 7])
                            .style(theme::pill_badge_style(p, badge_col)),
                            text(f.path.clone())
                                .size(11.5)
                                .font(MONO_MEDIUM)
                                .color(if remove {
                                    p.text_secondary
                                } else {
                                    p.text_primary
                                })
                                .width(Length::Fill),
                            text(format_unix_local(f.modified_ts))
                                .size(10.5)
                                .font(MONO_MEDIUM)
                                .color(p.text_muted),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(move |_, _| button::Style {
                        background: None,
                        text_color: p.text_primary,
                        ..Default::default()
                    })
                    .on_press(Message::ToggleDedupRemove(g.hash.clone(), f.path.clone()));

                    let open_btn = button(icons::external(13.0, p.text_muted))
                        .padding(5)
                        .style(theme::win_control_btn(p, false))
                        .on_press(Message::OpenInExplorer(f.path.clone()));

                    let file_row = container(
                        row![toggle_btn, open_btn]
                            .spacing(4)
                            .padding(iced::Padding {
                                top: 0.0,
                                right: 6.0,
                                bottom: 0.0,
                                left: 0.0,
                            })
                            .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if remove {
                            theme::with_alpha(p.muted_coral, 0.06)
                        } else {
                            theme::with_alpha(p.mint_slate, 0.06)
                        })),
                        border: Border {
                            radius: border::Radius::from(8.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    });

                    files_col = files_col.push(file_row);
                }

                let group_card = container(column![g_header, files_col].spacing(10))
                    .width(Length::Fill)
                    .padding(14)
                    .style(theme::card_style(p));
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
                            .size(12)
                            .font(INTER_MEDIUM),
                        )
                        .padding([8, 18])
                        .style(theme::ghost_pill_btn(p))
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
                    .style(theme::scrollable_style(p)),
            );
        } else {
            page = page.push(
                container(
                    column![
                        icons::check(38.0, p.mint_slate),
                        text(l.t(
                            "Không tìm thấy tệp trùng lặp nào!",
                            "Zero duplicate files found!"
                        ))
                        .size(14)
                        .font(INTER_SEMIBOLD)
                        .color(p.mint_slate),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
            );
        }
    } else if app.dedup_scanning {
        // Real-time 4-Stage Funnel Telemetry + In-Hero Cancel Button (P2)
        let (stage_label, detail_txt, pct, live_funnel) = if let Some(ref prog) = app.dedup_progress
        {
            let lbl = match prog.stage {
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
            let progress_pct = if prog.files_total > 0 {
                let stage_base = match prog.stage {
                    1 => 5.0,
                    2 => 25.0,
                    3 => 55.0,
                    _ => 95.0,
                };
                let stage_span = match prog.stage {
                    2 => 30.0,
                    3 => 40.0,
                    _ => 5.0,
                };
                (stage_base + (prog.files_processed as f32 / prog.files_total as f32) * stage_span)
                    .clamp(5.0, 99.0)
            } else {
                15.0
            };
            let det = if prog.files_total > 0 {
                format!(
                    "{} / {} {} · {}",
                    format_count(prog.files_processed),
                    format_count(prog.files_total),
                    l.t("ứng viên", "candidates"),
                    format_duration(prog.elapsed_ms)
                )
            } else {
                format!(
                    "{} {} · {}",
                    format_count(prog.files_processed),
                    l.t("tệp đã duyệt", "files scanned"),
                    format_duration(prog.elapsed_ms)
                )
            };
            let funnel = row![
                funnel_card(
                    p,
                    l.t("1. Ứng viên kích thước", "1. Size Candidates"),
                    format_count(prog.size_candidates),
                    p.sage_jade
                ),
                funnel_card(
                    p,
                    l.t("2. Qua Pre-Hash 4KB", "2. 4KB Pre-Hash"),
                    format_count(prog.prehash_candidates),
                    p.soft_violet
                ),
                funnel_card(
                    p,
                    l.t("3. Nhóm trùng tìm thấy", "3. Duplicate Groups"),
                    format_count(prog.groups_found),
                    p.mint_slate
                ),
                funnel_card(
                    p,
                    l.t("4. Thời gian quét", "4. Elapsed"),
                    format_duration(prog.elapsed_ms),
                    p.warm_amber
                ),
            ]
            .spacing(10);
            (lbl, det, progress_pct, Some(funnel))
        } else {
            (
                l.t(
                    "Đang khởi tạo Pipeline BLAKE3 SIMD 4 tầng...",
                    "Initializing 4-Stage SIMD BLAKE3 Pipeline...",
                ),
                String::new(),
                6.0,
                None,
            )
        };

        if let Some(funnel) = live_funnel {
            page = page.push(funnel);
        }

        let fill_p = (pct.round() as u16).clamp(2, 100);
        let empty_p = 100u16.saturating_sub(fill_p).max(1);
        let bar = container(
            row![
                container(space::horizontal())
                    .width(Length::FillPortion(fill_p))
                    .height(Length::Fixed(6.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(p.soft_violet)),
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

        page = page.push(
            container(
                column![
                    icons::brand_orb(56.0),
                    text(stage_label)
                        .size(16)
                        .font(INTER_SEMIBOLD)
                        .color(p.soft_violet),
                    bar,
                    text(detail_txt)
                        .size(12.5)
                        .font(MONO_MEDIUM)
                        .color(p.sage_jade),
                    button(
                        text(l.t("Hủy quét trùng lặp (Esc)", "Cancel Dedup Scan (Esc)"))
                            .size(12)
                            .font(INTER_MEDIUM)
                    )
                    .padding([8, 18])
                    .style(theme::accent_soft_btn(p, p.muted_coral))
                    .on_press(Message::CancelDedup),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        );
    } else {
        page = page.push(
            container(
                column![
                    icons::dedup(42.0, p.soft_violet),
                    text(l.t(
                        "Thêm một hoặc nhiều thư mục rồi nhấn Bắt đầu quét BLAKE3",
                        "Add one or more folders and click Start BLAKE3 Scan"
                    ))
                    .size(13.5)
                    .color(p.text_secondary),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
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
    p: Palette,
    title: &'static str,
    value: String,
    accent: Color,
) -> Element<'a, Message> {
    container(
        column![
            text(title).size(11).color(p.text_secondary),
            text(value).size(16).font(MONO_MEDIUM).color(accent),
        ]
        .spacing(4),
    )
    .width(Length::FillPortion(1))
    .padding([12, 14])
    .style(theme::card_style(p))
    .into()
}
