//! Editor shell: header, navigation strip, preset browser (top strip or side
//! sidebar), footer and the Settings page with the full theme workspace.
//! Navigation and Settings are the working exceptions; preset
//! arrows/favorite and MASTER stay inert catalog controls.

use super::catalog::ControlId;
use super::layout::BrowserPlacement;
use super::model::{
    AppearanceAction, NavigationAction, Page, Quality, SceneId, UiState, VisualizerStyle,
};
use super::theme::Palette;
use super::widgets::{
    self, action, body, color, knob_observed, meter_live, mono, note, panel, pill, tab,
};
use super::Message;
use crate::Controls;
#[cfg(feature = "standalone")]
use crate::audio_settings::AudioSettingsUi;
/// Audio settings UI handle: real controller state under standalone, `()`
/// under CLAP (host-managed audio, no controller).
#[cfg(feature = "standalone")]
pub type AudioUiRef<'a> = Option<&'a AudioSettingsUi>;
#[cfg(not(feature = "standalone"))]
pub type AudioUiRef<'a> = Option<&'a ()>;
#[cfg(feature = "standalone")]
use nice_plug::wrapper::standalone::controller::{
    AudioPhase, BackendId, BufferRequest, StreamState,
};
use nice_plug_iced::iced::{
    Border, Element, Fill,
    widget::{button, column, container, pick_list, row, scrollable, space::Space, text_editor},
};

/// Observed readout for one of the original five / master parameters.
pub fn observed_fmt(id: ControlId, controls: &Controls) -> String {
    use super::param_key::ParamKey;
    #[allow(unused_imports)]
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

fn scene_number(scene: SceneId) -> u32 {
    // Header numbering follows the reference scene manifest (01..10), not the
    // internal enum order.
    match scene {
        SceneId::GraphiteStudio => 1,
        SceneId::IvoryConsole => 2,
        SceneId::MidnightMatrix => 3,
        SceneId::AmberInstrument => 4,
        SceneId::PolarPrecision => 5,
        SceneId::DeepCurrent => 6,
        SceneId::CopperRack => 7,
        SceneId::VioletPerformance => 8,
        SceneId::SlateWorkbench => 9,
        SceneId::SilverSignal => 10,
    }
}

fn inert_button(p: &Palette, _id: ControlId, glyph: &str) -> Element<'static, Message> {
    let p = *p;
    container(body(glyph, 15, p.disabled))
        .padding([2, 8])
        .style(move |_| widgets::box_style(p.panel, p.border, 4.0))
        .into()
}

pub fn header(p: &Palette, ui: &UiState, controls: &Controls, browser: &crate::patch::Browser, peak_l: f32, peak_r: f32) -> Element<'static, Message> {
    let logo = row![body("TIDE", 26, p.text), mono("WAVETABLE SYNTH", 11, p.muted)].spacing(10);
    let scene = mono(
        format!("{:02} / {}", scene_number(ui.scene), ui.scene.name().to_uppercase()),
        12,
        p.muted,
    );
    let cur_name = browser.current().map(|p| p.name.clone()).unwrap_or_else(|| "Init".into());
    let dirty = if browser.dirty { " •" } else { "" };
    let fav = browser.current_id.as_ref().map(|id| browser.is_favorite(id)).unwrap_or(false);
    let preset = row![
        action(p, "‹", Message::Preset(super::PresetAction::Prev)),
        {
            let p = *p;
            let open = ui.preset_open;
            button(
                row![
                    body(format!("{cur_name}{dirty}"), 15, p.text),
                    body(if open { "▴" } else { "▾" }, 12, p.muted),
                ]
                .spacing(8)
                .align_y(nice_plug_iced::iced::Center),
            )
            .padding([4, 18])
            .style(move |_, status| {
                let mut s = button::Style::default();
                let hov = matches!(status, button::Status::Hovered);
                s.background = Some(if open || hov { color(p.raised) } else { color(p.panel) }.into());
                s.text_color = color(p.text);
                s.border = Border { color: color(if open { p.accent } else { p.border }), width: 1.0, radius: 4.0.into() };
                s
            })
            .on_press(Message::TogglePresetMenu)
        },
        action(p, if fav { "★" } else { "☆" }, Message::Preset(super::PresetAction::Favorite)),
        action(p, "›", Message::Preset(super::PresetAction::Next)),
    ]
    .spacing(6);
    let master = {
        use nice_plug::params::Params;
        let ptr = controls.param_map().into_iter().find(|(i, _, _)| i == "level").map(|(_, ptr, _)| ptr);
        if let Some(ptr) = ptr {
            unsafe {
                let frac = ptr.modulated_normalized_value();
                let readout = ptr.normalized_value_to_string(frac, true);
                widgets::knob_live(p, "level", "MASTER", frac, readout, 34.0)
            }
        } else {
            knob_observed(p, ControlId::MasterLevel, observed_fmt(ControlId::MasterLevel, controls), 34.0)
        }
    };
    let meters = meter_live(p, peak_l, peak_r);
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

