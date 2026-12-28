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
use super::widgets::{self, knob, knob_observed, mono, note, panel, pill};
use super::{Message, NavigationAction};
use crate::Controls;
use nice_plug::params::Params;
use nice_plug_iced::iced::{
    Element, Fill, Point, Rectangle,
    widget::{button, canvas, column, container, row, scrollable, space::Space},
};

/// Compact density for the dense control pages (SYNTH/FX/MOD/ARP) so all
/// oscillators/envelopes/routes fit the window without scrolling at normal sizes.
/// Colors are untouched; only layout density is reduced. PLAY keeps full density.
fn compact(p: &Palette) -> Palette {
    let mut c = *p;
    c.knob_diameter = c.knob_diameter.min(30.0);
    c.macro_diameter = c.macro_diameter.min(42.0);
    c.panel_padding = c.panel_padding.min(6.0);
    c.panel_gap = c.panel_gap.min(5.0);
    c.font_small = c.font_small.min(10.0);
    c.control_height = c.control_height.min(26.0);
    c
}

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

fn bank_selector(p: &Palette, controls: &Controls, which: char) -> Element<'static, Message> {
    let p = *p;
    let pre = match which { 'A' => "a", 'B' => "b", 'C' => "c", _ => "d" };
    let idx = match which { 'A' => controls.a_bank.value(), 'B' => controls.b_bank.value(), 'C' => controls.c_bank.value(), _ => controls.d_bank.value() } as usize;
    let reg = crate::engine::wavetables::shared_banks().load();
    let name = reg.get(idx).map(|b| b.name.to_string()).unwrap_or_else(|| "—".to_string());
    let pid = format!("{pre}_bank");
    let btn = button(container(mono(name, p.font_small as u32, p.display_text))
        .padding([3, 8]).style(move |_| widgets::box_style(p.display, p.border, p.control_radius)))
        .padding(0).style(|_, _| button::Style::default())
        .on_press(Message::ParamGestureById(pid, super::GestureAction::Step(1)));
    widgets::hint_tooltip(&p, btn, "Wavetable bank — click to cycle".to_string())
}

fn wave_selector(p: &Palette, which: u8, mode: u8) -> Element<'static, Message> {
    let p = *p;
    let label = if mode == 1 { "3D" } else { "2D" };
    let btn = button(container(mono(label.to_string(), p.font_small as u32, p.display_text))
        .padding([3, 8]).style(move |_| widgets::box_style(p.display, p.border, p.control_radius)))
        .padding(0).style(|_, _| button::Style::default())
        .on_press(Message::CycleUiPref(which));
    widgets::hint_tooltip(&p, btn, "Wave view — click 2D/3D".to_string())
}

fn osc_scope_box(p: &Palette, controls: &Controls, which: char, view3d: bool, h: f32) -> Element<'static, Message> {
    let reg = crate::engine::wavetables::registry();
    let (bank, pos, warp, mode) = match which {
        'A' => (controls.a_bank.value(), controls.shape.value(), controls.a_warp.value(), controls.a_wmode.value()),
        'B' => (controls.b_bank.value(), controls.shape.value(), controls.b_warp.value(), controls.b_wmode.value()),
        'C' => (controls.c_bank.value(), controls.c_pos.value(), controls.c_warp.value(), controls.c_wmode.value()),
        _ => (controls.d_bank.value(), controls.d_pos.value(), controls.d_warp.value(), controls.d_wmode.value()),
    };
    let frames = reg[(bank as usize).min(reg.len() - 1)].frames.clone();
    let p = *p;
    container(canvas(super::bank_scope::OscScope { frames, pos, warp, mode: mode as u8, view3d, p })
        .width(Fill).height(h))
        .width(Fill)
        .style(move |_| widgets::box_style(p.display, p.border, 6.0))
        .into()
}

fn osc_panel(p: &Palette, controls: &Controls, which: char, wave_mode: u8) -> Element<'static, Message> {
    let pre = match which { 'A' => "a", 'B' => "b", 'C' => "c", _ => "d" };
    let idx = match which { 'A' => 0u8, 'B' => 1, 'C' => 2, _ => 3 };
    let d = p.knob_diameter;
    let lb = |suffix: &str, label: &str| live_by_id(p, controls, &format!("{pre}_{suffix}"), label, d);
    panel(
        p,
        &format!("OSC {which}"),
        column![
            row![
                lb("on", "PWR"),
                bank_selector(p, controls, which),
                wave_selector(p, idx, wave_mode),
                Space::new().width(Fill),
                lb("oct", "OCT"),
                lb("semi", "SEMI"),
                lb("fine", "FINE"),
            ]
            .spacing(6),
            osc_scope_box(p, controls, which, wave_mode == 1, 100.0 * p.scale),
            row![
                lb("pos", "POS"),
                lb("warp", "WARP"),
                lb("uni", "UNISON"),
                lb("gain", "LEVEL"),
                lb("pan", "PAN"),
            ]
            .spacing(8),
            row![
                mono("WARP", 9, p.muted),
                lb("wmode", "mode"),
                mono("DET", 9, p.muted),
                lb("detune", "ct"),
                lb("blend", "blend"),
                lb("width", "width"),
                lb("stack", "stack"),
                lb("umode", "umode"),
                lb("phase", "phase"),
            ]
            .spacing(6),
        ]
        .spacing(4)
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
                live_control(p, controls, ControlId::FilterPower, d),
                live_control(p, controls, ControlId::FilterMode, d),
                Space::new().width(Fill),
            ]
            .spacing(6),
            scope_box(p, 22.0),
            row![
                live_control(p, controls, ControlId::FilterCutoff, d),
                live_control(p, controls, ControlId::FilterRes, d),
                live_control(p, controls, ControlId::FilterDrive, d),
                live_control(p, controls, ControlId::FilterMix, d),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    )
}

