//! Page compositions: PLAY, SYNTH, FX, MOD, ARP.
//!
//! Every musical control here is a render-only `ControlId` widget. The PLAY
//! central visual is an explicitly unconnected static fixture until prompt 03.

use super::bank_scope;
use super::catalog::ControlId;
use super::design::*;
use super::model::{AppearanceAction, UiState, VisualizerStyle};
use super::play_fixture::PlayFixture;
use super::shell;
use super::widgets::{self, knob, knob_observed, mono, note, panel, pill, toggle};
use super::{Message, NavigationAction};
use crate::Controls;
use nice_plug_iced::iced::{
    Element, Fill,
    widget::{canvas, column, container, row, scrollable, space::Space},
};

fn macros() -> Element<'static, Message> {
    row![
        knob(ControlId::MacroMotion, 46.0),
        knob(ControlId::MacroTone, 46.0),
        knob(ControlId::MacroSpace, 46.0),
        knob(ControlId::MacroTexture, 46.0),
    ]
    .spacing(14)
    .into()
}

fn effects_strip() -> Element<'static, Message> {
    let fx = |power: ControlId, a: ControlId, b: ControlId, c: ControlId, detail: ControlId| {
        row![
            toggle(power, false),
            knob(a, 34.0),
            knob(b, 34.0),
            knob(c, 34.0),
            knob(detail, 22.0),
        ]
        .spacing(8)
        .into()
    };
    row![
        panel(
            "CHORUS",
            fx(
                ControlId::ChorusPower,
                ControlId::ChorusRate,
                ControlId::ChorusDepth,
                ControlId::ChorusMix,
                ControlId::ChorusDetail
            )
        ),
        panel(
            "DELAY",
            fx(
                ControlId::DelayPower,
                ControlId::DelayTime,
                ControlId::DelayFeedback,
                ControlId::DelayMix,
                ControlId::DelayDetail
            )
        ),
        panel(
            "REVERB",
            fx(
                ControlId::ReverbPower,
                ControlId::ReverbSize,
                ControlId::ReverbDamp,
                ControlId::ReverbMix,
                ControlId::ReverbDetail
            )
        ),
    ]
    .spacing(GAP as f32)
    .into()
}

fn osc_panel(which: char) -> Element<'static, Message> {
    let (power, bank, wave, oct, semi, fine, warp, uni, level, position) = match which {
        'A' => (
            ControlId::OscAPower,
            ControlId::OscABank,
            ControlId::OscAWave,
            ControlId::OscAOct,
            ControlId::OscASemi,
            ControlId::OscAFine,
            ControlId::OscAWarp,
            ControlId::OscAUnison,
            ControlId::OscALevel,
            ControlId::OscAPosition,
        ),
        _ => (
            ControlId::OscBPower,
            ControlId::OscBBank,
            ControlId::OscBWave,
            ControlId::OscBOct,
            ControlId::OscBSemi,
            ControlId::OscBFine,
            ControlId::OscBWarp,
            ControlId::OscBUnison,
            ControlId::OscBLevel,
            ControlId::OscAPosition,
        ),
    };
    panel(
        &format!("OSC {which}"),
        column![
            row![
                toggle(power, which == 'A'),
                field_text(bank, "Tide Original"),
                field_text(wave, "SINE"),
                Space::new().width(Fill),
                field_text(oct, "0"),
                field_text(semi, "0"),
                field_text(fine, "0.0"),
            ]
            .spacing(6),
            container(canvas(bank_scope::Scope).width(Fill).height(90))
                .width(Fill)
                .style(|_| widgets::box_style(DISPLAY, LINE, 6.0)),
            row![
                knob(position, 40.0),
                knob(warp, 40.0),
                knob(uni, 40.0),
                knob(level, 40.0),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    )
}

fn field_text(id: ControlId, value: &str) -> Element<'static, Message> {
    super::widgets::field(id, value)
}

