//! Static wavetable scope used as the oscillator/filter/env/LFO display.
//!
//! Read-only: it samples the existing wavetable bank for presentation and never
//! touches parameters or synthesis state.

use super::Message;
use super::design::{ACCENT, DISPLAY, TRACE};
use crate::bank;
use nice_plug_iced::iced::{self, Point, Rectangle, widget::canvas};

fn color(c: u32) -> iced::Color {
    iced::Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub struct Scope;

impl canvas::Program<Message> for Scope {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        rect: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, rect.size());
        let w = rect.width;
        let h = rect.height;
        // Grid.
        for i in 0..=8 {
            let x = w * i as f32 / 8.;
            f.stroke(
                &canvas::Path::line(Point::new(x, 0.), Point::new(x, h)),
                canvas::Stroke::default().with_color(color(DISPLAY)).with_width(0.75),
            );
        }
        for i in 0..=3 {
            let y = h * i as f32 / 3.;
            f.stroke(
                &canvas::Path::line(Point::new(0., y), Point::new(w, y)),
                canvas::Stroke::default().with_color(color(DISPLAY)).with_width(0.75),
            );
        }
        // Static ribbons from the wavetable bank (presentation only).
        for band in 0..6 {
            let m = 0.2 + 0.12 * band as f32;
            let path = canvas::Path::new(|p| {
                for i in 0..=160 {
                    let u = i as f32 / 160.;
                    let a = u * std::f32::consts::TAU;
                    let (left, right, fraction) = bank::position(m);
                    let v = crate::dsp::blend(
                        bank::sample(left, a),
                        bank::sample(right, a),
                        fraction,
                    );
                    let pos = Point::new(u * w, h * 0.5 - v * h * 0.3);
                    if i == 0 {
                        p.move_to(pos)
                    } else {
                        p.line_to(pos)
                    }
                }
            });
            f.stroke(
                &path,
                canvas::Stroke::default()
                    .with_width(1.2)
                    .with_color(color(TRACE).scale_alpha(0.25 + 0.1 * band as f32)),
            );
        }
        let _ = ACCENT;
        vec![f.into_geometry()]
    }
}