pub fn nav(p: &Palette, ui: &UiState) -> Element<'static, Message> {
    let p = *p;
    // PLAY sits immediately left of SYNTH; exactly one page is active.
    let strip = row![
        tab(&p, Page::Play, ui.page == Page::Play),
        tab(&p, Page::Synth, ui.page == Page::Synth),
        tab(&p, Page::Fx, ui.page == Page::Fx),
        tab(&p, Page::Mod, ui.page == Page::Mod),
        tab(&p, Page::Arp, ui.page == Page::Arp),
    ]
    .spacing(4);
    container(strip)
        .padding([2, 12])
        .width(Fill)
        .style(move |_| widgets::box_style(p.background, p.border, 0.0))
        .into()
}

/// Category pills for the preset browser (Serum folder categories; "" = All).
/// Wraps into rows of 8 so all categories stay reachable in the overlay.
fn browser_categories(p: &Palette, vertical: bool, browser: &crate::patch::Browser) -> Element<'static, Message> {
    let mut cats: Vec<(String, String)> = vec![(String::new(), "All".to_string())];
    for c in browser.categories() {
        cats.push((c.clone(), c));
    }
    let mut pills: Vec<Element<'static, Message>> = cats
        .iter()
        .map(|(c, label)| pill(p, label, *c == browser.category, Message::Preset(super::PresetAction::Category(c.clone()))))
        .collect();
    if vertical {
        return column(pills).spacing(4).into();
    }
    let mut rows: Vec<Element<'static, Message>> = Vec::new();
    while !pills.is_empty() {
        let n = 8.min(pills.len());
        let chunk: Vec<Element<'static, Message>> = pills.drain(..n).collect();
        rows.push(row(chunk).spacing(4).into());
    }
    column(rows).spacing(4).into()
}

fn browser_preset_list(p: &Palette, vertical: bool, browser: &crate::patch::Browser) -> Element<'static, Message> {
    let p = *p;
    let list = browser.filtered();
    let rows: Vec<Element<'static, Message>> = list.iter().map(|patch| {
        let active = browser.current_id.as_deref() == Some(patch.id.as_str());
        let fav = browser.is_favorite(&patch.id);
        // Coverage badge: '*' marks presets with dropped/approximated features.
        let badge = if patch.coverage.is_empty() { "" } else { " *" };
        let label = format!("{}{}{}", if fav { "★ " } else { "" }, patch.name, badge);
        let id = patch.id.clone();
        let el = container(body(label, 12, if active { p.selection_text } else { p.display_text }))
            .padding([3, 10])
            .width(if vertical { Fill } else { nice_plug_iced::iced::Length::Shrink })
            .style(move |_| widgets::box_style(if active { p.selection } else { p.display }, if active { p.accent } else { p.border }, 4.0));
        button(el).padding(0).width(if vertical { Fill } else { nice_plug_iced::iced::Length::Shrink })
            .style(|_, _| button::Style::default())
            .on_press(Message::Preset(super::PresetAction::Select(id))).into()
    }).collect();
    if rows.is_empty() {
        return container(mono("No matching sounds", 11, p.muted)).padding([3, 10]).into();
    }
    if vertical { column(rows).spacing(4).into() } else { row(rows).spacing(6).into() }
}