pub fn synth(controls: &Controls) -> Element<'static, Message> {
    let filter = panel(
        "FILTER",
        column![
            row![
                toggle(ControlId::FilterPower, true),
                field_text(ControlId::FilterMode, "LP6"),
                Space::new().width(Fill),
            ]
            .spacing(6),
            container(canvas(bank_scope::Scope).width(Fill).height(70))
                .width(Fill)
                .style(|_| widgets::box_style(DISPLAY, LINE, 6.0)),
            row![
                knob_observed(
                    ControlId::FilterCutoff,
                    shell::observed_fmt(ControlId::FilterCutoff, controls),
                    40.0
                ),
                knob(ControlId::FilterRes, 40.0),
                knob(ControlId::FilterDrive, 40.0),
                knob(ControlId::FilterMix, 40.0),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    );
    let env = panel(
        "ENV 1",
        column![
            row![
                toggle(ControlId::EnvPower, true),
                field_text(ControlId::EnvMenu, "ADSR")
            ]
            .spacing(6),
            container(canvas(bank_scope::Scope).width(Fill).height(70))
                .width(Fill)
                .style(|_| widgets::box_style(DISPLAY, LINE, 6.0)),
            row![
                knob_observed(
                    ControlId::EnvAttack,
                    shell::observed_fmt(ControlId::EnvAttack, controls),
                    40.0
                ),
                knob(ControlId::EnvDecay, 40.0),
                knob(ControlId::EnvSustain, 40.0),
                knob_observed(
                    ControlId::EnvRelease,
                    shell::observed_fmt(ControlId::EnvRelease, controls),
                    40.0
                ),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    );
    let lfo = panel(
        "LFO 1",
        column![
            row![
                toggle(ControlId::LfoPower, false),
                field_text(ControlId::LfoMenu, "SINE"),
                field_text(ControlId::LfoSync, "SYNC")
            ]
            .spacing(6),
            container(canvas(bank_scope::Scope).width(Fill).height(70))
                .width(Fill)
                .style(|_| widgets::box_style(DISPLAY, LINE, 6.0)),
            row![
                knob(ControlId::LfoRate, 40.0),
                knob(ControlId::LfoPhase, 40.0),
                knob(ControlId::LfoSmooth, 40.0),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    );
    scrollable(
        column![
            row![osc_panel('A'), osc_panel('B')].spacing(GAP as f32),
            row![filter, env, lfo].spacing(GAP as f32),
            effects_strip(),
            row![mono("MACROS", 12, MUTED), macros()].spacing(10),
        ]
        .spacing(GAP as f32)
        .padding(PAD),
    )
    .into()
}

pub fn play(ui: &UiState, _controls: &Controls) -> Element<'static, Message> {
    let style_pills: Vec<Element<'static, Message>> = VisualizerStyle::ALL
        .iter()
        .map(|v| {
            pill(
                v.name(),
                *v == ui.visualizer,
                Message::Appearance(AppearanceAction::VisualizerStyle(*v)),
            )
        })
        .collect();
    let visual = container(
        column![
            canvas(PlayFixture).width(Fill).height(430),
            row![
                mono("PLAY", 16, TEXT),
                mono(ui.visualizer.name().to_uppercase(), 12, ACCENT),
                Space::new().width(Fill),
                mono("WAITING FOR AUDIO VISUALIZATION", 12, DISABLED),
            ]
            .spacing(8)
            .padding(6),
        ],
    )
    .width(Fill)
    .style(|_| widgets::box_style(DISPLAY, LINE, 8.0));
    // Dominant visual area with a generous fixed height (the scrollable passes
    // infinite vertical limits, so Fill would collapse). Prompt 03 replaces the
    // fixture canvas with the real visualizer at this size.
    column![
        row![
            mono("PERFORMANCE", 12, MUTED),
            row(style_pills).spacing(4),
            Space::new().width(Fill),
            pill(
                "APPEARANCE",
                false,
                Message::Navigate(NavigationAction::SettingsOpen)
            ),
        ]
        .spacing(8),
        visual,
        row![macros(), Space::new().width(Fill)].spacing(10),
    ]
    .spacing(GAP as f32)
    .padding(PAD)
    .width(Fill)
    .into()
}

pub fn fx() -> Element<'static, Message> {
    let detail = |power: ControlId, knobs: [ControlId; 3]| {
        row![
            toggle(power, false),
            knob(knobs[0], 44.0),
            knob(knobs[1], 44.0),
            knob(knobs[2], 44.0),
        ]
        .spacing(12)
        .into()
    };
    scrollable(
        column![
            panel(
                "CHORUS",
                detail(
                    ControlId::ChorusPower,
                    [
                        ControlId::ChorusRate,
                        ControlId::ChorusDepth,
                        ControlId::ChorusMix
                    ]
                )
            ),
            panel(
                "DELAY",
                detail(
                    ControlId::DelayPower,
                    [
                        ControlId::DelayTime,
                        ControlId::DelayFeedback,
                        ControlId::DelayMix
                    ]
                )
            ),
            panel(
                "REVERB",
                detail(
                    ControlId::ReverbPower,
                    [
                        ControlId::ReverbSize,
                        ControlId::ReverbDamp,
                        ControlId::ReverbMix
                    ]
                )
            ),
        ]
        .spacing(GAP as f32)
        .padding(PAD),
    )
    .into()
}

pub fn mod_page() -> Element<'static, Message> {
    let rows: Vec<Element<'static, Message>> = (0..8)
        .map(|i| {
            row![
                mono(format!("ROW {}", i + 1), 11, MUTED),
                toggle(ControlId::ModEnable, false),
                field_text(ControlId::ModSource, "—"),
                field_text(ControlId::ModDest, "—"),
                knob(ControlId::ModDepth, 26.0),
            ]
            .spacing(8)
            .into()
        })
        .collect();
    scrollable(
        column![panel("MODULATION ROUTES", column(rows).spacing(6).into())]
            .spacing(GAP as f32)
            .padding(PAD),
    )
    .into()
}

pub fn arp() -> Element<'static, Message> {
    scrollable(
        column![
            panel(
                "ARP",
                column![
                    row![
                        toggle(ControlId::ArpEnable, false),
                        field_text(ControlId::ArpDirection, "UP"),
                        field_text(ControlId::ArpRate, "1/8"),
                        field_text(ControlId::ArpOctaves, "1"),
                        field_text(ControlId::ArpGate, "50%"),
                    ]
                    .spacing(8),
                    note(
                        "Sequencer / ARP implementation is render-only in this version.",
                        11,
                        DISABLED,
                    ),
                ]
                .spacing(6)
                .into(),
            )
        ]
        .spacing(GAP as f32)
        .padding(PAD),
    )
    .into()
}