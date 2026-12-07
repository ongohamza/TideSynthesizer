//! Page compositions: PLAY, SYNTH, FX, MOD, ARP.
//!
//! Every musical control here is a render-only `ControlId` widget. The PLAY
//! central visual is an explicitly unconnected static fixture until prompt 03.
//!
//! SYNTH is arranged per scene by `layout::SynthArrangement`: the same shared
//! panel builders (`osc_panel`, `filter_panel`, `env_panel`, `lfo_panel`,
//! `fx_panel`, macro knobs) are regrouped to match each reference scene image.

use super::bank_scope::Scope;
use super::catalog::ControlId;
use super::layout::SynthArrangement;
use super::model::{AppearanceAction, UiState, VisualizerStyle};
use super::shell;
use super::theme::Palette;
use super::widgets::{self, knob, knob_observed, mono, note, panel, pill, toggle};
use super::{Message, NavigationAction};
use crate::Controls;
use nice_plug_iced::iced::{
    Element, Fill,
    widget::{canvas, column, container, row, scrollable, space::Space},
};

fn field_text(p: &Palette, id: ControlId, value: &str) -> Element<'static, Message> {
    widgets::field(p, id, value)
}

/// An inert knob at an explicit diameter with its catalog readout.
fn knob_d(p: &Palette, id: ControlId, d: f32) -> Element<'static, Message> {
    knob_observed(p, id, id.readout(), d)
}

fn scope_box(p: &Palette, height: f32) -> Element<'static, Message> {
    let p = *p;
    container(canvas(Scope::new(&p)).width(Fill).height(height))
        .width(Fill)
        .style(move |_| widgets::box_style(p.display, p.border, 6.0))
        .into()
}