fn env_panel(p: &Palette, controls: &Controls, env_scale: u8) -> Element<'static, Message> {
    let d = p.knob_diameter;
    panel(
        p,
        "ENV 1",
        column![
            row![
                live_control(p, controls, ControlId::EnvPower, d),
                {
                    let p = *p;
                    let label = match env_scale { 1 => "0..2s", 2 => "0..5s", _ => "ADSR" };
                    let btn = button(container(mono(label.to_string(), p.font_small as u32, p.display_text))
                        .padding([3, 8]).style(move |_| widgets::box_style(p.display, p.border, p.control_radius)))
                        .padding(0).style(|_, _| button::Style::default())
                        .on_press(Message::CycleUiPref(2));
                    widgets::hint_tooltip(&p, btn, "Env scale — click FIT/2s/5s".to_string())
                }
            ]
            .spacing(6),
            scope_box(p, 22.0),
            row![
                live_control(p, controls, ControlId::EnvAttack, d),
                live_control(p, controls, ControlId::EnvDecay, d),
                live_control(p, controls, ControlId::EnvSustain, d),
                live_control(p, controls, ControlId::EnvRelease, d),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    )
}

fn lfo_panel(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    let d = p.knob_diameter;
    panel(
        p,
        "LFO 1",
        column![
            row![
                live_control(p, controls, ControlId::LfoPower, d),
                live_control(p, controls, ControlId::LfoMenu, d),
                live_control(p, controls, ControlId::LfoSync, d)
            ]
            .spacing(6),
            scope_box(p, 22.0),
            row![
                live_control(p, controls, ControlId::LfoRate, d),
                live_control(p, controls, ControlId::LfoPhase, d),
                live_control(p, controls, ControlId::LfoSmooth, d),
            ]
            .spacing(10),
        ]
        .spacing(6)
        .into(),
    )
}

/// One effect as a compact horizontal strip: power + three knobs.
fn fx_strip_unit(p: &Palette, controls: &Controls, power: ControlId, a: ControlId, b: ControlId, c: ControlId) -> Element<'static, Message> {
    let p = *p;
    let d = p.knob_diameter * 0.72;
    container(
        row![
            live_control(&p, controls, power, d),
            live_control(&p, controls, a, d),
            live_control(&p, controls, b, d),
            live_control(&p, controls, c, d),
        ]
        .spacing(10)
        .align_y(nice_plug_iced::iced::Center),
    )
    .padding(p.panel_padding as u16)
    .style(move |_| widgets::box_style(p.panel, p.border, p.panel_radius))
    .into()
}

/// One tempo-sync-capable effect strip: power + SYNC + TIME/DIV + two knobs.
fn fx_strip_sync_unit(
    p: &Palette,
    controls: &Controls,
    power: ControlId,
    sync_pid: &str,
    div_pid: &str,
    value_pid: &str,
    value_label: &str,
    b: ControlId,
    c: ControlId,
) -> Element<'static, Message> {
    let p = *p;
    let d = p.knob_diameter * 0.72;
    container(
        row![
            live_control(&p, controls, power, d),
            fx_sync_toggle(&p, controls, sync_pid),
            fx_time_slot(&p, controls, sync_pid, div_pid, value_pid, value_label, d),
            live_control(&p, controls, b, d),
            live_control(&p, controls, c, d),
        ]
        .spacing(8)
        .align_y(nice_plug_iced::iced::Center),
    )
    .padding(p.panel_padding as u16)
    .style(move |_| widgets::box_style(p.panel, p.border, p.panel_radius))
    .into()
}

fn fx_strip(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    row![
        fx_strip_unit(
            p, controls,
            ControlId::ChorusPower,
            ControlId::ChorusRate,
            ControlId::ChorusDepth,
            ControlId::ChorusMix
        ),
        fx_strip_sync_unit(
            p, controls,
            ControlId::DelayPower,
            "delay_sync",
            "delay_div",
            "delay_time",
            "TIME",
            ControlId::DelayFeedback,
            ControlId::DelayMix
        ),
        fx_strip_sync_unit(
            p, controls,
            ControlId::ReverbPower,
            "reverb_sync",
            "reverb_div",
            "reverb_size",
            "SIZE",
            ControlId::ReverbDamp,
            ControlId::ReverbMix
        ),
    ]
    .spacing(p.panel_gap)
    .into()
}

