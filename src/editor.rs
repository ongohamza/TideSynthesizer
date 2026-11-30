mod design;
use self::design::*;
use super::{Controls, bank, dsp, presets::PRESETS};
use nice_plug::prelude::*;
use nice_plug_iced::{
    IcedNiceContext, PersistentState,
    iced::{
        self, Border, Color, Element, Fill, Font, Point, Rectangle, Subscription, Theme,
        widget::{Column, Space, canvas, column, container, row, slider, text},
    },
};
use std::sync::Arc;

pub const WIDTH: u32 = 712;
pub const HEIGHT: u32 = 496;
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
pub struct Panel {
    state: PersistentState<Arc<Controls>>,
    ctx: IcedNiceContext,
}
#[derive(Debug, Clone)]
pub enum Message {
    Adjust(usize, f32),
    Preset(&'static str),
    Poll,
}
impl Panel {
    pub fn new(state: PersistentState<Arc<Controls>>, ctx: IcedNiceContext) -> Self {
        Self { state, ctx }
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
        } else if let Message::Adjust(i, v) = m {
            let p = self.state.ordered()[i];
            let setter = self.ctx.nice_context.param_setter();
            setter.begin_set_parameter(p);
            setter.set_parameter_normalized(p, v);
            setter.end_set_parameter(p);
        }
    }
    pub fn view(&self) -> Element<'_, Message> {
        let params = self.state.ordered();
        surface(
            params.map(|p| p.modulated_normalized_value()),
            params.map(|p| p.value()),
        )
    }
}
fn surface(pos: [f32; 5], values: [f32; 5]) -> Element<'static, Message> {
    let names = ["Position", "Attack", "Release", "Cutoff", "Level"];
    let readouts = [
        format!("{:.0}%", values[0] * 100.),
        format!("{:.0} ms", values[1]),
        format!("{:.0} ms", values[2]),
        format!("{:.2} kHz", values[3] / 1000.),
        format!("{:.0}%", values[4] * 100.),
    ];
    let control = |i: usize| {
        column![
            row![
                text(names[i]).size(u32::from(LABEL)).color(color(WHITE)),
                Space::new().width(Fill),
                mono(readouts[i].clone(), u32::from(LABEL), ACCENT)
            ]
            .align_y(iced::Center),
            slider(0.0..=1.0, pos[i], move |v| Message::Adjust(i, v))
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
            PRESETS.iter().find(|(_, patch)| patch.iter().zip(values).all(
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
            canvas(Waves(pos[0])).width(Fill).height(126),
            control(0)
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
                    column![control(1), control(2)].spacing(u32::from(GAP))
                ),
                group(
                    "FILTER  /  OUTPUT",
                    column![control(3), control(4)].spacing(u32::from(GAP))
                )
            ]
            .spacing(u32::from(GAP))
            .height(Fill)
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
        let mut norm = params.ordered().map(|p| p.modulated_normalized_value());
        let mut plain = params.ordered().map(|p| p.value());
        norm[0] = position;
        plain[0] = position;
        let mut ui = UserInterface::build(
            surface(norm, plain),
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
