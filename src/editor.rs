//! Tide editor: shell composition, message handling and the headless preview.
//!
//! The editor is presentation-only for musical controls (see `catalog` and
//! `boundary`); navigation, Settings and the onscreen keyboard are the working
//! exceptions. Synthesis stays on the audio thread.

mod bank_scope;
mod boundary;
mod catalog;
mod design;
mod inert_tests;
mod keyboard;
mod model;
mod pages;
mod param_key;
mod play_fixture;
mod shell;
mod widgets;

pub use boundary::{HostBoundary, NullBoundary, ParamBoundary};
pub use catalog::ControlId;
pub use model::{
    AppearanceAction, AudioSettingsAction, KeyboardAction, NavigationAction, Page, PanelId,
    SceneId, UiState, VisualizerStyle,
};

use self::design::*;
use super::{Controls, KeyboardNote, presets::PRESETS};
use keyboard::Keyboard;
use nice_plug::prelude::*;
use nice_plug_iced::iced::{self, Element, Font, Subscription, widget::space::Space};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, mpsc};

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 800;
pub const BODY: Font = Font::with_name("Barlow");
pub const FONTS: [&[u8]; 3] = [
    include_bytes!("editor/fonts/Barlow-Regular.ttf"),
    include_bytes!("editor/fonts/Barlow-Bold.ttf"),
    include_bytes!("editor/fonts/IBMPlexMono-Regular.ttf"),
];

/// The editor message surface. Musical controls emit `Poke` (a no-op); nothing
/// here carries a parameter value or a numeric parameter index.
#[derive(Debug, Clone)]
pub enum Message {
    Navigate(NavigationAction),
    Appearance(AppearanceAction),
    AudioSettings(AudioSettingsAction),
    Keyboard(KeyboardAction),
    Poke(ControlId),
    Poll,
}

pub fn presets_name() -> &'static str {
    PRESETS.first().map(|(name, _)| *name).unwrap_or("Init")
}

pub fn preset_count() -> usize {
    PRESETS.len()
}

pub struct Panel {
    controls: Arc<Controls>,
    boundary: Box<dyn ParamBoundary>,
    note_tx: mpsc::Sender<KeyboardNote>,
    active_keys: Arc<Mutex<HashSet<(u8, u8)>>>,
    pub ui: UiState,
}

impl Panel {
    pub fn new(
        controls: Arc<Controls>,
        boundary: Box<dyn ParamBoundary>,
        note_tx: mpsc::Sender<KeyboardNote>,
        active_keys: Arc<Mutex<HashSet<(u8, u8)>>>,
    ) -> Self {
        Self {
            controls,
            boundary,
            note_tx,
            active_keys,
            ui: UiState::default(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        iced::poll_events().map(|_| Message::Poll)
    }

    pub fn update(&mut self, m: Message) {
        match m {
            Message::Navigate(NavigationAction::Page(page)) => {
                self.ui.page = page;
                self.ui.settings_open = false;
            }
            Message::Navigate(NavigationAction::SettingsOpen) => {
                self.ui.settings_open = true;
            }
            Message::Navigate(NavigationAction::SettingsClose) => {
                self.ui.settings_open = false;
            }
            Message::Appearance(AppearanceAction::Scene(scene)) => self.ui.scene = scene,
            Message::Appearance(AppearanceAction::VisualizerStyle(style)) => {
                self.ui.visualizer = style;
            }
            Message::Appearance(AppearanceAction::ReducedMotion(on)) => {
                self.ui.reduced_motion = on;
            }
            // Audio device settings are structured only until prompt 04.
            Message::AudioSettings(_) => {}
            // Onscreen keyboard: forward to the established note transport.
            Message::Keyboard(KeyboardAction::On { key }) => {
                let _ = self.note_tx.send(KeyboardNote::On { key });
            }
            Message::Keyboard(KeyboardAction::Off { key }) => {
                let _ = self.note_tx.send(KeyboardNote::Off { key });
            }
            Message::Keyboard(KeyboardAction::Glide { from, to }) => {
                let _ = self.note_tx.send(KeyboardNote::Off { key: from });
                let _ = self.note_tx.send(KeyboardNote::On { key: to });
            }
            // Musical controls are inert: a poke changes nothing.
            Message::Poke(_) => {}
            Message::Poll => {}
        }
        // The boundary is intentionally never driven by the view in prompt 01.
        let _ = &self.boundary;
    }

    pub fn view(&self) -> Element<'_, Message> {
        let settings_open = self.ui.settings_open || self.ui.page == Page::Settings;
        let page_el: Element<'_, Message> = if settings_open {
            shell::settings(&self.ui, &self.controls)
        } else {
            match self.ui.page {
                Page::Play => pages::play(&self.ui, &self.controls),
                Page::Synth => pages::synth(&self.controls),
                Page::Fx => pages::fx(),
                Page::Mod => pages::mod_page(),
                Page::Arp => pages::arp(),
                Page::Settings => shell::settings(&self.ui, &self.controls),
            }
        };
        let keyboard_row = nice_plug_iced::iced::widget::row![
            widgets::wheel(ControlId::WheelPitch),
            Space::new().width(4),
            widgets::wheel(ControlId::WheelMod),
            Space::new().width(8),
            nice_plug_iced::iced::widget::canvas(Keyboard::new(self.active_keys.clone()))
                .width(nice_plug_iced::iced::Fill)
                .height(KEYBOARD_H),
        ]
        .spacing(8)
        .padding([0u16, PAD]);
        nice_plug_iced::iced::widget::container(
            nice_plug_iced::iced::widget::column![
                shell::header(&self.ui, &self.controls),
                shell::nav(&self.ui),
                shell::browser(),
                nice_plug_iced::iced::widget::scrollable(page_el).height(nice_plug_iced::iced::Fill),
                keyboard_row,
                shell::footer(&self.ui),
            ]
            .spacing(GAP as f32),
        )
        .width(nice_plug_iced::iced::Fill)
        .height(nice_plug_iced::iced::Fill)
        .style(|_| {
            nice_plug_iced::iced::widget::container::Style::default()
                .background(widgets::color(BASE))
        })
        .into()
    }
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
    let pages = [
        ("play", Page::Play),
        ("synth", Page::Synth),
        ("fx", Page::Fx),
        ("mod", Page::Mod),
        ("arp", Page::Arp),
        ("settings", Page::Settings),
    ];
    // Render every page at the preferred size AND the small minimum bounds so
    // text-overflow / clipping regressions are caught at both sizes.
    let sizes = [(WIDTH, HEIGHT), (960, 600)];
    for (name, page) in pages {
        for (w, h) in sizes {
            let controls: Arc<Controls> = Arc::default();
            let (note_tx, _note_rx) = mpsc::channel();
            let active_keys = Arc::new(Mutex::new(HashSet::new()));
            let mut panel = Panel::new(controls, Box::new(NullBoundary), note_tx, active_keys);
            panel.ui.page = page;
            let mut ui = UserInterface::build(
                panel.view(),
                iced::Size::new(w as f32, h as f32),
                Cache::new(),
                &mut renderer,
            );
            ui.draw(
                &mut renderer,
                &iced::Theme::Dark,
                &Style::default(),
                iced::mouse::Cursor::Unavailable,
            );
            let rgba = Headless::screenshot(
                &mut renderer,
                iced::Size::new(w, h),
                1.0,
                widgets::color(BASE),
            );
            let suffix = if (w, h) == (WIDTH, HEIGHT) {
                String::new()
            } else {
                format!("-{w}x{h}")
            };
            std::fs::write(format!("{name}{suffix}.rgba"), rgba).expect("write preview");
        }
    }
}