/// Three stacked effect rows (Copper Rack style).
fn fx_rows(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    let row_of = |power: ControlId, a: ControlId, b: ControlId, c: ControlId| {
        let d = p.knob_diameter * 0.72;
        row![
            live_control(p, controls, power, d),
            Space::new().width(6),
            live_control(p, controls, a, d),
            live_control(p, controls, b, d),
            live_control(p, controls, c, d),
        ]
        .spacing(12)
        .align_y(nice_plug_iced::iced::Center)
        .into()
    };
    let row_of_sync = |power: ControlId, sync_pid: &str, div_pid: &str, value_pid: &str, value_label: &str, b: ControlId, c: ControlId| {
        let d = p.knob_diameter * 0.72;
        row![
            live_control(p, controls, power, d),
            Space::new().width(6),
            fx_sync_toggle(p, controls, sync_pid),
            fx_time_slot(p, controls, sync_pid, div_pid, value_pid, value_label, d),
            live_control(p, controls, b, d),
            live_control(p, controls, c, d),
        ]
        .spacing(12)
        .align_y(nice_plug_iced::iced::Center)
        .into()
    };
    column![
        panel(p, "CHORUS", row_of(ControlId::ChorusPower, ControlId::ChorusRate, ControlId::ChorusDepth, ControlId::ChorusMix)),
        panel(p, "DELAY", row_of_sync(ControlId::DelayPower, "delay_sync", "delay_div", "delay_time", "TIME", ControlId::DelayFeedback, ControlId::DelayMix)),
        panel(p, "REVERB", row_of_sync(ControlId::ReverbPower, "reverb_sync", "reverb_div", "reverb_size", "SIZE", ControlId::ReverbDamp, ControlId::ReverbMix)),
    ]
    .spacing(p.panel_gap)
    .into()
}

/// FX as a vertical stack of three panels (Graphite / Deep Current / Violet).
fn fx_stack(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    let unit = |power: ControlId, a: ControlId, b: ControlId, c: ControlId| {
        let d = p.knob_diameter * 0.66;
        row![
            live_control(p, controls, power, d),
            live_control(p, controls, a, d),
            live_control(p, controls, b, d),
            live_control(p, controls, c, d),
        ]
        .spacing(8)
        .align_y(nice_plug_iced::iced::Center)
        .into()
    };
    let unit_sync = |power: ControlId, sync_pid: &str, div_pid: &str, value_pid: &str, value_label: &str, b: ControlId, c: ControlId| {
        let d = p.knob_diameter * 0.66;
        row![
            live_control(p, controls, power, d),
            fx_sync_toggle(p, controls, sync_pid),
            fx_time_slot(p, controls, sync_pid, div_pid, value_pid, value_label, d),
            live_control(p, controls, b, d),
            live_control(p, controls, c, d),
        ]
        .spacing(8)
        .align_y(nice_plug_iced::iced::Center)
        .into()
    };
    column![
        panel(p, "CHORUS", unit(ControlId::ChorusPower, ControlId::ChorusRate, ControlId::ChorusDepth, ControlId::ChorusMix)),
        panel(p, "DELAY", unit_sync(ControlId::DelayPower, "delay_sync", "delay_div", "delay_time", "TIME", ControlId::DelayFeedback, ControlId::DelayMix)),
        panel(p, "REVERB", unit_sync(ControlId::ReverbPower, "reverb_sync", "reverb_div", "reverb_size", "SIZE", ControlId::ReverbDamp, ControlId::ReverbMix)),
    ]
    .spacing(p.panel_gap)
    .into()
}

/// Quick amp-envelope knobs on the PLAY page (right of the macro row) so a
/// newcomer can shape the sound without switching to SYNTH / ENV 1. They bind
/// to the same live host params as the ENV 1 panel.
fn amp_env_play(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    let d = (p.macro_diameter * 0.66).min(32.0);
    row![
        mono("AMP ENV", 9, p.muted),
        live_control(p, controls, ControlId::EnvAttack, d),
        live_control(p, controls, ControlId::EnvDecay, d),
        live_control(p, controls, ControlId::EnvSustain, d),
        live_control(p, controls, ControlId::EnvRelease, d),
    ]
    .spacing(8)
    .align_y(nice_plug_iced::iced::Center)
    .into()
}

fn macro_row(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    // Eight assignable macros in one compact row (reduced diameter keeps the
    // panel height bounded so the visualizer area is not squeezed).
    let d = (p.macro_diameter * 0.66).min(32.0);
    row![
        macro_knob(p, controls, ControlId::MacroMotion, d),
        macro_knob(p, controls, ControlId::MacroTone, d),
        macro_knob(p, controls, ControlId::MacroSpace, d),
        macro_knob(p, controls, ControlId::MacroTexture, d),
        macro_knob(p, controls, ControlId::Macro5, d),
        macro_knob(p, controls, ControlId::Macro6, d),
        macro_knob(p, controls, ControlId::Macro7, d),
        macro_knob(p, controls, ControlId::Macro8, d),
    ]
    .spacing(6)
    .into()
}