fn search_field(p: &Palette, browser: &crate::patch::Browser, width: impl Into<nice_plug_iced::iced::Length>) -> Element<'static, Message> {
    let p = *p;
    nice_plug_iced::iced::widget::text_input("Search sounds…", &browser.query)
        .on_input(|q| Message::Preset(super::PresetAction::Search(q)))
        .padding([4, 10])
        .size(12)
        .width(width)
        .style(move |_, _| nice_plug_iced::iced::widget::text_input::Style {
            background: color(p.display).into(),
            border: Border { color: color(p.border), width: 1.0, radius: 4.0.into() },
            icon: color(p.muted),
            placeholder: color(p.display_muted),
            value: color(p.display_text),
            selection: color(p.selection),
        })
        .into()
}

/// Pigments-style preset dropdown panel (overlay below the header). Clean search
/// area at top, category pills, then a scrollable full-width preset list. Selecting
/// a preset loads it and closes the menu (handled in Panel::update).
pub fn preset_menu(p: &Palette, browser: &crate::patch::Browser) -> Element<'static, Message> {
    let p = *p;
    let count = browser.filtered().len();
    container(
        column![
            row![
                mono("PRESETS", 13, p.muted),
                Space::new().width(8),
                search_field(&p, browser, Fill),
                action(&p, "✕", Message::TogglePresetMenu),
            ]
            .spacing(6)
            .align_y(nice_plug_iced::iced::Center),
            browser_categories(&p, false, browser),
            container(scrollable(browser_preset_list(&p, true, browser)).height(300.0 * p.scale)).width(Fill),
            row![
                mono(format!("{} PRESET{}", count, if count == 1 { "" } else { "S" }), 11, p.muted),
                Space::new().width(Fill),
                action(&p, "SAVE", Message::Preset(super::PresetAction::Save)),
            ]
            .align_y(nice_plug_iced::iced::Center),
        ]
        .spacing(8)
        .padding(10)
        .width(720),
    )
    .style(move |_| widgets::box_style(p.panel, p.accent, p.panel_radius))
    .into()
}

/// Real footer telemetry snapshot (read from the engine seqlock/atomics off-RT).
#[derive(Clone, Copy, Default)]
pub struct FooterData {
    pub voices: u32,
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
    pub cpu: f32,
    pub clip: u64,
    pub tempo: f32,
}

pub fn footer(p: &Palette, ui: &UiState, d: FooterData) -> Element<'static, Message> {
    let gear = body("⚙", 15, if ui.settings_open { p.accent } else { p.muted });
    let gear_btn: Element<'static, Message> = button(gear)
        .style(|_, _| button::Style::default())
        .on_press(if ui.settings_open {
            Message::Navigate(NavigationAction::SettingsClose)
        } else {
            Message::Navigate(NavigationAction::SettingsOpen)
        })
        .into();
    let voices = format!("VOICES {}/8", d.voices.min(8));
    let tempo = if d.tempo > 0.0 { format!("TEMPO {:.0}", d.tempo) } else { "TEMPO —".to_string() };
    let cpu = format!("CPU {:.0}%", (d.cpu * 100.0).min(999.0));
    let meters = format!("L {:.0} / R {:.0} dB",
        20.0 * d.peak_l.max(1e-6).log10(), 20.0 * d.peak_r.max(1e-6).log10());
    let clip = if d.clip > 0 { format!("CLIP {}", d.clip) } else { "NO CLIP".to_string() };
    let clip_color = if d.clip > 0 { p.accent } else { p.muted };
    row![
        gear_btn,
        Space::new().width(10),
        mono(&voices, 11, p.muted),
        Space::new().width(14),
        mono(&tempo, 11, p.muted),
        Space::new().width(14),
        mono(&cpu, 11, p.muted),
        Space::new().width(14),
        mono(&meters, 11, p.muted),
        Space::new().width(14),
        mono(&clip, 11, clip_color),
        Space::new().width(Fill),
        mono("FAST ENGINE", 10, p.muted),
    ]
    .align_y(nice_plug_iced::iced::Center)
    .padding([4, 12])
    .into()
}

