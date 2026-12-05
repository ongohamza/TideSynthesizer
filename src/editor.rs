mod design;
mod param_key;
use self::design::*;
use self::param_key::{ParamKey, UI_ORDER};
use super::{Controls, KeyboardNote, bank, dsp, presets::PRESETS};
use nice_plug::prelude::*;
use nice_plug_iced::{
    IcedNiceContext, PersistentState,
    iced::{
        self, Border, Color, Element, Fill, Font, Point, Rectangle, Size, Subscription, Theme,
        widget::{Column, Space, canvas, column, container, row, slider, text},
    },
};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, mpsc};

pub const WIDTH: u32 = 712;
pub const HEIGHT: u32 = 580;
pub const BODY: Font = Font::with_name("Barlow");
pub const FONTS: [&[u8]; 3] = [
    include_bytes!("editor/fonts/Barlow-Regular.ttf"),
    include_bytes!("editor/fonts/Barlow-Bold.ttf"),
    include_bytes!("editor/fonts/IBMPlexMono-Regular.ttf"),
];
const BASE: u32 = 0x10171d;
const SURFACE: u32 = 0x18232c;
const SCOPE: u32 = 0x111e26;
const LINE: u32 = 0x35464e;
const WHITE: u32 = 0xf0f2e8;
fn color(c: u32) -> Color {
    Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
fn box_style(fill: u32, edge: u32, radius: f32) -> container::Style {
    container::Style::default().background(color(fill)).border(
        Border::default()
            .color(color(edge))
            .width(1)
            .rounded(radius),
    )
}
fn mono<'a>(s: impl Into<String>, size: u32, c: u32) -> iced::widget::Text<'a> {
    text(s.into())
        .size(size)
        .font(Font::with_name("IBM Plex Mono"))
        .color(color(c))
}
struct Waves(f32);
impl canvas::Program<Message> for Waves {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &Theme,
        rect: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, rect.size());
        let w = rect.width;
        let h = rect.height;
        for i in 0..=16 {
            let x = w * i as f32 / 16.;
            f.stroke(
                &canvas::Path::line(Point::new(x, 0.), Point::new(x, h)),
                canvas::Stroke::default()
                    .with_color(color(0x24353d))
                    .with_width(0.75),
            );
        }
        for i in 0..=4 {
            let y = h * i as f32 / 4.;
            f.stroke(
                &canvas::Path::line(Point::new(0., y), Point::new(w, y)),
                canvas::Stroke::default()
                    .with_color(color(0x24353d))
                    .with_width(0.75),
            );
        }
        let path = |m: f32, z: f32| {
            canvas::Path::new(|p| {
                for i in 0..=240 {
                    let u = i as f32 / 240.;
                    let a = u * std::f32::consts::TAU;
                    let (left, right, fraction) = bank::position(m);
                    let v = dsp::blend(bank::sample(left, a), bank::sample(right, a), fraction);
                    let pos = Point::new(
                        5. + u * (w - 52.) + z * 42.,
                        h * (0.66 - 0.34 * z) - v * h * 0.265,
                    );
                    if i == 0 {
                        p.move_to(pos)
                    } else {
                        p.line_to(pos)
                    }
                }
            })
        };
        for i in (0..11).rev() {
            let z = i as f32 / 10.;
            f.stroke(
                &path(z, z),
                canvas::Stroke::default()
                    .with_width(1.15)
                    .with_color(color(TRACE).scale_alpha(0.34 + 0.34 * (1. - z))),
            );
        }
        f.stroke(
            &path(self.0, self.0),
            canvas::Stroke::default()
                .with_width(2.8)
                .with_color(color(ACCENT)),
        );
        vec![f.into_geometry()]
    }
}

