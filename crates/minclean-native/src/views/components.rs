use crate::app::Message;
use crate::theme::with_alpha;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, LineCap, Path, Stroke};
use iced::{Element, Length, Point, Rectangle, Renderer, Theme};
use minstudio_ui::StudioTheme;
use std::f32::consts::TAU;

struct SpinnerProgram {
    phase: f32,
    theme: StudioTheme,
}

impl canvas::Program<Message> for SpinnerProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let radius = (bounds.width.min(bounds.height) * 0.42).max(6.0);
        let stroke_w = (radius * 0.18).clamp(2.2, 4.5);

        // Background track ring
        frame.stroke(
            &Path::circle(center, radius),
            Stroke::default()
                .with_color(with_alpha(
                    self.theme.accent_from,
                    if self.theme.is_dark { 0.18 } else { 0.22 },
                ))
                .with_width(stroke_w),
        );

        // Animated primary comet arc
        let start_a = self.phase * 3.8;
        let span = TAU * 0.62;
        let steps = 28usize;
        let arc = Path::new(|b| {
            for i in 0..=steps {
                let a = start_a + span * (i as f32 / steps as f32);
                let pt = Point::new(center.x + a.cos() * radius, center.y + a.sin() * radius);
                if i == 0 {
                    b.move_to(pt);
                } else {
                    b.line_to(pt);
                }
            }
        });
        frame.stroke(
            &arc,
            Stroke::default()
                .with_color(self.theme.accent_from)
                .with_width(stroke_w)
                .with_line_cap(LineCap::Round),
        );

        // Inner counter-rotating accent dot
        let inner_r = radius * 0.52;
        let dot_a = -self.phase * 2.4;
        let dot_pt = Point::new(
            center.x + dot_a.cos() * inner_r,
            center.y + dot_a.sin() * inner_r,
        );
        frame.fill(
            &Path::circle(dot_pt, (stroke_w * 0.72).max(2.0)),
            self.theme.accent_to,
        );

        vec![frame.into_geometry()]
    }
}

/// Animated GPU arc spinner driven by `app.phase`.
pub fn loading_spinner<'a>(size: f32, phase: f32, theme: StudioTheme) -> Element<'a, Message> {
    canvas::Canvas::new(SpinnerProgram { phase, theme })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

/// Suggests a safe official CLI command for read-only telemetry caches (Docker Desktop, WSL2 VHDX, etc.).
pub fn suggested_cli_for_readonly_cache(id: &str, name: &str, path: &str) -> Option<&'static str> {
    let id_l = id.to_ascii_lowercase();
    let name_l = name.to_ascii_lowercase();
    let path_l = path.to_ascii_lowercase();
    if id_l.contains("docker") || name_l.contains("docker") || path_l.contains("docker") {
        Some("docker system prune -af --volumes")
    } else if id_l.contains("wsl") || name_l.contains("wsl") || path_l.contains("ext4.vhdx") {
        Some("wsl --shutdown")
    } else if id_l.contains("conda") || name_l.contains("conda") {
        Some("conda clean --all -y")
    } else if id_l.contains("pnpm") || name_l.contains("pnpm") {
        Some("pnpm store prune")
    } else if id_l.contains("go") && name_l.contains("go") {
        Some("go clean -modcache")
    } else {
        None
    }
}
