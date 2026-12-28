//! Shared native widget renderers for the shell and pages.
//!
//! Musical widgets (knobs, toggles, fields, wheels) are render-only: they carry
//! a `ControlId` for identity/tooltip but no press/drag/wheel handler, so a
//! pointer gesture cannot change a value or emit a gesture. Navigation tabs and
//! appearance pills are the only interactive widgets besides the keyboard.
//!
//! Every renderer takes a `&Palette` (derived from the committed or previewed
//! theme) so scene/theme changes restyle the shell without touching audio state.

use super::catalog::ControlId;
use super::model::{NavigationAction, Page};
use super::theme::Palette;
use super::{GestureAction, Message};
use nice_plug_iced::iced::{
    self, Border, Color, Element, Fill, Point, Rectangle, Size,
    widget::{button, canvas, column, container, row, space::Space, text, tooltip},
};

/// 0xRRGGBBAA to iced color, honoring the alpha byte (e.g. translucent raised).
pub fn color(c: u32) -> Color {
    Color::from_rgba8(
        (c >> 24) as u8,
        (c >> 16) as u8,
        (c >> 8) as u8,
        (c & 0xff) as f32 / 255.0,
    )
}

pub fn box_style(fill: u32, edge: u32, radius: f32) -> container::Style {
    container::Style::default().background(color(fill)).border(
        Border::default()
            .color(color(edge))
            .width(1.0)
            .rounded(radius),
    )
}

pub fn mono<'a>(s: impl Into<String>, size: u32, c: u32) -> iced::widget::Text<'a> {
    text(s.into())
        .size(size)
        .font(nice_plug_iced::iced::Font::with_name("IBM Plex Mono"))
        .color(color(c))
}

pub fn body<'a>(s: impl Into<String>, size: u32, c: u32) -> iced::widget::Text<'a> {
    text(s.into()).size(size).color(color(c))
}

/// A wrapped, width-bounded note line. Long explanatory text MUST use this (or
/// another width-bounded form) so it can never paint over the rows beneath it
/// when the window is narrower than the text.
pub fn note<'a>(s: impl Into<String>, size: u32, c: u32) -> iced::widget::Text<'a> {
    mono(s, size, c).width(Fill).line_height(1.35)
}

/// A static presentation fraction for a knob, derived from its catalog readout.
fn knob_fraction(id: ControlId) -> f32 {
    let readout = id.readout();
    let mut h: u32 = 17;
    for b in readout.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as u32);
    }
    0.15 + (h % 61) as f32 / 100.0
}

struct KnobFace {
    fraction: f32,
    p: Palette,
}

impl canvas::Program<Message> for KnobFace {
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
        let r = (w.min(h) / 2.0) - 2.0;
        let cx = w / 2.0;
        let cy = h / 2.0;
        let center = Point::new(cx, cy);
        // Face.
        f.fill(&canvas::Path::circle(center, r), color(p.knob_face));
        // Track ring.
        f.stroke(
            &canvas::Path::circle(center, r - 2.0),
            canvas::Stroke::default().with_color(color(p.border)).with_width(2.5),
        );
        // Active arc approximated by a pointer + accent tip dot.
        let start = -2.356; // -135deg
        let sweep = 4.712; // 270deg
        let angle = start + sweep * self.fraction;
        let px = cx + (r - 5.0) * angle.cos();
        let py = cy + (r - 5.0) * angle.sin();
        f.stroke(
            &canvas::Path::line(center, Point::new(px, py)),
            canvas::Stroke::default().with_color(color(p.text)).with_width(2.0),
        );
        f.fill(
            &canvas::Path::circle(Point::new(px, py), 2.5),
            color(p.accent),
        );
        vec![f.into_geometry()]
    }
}

/// Shared hover hint: an opaque panel chip (border + padding + contrast-safe
/// text) so a tooltip never paints bare text over neighbouring controls. Every
/// inert widget routes through this so future widgets inherit readable styling.
pub fn hint_tooltip(
    p: &Palette,
    content: impl Into<Element<'static, Message>>,
    label: String,
) -> Element<'static, Message> {
    let p = *p;
    tooltip(
        content,
        container(mono(label, 11, p.text)).padding([4, 8]),
        tooltip::Position::Top,
    )
    .style(move |_| box_style(p.panel, p.border, 6.0))
    .into()
}

