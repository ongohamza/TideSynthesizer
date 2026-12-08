//! The original 24-key onscreen mouse keyboard.
//!
//! Preserved from the seed editor: same key map, same hit-testing, same
//! press/drag/release semantics. It now publishes `Message::Keyboard` actions
//! which `Panel::update` forwards to the established note transport; synthesis
//! stays on the audio thread.

use super::Message;
use super::model::KeyboardAction;
use super::theme::Palette;
use super::widgets::color;
use nice_plug_iced::iced::{
    self, Point, Rectangle,
    widget::canvas,
};
use std::sync::{Arc, Mutex};

pub const WHITE_KEYS: [u8; 14] = [48, 50, 52, 53, 55, 57, 59, 60, 62, 64, 65, 67, 69, 71];
pub const BLACK_KEYS: [(usize, u8); 10] = [
    (0, 49),
    (1, 51),
    (3, 54),
    (4, 56),
    (5, 58),
    (7, 61),
    (8, 63),
    (10, 66),
    (11, 68),
    (12, 70),
];

pub struct Keyboard {
    telemetry: Arc<crate::engine::telemetry::Telemetry>,
    p: Palette,
}

impl Keyboard {
    pub fn new(telemetry: Arc<crate::engine::telemetry::Telemetry>, p: &Palette) -> Self {
        Self {
            telemetry,
            p: *p,
        }
    }

    fn key_at(&self, position: Point, bounds: Rectangle) -> Option<u8> {
        let white_width = bounds.width / 14.0;
        for &(white_index, key) in BLACK_KEYS.iter() {
            let rect = Rectangle::new(
                Point::new((white_index as f32 + 0.7) * white_width, 0.),
                iced::Size::new(0.6 * white_width, 0.6 * bounds.height),
            );
            if rect.contains(position) {
                return Some(key);
            }
        }
        for (i, &key) in WHITE_KEYS.iter().enumerate() {
            let rect = Rectangle::new(
                Point::new(i as f32 * white_width, 0.),
                iced::Size::new(white_width, bounds.height),
            );
            if rect.contains(position) {
                return Some(key);
            }
        }
        None
    }

    /// Capture-loss release: drop the held key whenever the canvas is no longer
    /// holding a pointer. Returns the `Off` action to publish when a note was
    /// reconciled away. The iced_baseview X11 shell delivers `ButtonReleased`
    /// only while the canvas state is still armed and the cursor is inside the
    /// window, so a release that lands outside (or after a state reset) would
    /// otherwise leave a stuck audition note. The shared `active_keys` set is
    /// the single source of truth for what is sounding, so reconciling it here
    /// is safe and idempotent.
    fn release_if_idle(
        &self,
        state: &Option<u8>,
        cursor: iced::mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let holding = matches!(cursor, iced::mouse::Cursor::Available(_));
        let Some(key) = *state else {
            return None;
        };
        if holding {
            // Cursor still inside the window: the press/glide/release handlers
            // own the note; nothing to reconcile.
            return None;
        }
        // Cursor gone (left the window / capture lost): publish a release; the
        // AUDIO side owns held state (the GUI never mutates DSP state).
        Some(
            canvas::Action::publish(Message::Keyboard(KeyboardAction::Off { key })).and_capture(),
        )
    }
}

impl canvas::Program<Message> for Keyboard {
    type State = Option<u8>;