fn macro_column(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    let d = (p.macro_diameter * 0.66).min(32.0);
    let left = column![
        macro_knob(p, controls, ControlId::MacroMotion, d),
        macro_knob(p, controls, ControlId::MacroTone, d),
        macro_knob(p, controls, ControlId::MacroSpace, d),
        macro_knob(p, controls, ControlId::MacroTexture, d),
    ]
    .spacing(8);
    let right = column![
        macro_knob(p, controls, ControlId::Macro5, d),
        macro_knob(p, controls, ControlId::Macro6, d),
        macro_knob(p, controls, ControlId::Macro7, d),
        macro_knob(p, controls, ControlId::Macro8, d),
    ]
    .spacing(8);
    row![left, right].spacing(10).into()
}

fn macros_panel(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    panel(p, "MACROS", macro_row(p, controls))
}

/// The SYNTH page for one scene arrangement.
/// XY joystick pad controlling the 4-oscillator bilinear mix. Drag to move.
struct Joystick { x: f32, y: f32, p: Palette }

#[derive(Default)]
struct JoystickState {
    /// True only between a left press inside the pad and the matching release
    /// (which is honoured anywhere, including far outside the pad/window).
    dragging: bool,
}

/// Normalize an absolute cursor position to pad coordinates (clamped 0..1).
/// Outside positions clamp to the edge instead of being ignored, so a drag
/// that leaves the pad keeps tracking and never gets stuck.
fn joy_xy_at(rect: Rectangle, abs: Point) -> (f32, f32) {
    let lx = abs.x - rect.x;
    let ly = abs.y - rect.y;
    let x = if rect.width > 0.0 { (lx / rect.width).clamp(0.0, 1.0) } else { 0.5 };
    let y = if rect.height > 0.0 { (1.0 - ly / rect.height).clamp(0.0, 1.0) } else { 0.5 };
    (x, y)
}

