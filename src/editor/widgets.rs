//! Shared native widget renderers for the shell and pages.
//!
//! Musical widgets (knobs, toggles, fields, wheels) are render-only: they carry
//! a `ControlId` for identity/tooltip but no press/drag/wheel handler, so a
//! pointer gesture cannot change a value or emit a gesture. Navigation tabs and
//! appearance pills are the only interactive widgets besides the keyboard.

use super::catalog::ControlId;
use super::design::*;
use super::model::{NavigationAction, Page};
use super::Message;
use nice_plug_iced::iced::{
    self, Border, Color, Element, Fill, Font, Point, Rectangle, Size,
    widget::{button, canvas, column, container, row, text, tooltip},
};

pub fn color(c: u32) -> Color {
    Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8)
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
        .font(Font::with_name("IBM Plex Mono"))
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
        let mut f = canvas::Frame::new(renderer, rect.size());
        let w = rect.width;
        let h = rect.height;
        let r = (w.min(h) / 2.0) - 2.0;
        let cx = w / 2.0;
        let cy = h / 2.0;
        let center = Point::new(cx, cy);
        // Face.
        f.fill(&canvas::Path::circle(center, r), color(KNOB_FACE));
        // Track ring.
        f.stroke(
            &canvas::Path::circle(center, r - 2.0),
            canvas::Stroke::default().with_color(color(LINE)).with_width(2.5),
        );
        // Active arc approximated by a pointer + accent tip dot.
        let start = -2.356; // -135deg
        let sweep = 4.712; // 270deg
        let angle = start + sweep * self.fraction;
        let px = cx + (r - 5.0) * angle.cos();
        let py = cy + (r - 5.0) * angle.sin();
        f.stroke(
            &canvas::Path::line(center, Point::new(px, py)),
            canvas::Stroke::default().with_color(color(TEXT)).with_width(2.0),
        );
        f.fill(
            &canvas::Path::circle(Point::new(px, py), 2.5),
            color(ACCENT),
        );
        vec![f.into_geometry()]
    }
}

/// An inert rotary knob: face + ring + pointer, tooltip only.
pub fn knob(id: ControlId, diameter: f32) -> Element<'static, Message> {
    knob_observed(id, id.readout(), diameter)
}

/// An inert rotary knob with an explicit (possibly observed) readout.
pub fn knob_observed(
    id: ControlId,
    readout: String,
    diameter: f32,
) -> Element<'static, Message> {
    let face = canvas(KnobFace {
        fraction: knob_fraction(id),
    })
    .width(diameter)
    .height(diameter);
    let col = column![
        face,
        mono(id.label(), u32::from(LABEL), MUTED),
        mono(readout, u32::from(LABEL), ACCENT),
    ]
    .spacing(2);
    tooltip(
        col,
        mono(format!("{} — sound control inactive", id.label()), 11, MUTED),
        tooltip::Position::Top,
    )
    .into()
}

struct InertDot {
    on: bool,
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
            color(if self.on { ACCENT } else { DISABLED }),
        );
        vec![f.into_geometry()]
    }
}

/// An inert toggle (power/enable): dot + label, tooltip only.
pub fn toggle(id: ControlId, on: bool) -> Element<'static, Message> {
    let dot = canvas(InertDot { on }).width(14).height(14);
    let col = column![
        row![dot, mono(id.label(), u32::from(LABEL), MUTED)].spacing(6),
        mono(
            if on { "ON" } else { "OFF" },
            u32::from(LABEL),
            if on { ACCENT } else { DISABLED }
        ),
    ]
    .spacing(2);
    tooltip(
        col,
        mono(format!("{} — sound control inactive", id.label()), 11, MUTED),
        tooltip::Position::Top,
    )
    .into()
}

/// An inert label/value field.
pub fn field(id: ControlId, value: &str) -> Element<'static, Message> {
    field_observed(id, value.to_string())
}

/// An inert label/value field with an explicit readout.
pub fn field_observed(id: ControlId, value: String) -> Element<'static, Message> {
    let col = column![
        mono(id.label(), u32::from(LABEL), MUTED),
        container(mono(value, u32::from(LABEL), TEXT))
            .padding([3, 8])
            .style(|_| box_style(DISPLAY, LINE, 4.0)),
    ]
    .spacing(2);
    tooltip(
        col,
        mono(format!("{} — sound control inactive", id.label()), 11, MUTED),
        tooltip::Position::Top,
    )
    .into()
}

