//! Editor shell: header, navigation strip, preset browser, footer and the
//! Settings page. Navigation and Settings are the working exceptions; preset
//! arrows/favorite and MASTER stay inert catalog controls.

use super::catalog::ControlId;
use super::design::*;
use super::model::{AppearanceAction, NavigationAction, Page, SceneId, UiState, VisualizerStyle};
use super::widgets::{
    self, body, field, inactive_notice, knob_observed, meter_idle, mono, note, panel, pill, tab,
    toggle,
};
use super::Message;
use crate::Controls;
use nice_plug_iced::iced::{
    Element, Fill,
    widget::{button, column, container, row, scrollable, space::Space},
};

/// Observed readout for one of the original five / master parameters.
pub fn observed_fmt(id: ControlId, controls: &Controls) -> String {
    use super::param_key::ParamKey;
    use nice_plug::prelude::Param;
    let key = match id {
        ControlId::OscAPosition => ParamKey::Shape,
        ControlId::EnvAttack => ParamKey::Attack,
        ControlId::EnvRelease => ParamKey::Release,
        ControlId::FilterCutoff => ParamKey::Cutoff,
        ControlId::MasterLevel => ParamKey::Master,
        _ => return id.readout(),
    };
    let p = key.resolve(controls);
    let v = p.value();
    match id {
        ControlId::FilterCutoff => format!("{:.2} kHz", v / 1000.),
        ControlId::OscAPosition | ControlId::MasterLevel => format!("{:.0}%", v * 100.),
        _ => format!("{:.0} ms", v),
    }
}

fn current_preset() -> &'static str {
    super::presets_name()
}

fn inert_button(_id: ControlId, glyph: &str) -> Element<'static, Message> {
    container(body(glyph, 15, DISABLED))
        .padding([2, 8])
        .style(|_| widgets::box_style(SURFACE, LINE, 4.0))
        .into()
}

pub fn header(ui: &UiState, controls: &Controls) -> Element<'static, Message> {
    let logo = row![body("TIDE", 26, TEXT), mono("WAVETABLE SYNTH", 11, MUTED)].spacing(10);
    let scene = mono(format!("03 / {}", ui.scene.name().to_uppercase()), 12, MUTED);
    let preset = row![
        inert_button(ControlId::PresetPrev, "‹"),
        container(body(current_preset(), 15, TEXT)).padding([4, 24]),
        inert_button(ControlId::Favorite, "☆"),
        inert_button(ControlId::PresetNext, "›"),
    ]
    .spacing(6);
    let master = knob_observed(
        ControlId::MasterLevel,
        observed_fmt(ControlId::MasterLevel, controls),
        34.0,
    );
    let meters = meter_idle();
    row![
        logo,
        Space::new().width(Fill),
        scene,
        Space::new().width(Fill),
        preset,
        Space::new().width(Fill),
        master,
        Space::new().width(10),
        meters,
    ]
    .align_y(nice_plug_iced::iced::Center)
    .padding([6, 12])
    .into()
}

pub fn nav(ui: &UiState) -> Element<'static, Message> {
    // PLAY sits immediately left of SYNTH; exactly one page is active.
    let strip = row![
        tab(Page::Play, ui.page == Page::Play),
        tab(Page::Synth, ui.page == Page::Synth),
        tab(Page::Fx, ui.page == Page::Fx),
        tab(Page::Mod, ui.page == Page::Mod),
        tab(Page::Arp, ui.page == Page::Arp),
    ]
    .spacing(4);
    container(strip)
        .padding([2, 12])
        .width(Fill)
        .style(|_| widgets::box_style(BASE, LINE, 0.0))
        .into()
}