impl canvas::Program<Message> for Joystick {
    type State = JoystickState;
    fn draw(&self, _: &JoystickState, renderer: &nice_plug_iced::iced::Renderer, _: &nice_plug_iced::iced::Theme, rect: Rectangle, _: nice_plug_iced::iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let p = &self.p;
        let mut f = canvas::Frame::new(renderer, rect.size());
        f.fill_rectangle(Point::ORIGIN, rect.size(), widgets::color(p.display));
        let cx = rect.width / 2.0; let cy = rect.height / 2.0;
        let grid = widgets::color(p.border).scale_alpha(0.4);
        f.stroke(&canvas::Path::line(Point::new(cx, 0.), Point::new(cx, rect.height)), canvas::Stroke::default().with_color(grid).with_width(0.75));
        f.stroke(&canvas::Path::line(Point::new(0., cy), Point::new(rect.width, cy)), canvas::Stroke::default().with_color(grid).with_width(0.75));
        // corner labels A B C D
        let hx = self.x * rect.width; let hy = (1.0 - self.y) * rect.height;
        f.stroke(&canvas::Path::line(Point::new(cx, cy), Point::new(hx, hy)), canvas::Stroke::default().with_color(widgets::color(p.accent).scale_alpha(0.6)).with_width(1.5));
        f.fill(&canvas::Path::circle(Point::new(hx, hy), 6.0), widgets::color(p.accent));
        vec![f.into_geometry()]
    }
    fn update(&self, state: &mut JoystickState, event: &canvas::Event, rect: Rectangle, cursor: nice_plug_iced::iced::mouse::Cursor) -> Option<canvas::Action<Message>> {
        use nice_plug_iced::iced::mouse;
        let publish_at = |abs: Point| {
            let (x, y) = joy_xy_at(rect, abs);
            canvas::Action::publish(Message::JoyXY { x, y }).and_capture()
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                // Only a left press that lands on the pad starts a drag.
                cursor.position_in(rect)?;
                let abs = cursor.position()?;
                state.dragging = true;
                Some(publish_at(abs))
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                // Hover never moves the joystick; only an active drag does.
                if !state.dragging {
                    return None;
                }
                let abs = cursor.position()?;
                Some(publish_at(abs))
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                // Unconditional end of drag, even if the pointer is outside the
                // pad: the release must never stay "bound" to the joystick.
                if state.dragging {
                    state.dragging = false;
                    Some(canvas::Action::capture())
                } else {
                    None
                }
            }
            _ => None,
        }
    }
    fn mouse_interaction(&self, state: &JoystickState, bounds: Rectangle, cursor: nice_plug_iced::iced::mouse::Cursor) -> nice_plug_iced::iced::mouse::Interaction {
        use nice_plug_iced::iced::mouse;
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

fn joystick_panel(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    let pc = compact(p);
    let p = &pc;
    panel(p, "JOYSTICK / OSC MIX", column![
        canvas(Joystick { x: controls.joy_x.value(), y: controls.joy_y.value(), p: *p }).width(Fill).height(120.0 * p.scale),
        row![
            mono("X SRC", 9, p.muted),
            live_by_id(p, controls, "joy_xsrc", "x", p.knob_diameter),
            mono("Y SRC", 9, p.muted),
            live_by_id(p, controls, "joy_ysrc", "y", p.knob_diameter),
        ].spacing(6),
        note("Drag to blend osc A/B/C/D (corners). Assign LFO/macro to X or Y.", 10, p.muted),
    ].spacing(6).into())
}

pub fn synth(p: &Palette, controls: &Controls, arrangement: SynthArrangement, wave_a: u8, wave_b: u8, wave_c: u8, wave_d: u8, env_scale: u8) -> Element<'static, Message> {
    let pc = compact(p);
    let p = &pc;
    let gap = p.panel_gap;
    let body = match arrangement {
        // 03 Midnight Matrix.
        SynthArrangement::Classic => column![
            row![osc_panel(p, controls, 'A', wave_a), osc_panel(p, controls, 'B', wave_b)].spacing(gap),
            row![filter_panel(p, controls), env_panel(p, controls, env_scale), lfo_panel(p, controls)].spacing(gap),
            row![fx_strip(p, controls), Space::new().width(Fill), macro_row(p, controls)].spacing(gap),
        ],
        // 02 Ivory Console.
        SynthArrangement::OscColumnCenterStack => column![
            row![
                column![osc_panel(p, controls, 'A', wave_a), osc_panel(p, controls, 'B', wave_b)].spacing(gap),
                column![
                    filter_panel(p, controls),
                    row![env_panel(p, controls, env_scale), lfo_panel(p, controls)].spacing(gap),
                    fx_strip(p, controls),
                ]
                .spacing(gap),
            ]
            .spacing(gap),
            row![macros_panel(p, controls), Space::new().width(Fill)].spacing(gap),
        ],
        // 01 Graphite Studio.
        SynthArrangement::OscRowFilterRight => column![
            row![osc_panel(p, controls, 'A', wave_a), osc_panel(p, controls, 'B', wave_b), filter_panel(p, controls)].spacing(gap),
            row![env_panel(p, controls, env_scale), lfo_panel(p, controls), fx_stack(p, controls)].spacing(gap),
            row![macros_panel(p, controls), Space::new().width(Fill)].spacing(gap),
        ],
        // 04 Amber Instrument.
        SynthArrangement::OscColumnRightColumn => column![
            row![
                column![osc_panel(p, controls, 'A', wave_a), osc_panel(p, controls, 'B', wave_b)].spacing(gap),
                column![filter_panel(p, controls), env_panel(p, controls, env_scale), lfo_panel(p, controls)].spacing(gap),
            ]
            .spacing(gap),
            row![fx_strip(p, controls), Space::new().width(Fill)].spacing(gap),
            row![macros_panel(p, controls), Space::new().width(Fill)].spacing(gap),
        ],
        // 05 Polar Precision.
        SynthArrangement::MacroTopFilterLeft => column![
            row![mono("MACROS", 12, p.muted), macro_row(p, controls)].spacing(10),
            row![filter_panel(p, controls), osc_panel(p, controls, 'A', wave_a), osc_panel(p, controls, 'B', wave_b)].spacing(gap),
            row![env_panel(p, controls, env_scale), lfo_panel(p, controls), Space::new().width(Fill)].spacing(gap),
            row![fx_strip(p, controls), Space::new().width(Fill)].spacing(gap),
        ],
        // 06 Deep Current.
        SynthArrangement::MacroColumnRight => column![
            row![
                column![osc_panel(p, controls, 'A', wave_a), osc_panel(p, controls, 'B', wave_b)].spacing(gap),
                column![env_panel(p, controls, env_scale), lfo_panel(p, controls)].spacing(gap),
                column![filter_panel(p, controls), fx_stack(p, controls)].spacing(gap),
                macro_column(p, controls),
            ]
            .spacing(gap),
        ],
        // 07 Copper Rack.
        SynthArrangement::FxRowsMacroColumn => column![
            row![osc_panel(p, controls, 'A', wave_a), osc_panel(p, controls, 'B', wave_b), filter_panel(p, controls)].spacing(gap),
            row![env_panel(p, controls, env_scale), lfo_panel(p, controls), macro_column(p, controls)].spacing(gap),
            fx_rows(p, controls),
        ],
        // 08 Violet Performance.
        SynthArrangement::MacroColumnLeft => column![
            row![
                macro_column(p, controls),
                column![
                    osc_panel(p, controls, 'A', wave_a),
                    osc_panel(p, controls, 'B', wave_b),
                    row![env_panel(p, controls, env_scale), lfo_panel(p, controls)].spacing(gap),
                ]
                .spacing(gap),
                column![filter_panel(p, controls), fx_stack(p, controls)].spacing(gap),
            ]
            .spacing(gap),
        ],
        // 09 Slate Workbench.
        SynthArrangement::OscRowEnvLfo => column![
            row![osc_panel(p, controls, 'A', wave_a), osc_panel(p, controls, 'B', wave_b), env_panel(p, controls, env_scale), lfo_panel(p, controls)].spacing(gap),
            row![filter_panel(p, controls), fx_strip(p, controls)].spacing(gap),
            row![macros_panel(p, controls), Space::new().width(Fill)].spacing(gap),
        ],
        // 10 Silver Signal.
        SynthArrangement::FilterLeftOscColumn => column![
            row![filter_panel(p, controls), column![osc_panel(p, controls, 'A', wave_a), osc_panel(p, controls, 'B', wave_b)].spacing(gap)].spacing(gap),
            row![env_panel(p, controls, env_scale), lfo_panel(p, controls), macros_panel(p, controls)].spacing(gap),
            row![fx_strip(p, controls), Space::new().width(Fill)].spacing(gap),
        ],
    };
    scrollable(column![body, row![osc_panel(p, controls, 'C', wave_c), osc_panel(p, controls, 'D', wave_d), joystick_panel(p, controls)].spacing(gap)].spacing(gap).padding(p.panel_padding as u16)).into()
}