    fn update(
        &self,
        state: &mut Option<u8>,
        event: &iced::event::Event,
        bounds: Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let iced::event::Event::Mouse(event) = event else {
            // Capture-loss reconciliation for non-mouse events: the iced_baseview
            // X11 shell only delivers ButtonReleased while the canvas state is
            // still armed and the cursor is inside the window, so a release that
            // lands outside (or after a state reset) would otherwise leave a
            // stuck audition note. The shared active_keys set is the single
            // source of truth for what is sounding, so reconciling it here is
            // safe and idempotent.
            if let Some(published) = self.release_if_idle(state, cursor) {
                *state = None;
                return Some(published);
            }
            return None;
        };
        let position = cursor.position_in(bounds);
        let mut action = None;
        match event {
            iced::mouse::Event::ButtonPressed(button) => {
                if *button == iced::mouse::Button::Left {
                    if let Some(key) = position.and_then(|p| self.key_at(p, bounds)) {
                        *state = Some(key);
                        action = Some(
                            canvas::Action::publish(Message::Keyboard(KeyboardAction::On { key }))
                                .and_capture(),
                        );
                    }
                }
            }
            iced::mouse::Event::ButtonReleased(button) => {
                if *button == iced::mouse::Button::Left
                    && let Some(key) = *state
                {
                    *state = None;
                    action = Some(
                        canvas::Action::publish(Message::Keyboard(KeyboardAction::Off { key }))
                            .and_capture(),
                    );
                }
            }
            iced::mouse::Event::CursorMoved { .. } => {
                if let Some(held) = *state {
                    if let Some(pos) = position {
                        match self.key_at(pos, bounds) {
                            Some(new_key) if new_key != held => {
                                *state = Some(new_key);
                                action = Some(
                                    canvas::Action::publish(Message::Keyboard(
                                        KeyboardAction::Glide { from: held, to: new_key },
                                    ))
                                    .and_capture(),
                                );
                            }
                            Some(_) => {}
                            None => {
                                *state = None;
                                action = Some(
                                    canvas::Action::publish(Message::Keyboard(
                                        KeyboardAction::Off { key: held },
                                    ))
                                    .and_capture(),
                                );
                            }
                        }
                    } else {
                        // Cursor left the canvas bounds mid-press (capture loss
                        // within the window): release so a drag onto another
                        // control cannot leave a stuck local held state.
                        *state = None;
                        action = Some(
                            canvas::Action::publish(Message::Keyboard(
                                KeyboardAction::Off { key: held },
                            ))
                            .and_capture(),
                        );
                    }
                }
            }
            _ => {}
        }
        // Capture-loss reconciliation after the event handler: a held key whose
        // pointer is gone must not stay sounding.
        if action.is_none() && let Some(published) = self.release_if_idle(state, cursor) {
            *state = None;
            action = Some(published);
        }
        action
    }

    fn draw(
        &self,
        state: &Option<u8>,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        rect: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, rect.size());
        let w = rect.width;
        let h = rect.height;
        let white_width = w / 14.0;
        let (ui, host, _voices) = self.telemetry.read_held();
        // Highlight follows the audio-owned held telemetry only (single source
        // of truth); local canvas state is used for glide/release bookkeeping.
        let active = |key: u8| {
            crate::engine::telemetry::held_bit(&ui, key)
                || crate::engine::telemetry::held_bit(&host, key)
        };
        const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        for (i, &key) in WHITE_KEYS.iter().enumerate() {
            f.fill_rectangle(
                Point::new(i as f32 * white_width, 0.),
                iced::Size::new(white_width, h),
                color(if active(key) { self.p.accent } else { self.p.key_white }),
            );
        }
        // Thin separators between white keys for a crisper, more detailed roll.
        for i in 1..WHITE_KEYS.len() {
            f.fill_rectangle(
                Point::new(i as f32 * white_width - 0.5, 0.),
                iced::Size::new(1.0, h),
                color(self.p.border),
            );
        }
        for &(white_index, key) in BLACK_KEYS.iter() {
            let bx = (white_index as f32 + 0.7) * white_width;
            let bw = 0.6 * white_width;
            let bh = 0.6 * h;
            f.fill_rectangle(
                Point::new(bx, 0.),
                iced::Size::new(bw, bh),
                color(if active(key) { self.p.accent } else { self.p.key_black }),
            );
            // Subtle top gloss + bottom edge so black keys read as raised.
            if !active(key) {
                f.fill_rectangle(Point::new(bx, 0.), iced::Size::new(bw, 1.5), color(self.p.raised));
                f.fill_rectangle(Point::new(bx, bh - 2.), iced::Size::new(bw, 2.), color(self.p.display));
            }
        }
        // Note-name labels on white keys; octave number on C.
        for (i, &key) in WHITE_KEYS.iter().enumerate() {
            let name = NAMES[(key % 12) as usize];
            let label = if name == "C" {
                format!("C{}", (key / 12) as i32 - 1)
            } else {
                name.to_string()
            };
            f.fill_text(canvas::Text {
                content: label,
                position: Point::new(i as f32 * white_width + white_width / 2.0, h - 4.0),
                color: color(if active(key) { self.p.key_black } else { self.p.muted }),
                size: iced::Pixels(9.0),
                font: iced::Font::with_name("IBM Plex Mono"),
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Bottom,
                ..Default::default()
            });
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Option<u8>,
        _bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        iced::mouse::Interaction::Pointer
    }
}