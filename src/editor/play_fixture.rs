//! Static Play-page visual fixture.
//!
//! Prompt 01 renders an explicitly unconnected layout fixture (deterministic
//! ribbons) with a "Waiting for audio visualization" status. The real
//! audio-reactive visualizer arrives in prompt 03; nothing here reads audio.
//! Colors come from the active palette.

use super::Message;
use super::theme::Palette;
use super::widgets::color;
use nice_plug_iced::iced::{self, Point, Rectangle, widget::canvas};

pub struct PlayFixture {
    p: Palette,
}

impl PlayFixture {
    pub fn new(p: &Palette) -> Self {
        Self { p: *p }
    }
}

impl canvas::Program<Message> for PlayFixture {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        rect: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let p = &self.p;
        let mut f = canvas::Frame::new(renderer, rect.size());
        let w = rect.width;
        let h = rect.height;
        // Faint vertical grid.
        let grid = color(p.border).scale_alpha(0.3);
        for i in 0..=16 {
            let x = w * i as f32 / 16.;
            f.stroke(
                &canvas::Path::line(Point::new(x, 0.), Point::new(x, h)),
                canvas::Stroke::default().with_color(grid).with_width(0.6),
            );
        }
        // Deterministic flowing ribbons spanning the full width (fixture, not
        // signal-derived). Prompt 03 replaces this with the real visualizer.
        for band in 0..5 {
            let phase = band as f32 * 0.7;
            let amp = 0.16 + 0.05 * band as f32;
            let path = canvas::Path::new(|p| {
                for i in 0..=200 {
                    let u = i as f32 / 200.;
                    let y = h * 0.5
                        + (u * std::f32::consts::TAU * 1.5 + phase).sin() * h * amp
                        + (u * std::f32::consts::TAU * 3.0 + phase * 2.0).sin() * h * 0.05;
                    let pos = Point::new(u * w, y);
                    if i == 0 {
                        p.move_to(pos)
                    } else {
                        p.line_to(pos)
                    }
                }
            });
            let col = if band % 2 == 0 { p.accent } else { p.mod_accent };
            f.stroke(
                &path,
                canvas::Stroke::default()
                    .with_width(1.6)
                    .with_color(color(col).scale_alpha(0.3 + 0.12 * band as f32)),
            );
        }
        vec![f.into_geometry()]
    }
}