pub fn play(
    p: &Palette,
    ui: &UiState,
    controls: &Controls,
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
    .height(Fill)
    .style(move |_| widgets::box_style(p.display, p.border, 8.0));
    // The PLAY page is not scrollable: the visual fills the exact remaining
    // window height (bounded parent), so there is never a scrollbar.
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
        row![
            macro_row(&p, controls),
            Space::new().width(Fill),
            amp_env_play(&p, controls),
        ]
        .spacing(10)
        .align_y(nice_plug_iced::iced::Center),
    ]
    .spacing(p.panel_gap)
    .padding(p.panel_padding as u16)
    .width(Fill)
    .height(Fill)
    .into()
}

pub fn fx(p: &Palette, controls: &crate::Controls) -> Element<'static, Message> {
    let pc = compact(p);
    let p = &pc;
    let live = |id: ControlId, d: f32| -> Element<'static, Message> {
        live_control(p, controls, id, d)
    };
    let detail = |power: ControlId, knobs: [ControlId; 3]| {
        let d = p.knob_diameter;
        row![
            live(power, d),
            live(knobs[0], d),
            live(knobs[1], d),
            live(knobs[2], d),
        ]
        .spacing(12)
        .into()
    };
    let detail_sync = |power: ControlId, sync_pid: &str, div_pid: &str, value_pid: &str, value_label: &str, b: ControlId, c: ControlId| {
        let d = p.knob_diameter;
        row![
            live(power, d),
            fx_sync_toggle(p, controls, sync_pid),
            fx_time_slot(p, controls, sync_pid, div_pid, value_pid, value_label, d),
            live(b, d),
            live(c, d),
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
                detail_sync(
                    ControlId::DelayPower,
                    "delay_sync",
                    "delay_div",
                    "delay_time",
                    "TIME",
                    ControlId::DelayFeedback,
                    ControlId::DelayMix
                )
            ),
            panel(
                p,
                "REVERB",
                detail_sync(
                    ControlId::ReverbPower,
                    "reverb_sync",
                    "reverb_div",
                    "reverb_size",
                    "SIZE",
                    ControlId::ReverbDamp,
                    ControlId::ReverbMix
                )
            ),
        ]
        .spacing(p.panel_gap)
        .padding(p.panel_padding as u16),
    )
    .into()
}

pub fn mod_page(p: &Palette, controls: &Controls) -> Element<'static, Message> {
    let pc = compact(p);
    let p = &pc;
    let d = p.knob_diameter * 0.45;
    let rows: Vec<Element<'static, Message>> = (0..8)
        .map(|i| {
            row![
                mono(format!("ROW {}", i + 1), 11, p.muted),
                live_by_id(p, controls, &format!("mod_en_{i}"), "ON", d),
                live_by_id(p, controls, &format!("mod_src_{i}"), "SRC", d),
                live_by_id(p, controls, &format!("mod_dst_{i}"), "DEST", d),
                live_by_id(p, controls, &format!("mod_depth_{i}"), "DEPTH", d),
            ]
            .spacing(6)
            .into()
        })
        .collect();
    scrollable(
        column![panel(p, "MODULATION ROUTES", column(rows).spacing(3).into())]
            .spacing(p.panel_gap)
            .padding(p.panel_padding as u16),
    )
    .into()
}

