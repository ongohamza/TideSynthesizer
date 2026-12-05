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
    self, action, body, field, inactive_notice, knob_observed, meter_idle, mono, note, panel, pill,
    tab, toggle,
};
use super::Message;
use crate::Controls;
use nice_plug_iced::iced::{
    Element, Fill,
    widget::{button, column, container, row, scrollable, space::Space, text_editor},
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

pub fn header(p: &Palette, ui: &UiState, controls: &Controls) -> Element<'static, Message> {
    let logo = row![body("TIDE", 26, p.text), mono("WAVETABLE SYNTH", 11, p.muted)].spacing(10);
    let scene = mono(
        format!("{:02} / {}", scene_number(ui.scene), ui.scene.name().to_uppercase()),
        12,
        p.muted,
    );
    let preset = row![
        inert_button(p, ControlId::PresetPrev, "‹"),
        container(body(current_preset(), 15, p.text)).padding([4, 24]),
        inert_button(p, ControlId::Favorite, "☆"),
        inert_button(p, ControlId::PresetNext, "›"),
    ]
    .spacing(6);
    let master = knob_observed(
        p,
        ControlId::MasterLevel,
        observed_fmt(ControlId::MasterLevel, controls),
        34.0,
    );
    let meters = meter_idle(p);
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

/// Category pills for the preset browser (presentation-only).
fn browser_categories(p: &Palette, vertical: bool) -> Element<'static, Message> {
    let cats = [
        (ControlId::BrowserCatAll, "All Sounds"),
        (ControlId::BrowserCatPads, "Pads"),
        (ControlId::BrowserCatKeys, "Keys"),
        (ControlId::BrowserCatBass, "Bass"),
        (ControlId::BrowserCatLeads, "Leads"),
        (ControlId::BrowserCatTextures, "Textures"),
    ];
    let rows: Vec<Element<'static, Message>> = cats
        .iter()
        .enumerate()
        .map(|(i, (id, label))| {
            pill(p, label, i == 0, Message::Poke(*id))
        })
        .collect();
    if vertical {
        column(rows).spacing(4).into()
    } else {
        row(rows).spacing(4).into()
    }
}

fn browser_preset_list(p: &Palette, vertical: bool) -> Element<'static, Message> {
    let current = current_preset();
    let p = *p;
    let init = container(body("Init", 12, p.text))
        .padding([3, 10])
        .style(move |_| widgets::box_style(p.display, p.border, 4.0));
    let picked = container(body(current, 12, p.selection_text))
        .padding([3, 10])
        .style(move |_| widgets::box_style(p.selection, p.accent, 4.0));
    if vertical {
        column![init, picked].spacing(4).into()
    } else {
        row![init, picked].spacing(6).into()
    }
}

/// Horizontal browser strip under the navigation.
pub fn browser_top(p: &Palette) -> Element<'static, Message> {
    let p = *p;
    row![
        mono("PRESET BROWSER", 12, p.muted),
        Space::new().width(10),
        container(mono("Search sounds…", 12, p.disabled))
            .padding([4, 10])
            .style(move |_| widgets::box_style(p.display, p.border, 4.0)),
        Space::new().width(Fill),
        browser_categories(&p, false),
        Space::new().width(Fill),
        row![
            browser_preset_list(&p, false),
            mono(
                format!(
                    "{} PRESET{}",
                    super::preset_count(),
                    if super::preset_count() == 1 { "" } else { "S" }
                ),
                11,
                p.muted
            ),
            inert_button(&p, ControlId::BrowserInfo, "i"),
        ]
        .spacing(6),
    ]
    .align_y(nice_plug_iced::iced::Center)
    .padding([6, 12])
    .into()
}

/// Vertical browser sidebar (Graphite / Ivory / Amber / Polar / Copper /
/// Slate / Silver scenes).
pub fn browser_sidebar(p: &Palette) -> Element<'static, Message> {
    let p = *p;
    container(
        column![
            mono("BROWSER", 13, p.muted),
            container(mono("Search sounds…", 12, p.disabled))
                .width(Fill)
                .padding([4, 10])
                .style(move |_| widgets::box_style(p.display, p.border, 4.0)),
            container(scrollable(browser_categories(&p, true)).height(220))
                .width(Fill),
            container(scrollable(browser_preset_list(&p, true)).height(Fill))
                .width(Fill),
            row![
                mono(
                    format!(
                        "{} PRESET{}",
                        super::preset_count(),
                        if super::preset_count() == 1 { "" } else { "S" }
                    ),
                    11,
                    p.muted
                ),
                Space::new().width(Fill),
                inert_button(&p, ControlId::BrowserInfo, "i"),
            ]
            .align_y(nice_plug_iced::iced::Center),
        ]
        .spacing(8)
        .padding(p.panel_padding as u16)
        .width(220)
        .height(Fill),
    )
    .style(move |_| widgets::box_style(p.panel, p.border, p.panel_radius))
    .into()
}

#[allow(dead_code)]
pub fn browser(placement: BrowserPlacement, p: &Palette) -> Element<'static, Message> {
    match placement {
        BrowserPlacement::TopStrip => browser_top(p),
        BrowserPlacement::LeftSidebar | BrowserPlacement::RightSidebar => browser_sidebar(p),
    }
}

pub fn footer(p: &Palette, ui: &UiState) -> Element<'static, Message> {
    let gear = body("⚙", 15, if ui.settings_open { p.accent } else { p.muted });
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
        mono("VOICES 8", 11, p.muted),
        Space::new().width(14),
        mono("TEMPO —", 11, p.muted),
        Space::new().width(14),
        mono("CPU —", 11, p.muted),
        Space::new().width(Fill),
        inactive_notice(p),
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

pub fn settings<'a>(p: &Palette, ui: &'a UiState, _controls: &Controls) -> Element<'a, Message> {
    let appearance = theme_workspace(p, ui);
    let audio = panel(
        p,
        "AUDIO",
        column![
            note("Backend / device / rate / buffer are host-managed in CLAP and configurable in standalone from prompt 04.",
                11,
                p.muted
            ),
            row![
                toggle(p, ControlId::LfoOn, false),
                field(p, ControlId::LfoRate, "—"),
            ]
            .spacing(8),
            note("Apply / Revert arrive with the standalone device controller.", 11, p.disabled),
        ]
        .spacing(6)
        .into(),
    );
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
    scrollable(
        column![back, appearance, audio, engine]
            .spacing(p.panel_gap)
            .padding(p.panel_padding as u16),
    )
    .into()
}