pub fn browser() -> Element<'static, Message> {
    let cats: Vec<Element<'static, Message>> = [
        ControlId::BrowserCatAll,
        ControlId::BrowserCatPads,
        ControlId::BrowserCatKeys,
        ControlId::BrowserCatBass,
        ControlId::BrowserCatLeads,
        ControlId::BrowserCatTextures,
    ]
    .iter()
    .enumerate()
    .map(|(i, id)| pill(id.label(), i == 0, Message::Poke(*id)))
    .collect();
    let rows = row![
        container(body("Init", 12, TEXT))
            .padding([3, 10])
            .style(|_| widgets::box_style(DISPLAY, LINE, 4.0)),
        mono(
            format!(
                "{} PRESET{}",
                super::preset_count(),
                if super::preset_count() == 1 { "" } else { "S" }
            ),
            11,
            MUTED
        ),
        inert_button(ControlId::BrowserInfo, "i"),
    ]
    .spacing(6);
    row![
        mono("PRESET BROWSER", 12, MUTED),
        Space::new().width(10),
        container(mono("Search sounds…", 12, DISABLED))
            .padding([4, 10])
            .style(|_| widgets::box_style(DISPLAY, LINE, 4.0)),
        Space::new().width(Fill),
        row(cats).spacing(4),
        Space::new().width(Fill),
        rows,
    ]
    .align_y(nice_plug_iced::iced::Center)
    .padding([6, 12])
    .into()
}

pub fn footer(ui: &UiState) -> Element<'static, Message> {
    let gear = body("⚙", 15, if ui.settings_open { ACCENT } else { MUTED });
    let gear_btn: Element<'static, Message> = button(gear)
        .style(|_, _| button::Style::default())
        .on_press(if ui.settings_open {
            Message::Navigate(NavigationAction::SettingsClose)
        } else {
            Message::Navigate(NavigationAction::SettingsOpen)
        })
        .into();
    row![
        gear_btn,
        Space::new().width(10),
        mono("VOICES 8", 11, MUTED),
        Space::new().width(14),
        mono("TEMPO —", 11, MUTED),
        Space::new().width(14),
        mono("CPU —", 11, MUTED),
        Space::new().width(Fill),
        inactive_notice(),
    ]
    .align_y(nice_plug_iced::iced::Center)
    .padding([4, 12])
    .into()
}

pub fn settings(ui: &UiState, _controls: &Controls) -> Element<'static, Message> {
    let scenes: Vec<Element<'static, Message>> = SceneId::ALL
        .iter()
        .map(|s| {
            pill(
                s.name(),
                *s == ui.scene,
                Message::Appearance(AppearanceAction::Scene(*s)),
            )
        })
        .collect();
    let styles: Vec<Element<'static, Message>> = VisualizerStyle::ALL
        .iter()
        .map(|v| {
            pill(
                v.name(),
                *v == ui.visualizer,
                Message::Appearance(AppearanceAction::VisualizerStyle(*v)),
            )
        })
        .collect();
    let appearance = panel(
        "APPEARANCE",
        column![
            mono("SCENE", 11, MUTED),
            row(scenes).spacing(4),
            mono("VISUALIZER STYLE", 11, MUTED),
            row(styles).spacing(4),
            pill(
                if ui.reduced_motion { "REDUCED MOTION: ON" } else { "REDUCED MOTION: OFF" },
                ui.reduced_motion,
                Message::Appearance(AppearanceAction::ReducedMotion(!ui.reduced_motion)),
            ),
            note("CSS theme editing arrives in prompt 02.", 11, DISABLED),
        ]
        .spacing(6)
        .into(),
    );
    let audio = panel(
        "AUDIO",
        column![
            note(
                "Backend / device / rate / buffer are host-managed in CLAP and configurable in standalone from prompt 04.",
                11,
                MUTED
            ),
            row![
                toggle(ControlId::LfoOn, false),
                field(ControlId::LfoRate, "—"),
            ]
            .spacing(8),
            note("Apply / Revert arrive with the standalone device controller.", 11, DISABLED),
        ]
        .spacing(6)
        .into(),
    );
    let engine = panel(
        "ENGINE (FUTURE)",
        column![note("Fast / Protected mode — explicitly unavailable.", 11, DISABLED)]
            .spacing(4)
            .into(),
    );
    let back: Element<'static, Message> = button(body("← BACK", 13, TEXT))
        .on_press(Message::Navigate(NavigationAction::SettingsClose))
        .style(|_, _| button::Style::default())
        .into();
    scrollable(
        column![back, appearance, audio, engine]
            .spacing(GAP as f32)
            .padding(PAD),
    )
    .into()
}