/// 16-step x 8-row ARP piano-roll grid. Click toggles a cell; reads/writes the
/// shared lock-free pattern (GUI writes, audio reads).
struct ArpGrid {
    perf: std::sync::Arc<crate::engine::telemetry::PerfInput>,
    p: Palette,
}
impl canvas::Program<Message> for ArpGrid {
    type State = ();
    fn draw(&self, _: &(), renderer: &nice_plug_iced::iced::Renderer, _: &nice_plug_iced::iced::Theme, rect: Rectangle, _: nice_plug_iced::iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, rect.size());
        let cw = rect.width / 16.0;
        let ch = rect.height / 8.0;
        for s in 0..16 {
            let packed = self.perf.arp_step(s);
            let on = packed & 1 != 0;
            let note = ((packed >> 1) & 0x7f) as usize;
            for r in 0..8 {
                let n = 60 + (7 - r);
                let active = on && note == n;
                let col = if active { self.p.accent } else if (s / 4) % 2 == 0 { self.p.display } else { self.p.panel };
                f.fill_rectangle(Point::new(s as f32 * cw + 0.5, r as f32 * ch + 0.5), nice_plug_iced::iced::Size::new(cw - 1.0, ch - 1.0), widgets::color(col));
            }
        }
        vec![f.into_geometry()]
    }
    fn update(&self, _: &mut (), event: &canvas::Event, rect: Rectangle, cursor: nice_plug_iced::iced::mouse::Cursor) -> Option<canvas::Action<Message>> {
        use nice_plug_iced::iced::mouse;
        let pos = cursor.position_in(rect)?;
        if let canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            let s = ((pos.x / (rect.width / 16.0)) as usize).min(15);
            let r = ((pos.y / (rect.height / 8.0)) as usize).min(7);
            let note = (60 + (7 - r)) as u8;
            let cur = self.perf.arp_step(s);
            let cur_on = cur & 1 != 0 && ((cur >> 1) & 0x7f) as u8 == note;
            return Some(canvas::Action::publish(Message::ArpPattern { step: s, note, on: !cur_on }).and_capture());
        }
        None
    }
}

pub fn arp(p: &Palette, controls: &Controls, perf: &std::sync::Arc<crate::engine::telemetry::PerfInput>) -> Element<'static, Message> {
    let pc = compact(p);
    let p = &pc;
    let d = p.knob_diameter;
    let grid = canvas(ArpGrid { perf: perf.clone(), p: *p }).width(Fill).height(160.0 * p.scale);
    scrollable(
        column![
            panel(
                p,
                "ARP",
                column![
                    row![
                        live_control(p, controls, ControlId::ArpEnable, d),
                        live_control(p, controls, ControlId::ArpDirection, d),
                        live_control(p, controls, ControlId::ArpRate, d),
                        live_control(p, controls, ControlId::ArpOctaves, d),
                        live_control(p, controls, ControlId::ArpGate, d),
                    ]
                    .spacing(8),
                    row![
                        mono("MODE", 10, p.muted),
                        live_by_id(p, controls, "arp_mode", "held/pat", d),
                        mono("ROUTE", 10, p.muted),
                        live_by_id(p, controls, "arp_route", "A/B", d),
                    ]
                    .spacing(8),
                    grid,
                    note("Pattern mode: click the grid to place notes (16 steps). Route assigns the ARP to osc A, B or both.", 11, p.muted),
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

/// Macro knob with a compact percent readout (0..1 -> "50%") so the macro row
/// fits the window width without the wide 6-decimal text overflowing.
fn macro_knob(p: &Palette, controls: &Controls, id: ControlId, d: f32) -> Element<'static, Message> {
    let Some(pid) = id.param_id() else { return knob_d(p, id, d); };
    let Some(ptr) = controls.param_map().into_iter().find(|(i, _, _)| i == pid).map(|(_, ptr, _)| ptr) else {
        return knob_d(p, id, d);
    };
    unsafe {
        let frac = ptr.modulated_normalized_value();
        let readout = format!("{:.0}%", frac * 100.0);
        widgets::knob_live(p, pid, id.label(), frac, readout, d)
    }
}

/// Build a LIVE widget for any sound control: float knob (drag/wheel/reset),
/// bool toggle (click), or discrete selector (click/wheel step). Readout and
/// fraction come from the real host param via ParamPtr. UI-only controls (graphs,
/// bank/wave visualization prefs) fall back to their inert render.
fn live_control(p: &Palette, controls: &Controls, id: ControlId, d: f32) -> Element<'static, Message> {
    let Some(pid) = id.param_id() else { return knob_d(p, id, d); };
    live_by_id(p, controls, pid, id.label(), d)
}

/// Live widget by stable param ID string (covers indexed MOD rows etc.).
fn live_by_id(p: &Palette, controls: &Controls, pid: &str, label: &str, d: f32) -> Element<'static, Message> {
    let Some(ptr) = controls.param_map().into_iter().find(|(i, _, _)| i == pid).map(|(_, ptr, _)| ptr) else {
        return widgets::field(p, ControlId::ModDepth, "—");
    };
    unsafe {
        let frac = ptr.modulated_normalized_value();
        let readout = ptr.normalized_value_to_string(frac, true);
        match ptr.step_count() {
            None => widgets::knob_live(p, pid, label, frac, readout, d),
            Some(1) => widgets::toggle_live(p, pid, label, frac > 0.5), // BoolParam
            Some(_) => widgets::cycle_live(p, pid, label, readout),
        }
    }
}

/// True when a boolean host param (by stable ID) is currently on.
fn param_on(controls: &Controls, pid: &str) -> bool {
    controls
        .param_map()
        .into_iter()
        .find(|(i, _, _)| i == pid)
        .map(|(_, ptr, _)| unsafe { ptr.modulated_normalized_value() > 0.5 })
        .unwrap_or(false)
}

/// Live SYNC toggle for tempo-synced effects (click toggles the host bool).
fn fx_sync_toggle(p: &Palette, controls: &Controls, sync_pid: &str) -> Element<'static, Message> {
    live_by_id(p, controls, sync_pid, "SYNC", p.knob_diameter)
}