/// A navigation tab. Active-page styling is exclusive.
pub fn tab(page: Page, active: bool) -> Element<'static, Message> {
    let label = body(page.nav_label(), 14, if active { TEXT } else { MUTED });
    button(label)
        .padding([6, 18])
        .style(move |_, status| {
            let mut s = button::Style::default();
            let hovered = matches!(status, button::Status::Hovered);
            s.background = Some(if active {
                color(SURFACE)
            } else if hovered {
                color(RAISED)
            } else {
                Color::TRANSPARENT
            }
            .into());
            s.text_color = if active { color(TEXT) } else { color(MUTED) };
            s.border = Border {
                color: color(if active { ACCENT } else { LINE }),
                width: if active { 2.0 } else { 0.0 },
                radius: 4.0.into(),
            };
            s
        })
        .on_press(Message::Navigate(NavigationAction::Page(page)))
        .into()
}

/// An appearance-only pill (visualizer style / scene), wired to a preference.
pub fn pill(label: &str, active: bool, on_press: Message) -> Element<'static, Message> {
    button(body(label, 12, if active { SELECTION_TEXT } else { MUTED }))
        .padding([4, 12])
        .style(move |_, status| {
            let mut s = button::Style::default();
            let hovered = matches!(status, button::Status::Hovered);
            s.background = Some(if active {
                color(SELECTION)
            } else if hovered {
                color(RAISED)
            } else {
                color(SURFACE)
            }
            .into());
            s.border = Border {
                color: color(if active { ACCENT } else { LINE }),
                width: 1.0,
                radius: 999.0.into(),
            };
            s
        })
        .on_press(on_press)
        .into()
}

/// A titled panel container.
pub fn panel<'a>(title: &str, body_el: Element<'a, Message>) -> Element<'a, Message> {
    container(
        column![mono(title, u32::from(LABEL) + 1, MUTED), body_el].spacing(6),
    )
    .padding(PAD)
    .width(Fill)
    .style(|_| box_style(SURFACE, LINE, 8.0))
    .into()
}

struct MeterSeg {
    hot: bool,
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
        f.fill_rectangle(
            Point::ORIGIN,
            rect.size(),
            color(if self.hot { METER_LOW } else { DISPLAY }),
        );
        vec![f.into_geometry()]
    }
}

/// Idle L/R meter region: honest "no signal", not a fake live meter.
pub fn meter_idle() -> Element<'static, Message> {
    let seg_row = || -> Vec<Element<'static, Message>> {
        (0..8)
            .map(|i| canvas(MeterSeg { hot: i < 3 }).width(9).height(7).into())
            .collect()
    };
    let column = column![
        row![mono("L", 9, MUTED), row(seg_row()).spacing(2)].spacing(4),
        row![mono("R", 9, MUTED), row(seg_row()).spacing(2)].spacing(4),
        mono("NO SIGNAL", 8, DISABLED),
    ]
    .spacing(2);
    container(column).padding([4, 6]).style(|_| box_style(DISPLAY, LINE, 4.0)).into()
}

struct WheelBar;

impl canvas::Program<Message> for WheelBar {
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
        f.fill_rectangle(Point::ORIGIN, rect.size(), color(DISPLAY));
        f.fill_rectangle(
            Point::new(0., rect.height * 0.4),
            Size::new(rect.width, 6.),
            color(MUTED),
        );
        vec![f.into_geometry()]
    }
}

/// An inert pitch/mod wheel.
pub fn wheel(id: ControlId) -> Element<'static, Message> {
    let bar = canvas(WheelBar).width(16).height(70);
    let col = column![bar, mono(id.label(), 9, MUTED)].spacing(2);
    tooltip(
        col,
        mono(format!("{} wheel — inactive", id.label()), 11, MUTED),
        tooltip::Position::Top,
    )
    .into()
}

/// The single restrained "Sound controls inactive" notice.
pub fn inactive_notice() -> Element<'static, Message> {
    container(mono("SOUND CONTROLS INACTIVE", 10, MOD_ACCENT))
        .padding([2, 8])
        .style(|_| box_style(SURFACE, MOD_ACCENT, 999.0))
        .into()
}