/// An inert rotary knob: face + ring + pointer, tooltip only.
/// A live, gesture-capable knob bound to a real host float parameter (Prompt 17).
/// Drag vertically (fine with shift), wheel, or double-click to reset. Emits
/// `Message::ParamGesture` through the editor boundary; never writes audio state
/// directly. `fraction` is the current normalized value [0,1].
pub fn knob_live(
    p: &Palette,
    id: &str,
    label: &str,
    fraction: f32,
    readout: String,
    diameter: f32,
) -> Element<'static, Message> {
    let face = canvas(KnobLive { id: id.to_string(), fraction: fraction.clamp(0.0, 1.0), p: *p })
        .width(diameter)
        .height(diameter);
    let col = column![
        face,
        mono(label.to_string(), p.font_small as u32, p.muted),
        mono(readout, p.font_small as u32, p.accent),
    ]
    .spacing(2);
    hint_tooltip(p, col, format!("{} — drag / wheel / double-click reset", label))
}

/// Vertical pixels for a full 0..1 knob sweep: normal drag vs Shift-fine drag.
/// Tuned to feel like FL Studio / Serum knobs (short, responsive travel).
const DRAG_PX: f32 = 140.0;
const FINE_DRAG_PX: f32 = 700.0;

struct KnobLive {
    id: String,
    fraction: f32,
    p: Palette,
}

#[derive(Default)]
struct KnobLiveState {
    /// (absolute cursor y at press, fraction at press). Absolute so the drag keeps
    /// tracking and, crucially, RELEASE is honoured even when the cursor leaves the
    /// knob bounds (the old position_in early-return swallowed the release).
    drag_start: Option<(f32, f32)>,
    last_press: Option<std::time::Instant>,
    shift: bool,
}

impl canvas::Program<Message> for KnobLive {
    type State = KnobLiveState;
    fn draw(
        &self,
        _: &KnobLiveState,
        renderer: &iced::Renderer,
        theme: &iced::Theme,
        rect: Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let face = KnobFace { fraction: self.fraction, p: self.p };
        face.draw(&(), renderer, theme, rect, cursor)
    }
    fn mouse_interaction(
        &self,
        state: &KnobLiveState,
        _bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if state.drag_start.is_some() {
            iced::mouse::Interaction::Grabbing
        } else {
            iced::mouse::Interaction::Pointer
        }
    }
    fn update(
        &self,
        state: &mut KnobLiveState,
        event: &canvas::Event,
        rect: Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        use nice_plug_iced::iced::{keyboard, mouse};
        let publish = |m: Message| Some(canvas::Action::publish(m).and_capture());
        match event {
            canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => {
                state.shift = mods.shift();
                None
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                // Only start a drag when the press lands on the knob itself.
                cursor.position_in(rect)?;
                let now = std::time::Instant::now();
                if let Some(prev) = state.last_press {
                    if now.duration_since(prev).as_millis() < 350 {
                        state.last_press = None;
                        state.drag_start = None;
                        return publish(Message::ParamGestureById(self.id.clone(), GestureAction::Reset));
                    }
                }
                state.last_press = Some(now);
                let abs_y = cursor.position().map(|p| p.y).unwrap_or(0.0);
                state.drag_start = Some((abs_y, self.fraction));
                publish(Message::ParamGestureById(self.id.clone(), GestureAction::Begin))
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some((start_y, start_f)) = state.drag_start {
                    let abs_y = cursor.position().map(|p| p.y).unwrap_or(start_y);
                    let dy = start_y - abs_y;
                    // FL-style responsiveness: ~140px of vertical travel sweeps the
                    // full range (the old 500px felt like dragging across the screen
                    // for a tiny change). Shift = fine (~700px) for precision.
                    let denom = if state.shift { FINE_DRAG_PX } else { DRAG_PX };
                    let nf = (start_f + dy / denom).clamp(0.0, 1.0);
                    return publish(Message::ParamGestureById(self.id.clone(), GestureAction::Set(nf)));
                }
                None
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                // Unconditional: end the gesture the instant the button is released,
                // even if the cursor is far outside the knob.
                if state.drag_start.take().is_some() {
                    return publish(Message::ParamGestureById(self.id.clone(), GestureAction::End));
                }
                None
            }
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                cursor.position_in(rect)?;
                let d = match delta { mouse::ScrollDelta::Lines { y, .. } => *y, mouse::ScrollDelta::Pixels { y, .. } => *y / 20.0 };
                let step = if state.shift { 0.005 } else { 0.03 };
                let nf = (self.fraction + d * step).clamp(0.0, 1.0);
                publish(Message::ParamGestureById(self.id.clone(), GestureAction::Set(nf)))
            }
            _ => None,
        }
    }
}