fn osc_panel(p: &Palette, which: char) -> Element<'static, Message> {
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
    let d = p.knob_diameter;
    panel(
        p,
        &format!("OSC {which}"),
        column![
            row![
                toggle(p, power, which == 'A'),
                field_text(p, bank, "Tide Original"),
                field_text(p, wave, "SINE"),
                Space::new().width(Fill),
                field_text(p, oct, "0"),
                field_text(p, semi, "0"),
                field_text(p, fine, "0.0"),
            ]
            .spacing(6),
            scope_box(p, 90.0),
            row![
                knob_d(p, position, d),
                knob(p, warp),
                knob(p, uni),
                knob(p, level),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    )
}

fn filter_panel(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    let d = p.knob_diameter;
    panel(
        p,
        "FILTER",
        column![
            row![
                toggle(p, ControlId::FilterPower, true),
                field_text(p, ControlId::FilterMode, "LP6"),
                Space::new().width(Fill),
            ]
            .spacing(6),
            scope_box(p, 70.0),
            row![
                knob_observed(
                    p,
                    ControlId::FilterCutoff,
                    shell::observed_fmt(ControlId::FilterCutoff, controls),
                    d
                ),
                knob(p, ControlId::FilterRes),
                knob(p, ControlId::FilterDrive),
                knob(p, ControlId::FilterMix),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    )
}

fn env_panel(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    let d = p.knob_diameter;
    panel(
        p,
        "ENV 1",
        column![
            row![
                toggle(p, ControlId::EnvPower, true),
                field_text(p, ControlId::EnvMenu, "ADSR")
            ]
            .spacing(6),
            scope_box(p, 70.0),
            row![
                knob_observed(
                    p,
                    ControlId::EnvAttack,
                    shell::observed_fmt(ControlId::EnvAttack, controls),
                    d
                ),
                knob(p, ControlId::EnvDecay),
                knob(p, ControlId::EnvSustain),
                knob_observed(
                    p,
                    ControlId::EnvRelease,
                    shell::observed_fmt(ControlId::EnvRelease, controls),
                    d
                ),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    )
}

fn lfo_panel(p: &Palette) -> Element<'static, Message> {
    let _d = p.knob_diameter;
    panel(
        p,
        "LFO 1",
        column![
            row![
                toggle(p, ControlId::LfoPower, false),
                field_text(p, ControlId::LfoMenu, "SINE"),
                field_text(p, ControlId::LfoSync, "SYNC")
            ]
            .spacing(6),
            scope_box(p, 70.0),
            row![
                knob(p, ControlId::LfoRate),
                knob(p, ControlId::LfoPhase),
                knob(p, ControlId::LfoSmooth),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    )
}

/// One effect as a compact horizontal strip: power + three knobs.
fn fx_strip_unit(p: &Palette, power: ControlId, a: ControlId, b: ControlId, c: ControlId) -> Element<'static, Message> {
    let p = *p;
    let d = p.knob_diameter * 0.72;
    container(
        row![
            toggle(&p, power, false),
            knob_d(&p, a, d),
            knob_d(&p, b, d),
            knob_d(&p, c, d),
        ]
        .spacing(10)
        .align_y(nice_plug_iced::iced::Center),
    )
    .padding(p.panel_padding as u16)
    .style(move |_| widgets::box_style(p.panel, p.border, p.panel_radius))
    .into()
}

fn fx_strip(p: &Palette) -> Element<'static, Message> {
    row![
        fx_strip_unit(
            p,
            ControlId::ChorusPower,
            ControlId::ChorusRate,
            ControlId::ChorusDepth,
            ControlId::ChorusMix
        ),
        fx_strip_unit(
            p,
            ControlId::DelayPower,
            ControlId::DelayTime,
            ControlId::DelayFeedback,
            ControlId::DelayMix
        ),
        fx_strip_unit(
            p,
            ControlId::ReverbPower,
            ControlId::ReverbSize,
            ControlId::ReverbDamp,
            ControlId::ReverbMix
        ),
    ]
    .spacing(p.panel_gap)
    .into()
}

/// Three stacked effect rows (Copper Rack style).
fn fx_rows(p: &Palette) -> Element<'static, Message> {
    let row_of = |power: ControlId, a: ControlId, b: ControlId, c: ControlId| {
        let d = p.knob_diameter * 0.72;
        row![
            toggle(p, power, false),
            Space::new().width(6),
            knob_d(p, a, d),
            knob_d(p, b, d),
            knob_d(p, c, d),
        ]
        .spacing(12)
        .align_y(nice_plug_iced::iced::Center)
        .into()
    };
    column![
        panel(p, "CHORUS", row_of(ControlId::ChorusPower, ControlId::ChorusRate, ControlId::ChorusDepth, ControlId::ChorusMix)),
        panel(p, "DELAY", row_of(ControlId::DelayPower, ControlId::DelayTime, ControlId::DelayFeedback, ControlId::DelayMix)),
        panel(p, "REVERB", row_of(ControlId::ReverbPower, ControlId::ReverbSize, ControlId::ReverbDamp, ControlId::ReverbMix)),
    ]
    .spacing(p.panel_gap)
    .into()
}

/// FX as a vertical stack of three panels (Graphite / Deep Current / Violet).
fn fx_stack(p: &Palette) -> Element<'static, Message> {
    let unit = |power: ControlId, a: ControlId, b: ControlId, c: ControlId| {
        let d = p.knob_diameter * 0.66;
        row![
            toggle(p, power, false),
            knob_d(p, a, d),
            knob_d(p, b, d),
            knob_d(p, c, d),
        ]
        .spacing(8)
        .align_y(nice_plug_iced::iced::Center)
        .into()
    };
    column![
        panel(p, "CHORUS", unit(ControlId::ChorusPower, ControlId::ChorusRate, ControlId::ChorusDepth, ControlId::ChorusMix)),
        panel(p, "DELAY", unit(ControlId::DelayPower, ControlId::DelayTime, ControlId::DelayFeedback, ControlId::DelayMix)),
        panel(p, "REVERB", unit(ControlId::ReverbPower, ControlId::ReverbSize, ControlId::ReverbDamp, ControlId::ReverbMix)),
    ]
    .spacing(p.panel_gap)
    .into()
}

fn macro_row(p: &Palette) -> Element<'static, Message> {
    let d = p.macro_diameter;
    row![
        knob_d(p, ControlId::MacroMotion, d),
        knob_d(p, ControlId::MacroTone, d),
        knob_d(p, ControlId::MacroSpace, d),
        knob_d(p, ControlId::MacroTexture, d),
    ]
    .spacing(14)
    .into()
}

fn macro_column(p: &Palette) -> Element<'static, Message> {
    let d = p.macro_diameter;
    column![
        knob_d(p, ControlId::MacroMotion, d),
        knob_d(p, ControlId::MacroTone, d),
        knob_d(p, ControlId::MacroSpace, d),
        knob_d(p, ControlId::MacroTexture, d),
    ]
    .spacing(10)
    .into()
}

