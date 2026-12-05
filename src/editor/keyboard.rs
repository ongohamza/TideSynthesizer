//! The original 24-key onscreen mouse keyboard.
//!
//! Preserved from the seed editor: same key map, same hit-testing, same
//! press/drag/release semantics. It now publishes `Message::Keyboard` actions
//! which `Panel::update` forwards to the established note transport; synthesis
//! stays on the audio thread.

use super::Message;
use super::design::{ACCENT, BLACK_KEY, WHITE_KEY};
use super::model::KeyboardAction;
use nice_plug_iced::iced::{
    self, Point, Rectangle, Size,
    widget::canvas,
};
use std::collections::HashSet;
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

fn color(c: u32) -> iced::Color {
    iced::Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub struct Keyboard {
    active_keys: Arc<Mutex<HashSet<(u8, u8)>>>,
}

impl Keyboard {
    pub fn new(active_keys: Arc<Mutex<HashSet<(u8, u8)>>>) -> Self {
        Self { active_keys }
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
                    }
                }
            }
            _ => {}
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
        let keys = self.active_keys.lock().unwrap();
        let active = |key: u8| keys.iter().any(|(k, _)| *k == key) || *state == Some(key);
        for (i, &key) in WHITE_KEYS.iter().enumerate() {
            f.fill_rectangle(
                Point::new(i as f32 * white_width, 0.),
                iced::Size::new(white_width, h),
                color(if active(key) { ACCENT } else { WHITE_KEY }),
            );
        }
        for &(white_index, key) in BLACK_KEYS.iter() {
            f.fill_rectangle(
                Point::new((white_index as f32 + 0.7) * white_width, 0.),
                iced::Size::new(0.6 * white_width, 0.6 * h),
                color(if active(key) { ACCENT } else { BLACK_KEY }),
            );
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