/// A live boolean toggle (power/enable): click flips the host bool param.
pub fn toggle_live(p: &Palette, id: &str, label: &str, on: bool) -> Element<'static, Message> {
    let p = *p;
    let dot_color = if on { p.accent } else { p.disabled };
    let dot = container(Space::new().width(10).height(10))
        .width(12).height(12)
        .style(move |_| container::Style {
            background: Some(color(dot_color).into()),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        });
    let col = column![
        row![dot, mono(label.to_string(), p.font_small as u32, p.muted)].spacing(6),
        mono(if on { "ON" } else { "OFF" }, p.font_small as u32, if on { p.accent } else { p.disabled }),
    ]
    .spacing(2);
    let btn = button(col)
        .padding(0)
        .style(|_, _| button::Style::default())
        .on_press(Message::ParamGestureById(id.to_string(), GestureAction::Toggle));
    hint_tooltip(&p, btn, format!("{} — click to toggle", label))
}

/// A live discrete selector (enum/int): click steps +1, wheel steps ±, right-click -1.
pub fn cycle_live(p: &Palette, id: &str, label: &str, value: String) -> Element<'static, Message> {
    let p = *p;
    let face = canvas(ClickCycle { id: id.to_string(), p }).width(64).height(16);
    let col = column![
        mono(label.to_string(), p.font_small as u32, p.muted),
        row![face, mono(value, p.font_small as u32, p.display_text)].spacing(4),
    ]
    .spacing(2);
    hint_tooltip(&p, col, format!("{} — click +1 / right-click -1 / wheel", label))
}

struct ClickCycle { id: String, p: Palette }

impl canvas::Program<Message> for ClickCycle {
    type State = ();
    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &iced::Theme, rect: Rectangle, _: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, rect.size());
        f.fill(&canvas::Path::rectangle(Point::ORIGIN, rect.size()), color(self.p.display));
        f.stroke(&canvas::Path::rectangle(Point::ORIGIN, rect.size()), canvas::Stroke::default().with_color(color(self.p.border)).with_width(1.0));
        // small up/down glyphs
        let cx = rect.width - 10.0;
        f.fill(&canvas::Path::circle(Point::new(cx, 6.0), 2.0), color(self.p.accent));
        f.fill(&canvas::Path::circle(Point::new(cx, rect.height - 6.0), 2.0), color(self.p.muted));
        vec![f.into_geometry()]
    }
    fn update(&self, _: &mut (), event: &canvas::Event, rect: Rectangle, cursor: iced::mouse::Cursor) -> Option<canvas::Action<Message>> {
        use nice_plug_iced::iced::mouse;
        let pos = cursor.position_in(rect)?;
        let publish = |m: Message| Some(canvas::Action::publish(m).and_capture());
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                // top half = +1, bottom half = -1
                let d = if pos.y < rect.height / 2.0 { 1 } else { -1 };
                publish(Message::ParamGestureById(self.id.clone(), GestureAction::Step(d)))
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) =>
                publish(Message::ParamGestureById(self.id.clone(), GestureAction::Step(-1))),
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let d = match delta { mouse::ScrollDelta::Lines { y, .. } => *y, mouse::ScrollDelta::Pixels { y, .. } => *y / 20.0 };
                publish(Message::ParamGestureById(self.id.clone(), GestureAction::Step(if d >= 0.0 { 1 } else { -1 })))
            }
            _ => None,
        }
    }
}

pub fn knob(p: &Palette, id: ControlId) -> Element<'static, Message> {
    knob_observed(p, id, id.readout(), p.knob_diameter)
}