fn macros_panel(p: &Palette) -> Element<'static, Message> {
    panel(p, "MACROS", macro_row(p))
}

/// The SYNTH page for one scene arrangement.
pub fn synth(p: &Palette, controls: &Controls, arrangement: SynthArrangement) -> Element<'static, Message> {
    let gap = p.panel_gap;
    let body = match arrangement {
        // 03 Midnight Matrix.
        SynthArrangement::Classic => column![
            row![osc_panel(p, 'A'), osc_panel(p, 'B')].spacing(gap),
            row![filter_panel(p, controls), env_panel(p, controls), lfo_panel(p)].spacing(gap),
            row![fx_strip(p), Space::new().width(Fill), macro_row(p)].spacing(gap),
        ],
        // 02 Ivory Console.
        SynthArrangement::OscColumnCenterStack => column![
            row![
                column![osc_panel(p, 'A'), osc_panel(p, 'B')].spacing(gap),
                column![
                    filter_panel(p, controls),
                    row![env_panel(p, controls), lfo_panel(p)].spacing(gap),
                    fx_strip(p),
                ]
                .spacing(gap),
            ]
            .spacing(gap),
            row![macros_panel(p), Space::new().width(Fill)].spacing(gap),
        ],
        // 01 Graphite Studio.
        SynthArrangement::OscRowFilterRight => column![
            row![osc_panel(p, 'A'), osc_panel(p, 'B'), filter_panel(p, controls)].spacing(gap),
            row![env_panel(p, controls), lfo_panel(p), fx_stack(p)].spacing(gap),
            row![macros_panel(p), Space::new().width(Fill)].spacing(gap),
        ],
        // 04 Amber Instrument.
        SynthArrangement::OscColumnRightColumn => column![
            row![
                column![osc_panel(p, 'A'), osc_panel(p, 'B')].spacing(gap),
                column![filter_panel(p, controls), env_panel(p, controls), lfo_panel(p)].spacing(gap),
            ]
            .spacing(gap),
            row![fx_strip(p), Space::new().width(Fill)].spacing(gap),
            row![macros_panel(p), Space::new().width(Fill)].spacing(gap),
        ],
        // 05 Polar Precision.
        SynthArrangement::MacroTopFilterLeft => column![
            row![mono("MACROS", 12, p.muted), macro_row(p)].spacing(10),
            row![filter_panel(p, controls), osc_panel(p, 'A'), osc_panel(p, 'B')].spacing(gap),
            row![env_panel(p, controls), lfo_panel(p), Space::new().width(Fill)].spacing(gap),
            row![fx_strip(p), Space::new().width(Fill)].spacing(gap),
        ],
        // 06 Deep Current.
        SynthArrangement::MacroColumnRight => column![
            row![
                column![osc_panel(p, 'A'), osc_panel(p, 'B')].spacing(gap),
                column![env_panel(p, controls), lfo_panel(p)].spacing(gap),
                column![filter_panel(p, controls), fx_stack(p)].spacing(gap),
                macro_column(p),
            ]
            .spacing(gap),
        ],
        // 07 Copper Rack.
        SynthArrangement::FxRowsMacroColumn => column![
            row![osc_panel(p, 'A'), osc_panel(p, 'B'), filter_panel(p, controls)].spacing(gap),
            row![env_panel(p, controls), lfo_panel(p), macro_column(p)].spacing(gap),
            fx_rows(p),
        ],
        // 08 Violet Performance.
        SynthArrangement::MacroColumnLeft => column![
            row![
                macro_column(p),
                column![
                    osc_panel(p, 'A'),
                    osc_panel(p, 'B'),
                    row![env_panel(p, controls), lfo_panel(p)].spacing(gap),
                ]
                .spacing(gap),
                column![filter_panel(p, controls), fx_stack(p)].spacing(gap),
            ]
            .spacing(gap),
        ],
        // 09 Slate Workbench.
        SynthArrangement::OscRowEnvLfo => column![
            row![osc_panel(p, 'A'), osc_panel(p, 'B'), env_panel(p, controls), lfo_panel(p)].spacing(gap),
            row![filter_panel(p, controls), fx_strip(p)].spacing(gap),
            row![macros_panel(p), Space::new().width(Fill)].spacing(gap),
        ],
        // 10 Silver Signal.
        SynthArrangement::FilterLeftOscColumn => column![
            row![filter_panel(p, controls), column![osc_panel(p, 'A'), osc_panel(p, 'B')].spacing(gap)].spacing(gap),
            row![env_panel(p, controls), lfo_panel(p), macros_panel(p)].spacing(gap),
            row![fx_strip(p), Space::new().width(Fill)].spacing(gap),
        ],
    };
    scrollable(column![body].spacing(gap).padding(p.panel_padding as u16)).into()
}