/// The theme workspace: selectors, CSS editor, diagnostics and the nine theme
/// actions. Theme save is distinct from the inert preset-save button.
fn theme_workspace<'a>(p: &Palette, ui: &'a UiState) -> Element<'a, Message> {
    let scenes: Vec<Element<'static, Message>> = SceneId::ALL
        .iter()
        .map(|s| {
            pill(
                p,
                s.name(),
                *s == ui.scene,
                Message::Appearance(AppearanceAction::Scene(*s)),
            )
        })
        .collect();
    // Wrapped so every scene pill stays reachable at the 960x600 minimum.
    let mut scene_rows: Vec<Element<'static, Message>> = Vec::new();
    let mut chunk: Vec<Element<'static, Message>> = Vec::new();
    for scene in scenes {
        chunk.push(scene);
        if chunk.len() == 5 {
            scene_rows.push(nice_plug_iced::iced::widget::row(chunk.drain(..)).spacing(4).into());
        }
    }
    if !chunk.is_empty() {
        scene_rows.push(nice_plug_iced::iced::widget::row(chunk).spacing(4).into());
    }
    let scenes: Element<'static, Message> = column(scene_rows).spacing(4).into();
    // Built-in theme of the current scene plus every user theme on disk.
    let mut themes: Vec<Element<'static, Message>> = SceneId::ALL
        .iter()
        .filter(|s| **s == ui.scene)
        .map(|s| {
            pill(
                p,
                &format!("{} (built-in)", s.name()),
                ui.draft.origin == super::model::ThemeOrigin::Builtin(*s),
                Message::Appearance(AppearanceAction::ThemeResetBuiltin),
            )
        })
        .collect();
    for user in &ui.user_themes {
        let active = ui.draft.origin == super::model::ThemeOrigin::User(user.path.clone());
        themes.push(pill(
            p,
            &format!("{} ({})", user.name, user.id),
            active,
            Message::Appearance(AppearanceAction::ThemePickUser(user.id.clone())),
        ));
    }
    let qualities: Vec<Element<'static, Message>> = Quality::ALL
        .iter()
        .map(|q| {
            pill(
                p,
                q.name(),
                *q == ui.quality,
                Message::Appearance(AppearanceAction::Quality(*q)),
            )
        })
        .collect();
    let styles: Vec<Element<'static, Message>> = VisualizerStyle::ALL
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
    let editor: Element<'a, Message> = text_editor::TextEditor::new(&ui.draft.content)
        .on_action(|a| Message::Appearance(AppearanceAction::ThemeEditor(a)))
        .font(nice_plug_iced::iced::Font::with_name("IBM Plex Mono"))
        .height(nice_plug_iced::iced::Length::Fixed(240.0))
        .padding(8u16)
        .into();
    let diagnostics = if ui.draft.diagnostics.is_empty() {
        note(if ui.draft.preview.is_some() {
                "Draft compiles. Live preview is active; Apply commits it."
            } else {
                "Edit the CSS above; the draft compiles after a 150 ms debounce."
            },
            11,
            p.muted,
        )
    } else {
        note(&ui.draft.diagnostics, 11, p.danger)
    };
    panel(
        p,
        "APPEARANCE",
        column![
            mono("SCENE", 11, p.muted),
            scenes,
            mono("THEME", 11, p.muted),
            row(themes).spacing(4),
            mono("VISUALIZER STYLE", 11, p.muted),
            row(styles).spacing(4),
            mono("QUALITY", 11, p.muted),
            row(qualities).spacing(4),
            mono("UI SCALE", 11, p.muted),
            row([0.5f32, 0.75, 1.0, 1.25, 1.5, 2.0].iter().map(|z| {
                pill(p, &format!("{:.0}%", z * 100.0), (ui.zoom - z).abs() < 0.01, Message::SetZoom(*z))
            }).collect::<Vec<_>>()).spacing(4),
            row![
                pill(
                    p,
                    if ui.reduced_motion { "REDUCED MOTION: ON" } else { "REDUCED MOTION: OFF" },
                    ui.reduced_motion,
                    Message::Appearance(AppearanceAction::ReducedMotion(!ui.reduced_motion)),
                ),
                pill(
                    p,
                    if ui.animation_pause { "ANIMATION: PAUSED" } else { "ANIMATION: RUNNING" },
                    ui.animation_pause,
                    Message::Appearance(AppearanceAction::AnimationPause(!ui.animation_pause)),
                ),
            ]
            .spacing(4),
            mono("CSS THEME (45 TOKENS)", 11, p.muted),
            editor,
            diagnostics,
            row![
                action(p, "APPLY", Message::Appearance(AppearanceAction::ThemeApply)),
                action(p, "REVERT", Message::Appearance(AppearanceAction::ThemeRevert)),
                action(
                    p,
                    "RESET BUILT-IN",
                    Message::Appearance(AppearanceAction::ThemeResetBuiltin)
                ),
                action(p, "IMPORT", Message::Appearance(AppearanceAction::ThemeImport)),
                action(p, "SAVE", Message::Appearance(AppearanceAction::ThemeSave)),
                action(
                    p,
                    "SAVE AS",
                    Message::Appearance(AppearanceAction::ThemeSaveAs)
                ),
                action(
                    p,
                    "EXPORT",
                    Message::Appearance(AppearanceAction::ThemeExport)
                ),
            ]
            .spacing(6),
            note("Theme save writes a .css file and is distinct from the inert preset-save button.",
                11,
                p.disabled,
            ),
        ]
        .spacing(6)
        .into(),
    )
}