/// An inert rotary knob with an explicit (possibly observed) readout.
pub fn knob_observed(
    p: &Palette,
    id: ControlId,
    readout: String,
    diameter: f32,
) -> Element<'static, Message> {
    let face = canvas(KnobFace {
        fraction: knob_fraction(id),
        p: *p,
    })
    .width(diameter)
    .height(diameter);
    let col = column![
        face,
        mono(id.label(), p.font_small as u32, p.muted),
        mono(readout, p.font_small as u32, p.accent),
    ]
    .spacing(2);
    hint_tooltip(p, col, format!("{} — sound control inactive", id.label()))
}

struct InertDot {
    on: bool,
    p: Palette,
}

impl canvas::Program<Message> for InertDot {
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
        let r = rect.width.min(rect.height) / 2.0;
        f.fill(
            &canvas::Path::circle(Point::new(r, r), r - 1.0),
            color(if self.on { self.p.accent } else { self.p.disabled }),
        );
        vec![f.into_geometry()]
    }
}

/// An inert toggle (power/enable): dot + label, tooltip only.
pub fn toggle(p: &Palette, id: ControlId, on: bool) -> Element<'static, Message> {
    let dot = canvas(InertDot { on, p: *p }).width(14).height(14);
    let col = column![
        row![dot, mono(id.label(), p.font_small as u32, p.muted)].spacing(6),
        mono(
            if on { "ON" } else { "OFF" },
            p.font_small as u32,
            if on { p.accent } else { p.disabled }
        ),
    ]
    .spacing(2);
    hint_tooltip(p, col, format!("{} — sound control inactive", id.label()))
}

/// An inert label/value field.
pub fn field(p: &Palette, id: ControlId, value: &str) -> Element<'static, Message> {
    field_observed(p, id, value.to_string())
}

/// An inert label/value field with an explicit readout.
pub fn field_observed(p: &Palette, id: ControlId, value: String) -> Element<'static, Message> {
    let p = *p;
    let col = column![
        mono(id.label(), p.font_small as u32, p.muted),
        container(mono(value, p.font_small as u32, p.display_text))
            .padding([3, 8])
            .style(move |_| box_style(p.display, p.border, p.control_radius)),
    ]
    .spacing(2);
    hint_tooltip(&p, col, format!("{} — sound control inactive", id.label()))
}

/// A navigation tab. Active-page styling is exclusive.
pub fn tab(p: &Palette, page: Page, active: bool) -> Element<'static, Message> {
    let p = *p;
    let label = body(page.nav_label(), 14, if active { p.text } else { p.muted });
    button(label)
        .padding([6, 18])
        .style(move |_, status| {
            let mut s = button::Style::default();
            let hovered = matches!(status, button::Status::Hovered);
            s.background = Some(if active {
                color(p.panel)
            } else if hovered {
                color(p.raised)
            } else {
                Color::TRANSPARENT
            }
            .into());
            s.text_color = if active { color(p.text) } else { color(p.muted) };
            s.border = Border {
                color: color(if active { p.accent } else { p.border }),
                width: if active { 2.0 } else { 0.0 },
                radius: 4.0.into(),
            };
            s
        })
        .on_press(Message::Navigate(NavigationAction::Page(page)))
        .into()
}

/// An appearance-only pill (visualizer style / scene / quality), wired to a
/// preference.
pub fn pill(p: &Palette, label: &str, active: bool, on_press: Message) -> Element<'static, Message> {
    let p = *p;
    button(body(label, 12, if active { p.selection_text } else { p.muted }))
        .padding([4, 12])
        .style(move |_, status| {
            let mut s = button::Style::default();
            let hovered = matches!(status, button::Status::Hovered);
            s.background = Some(if active {
                color(p.selection)
            } else if hovered {
                color(p.raised)
            } else {
                color(p.panel)
            }
            .into());
            s.border = Border {
                color: color(if active { p.accent } else { p.border }),
                width: 1.0,
                radius: 999.0.into(),
            };
            s
        })
        .on_press(on_press)
        .into()
}

/// A small action button (Apply / Revert / Import / ...).
pub fn action(p: &Palette, label: &str, on_press: Message) -> Element<'static, Message> {
    let p = *p;
    button(body(label, 12, p.text))
        .padding([4, 12])
        .style(move |_, status| {
            let mut s = button::Style::default();
            let hovered = matches!(status, button::Status::Hovered);
            s.background = Some(if hovered { color(p.raised) } else { color(p.panel) }.into());
            s.border = Border {
                color: color(p.border),
                width: 1.0,
                radius: (p.control_radius).into(),
            };
            s
        })
        .on_press(on_press)
        .into()
}