pub fn play(
    p: &Palette,
    ui: &UiState,
    _controls: &Controls,
    snapshots: &std::sync::Arc<super::visual::analysis::SnapshotQueue>,
    shader_ok: bool,
) -> Element<'static, Message> {
    let style_pills: Vec<Element<'static, Message>> = VisualizerStyle::ALL
        .iter()
        .map(|v| {
            pill(
                p,
                v.name(),
                *v == ui.visualizer,
                Message::Appearance(AppearanceAction::VisualizerStyle(*v)),
            )
        })
        .collect();
    let p = *p;
    let visual_area: Element<'static, Message> =
        super::visual::widget::visual_element(ui, &p, snapshots, shader_ok);
    let visual = container(
        column![
            visual_area,
            row![
                mono("PLAY", 16, p.display_text),
                mono(ui.visualizer.name().to_uppercase(), 12, super::theme::palette::readable_on_display(&p, p.accent)),
                Space::new().width(Fill),
                mono(
                    if ui.animation_pause {
                        "ANIMATION PAUSED"
                    } else {
                        "AUDIO-REACTIVE"
                    },
                    12,
                    p.display_muted
                ),
            ]
            .spacing(8)
            .padding(6),
        ],
    )
    .width(Fill)
    .style(move |_| widgets::box_style(p.display, p.border, 8.0));
    // Dominant visual area with a generous fixed height (the scrollable passes
    // infinite vertical limits, so Fill would collapse). Prompt 03 replaces the
    // fixture canvas with the real visualizer at this size.
    column![
        row![
            mono("PERFORMANCE", 12, p.muted),
            row(style_pills).spacing(4),
            Space::new().width(Fill),
            pill(
                &p,
                "APPEARANCE",
                false,
                Message::Navigate(NavigationAction::SettingsOpen)
            ),
        ]
        .spacing(8),
        visual,
        row![macro_row(&p), Space::new().width(Fill)].spacing(10),
    ]
    .spacing(p.panel_gap)
    .padding(p.panel_padding as u16)
    .width(Fill)
    .into()
}

