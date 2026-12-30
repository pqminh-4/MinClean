#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod i18n;
mod icons;
mod ipc;
mod theme;
mod views;
mod viz;

use app::MinCleanApp;
use iced::{window, Size};

fn load_window_icon() -> Option<window::Icon> {
    let png_bytes = include_bytes!("../assets/icons/icon.png");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];

    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in raw.as_chunks::<3>().0 {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in raw.as_chunks::<2>().0 {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::Indexed => return None,
    };

    window::icon::from_rgba(rgba, info.width, info.height).ok()
}

pub fn main() -> iced::Result {
    // Single-instance handoff: forward Explorer "Scan with MinClean" into the active window
    // instead of spawning a second ~150 MB GPU process (skipped during automated --qa-capture).
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let is_qa = raw_args.iter().any(|a| a == "--qa-capture");
    if !is_qa {
        let scan_arg = raw_args
            .windows(2)
            .find(|w| w[0] == "--scan")
            .map(|w| w[1].as_str());
        if ipc::try_handoff_to_existing_instance(scan_arg) {
            return Ok(());
        }
    }

    iced::application(MinCleanApp::boot, MinCleanApp::update, MinCleanApp::view)
        .title(MinCleanApp::title)
        .theme(MinCleanApp::theme)
        .subscription(MinCleanApp::subscription)
        .font(theme::FONT_INTER_REGULAR)
        .font(theme::FONT_INTER_MEDIUM)
        .font(theme::FONT_INTER_SEMIBOLD)
        .font(theme::FONT_INTER_BOLD)
        .font(theme::FONT_MONO_REGULAR)
        .font(theme::FONT_MONO_MEDIUM)
        .default_font(theme::INTER)
        .window(window::Settings {
            size: Size::new(1180.0, 700.0),
            min_size: Some(Size::new(920.0, 580.0)),
            decorations: false,
            resizable: true,
            exit_on_close_request: false,
            position: window::Position::Centered,
            icon: load_window_icon(),
            ..Default::default()
        })
        .run()
}