pub fn settings<'a>(
    p: &Palette,
    ui: &'a UiState,
    _controls: &Controls,
    audio: AudioUiRef<'a>,
    observed_rate: u32,
) -> Element<'a, Message> {
    let appearance = theme_workspace(p, ui);
    let audio = audio_panel(p, audio, observed_rate);
    let presets = presets_panel(p, ui);
    let engine = panel(
        p,
        "ENGINE (FUTURE)",
        column![note("Fast / Protected mode — explicitly unavailable.", 11, p.disabled)]
            .spacing(4)
            .into(),
    );
    let back: Element<'static, Message> = button(body("← BACK", 13, p.text))
        .on_press(Message::Navigate(NavigationAction::SettingsClose))
        .style(|_, _| button::Style::default())
        .into();
    // Capture aid: TIDE_CAPTURE_AUDIO_FIRST reorders the settings column so the
    // AUDIO panel is visible at the top for native captures (the APPEARANCE
    // workspace is tall and pushes AUDIO off-screen at 1280x800).
    let capture_audio_first = std::env::var("TIDE_CAPTURE_AUDIO_FIRST").is_ok();
    let items: Vec<Element<'_, Message>> = if capture_audio_first {
        vec![back, audio, presets, appearance, engine]
    } else {
        vec![back, appearance, presets, audio, engine]
    };
    let mut col = column![].spacing(p.panel_gap).padding(p.panel_padding as u16);
    for item in items {
        col = col.push(item);
    }
    scrollable(col).into()
}

/// PRESETS settings panel: choose the preset folder (text field + Browse + Apply).
fn presets_panel<'a>(p: &Palette, ui: &'a UiState) -> Element<'a, Message> {
    let pal = *p;
    let default_dir = crate::preset_store::default_preset_dir();
    let field = nice_plug_iced::iced::widget::text_input(
        &default_dir.to_string_lossy(),
        &ui.preset_folder,
    )
    .on_input(|s| Message::Appearance(AppearanceAction::PresetFolder(s)))
    .padding([4, 10])
    .size(12)
    .width(nice_plug_iced::iced::Length::Fill)
    .style(move |_, _| nice_plug_iced::iced::widget::text_input::Style {
        background: color(pal.display).into(),
        border: Border { color: color(pal.border), width: 1.0, radius: 4.0.into() },
        icon: color(pal.muted),
        placeholder: color(pal.muted),
        value: color(pal.text),
        selection: color(pal.raised),
    });
    let browse = action(p, "BROWSE…", Message::Appearance(AppearanceAction::PresetFolderBrowse));
    let apply = action(p, "APPLY", Message::Appearance(AppearanceAction::PresetFolderApply));
    let row = nice_plug_iced::iced::widget::row![field, browse, apply]
        .spacing(8)
        .align_y(nice_plug_iced::iced::Alignment::Center);
    let hint = note(
        "Factory presets are seeded here on first run. Leave empty for the default folder.",
        11,
        p.muted,
    );
    panel(p, "PRESETS", column![row, hint].spacing(6).into())
}

