//! The Play visualizer widget: an iced `Shader` element fed by the latest
//! `VisualSnapshot`, with a Canvas fallback when the shader path cannot render.
//!
//! The widget owns no GPU resources: the `VisualPipeline` is renderer-owned and
//! shared by primitive type. Frame scheduling is bounded: the UI consumes at
//! most four snapshots per tick and keeps the newest; hidden/closed editors
//! stop demanding capture so no redraws happen.

use super::analysis::{SnapshotQueue, VisualSnapshot};
use super::shader::VisualPrimitive;
use super::styles::{VisualUniforms, VisualStyle};
use super::super::model::{Quality, UiState};
use super::super::theme::Palette;
use super::super::Message;
use iced_widget::shader::{Program, Shader};
use nice_plug_iced::iced::{
    Element, Fill, Point, Rectangle as CoreRectangle, Size,
    widget::canvas,
};
use std::sync::Arc;

/// The shader program: renders the newest snapshot consumed at view-build time.
///
/// The snapshot is consumed by [`visual_element`] (the UI never waits on the
/// analysis worker), so a frozen/closed editor simply stops rebuilding the view
/// and the worker's drop-when-full queue keeps audio untouched.
pub struct VisualProgram {
    pub style: VisualStyle,
    pub quality: Quality,
    pub reduced_motion: bool,
    /// Animation pause: freezes decorative phase, levels stay live.
    pub paused: bool,
    pub palette: Palette,
    /// Newest snapshot consumed by `visual_element` (None => idle/blank).
    pub snapshot: Option<VisualSnapshot>,
}

impl Program<Message> for VisualProgram {
    type State = ();
    type Primitive = VisualPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: nice_plug_iced::iced::mouse::Cursor,
        _bounds: CoreRectangle,
    ) -> Self::Primitive {
        // Decorative motion time comes from the snapshot's monotonic sample
        // timestamp, so it advances with real audio and is idle in silence.
        let time = self
            .snapshot
            .as_ref()
            .map(|s| s.timestamp as f32 / s.sample_rate.max(1) as f32)
            .unwrap_or(0.0);
        let uniforms = match &self.snapshot {
            Some(snap) => VisualUniforms::from_snapshot(
                snap,
                self.style,
                self.quality.instance_ceiling(),
                self.reduced_motion,
                self.paused,
                time,
                &self.palette,
            ),
            None => VisualUniforms::from_snapshot(
                &VisualSnapshot::blank(0),
                self.style,
                self.quality.instance_ceiling(),
                self.reduced_motion,
                self.paused,
                0.0,
                &self.palette,
            ),
        };
        VisualPrimitive { uniforms }
    }
}

/// Canvas fallback: a simple waveform/spectrum trace from the newest snapshot.
/// Reports fallback status; never silently pretends the GPU ran.
struct FallbackCanvas {
    snapshot: Option<VisualSnapshot>,
    palette: Palette,
}

impl canvas::Program<Message> for FallbackCanvas {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &nice_plug_iced::iced::Renderer,
        _: &nice_plug_iced::iced::Theme,
        rect: CoreRectangle,
        _: nice_plug_iced::iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, rect.size());
        let w = rect.width;
        let h = rect.height;
        f.fill_rectangle(Point::ORIGIN, rect.size(), super::super::widgets::color(self.palette.display));
        if let Some(snap) = &self.snapshot {
            // Spectrum bars from the 128 bands. The accent is saturated in both
            // light and dark themes, so it stays legible on either display well.
            let bars = 64usize;
            for i in 0..bars {
                let lvl = snap.bands[i * 2].clamp(-90.0, 0.0);
                let norm = (lvl + 90.0) / 90.0;
                let bw = w / bars as f32;
                let bh = norm * h * 0.8;
                f.fill_rectangle(
                    Point::new(i as f32 * bw, h - bh),
                    Size::new(bw * 0.8, bh),
                    super::super::widgets::color(self.palette.accent),
                );
            }
            // Real mono waveform polyline (stride-2 over the 256 L/R scope).
            let path = canvas::Path::new(|p| {
                for k in 0..128 {
                    let j = k * 2;
                    let mono = (snap.scope[j * 2] + snap.scope[j * 2 + 1]) * 0.5;
                    let pt = Point::new(k as f32 / 127.0 * w, h * 0.5 - mono.clamp(-1.0, 1.0) * h * 0.35);
                    if k == 0 {
                        p.move_to(pt);
                    } else {
                        p.line_to(pt);
                    }
                }
            });
            f.stroke(
                &path,
                canvas::Stroke::default()
                    .with_color(super::super::widgets::color(self.palette.text))
                    .with_width(1.5),
            );
        }
        vec![f.into_geometry()]
    }
}

/// Build the Play visual element. Uses the shader when available; the caller
/// passes `shader_ok` (false when the renderer lacks the wgpu shader path).
pub fn visual_element(
    ui: &UiState,
    palette: &Palette,
    queue: &Arc<SnapshotQueue>,
    shader_ok: bool,
) -> Element<'static, Message> {
    let style = VisualStyle::from_id(ui.visualizer.id());
    // Consume at most four snapshots and keep the newest; never waits on the
    // worker. Called on each view rebuild (driven by the worker's poll demand),
    // so the Play page reacts to real output without a GPU readback or timer.
    // Retain the newest snapshot: an empty queue (rebuild between publishes)
    // must reuse the last frame, never collapse to blank (flicker).
    if let Some(fresh) = queue.consume().last().cloned() {
        *ui.last_visual.borrow_mut() = Some(fresh);
    }
    let snapshot = ui.last_visual.borrow().clone();
    if shader_ok {
        let program = VisualProgram {
            style,
            quality: ui.quality,
            reduced_motion: ui.reduced_motion,
            paused: ui.animation_pause,
            palette: *palette,
            snapshot,
        };
        Shader::new(program)
            .width(Fill)
            .height(nice_plug_iced::iced::Length::Fixed(430.0))
            .into()
    } else {
        // Canvas fallback: truthful spectrum + real waveform from the last
        // snapshot, with a visible status label (never pretend the GPU ran).
        nice_plug_iced::iced::widget::column![
            canvas(FallbackCanvas {
                snapshot,
                palette: *palette,
            })
            .width(Fill)
            .height(430),
            super::super::widgets::mono(
                "CANVAS FALLBACK - GPU shader path unavailable",
                11,
                palette.disabled,
            ),
        ]
        .spacing(4)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_queue_reuses_retained_snapshot() {
        let ui = UiState::default();
        let p = ui.palette;
        let q = SnapshotQueue::new();
        q.publish(VisualSnapshot::blank(1));
        let _ = visual_element(&ui, &p, &q, true);
        assert!(ui.last_visual.borrow().is_some(), "first rebuild retains");
        // Queue is now empty; a rebuild between publishes must reuse, not blank.
        let _ = visual_element(&ui, &p, &q, true);
        assert!(ui.last_visual.borrow().is_some(), "empty queue retains last");
    }
}
