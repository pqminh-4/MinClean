use crate::app::{Message, MinCleanApp};
use crate::i18n::{format_bytes, Lang};
use crate::icons;
use crate::theme::{self, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use iced::border;
use iced::widget::{button, column, container, mouse_area, opaque, row, scrollable, space, text};
use iced::{Alignment, Background, Border, Element, Length};

pub fn view(app: &MinCleanApp) -> Option<Element<'_, Message>> {
    if !app.update_modal_open {
        return None;
    }
    let info = app.update_available.as_ref()?;
    let l = app.lang;
    let p = app.palette();

    let mode_label = if info.install_kind.is_all_users() {
        l.t(
            "Cập nhật bộ cài (Mọi người dùng)",
            "Silent Setup (All Users)",
        )
    } else if info.install_kind.is_nsis() {
        l.t("Cập nhật bộ cài tự động", "Silent Setup Update")
    } else {
        l.t("Hoán đổi Portable nguyên tử", "Portable Atomic Swap")
    };

    let notes = match l {
        Lang::Vi if !info.notes_vi.trim().is_empty() => info.notes_vi.as_str(),
        Lang::En if !info.notes_en.trim().is_empty() => info.notes_en.as_str(),
        _ => {
            if !info.notes_en.trim().is_empty() {
                info.notes_en.as_str()
            } else {
                info.notes_vi.as_str()
            }
        }
    };

    let header = row![
        icons::brand_orb(34.0),
        column![
            text(l.t("Phiên bản mới đã sẵn sàng", "New Version Available"))
                .size(16)
                .font(INTER_BOLD)
                .color(p.text_primary),
            row![
                container(
                    text(format!("v{}", info.current_version))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(p.text_secondary)
                )
                .padding([2, 8])
                .style(theme::pill_badge_style(p, p.text_muted)),
                text("→").size(12).color(p.sage_jade),
                container(
                    text(format!("v{}", info.version))
                        .size(11)
                        .font(MONO_MEDIUM)
                        .color(p.mint_slate)
                )
                .padding([2, 9])
                .style(theme::pill_badge_style(p, p.mint_slate)),
                container(
                    text(mode_label)
                        .size(10)
                        .font(MONO_MEDIUM)
                        .color(p.sage_jade)
                )
                .padding([2, 8])
                .style(theme::pill_badge_style(p, p.sage_jade)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(5)
        .width(Length::Fill),
        button(icons::close(14.0, p.text_secondary))
            .padding(6)
            .style(theme::win_control_btn(p, false))
            .on_press_maybe((!app.update_downloading).then_some(Message::CloseUpdateModal)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let security_strip = container(
        row![
            icons::shield(14.0, p.mint_slate),
            text(l.t(
                "Đã xác thực chữ ký số Ed25519 · Kiểm tra băm BLAKE3 trước khi cài",
                "Ed25519 Signature Verified · BLAKE3 Checksum Verified Before Apply"
            ))
            .size(11.5)
            .color(p.mint_slate)
            .width(Length::Fill),
            text(format_bytes(info.artifact.size_bytes))
                .size(11.5)
                .font(MONO_MEDIUM)
                .color(p.text_secondary),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([9, 13])
    .style(theme::card_accent(p, p.mint_slate));

    let notes_box = container(
        column![
            row![
                text(l.t("Ghi chú phát hành (Changelog)", "Release Notes"))
                    .size(12)
                    .font(INTER_SEMIBOLD)
                    .color(p.text_secondary),
                space::horizontal(),
                button(
                    row![
                        icons::external(12.0, p.sage_jade),
                        text("GitHub")
                            .size(11)
                            .font(INTER_MEDIUM)
                            .color(p.sage_jade),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                )
                .padding([3, 8])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::OpenReleaseUrl(info.release_url.clone())),
            ]
            .align_y(Alignment::Center),
            scrollable(
                text(notes.to_string())
                    .size(12.5)
                    .color(p.text_primary)
                    .width(Length::Fill)
            )
            .height(Length::Fixed(160.0))
            .style(theme::scrollable_style(p)),
        ]
        .spacing(8),
    )
    .width(Length::Fill)
    .padding(14)
    .style(theme::card_style(p));

    let mut body = column![header, security_strip, notes_box].spacing(14);

    if let Some(ref err_msg) = app.update_error {
        body = body.push(
            container(text(err_msg.clone()).size(11.5).color(p.muted_coral))
                .width(Length::Fill)
                .padding([10, 14])
                .style(theme::card_accent(p, p.muted_coral)),
        );
    }

    if app.update_downloading {
        let prog = app.update_progress.clone().unwrap_or_default();
        let total = prog.total_bytes.max(info.artifact.size_bytes).max(1);
        let pct = ((prog.downloaded_bytes as f64 / total as f64) * 100.0).clamp(0.0, 100.0);
        let fill_p = ((pct * 10.0).round() as u16).max(12);
        let empty_p = 1000u16.saturating_sub(fill_p).max(1);

        let status_line = if prog.verifying {
            l.t(
                "Đang xác thực mã băm BLAKE3 & chuẩn bị khởi động lại...",
                "Verifying BLAKE3 checksum & preparing restart...",
            )
            .to_string()
        } else {
            format!(
                "{:.0}% · {} / {} · {}/s",
                pct,
                format_bytes(prog.downloaded_bytes),
                format_bytes(total),
                format_bytes(prog.bytes_per_sec)
            )
        };

        let bar = container(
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
        .width(Length::Fill)
        .height(Length::Fixed(6.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_track)),
            border: Border {
                radius: border::Radius::from(999.0),
                ..Default::default()
            },
            ..Default::default()
        });

        body = body.push(
            column![
                row![
                    text(status_line)
                        .size(12)
                        .font(MONO_MEDIUM)
                        .color(p.sage_jade)
                        .width(Length::Fill),
                    button(text(l.t("Hủy tải", "Cancel")).size(11.5).font(INTER_MEDIUM))
                        .padding([5, 12])
                        .style(theme::accent_soft_btn(p, p.muted_coral))
                        .on_press_maybe((!prog.verifying).then_some(Message::CancelUpdateDownload)),
                ]
                .align_y(Alignment::Center),
                bar,
            ]
            .spacing(8),
        );
    } else {
        if app.elevation.is_elevated {
            body = body.push(
                text(l.t(
                    "MinClean sẽ tự giữ nguyên quyền Administrator (MFT Turbo) sau khi khởi động lại.",
                    "MinClean will automatically preserve Administrator (MFT Turbo) elevation on restart."
                ))
                .size(11)
                .color(p.warm_amber),
            );
        }

        let actions = row![
            button(
                text(l.t("Bỏ qua bản này", "Skip This Version"))
                    .size(12)
                    .font(INTER_MEDIUM)
            )
            .padding([8, 13])
            .style(theme::ghost_pill_btn(p))
            .on_press(Message::SkipAvailableVersion),
            space::horizontal(),
            button(text(l.t("Để sau", "Later")).size(12).font(INTER_MEDIUM))
                .padding([8, 15])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::CloseUpdateModal),
            button(
                row![
                    icons::download(14.0, p.text_on_cta),
                    text(l.t("Tải & Cập nhật", "Download & Update"))
                        .size(12.5)
                        .font(INTER_BOLD),
                ]
                .spacing(7)
                .align_y(Alignment::Center)
            )
            .padding([8, 20])
            .style(theme::primary_cta_btn(p))
            .on_press(Message::StartUpdateDownload),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        body = body.push(actions);
    }

    let modal_card = opaque(
        container(body)
            .max_width(560.0)
            .padding(22)
            .style(theme::modal_card_style(p)),
    );

    Some(opaque(
        mouse_area(
            container(modal_card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(theme::modal_backdrop_style(p)),
        )
        .on_press(Message::CloseUpdateModal),
    ))
}