/// The AUDIO settings panel. Standalone builds get the real controller-backed
/// draft/status UI; CLAP builds get the host-managed message plus safely
/// observed values only (no device enumeration, no CPAL stream).
fn audio_panel<'a>(
    p: &Palette,
    audio: AudioUiRef<'a>,
    observed_rate: u32,
) -> Element<'a, Message> {
    #[cfg(not(feature = "standalone"))]
    {
        let _ = (observed_rate, audio);
        let body = column![
            note(
                "Audio device, sample rate and buffer size are controlled by the host.",
                12,
                p.text
            ),
            mono(
                format!("OBSERVED SAMPLE RATE: {observed_rate} Hz"),
                11,
                p.muted
            ),
            note(
                "Safely observed values only; the plugin editor never enumerates or opens devices.",
                11,
                p.disabled
            ),
        ]
        .spacing(6);
        return panel(p, "AUDIO", body.into());
    }
    #[cfg(feature = "standalone")]
    {
        let Some(audio) = audio else {
            let body = column![
                note(
                    "Audio device, sample rate and buffer size are controlled by the host.",
                    12,
                    p.text
                ),
                mono(
                    format!("OBSERVED SAMPLE RATE: {observed_rate} Hz"),
                    11,
                    p.muted
                ),
                note(
                    "No standalone controller installed; the editor never opens devices itself.",
                    11,
                    p.disabled
                ),
            ]
            .spacing(6);
            return panel(p, "AUDIO", body.into());
        };

        let status = &audio.status;
        let draft = &audio.draft;

        // Dropdowns (pick_list) instead of pill rows: long device names truncate
        // inside a fixed-width control instead of overflowing button boundaries.
        let ps = *p;
        let pick_style = move |_: &nice_plug_iced::iced::Theme, _: pick_list::Status| pick_list::Style {
            text_color: color(ps.display_text),
            placeholder_color: color(ps.display_muted),
            handle_color: color(ps.muted),
            background: color(ps.display).into(),
            border: Border { color: color(ps.border), width: 1.0, radius: 4.0.into() },
        };
        let dd = |opts: Vec<String>, sel: Option<String>, w: u32, f: Box<dyn Fn(String) -> Message>| -> Element<'static, Message> {
            pick_list(opts, sel, f).text_size(11).padding([4, 8]).width(w).style(pick_style).into()
        };

        // Backend dropdown + honest unavailable reasons.
        let mut reasons: Vec<String> = Vec::new();
        for info in &status.capabilities.backends {
            if !info.available {
                if let Some(reason) = &info.reason {
                    reasons.push(format!("{}: {reason}", info.label));
                }
            }
        }
        let backend_opts: Vec<String> = status.capabilities.backends.iter().map(|b| b.label.to_string()).collect();
        let backend_sel = status.capabilities.backends.iter().find(|b| b.id == draft.backend).map(|b| b.label.to_string());
        let backend_map: Vec<(String, String)> = status.capabilities.backends.iter().map(|b| (b.label.to_string(), b.id.id().to_string())).collect();
        let backend_row = row![
            mono("BACKEND", 11, p.muted),
            dd(backend_opts, backend_sel, 200, Box::new(move |label| {
                let id = backend_map.iter().find(|(l, _)| *l == label).map(|(_, i)| i.clone()).unwrap_or_default();
                Message::AudioSettings(super::model::AudioSettingsAction::Backend(id))
            })),
        ].spacing(8);

        // Device dropdown (Default + enumerated outputs for the selected backend).
        let mut device_opts: Vec<String> = vec!["Default".to_string()];
        let mut seen_devices: Vec<String> = Vec::new();
        for dev in status.capabilities.devices.iter().filter(|d| draft.backend == BackendId::Auto || d.backend == draft.backend) {
            if dev.name.trim().is_empty() || dev.name == "unknown" || seen_devices.contains(&dev.name) { continue; }
            seen_devices.push(dev.name.clone());
            device_opts.push(dev.name.clone());
        }
        let device_sel = Some(draft.device.clone().unwrap_or_else(|| "Default".to_string()));
        let device_row = row![
            mono("DEVICE", 11, p.muted),
            dd(device_opts, device_sel, 380, Box::new(|name| {
                Message::AudioSettings(super::model::AudioSettingsAction::Device(if name == "Default" { String::new() } else { name }))
            })),
        ].spacing(8);

        // Channels / rate / buffer dropdowns.
        let ch_opts: Vec<String> = status.capabilities.channels.iter().map(|c| c.to_string()).collect();
        let ch_sel = Some(draft.channels.to_string());
        let channel_row = row![
            mono("CHANNELS", 11, p.muted),
            dd(ch_opts, ch_sel, 90, Box::new(|s| {
                Message::AudioSettings(super::model::AudioSettingsAction::Channels(s.parse().unwrap_or(2)))
            })),
        ].spacing(8);
        let rate_opts: Vec<String> = status.capabilities.rates.iter().map(|r| r.to_string()).collect();
        let rate_sel = Some(draft.sample_rate.to_string());
        let rate_row = row![
            mono("RATE", 11, p.muted),
            dd(rate_opts, rate_sel, 110, Box::new(|s| {
                Message::AudioSettings(super::model::AudioSettingsAction::Rate(s.parse().unwrap_or(48000)))
            })),
        ].spacing(8);
        let mut buf_opts: Vec<String> = vec!["Automatic".to_string()];
        for opt in &status.capabilities.buffers {
            if let Some(frames) = opt.frames { buf_opts.push(format!("{frames}")); }
        }
        let buf_sel = Some(match draft.buffer {
            BufferRequest::Automatic => "Automatic".to_string(),
            BufferRequest::Fixed(f) => format!("{f}"),
        });
        let buffer_row = row![
            mono("BUFFER", 11, p.muted),
            dd(buf_opts, buf_sel, 120, Box::new(|s| {
                let f = if s == "Automatic" { 0 } else { s.parse().unwrap_or(0) };
                Message::AudioSettings(super::model::AudioSettingsAction::Buffer(f))
            })),
        ].spacing(8);

        let apply_btn = button(
            widgets::body("APPLY", 12, p.selection_text),
        )
        .on_press(Message::AudioSettings(super::model::AudioSettingsAction::Apply))
        .padding([4, 12]);
        let revert_btn = button(widgets::body("REVERT DRAFT", 12, p.muted))
            .on_press(Message::AudioSettings(super::model::AudioSettingsAction::Revert))
            .padding([4, 12]);
        let refresh_btn = button(widgets::body("REFRESH", 12, p.muted))
            .on_press(Message::AudioSettings(super::model::AudioSettingsAction::Refresh))
            .padding([4, 12]);

        let phase = match status.phase {
            AudioPhase::Idle => "IDLE",
            AudioPhase::Refreshing => "REFRESHING",
            AudioPhase::Applying => "APPLYING",
            AudioPhase::Active => "ACTIVE",
            AudioPhase::Failed => "FAILED",
            AudioPhase::NoAudio => "NO AUDIO",
        };
        let stream = match status.stream_state {
            StreamState::Stopped => "stopped",
            StreamState::Running => "running",
            StreamState::Failed => "failed",
        };
        let active_line = match &status.active {
            Some(a) => format!(
                "{} / {} / {} ch / {} Hz / {} / reported {:?}",
                a.backend.label(),
                if a.device.is_empty() { "default".to_string() } else { a.device.clone() },
                a.channels,
                a.sample_rate,
                match a.buffer {
                    BufferRequest::Automatic => "automatic".to_string(),
                    BufferRequest::Fixed(f) => format!("{f} frames"),
                },
                a.reported_frames
            ),
            None => "none (no stream active)".to_string(),
        };
        let requested_line = format!(
            "{} / {} / {} ch / {} Hz / {}",
            draft.backend.label(),
            draft.device.clone().unwrap_or_else(|| "default".to_string()),
            draft.channels,
            draft.sample_rate,
            match draft.buffer {
                BufferRequest::Automatic => "automatic".to_string(),
                BufferRequest::Fixed(f) => format!("{f} frames"),
            }
        );
        let observed = status.observed;
        let observed_line = if observed.callbacks == 0 {
            "no callbacks observed yet".to_string()
        } else {
            format!(
                "latest {} / min {} / max {} frames over {} callbacks",
                observed.latest, observed.min, observed.max, observed.callbacks
            )
        };
        let duration_line = match audio.buffer_duration_ms() {
            Some(ms) => format!("buffer duration {:.2} ms (not round-trip latency)", ms),
            None => "buffer duration: unknown".to_string(),
        };

        let mut body = column![
            backend_row,
            device_row,
            row![channel_row, rate_row].spacing(12),
            buffer_row,
            row![apply_btn, revert_btn, refresh_btn].spacing(8),
        ]
        .spacing(6);
        if !reasons.is_empty() {
            body = body.push(note(reasons.join(" · "), 11, p.disabled));
        }
        body = body.push(mono(format!("PHASE {phase} · stream {stream}"), 11, p.muted));
        body = body.push(mono(format!("ACTIVE: {active_line}"), 11, p.text));
        body = body.push(mono(format!("REQUESTED: {requested_line}"), 11, p.muted));
        body = body.push(mono(observed_line, 11, p.muted));
        body = body.push(mono(duration_line, 11, p.muted));
        if let Some(err) = &status.error {
            body = body.push(note(format!("ERROR: {err}"), 11, p.danger));
        }
        if let Some(n) = &status.note {
            body = body.push(note(n.clone(), 11, p.disabled));
        }
        panel(p, "AUDIO", body.into())
    }
}