/// A titled panel container.
pub fn panel<'a>(p: &Palette, title: &str, body_el: Element<'a, Message>) -> Element<'a, Message> {
    let p = *p;
    container(
        column![mono(title, p.font_title as u32, p.muted), body_el].spacing(6),
    )
    .padding(p.panel_padding as u16)
    .width(Fill)
    .style(move |_| box_style(p.panel, p.border, p.panel_radius))
    .into()
}

struct MeterSeg {
    col: u32,
}

impl canvas::Program<Message> for MeterSeg {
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
        f.fill_rectangle(Point::ORIGIN, rect.size(), color(self.col));
        vec![f.into_geometry()]
    }
}

/// Map a linear peak to a lit-segment count over a -60..0 dB scale (8 segments).
fn meter_segments(peak: f32) -> usize {
    if peak < 1.0e-4 { return 0; }
    let db = 20.0 * peak.max(1.0e-6).log10();
    let frac = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    (frac * 8.0).round() as usize
}

/// Live L/R meter driven by real engine telemetry (peak). Segments light over a
/// -60..0 dB scale; top segments use the hot color. "NO SIGNAL" only when silent.
pub fn meter_live(p: &Palette, peak_l: f32, peak_r: f32) -> Element<'static, Message> {
    let p = *p;
    let seg_row = move |peak: f32| -> Vec<Element<'static, Message>> {
        let lit = meter_segments(peak);
        (0..8)
            .map(move |i| {
                let col = if i < lit {
                    if i >= 6 { p.meter_hot } else { p.meter_low }
                } else {
                    p.display
                };
                canvas(MeterSeg { col }).width(9).height(7).into()
            })
            .collect()
    };
    let silent = peak_l < 1.0e-4 && peak_r < 1.0e-4;
    let column = column![
        row![mono("L", 9, p.display_muted), row(seg_row(peak_l)).spacing(2)].spacing(4),
        row![mono("R", 9, p.display_muted), row(seg_row(peak_r)).spacing(2)].spacing(4),
        mono(if silent { "NO SIGNAL" } else { "SIGNAL" }, 8, p.display_muted),
    ]
    .spacing(2);
    container(column)
        .padding([4, 6])
        .style(move |_| box_style(p.display, p.border, 4.0))
        .into()
}

/// Idle meter (no telemetry available): honest "no signal".
pub fn meter_idle(p: &Palette) -> Element<'static, Message> {
    meter_live(p, 0.0, 0.0)
}

struct WheelBar {
    p: Palette,
    kind: u8,
    value: f32,
}

#[derive(Default)]
struct WheelState {
    dragging: bool,
}

impl canvas::Program<Message> for WheelBar {
    type State = WheelState;
    fn draw(&self, _: &WheelState, renderer: &iced::Renderer, _: &iced::Theme, rect: Rectangle, _: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, rect.size());
        f.fill_rectangle(Point::ORIGIN, rect.size(), color(self.p.display));
        let frac = if self.kind == 0 { (self.value + 1.0) / 2.0 } else { self.value };
        let y = rect.height * (1.0 - frac.clamp(0.0, 1.0));
        f.fill_rectangle(Point::new(0., y - 3.), Size::new(rect.width, 6.), color(self.p.accent));
        vec![f.into_geometry()]
    }
    fn mouse_interaction(&self, state: &WheelState, _b: Rectangle, _c: iced::mouse::Cursor) -> iced::mouse::Interaction {
        if state.dragging { iced::mouse::Interaction::Grabbing } else { iced::mouse::Interaction::Pointer }
    }
    fn update(&self, state: &mut WheelState, event: &canvas::Event, rect: Rectangle, cursor: iced::mouse::Cursor) -> Option<canvas::Action<Message>> {
        use nice_plug_iced::iced::mouse;
        let publish = |m: Message| Some(canvas::Action::publish(m).and_capture());
        let rel_y = cursor.position().map(|p| p.y - rect.y);
        let value_at = |y: f32| -> f32 {
            let frac = (1.0 - y / rect.height).clamp(0.0, 1.0);
            if self.kind == 0 { frac * 2.0 - 1.0 } else { frac }
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                cursor.position_in(rect)?;
                state.dragging = true;
                publish(Message::Wheel { kind: self.kind, value: value_at(rel_y.unwrap_or(0.0)), released: false })
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging =>
                publish(Message::Wheel { kind: self.kind, value: value_at(rel_y.unwrap_or(0.0)), released: false }),
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if !state.dragging { return None; }
                state.dragging = false;
                publish(Message::Wheel { kind: self.kind, value: value_at(rel_y.unwrap_or(0.0)), released: self.kind == 0 })
            }
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                cursor.position_in(rect)?;
                let d = match delta { mouse::ScrollDelta::Lines { y, .. } => *y, mouse::ScrollDelta::Pixels { y, .. } => *y / 20.0 };
                let nv = (self.value + d * 0.05).clamp(if self.kind == 0 { -1.0 } else { 0.0 }, 1.0);
                publish(Message::Wheel { kind: self.kind, value: nv, released: false })
            }
            _ => None,
        }
    }
}