pub fn fx(p: &Palette, controls: &crate::Controls) -> Element<'static, Message> {
    let live = |id: ControlId, d: f32| -> Element<'static, Message> {
        if let Some(f) = resolve_float(controls, id) {
            use nice_plug::params::Param;
            let frac = f.modulated_normalized_value();
            let readout = format!("{:.2}{}", f.value(), f.unit());
            widgets::knob_live(p, id, frac, readout, d)
        } else {
            knob_d(p, id, d)
        }
    };
    let detail = |power: ControlId, knobs: [ControlId; 3]| {
        let d = p.knob_diameter;
        row![
            toggle(p, power, false),
            live(knobs[0], d),
            live(knobs[1], d),
            live(knobs[2], d),
        ]
        .spacing(12)
        .into()
    };
    scrollable(
        column![
            panel(
                p,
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
                p,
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
                p,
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
        .spacing(p.panel_gap)
        .padding(p.panel_padding as u16),
    )
    .into()
}

pub fn mod_page(p: &Palette) -> Element<'static, Message> {
    let rows: Vec<Element<'static, Message>> = (0..8)
        .map(|i| {
            row![
                mono(format!("ROW {}", i + 1), 11, p.muted),
                toggle(p, ControlId::ModEnable, false),
                field_text(p, ControlId::ModSource, "—"),
                field_text(p, ControlId::ModDest, "—"),
                knob_d(p, ControlId::ModDepth, p.knob_diameter * 0.6),
            ]
            .spacing(8)
            .into()
        })
        .collect();
    scrollable(
        column![panel(p, "MODULATION ROUTES", column(rows).spacing(6).into())]
            .spacing(p.panel_gap)
            .padding(p.panel_padding as u16),
    )
    .into()
}

pub fn arp(p: &Palette) -> Element<'static, Message> {
    scrollable(
        column![
            panel(
                p,
                "ARP",
                column![
                    row![
                        toggle(p, ControlId::ArpEnable, false),
                        field_text(p, ControlId::ArpDirection, "UP"),
                        field_text(p, ControlId::ArpRate, "1/8"),
                        field_text(p, ControlId::ArpOctaves, "1"),
                        field_text(p, ControlId::ArpGate, "50%"),
                    ]
                    .spacing(8),
                    note("Sequencer / ARP implementation is render-only in this version.",
                        11,
                        p.disabled,
                    ),
                ]
                .spacing(6)
                .into(),
            )
        ]
        .spacing(p.panel_gap)
        .padding(p.panel_padding as u16),
    )
    .into()
}

/// Resolve a continuous ControlId to its live host float parameter (Prompt 17).
fn resolve_float<'a>(controls: &'a crate::Controls, id: ControlId) -> Option<&'a nice_plug::params::FloatParam> {
    let pid = id.param_id()?;
    let c = controls;
    Some(match pid {
        "shape" => &c.shape, "attack" => &c.attack, "release" => &c.release,
        "tone" => &c.tone, "level" => &c.level, "env_decay" => &c.env_decay,
        "env_sustain" => &c.env_sustain, "filter_resonance" => &c.filter_resonance,
        "filter_drive" => &c.filter_drive, "filter_mix" => &c.filter_mix,
        "lfo_hz" => &c.lfo_hz, "lfo_phase" => &c.lfo_phase, "lfo_smooth" => &c.lfo_smooth,
        "a_warp" => &c.a_warp, "a_gain" => &c.a_gain, "b_warp" => &c.b_warp, "b_gain" => &c.b_gain,
        "chorus_rate" => &c.chorus_rate, "chorus_depth" => &c.chorus_depth, "chorus_mix" => &c.chorus_mix,
        "delay_time" => &c.delay_time, "delay_feedback" => &c.delay_feedback, "delay_mix" => &c.delay_mix,
        "reverb_size" => &c.reverb_size, "reverb_damp" => &c.reverb_damp, "reverb_mix" => &c.reverb_mix,
        "macro_motion" => &c.macro_motion, "macro_tone" => &c.macro_tone,
        "macro_space" => &c.macro_space, "macro_texture" => &c.macro_texture,
        _ => return None,
    })
}
