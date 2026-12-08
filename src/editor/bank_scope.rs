//! Static wavetable scope used as the oscillator/filter/env/LFO display.
//!
//! Read-only: it samples the existing wavetable bank for presentation and never
//! touches parameters or synthesis state. Colors come from the active palette.

use super::Message;
use super::theme::Palette;
use crate::bank;
use nice_plug_iced::iced::{self, Point, Rectangle, widget::canvas};

pub struct Scope {
    p: Palette,
}

impl Scope {
    pub fn new(p: &Palette) -> Self {
        Self { p: *p }
    }
}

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
        let p = &self.p;
        let mut f = canvas::Frame::new(renderer, rect.size());
        let w = rect.width;
        let h = rect.height;
        // Grid.
        let grid = widgets_color(p.border).scale_alpha(0.35);
        for i in 0..=8 {
            let x = w * i as f32 / 8.;
            f.stroke(
                &canvas::Path::line(Point::new(x, 0.), Point::new(x, h)),
                canvas::Stroke::default().with_color(grid).with_width(0.75),
            );
        }
        for i in 0..=3 {
            let y = h * i as f32 / 3.;
            f.stroke(
                &canvas::Path::line(Point::new(0., y), Point::new(w, y)),
                canvas::Stroke::default().with_color(grid).with_width(0.75),
            );
        }
        // Static ribbons from the wavetable bank (presentation only).
        let trace = widgets_color(p.accent);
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
                    .with_color(trace.scale_alpha(0.25 + 0.1 * band as f32)),
            );
        }
        vec![f.into_geometry()]
    }
}

fn widgets_color(c: u32) -> iced::Color {
    iced::Color::from_rgba8(
        (c >> 24) as u8,
        (c >> 16) as u8,
        (c >> 8) as u8,
        (c & 0xff) as f32 / 255.0,
    )
}
/// Real per-oscillator wavetable display (2D tall single-frame + 3D surface).
/// Read-only: samples the prepared bank at the current position/warp; never
/// touches synthesis state. Current frame highlighted (Serum-style).
pub struct OscScope {
    pub frames: std::sync::Arc<[[f32; crate::engine::N]]>,
    pub pos: f32,
    pub warp: f32,
    pub mode: u8,
    pub view3d: bool,
    pub p: Palette,
}

impl OscScope {
    fn sample_at(&self, frame: usize, u: f32) -> f32 {
        let ph = u;
        let base = self.frames[frame.min(self.frames.len() - 1)][(ph * crate::engine::N as f32) as usize % crate::engine::N];
        let (q, tr) = crate::engine::osc::warp_sample(self.mode, ph, self.warp, base, 0.0);
        if (q - ph).abs() > 1e-6 {
            self.frames[frame.min(self.frames.len() - 1)][(q * crate::engine::N as f32) as usize % crate::engine::N]
        } else {
            tr
        }
    }
}

impl canvas::Program<Message> for OscScope {
    type State = ();
    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &iced::Theme, rect: Rectangle, _: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let p = &self.p;
        let mut f = canvas::Frame::new(renderer, rect.size());
        let w = rect.width;
        let h = rect.height;
        let n = self.frames.len().max(1);
        let cur = ((self.pos.clamp(0.0, 1.0) * (n - 1) as f32).round() as usize).min(n - 1);
        let grid = widgets_color(p.border).scale_alpha(0.3);
        for i in 0..=8 {
            let x = w * i as f32 / 8.0;
            f.stroke(&canvas::Path::line(Point::new(x, 0.), Point::new(x, h)), canvas::Stroke::default().with_color(grid).with_width(0.5));
        }
        if !self.view3d {
            // 2D: ghost neighbors + bold current frame, tall amplitude.
            for &g in &[cur.saturating_sub(1), (cur + 1).min(n - 1)] {
                let path = canvas::Path::new(|b| {
                    for i in 0..=200 {
                        let u = i as f32 / 200.0;
                        let v = self.sample_at(g, u);
                        let pos = Point::new(u * w, h * 0.5 - v * h * 0.42);
                        if i == 0 { b.move_to(pos) } else { b.line_to(pos) }
                    }
                });
                f.stroke(&path, canvas::Stroke::default().with_width(1.0).with_color(widgets_color(p.accent).scale_alpha(0.25)));
            }
            let path = canvas::Path::new(|b| {
                for i in 0..=240 {
                    let u = i as f32 / 240.0;
                    let v = self.sample_at(cur, u);
                    let pos = Point::new(u * w, h * 0.5 - v * h * 0.42);
                    if i == 0 { b.move_to(pos) } else { b.line_to(pos) }
                }
            });
            f.stroke(&path, canvas::Stroke::default().with_width(2.0).with_color(widgets_color(p.accent)));
        } else {
            // 3D surface: receding frame stack, current frame highlighted yellow.
            let depth = n.min(8);
            for d in 0..depth {
                let frame = (d * (n - 1) / (depth - 1).max(1)).min(n - 1);
                let is_cur = frame == cur;
                let ox = d as f32 * w * 0.06;
                let oy = d as f32 * h * 0.09;
                let aw = w * 0.7;
                let ah = h * 0.30;
                let path = canvas::Path::new(|b| {
                    for i in 0..=120 {
                        let u = i as f32 / 120.0;
                        let v = self.sample_at(frame, u);
                        let pos = Point::new(ox + u * aw, h * 0.72 - oy - v * ah);
                        if i == 0 { b.move_to(pos) } else { b.line_to(pos) }
                    }
                });
                let col = if is_cur { widgets_color(p.accent) } else { widgets_color(p.accent).scale_alpha(0.35) };
                f.stroke(&path, canvas::Stroke::default().with_width(if is_cur { 2.0 } else { 1.0 }).with_color(col));
            }
        }
        vec![f.into_geometry()]
    }
}