/// A live pitch/mod wheel. Pitch springs to center on release; mod latches.
pub fn wheel(p: &Palette, id: ControlId, value: f32) -> Element<'static, Message> {
    let kind = if id == ControlId::WheelPitch { 0 } else { 1 };
    let bar = canvas(WheelBar { p: *p, kind, value }).width(16).height(70);
    let col = column![bar, mono(id.label(), 9, p.muted)].spacing(2);
    hint_tooltip(p, col, format!("{} wheel — drag / wheel", id.label()))
}

/// The single restrained "Sound controls inactive" notice.
pub fn inactive_notice(p: &Palette) -> Element<'static, Message> {
    let p = *p;
    container(mono("SOUND CONTROLS INACTIVE", 10, p.mod_accent))
        .padding([2, 8])
        .style(move |_| box_style(p.panel, p.mod_accent, 999.0))
        .into()
}
#[cfg(test)]
mod knob_drag_tests {
    use super::*;
    use nice_plug_iced::iced::mouse;
    use nice_plug_iced::iced::widget::canvas::Program as _;

    fn knob() -> KnobLive {
        KnobLive { id: "attack".into(), fraction: 0.5, p: Palette::midnight() }
    }
    fn rect() -> Rectangle {
        Rectangle::new(Point::new(0.0, 180.0), Size::new(40.0, 40.0))
    }
    fn set_frac(action: canvas::Action<Message>) -> f32 {
        let (msg, _redraw, _status) = action.into_inner();
        match msg {
            Some(Message::ParamGestureById(_, GestureAction::Set(f))) => f,
            other => panic!("expected Set gesture, got {other:?}"),
        }
    }
    fn press(k: &KnobLive, st: &mut KnobLiveState) {
        let e = canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        k.update(st, &e, rect(), mouse::Cursor::Available(Point::new(20.0, 200.0))).expect("press begins gesture");
    }
    fn drag_to(k: &KnobLive, st: &mut KnobLiveState, y: f32) -> f32 {
        let e = canvas::Event::Mouse(mouse::Event::CursorMoved { position: Point::new(20.0, y) });
        set_frac(k.update(st, &e, rect(), mouse::Cursor::Available(Point::new(20.0, y))).expect("drag publishes"))
    }

    #[test]
    fn short_drag_sweeps_a_useful_range_like_fl() {
        let k = knob();
        let mut st = KnobLiveState::default();
        press(&k, &mut st);
        // 35px up = a quarter of full scale (the old 500px gave only ~7%).
        let f = drag_to(&k, &mut st, 165.0);
        assert!((f - 0.75).abs() < 1e-3, "35px should be ~25% of range: {f}");
        // Release far outside still ends the gesture.
        let rel = canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        assert!(k.update(&mut st, &rel, rect(), mouse::Cursor::Available(Point::new(900.0, 900.0))).is_some());
        assert!(st.drag_start.is_none());
    }

    #[test]
    fn shift_drag_is_fine() {
        let k = knob();
        let mut st = KnobLiveState::default();
        st.shift = true;
        press(&k, &mut st);
        let f = drag_to(&k, &mut st, 165.0);
        assert!((f - (0.5 + 35.0 / FINE_DRAG_PX)).abs() < 1e-3, "fine law: {f}");
        assert!(f < 0.6, "fine drag must move less than a normal drag");
    }
}