const WHITE_KEY: u32 = 0x3a4a54;
const BLACK_KEY: u32 = 0x10171d;
const WHITE_KEYS: [u8; 14] = [48, 50, 52, 53, 55, 57, 59, 60, 62, 64, 65, 67, 69, 71];
const BLACK_KEYS: [(usize, u8); 10] = [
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

struct Keyboard {
    note_tx: mpsc::Sender<KeyboardNote>,
    active_keys: Arc<Mutex<HashSet<(u8, u8)>>> ,
}

impl Keyboard {
    fn key_at(&self, position: Point, bounds: Rectangle) -> Option<u8> {
        let white_width = bounds.width / 14.0;
        for &(white_index, key) in BLACK_KEYS.iter() {
            let rect = Rectangle::new(
                Point::new((white_index as f32 + 0.7) * white_width, 0.),
                Size::new(0.6 * white_width, 0.6 * bounds.height),
            );
            if rect.contains(position) {
                return Some(key);
            }
        }
        for (i, &key) in WHITE_KEYS.iter().enumerate() {
            let rect = Rectangle::new(
                Point::new(i as f32 * white_width, 0.),
                Size::new(white_width, bounds.height),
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
                        self.note_tx.send(KeyboardNote::On { key }).ok();
                        action = Some(canvas::Action::request_redraw());
                    }
                }
            }
            iced::mouse::Event::ButtonReleased(button) => {
                if *button == iced::mouse::Button::Left {
                    if let Some(key) = *state {
                        *state = None;
                        self.note_tx.send(KeyboardNote::Off { key }).ok();
                        action = Some(canvas::Action::request_redraw());
                    }
                }
            }
            iced::mouse::Event::CursorMoved { .. } => {
                if let Some(held) = *state {
                    if let Some(pos) = position {
                        match self.key_at(pos, bounds) {
                            Some(new_key) if new_key != held => {
                                self.note_tx.send(KeyboardNote::Off { key: held }).ok();
                                *state = Some(new_key);
                                self.note_tx.send(KeyboardNote::On { key: new_key }).ok();
                                action = Some(canvas::Action::request_redraw());
                            }
                            Some(_) => {}
                            None => {
                                *state = None;
                                self.note_tx.send(KeyboardNote::Off { key: held }).ok();
                                action = Some(canvas::Action::request_redraw());
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        action.map(|a| a.and_capture())
    }

    fn draw(
        &self,
        state: &Option<u8>,
        renderer: &iced::Renderer,
        _theme: &Theme,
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
                Size::new(white_width, h),
                color(if active(key) { ACCENT } else { WHITE_KEY }),
            );
        }
        for &(white_index, key) in BLACK_KEYS.iter() {
            f.fill_rectangle(
                Point::new((white_index as f32 + 0.7) * white_width, 0.),
                Size::new(0.6 * white_width, 0.6 * h),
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

pub struct Panel {
    state: PersistentState<Arc<Controls>>,
    ctx: IcedNiceContext,
    note_tx: mpsc::Sender<KeyboardNote>,
    active_keys: Arc<Mutex<HashSet<(u8, u8)>>> ,
}
#[derive(Debug, Clone)]
pub enum Message {
    Adjust(ParamKey, f32),
    Preset(&'static str),
    Poll,
}
impl Panel {
    pub fn new(
        state: PersistentState<Arc<Controls>>,
        ctx: IcedNiceContext,
        note_tx: mpsc::Sender<KeyboardNote>,
        active_keys: Arc<Mutex<HashSet<(u8, u8)>>> ,
    ) -> Self {
        Self {
            state,
            ctx,
            note_tx,
            active_keys,
        }
    }
    pub fn subscription(&self) -> Subscription<Message> {
        iced::poll_events().map(|_| Message::Poll)
    }
    pub fn update(&mut self, m: Message) {
        if let Message::Preset(name) = m {
            if let Some((_, values)) = PRESETS.iter().find(|(key, _)| *key == name) {
                let setter = self.ctx.nice_context.param_setter();
                for (param, value) in self.state.ordered().iter().copied().zip(values) {
                    setter.begin_set_parameter(param);
                    setter.set_parameter(param, *value);
                    setter.end_set_parameter(param);
                }
            }
        } else if let Message::Adjust(key, v) = m {
            let p = key.resolve(&self.state);
            let setter = self.ctx.nice_context.param_setter();
            setter.begin_set_parameter(p);
            setter.set_parameter_normalized(p, v);
            setter.end_set_parameter(p);
        }
    }
    pub fn view(&self) -> Element<'_, Message> {
        let entries: Vec<(ParamKey, f32, f32)> = UI_ORDER
            .iter()
            .map(|&key| {
                let p = key.resolve(&self.state);
                (key, p.modulated_normalized_value(), p.value())
            })
            .collect();
        surface(&entries, self.note_tx.clone(), self.active_keys.clone())
    }
}
fn surface(
    entries: &[(ParamKey, f32, f32)],
    note_tx: mpsc::Sender<KeyboardNote>,
    active_keys: Arc<Mutex<HashSet<(u8, u8)>>> ,
) -> Element<'static, Message> {
    let find = |key: ParamKey| -> (f32, f32) {
        entries.iter()
            .find(|(k, _, _)| *k == key)
            .map(|(_, pos, val)| (*pos, *val))
            .unwrap_or((0.0, 0.0))
    };
    let control = |key: ParamKey| {
        let (pos, val) = find(key);
        let meta = key.meta();
        column![
            row![
                text(meta.label).size(u32::from(LABEL)).color(color(WHITE)),
                Space::new().width(Fill),
                mono((meta.format)(val), u32::from(LABEL), ACCENT)
            ]
            .align_y(iced::Center),
            slider(0.0..=1.0, pos, move |v| Message::Adjust(key, v))
                .step(0.001f32)
                .height(17)
                .style(|_, status| {
                    let mut s = slider::default(&Theme::Dark, status);
                    s.rail.backgrounds = (color(TRACE).into(), color(LINE).into());
                    s.rail.width = 3.;
                    s.handle.shape = slider::HandleShape::Rectangle {
                        width: THUMB,
                        border_radius: 2.into(),
                    };
                    s.handle.background = color(if matches!(status, slider::Status::Active) {
                        ACCENT
                    } else {
                        WHITE
                    })
                    .into();
                    s.handle.border_width = 0.;
                    s
                })
        ]
        .spacing(2)
    };
    let group = |name: &'static str, items: Column<'static, Message>| {
        container(column![mono(name, 12, MUTED), items].spacing(u32::from(GAP)))
            .width(Fill)
            .height(Fill)
            .padding([12, 16])
            .style(|_| box_style(SURFACE, LINE, 7.))
    };
    let header = row![
        text("Tide")
            .size(40)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..BODY
            })
            .color(color(WHITE)),
        Space::new().width(11),
        mono("WAVETABLE SYNTH", 12, MUTED),
        Space::new().width(Fill),
        iced::widget::pick_list(
            PRESETS.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            PRESETS.iter().find(|(_, patch)| patch.iter().zip(entries.iter().map(|(_, _, v)| v)).all(
                |(a, b)| (*a - b).abs() <= 1e-5 * a.abs().max(1.)
            )).map(|(name, _)| *name),
            Message::Preset
        ).placeholder("Presets").text_size(14).width(142)
    ]
    .align_y(iced::Center);
    let scope = container(
        column![
            row![
                mono("OSCILLATOR", 12, MUTED),
                Space::new().width(Fill),
                mono("SINE  /  HARMONICS", 12, TRACE)
            ],
            canvas(Waves(find(ParamKey::Shape).0)).width(Fill).height(126),
            control(ParamKey::Shape)
        ]
        .spacing(8),
    )
    .padding([12, 16])
    .width(Fill)
    .style(|_| box_style(SCOPE, LINE, 7.));
    container(
        column![
            header,
            scope,
            row![
                group(
                    "AMPLITUDE ENVELOPE",
                    column![
                        control(ParamKey::Attack),
                        control(ParamKey::Release)
                    ]
                    .spacing(u32::from(GAP))
                ),
                group(
                    "FILTER  /  OUTPUT",
                    column![
                        control(ParamKey::Cutoff),
                        control(ParamKey::Master)
                    ]
                    .spacing(u32::from(GAP))
                )
            ]
            .spacing(u32::from(GAP))
            .height(Fill),
            canvas(Keyboard { note_tx, active_keys }).width(Fill).height(70),
        ]
        .spacing(u32::from(GAP)),
    )
    .padding(f32::from(PAD))
    .width(Fill)
    .height(Fill)
    .style(|_| container::Style::default().background(color(BASE)))
    .into()
}

#[cfg(feature = "preview")]
pub fn render_preview() {
    use iced::core::renderer::{Headless, Style};
    use iced_runtime::user_interface::{Cache, UserInterface};
    for bytes in FONTS {
        iced_graphics::text::font_system()
            .write()
            .unwrap()
            .load_font(bytes.into());
    }
    let mut renderer = futures::executor::block_on(<iced::Renderer as Headless>::new(
        BODY,
        16.into(),
        Some("wgpu"),
    ))
    .expect("Vulkan adapter");
    for (name, position) in [("editor", 0.5), ("endpoint", 1.0)] {
        let params = Controls::default();
        let entries: Vec<(ParamKey, f32, f32)> = UI_ORDER
            .iter()
            .map(|&key| {
                let p = key.resolve(&params);
                let mut pos = p.modulated_normalized_value();
                let mut val = p.value();
                if key == ParamKey::Shape {
                    pos = position;
                    val = position;
                }
                (key, pos, val)
            })
            .collect();
        let (note_tx, _note_rx) = mpsc::channel();
        let active_keys = Arc::new(Mutex::new(HashSet::new()));
        let mut ui = UserInterface::build(
            surface(&entries, note_tx, active_keys),
            iced::Size::new(WIDTH as f32, HEIGHT as f32),
            Cache::new(),
            &mut renderer,
        );
        ui.draw(
            &mut renderer,
            &Theme::Dark,
            &Style::default(),
            iced::mouse::Cursor::Unavailable,
        );
        let rgba = Headless::screenshot(
            &mut renderer,
            iced::Size::new(WIDTH, HEIGHT),
            1.0,
            color(BASE),
        );
        std::fs::write(format!("{name}.rgba"), rgba).expect("write preview");
    }
}