/// Custom borderless title bar (standalone): theme-colored, perfectly square,
/// with a drag region and modern minimize / maximize / close buttons.
#[cfg(feature = "standalone")]
pub fn title_bar(p: &Palette) -> Element<'static, Message> {
    use super::TitleBarAction;
    use nice_plug_iced::iced::widget::{container, mouse_area, row, text};
    use nice_plug_iced::iced::{Alignment, Border, Fill};
    let scale = p.scale;
    let text_color = color(p.text);
    let panel_color = color(p.panel);
    let border_color = color(p.border);
    let border_w = p.border_width;
    let h = (26.0 * scale).max(20.0);
    let glyph_size = (12.0 * scale).max(10.0);
    let label_size = (11.0 * scale).max(9.0);
    let pad = (8.0 * scale) as u16;
    let btn = move |glyph: &'static str, act: TitleBarAction| -> Element<'static, Message> {
        mouse_area(
            container(text(glyph).size(glyph_size).color(text_color))
                .width(h)
                .height(h)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::TitleBar(act))
        .into()
    };
    let drag = mouse_area(
        container(text("TIDE").size(label_size).color(text_color))
            .width(Fill)
            .height(h)
            .align_y(Alignment::Center)
            .padding([0u16, pad]),
    )
    .on_press(Message::TitleBar(TitleBarAction::Drag));
    let bar = row![
        drag,
        btn("\u{2014}", TitleBarAction::Minimize),
        btn("\u{25A1}", TitleBarAction::Maximize),
        btn("\u{2715}", TitleBarAction::Close),
    ]
    .height(h)
    .align_y(Alignment::Center);
    container(bar)
        .width(Fill)
        .height(h)
        .style(move |_| {
            container::Style::default().background(panel_color).border(Border {
                color: border_color,
                width: border_w,
                radius: 0.0.into(),
                ..Border::default()
            })
        })
        .into()
}