/// TIME/SIZE slot of a tempo-sync-capable effect: the free ms/size knob when
/// sync is off, or the note-division selector (click / wheel) when sync is on.
fn fx_time_slot(
    p: &Palette,
    controls: &Controls,
    sync_pid: &str,
    div_pid: &str,
    value_pid: &str,
    label: &str,
    d: f32,
) -> Element<'static, Message> {
    if param_on(controls, sync_pid) {
        live_by_id(p, controls, div_pid, label, d)
    } else {
        live_by_id(p, controls, value_pid, label, d)
    }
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

#[cfg(test)]
mod joystick_tests {
    use super::*;
    use nice_plug_iced::iced::event::Status;
    use nice_plug_iced::iced::mouse;
    use nice_plug_iced::iced::widget::canvas::Program as _;

    fn joy() -> Joystick {
        Joystick { x: 0.5, y: 0.5, p: Palette::midnight() }
    }

    /// Unwraps an action into (message, captured).
    fn unpack(action: canvas::Action<Message>) -> (Option<Message>, bool) {
        let (message, _redraw, status) = action.into_inner();
        (message, status == Status::Captured)
    }

    #[test]
    fn hover_never_moves_the_joystick() {
        let rect = Rectangle::new(Point::new(100.0, 50.0), nice_plug_iced::iced::Size::new(200.0, 100.0));
        let j = joy();
        let mut state = JoystickState::default();
        let moved = canvas::Event::Mouse(mouse::Event::CursorMoved { position: Point::new(150.0, 100.0) });
        let action = j.update(&mut state, &moved, rect, mouse::Cursor::Available(Point::new(150.0, 100.0)));
        assert!(action.is_none(), "hover motion must not publish or capture");
        assert!(!state.dragging);
        // Coordinates mapping is still correct for an actual dragged position.
        let (x, y) = joy_xy_at(rect, Point::new(150.0, 100.0));
        assert!((x - 0.25).abs() < 1e-6 && (y - 0.5).abs() < 1e-6);
    }

    #[test]
    fn drag_tracks_outside_and_release_anywhere_ends_it() {
        let rect = Rectangle::new(Point::new(100.0, 50.0), nice_plug_iced::iced::Size::new(200.0, 100.0));
        let j = joy();
        let mut state = JoystickState::default();
        // Press outside: ignored.
        let press = canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        assert!(j.update(&mut state, &press, rect, mouse::Cursor::Available(Point::new(10.0, 10.0))).is_none());
        assert!(!state.dragging);
        // Press inside starts the drag and publishes the pressed position.
        assert!(j.update(&mut state, &press, rect, mouse::Cursor::Available(Point::new(150.0, 100.0))).is_some());
        assert!(state.dragging);
        // Move far outside while dragging: still tracked, clamped to top-left.
        let moved = canvas::Event::Mouse(mouse::Event::CursorMoved { position: Point::new(-500.0, -500.0) });
        let (msg, cap) = unpack(j.update(&mut state, &moved, rect, mouse::Cursor::Available(Point::new(-500.0, -500.0))).expect("drag move must publish"));
        assert!(cap, "drag move must keep capture while button is held");
        match msg {
            Some(Message::JoyXY { x, y }) => assert!(x == 0.0 && y == 1.0, "expected top-left clamp, got {x},{y}"),
            other => panic!("expected JoyXY, got {other:?}"),
        }
        // Release far outside: clears drag and stops publishing/capturing.
        let release = canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let action = j.update(&mut state, &release, rect, mouse::Cursor::Available(Point::new(-500.0, -500.0)));
        assert!(action.is_some(), "release must be consumed");
        assert!(!state.dragging, "release outside must end the drag");
        // Subsequent hover motion is inert again.
        let hover_pos = Point::new(200.0, 100.0);
        let action = j.update(&mut state, &moved, rect, mouse::Cursor::Available(hover_pos));
        assert!(action.is_none(), "mouse must not stay bound after release");
    }
}

#[cfg(test)]
mod amp_env_tests {
    use super::*;

    #[test]
    fn play_page_adsr_controls_bind_to_live_host_params() {
        let controls = Controls::default();
        let ids: Vec<String> = controls.param_map().into_iter().map(|(id, _, _)| id).collect();
        for (control, pid) in [
            (ControlId::EnvAttack, "attack"),
            (ControlId::EnvDecay, "env_decay"),
            (ControlId::EnvSustain, "env_sustain"),
            (ControlId::EnvRelease, "release"),
        ] {
            assert_eq!(control.param_id(), Some(pid));
            assert!(ids.iter().any(|i| i == pid), "missing live host param {pid}");
        }
    }
}