/// Thin edge / corner grips that initiate interactive window resizing.
#[cfg(feature = "standalone")]
pub fn resize_grips(p: &Palette) -> Element<'static, Message> {
    use super::TitleBarAction;
    use nice_plug_iced::iced::widget::{container, mouse_area, space::Space, stack};
    use nice_plug_iced::iced::{Alignment, Fill};
    let t = (4.0 * p.scale).max(3.0);
    let edge = |dir: u8, vertical: bool, start: bool| -> Element<'static, Message> {
        let grip = if vertical {
            mouse_area(Space::new().width(t).height(Fill))
                .on_press(Message::TitleBar(TitleBarAction::Resize(dir)))
        } else {
            mouse_area(Space::new().width(Fill).height(t))
                .on_press(Message::TitleBar(TitleBarAction::Resize(dir)))
        };
        let mut c = container(grip).width(Fill).height(Fill);
        if vertical {
            c = c.align_x(if start { Alignment::Start } else { Alignment::End });
        } else {
            c = c.align_y(if start { Alignment::Start } else { Alignment::End });
        }
        c.into()
    };
    let corner = container(
        mouse_area(Space::new().width(t * 3.0).height(t * 3.0))
            .on_press(Message::TitleBar(TitleBarAction::Resize(4))),
    )
    .width(Fill)
    .height(Fill)
    .align_x(Alignment::End)
    .align_y(Alignment::End);
    stack![
        edge(7, true, true),
        edge(3, true, false),
        edge(1, false, true),
        edge(5, false, false),
        corner,
    ]
    .into()
}
