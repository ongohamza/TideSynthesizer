//! Prompt-01 acceptance tests for the inert-control GUI shell.
//!
//! These instrument the GUI mutation boundary (`ParamBoundary`) with a recording
//! spy and drive `Panel::update` with every message the view can emit. They prove
//! musical controls cannot mutate host parameters or emit begin/set/end gestures,
//! that the 30-parameter host inventory is unchanged, and that the onscreen
//! keyboard still delivers notes and releases through the established transport.

use super::boundary::ParamBoundary;
#[allow(unused_imports)]
use super::catalog::{ControlId, ORIGINAL_FIVE};
#[allow(unused_imports)]
use super::keyboard::Keyboard;
#[allow(unused_imports)]
use nice_plug_iced::iced::widget::canvas::Program as _;
#[allow(unused_imports)]
use super::model::{
    AppearanceAction, AudioSettingsAction, DialogOp, KeyboardAction, NavigationAction, Page,
    Quality, SceneId, ThemeIo, ThemeOrigin, VisualizerStyle,
};
#[allow(unused_imports)]
use super::{Message, Panel};
use super::visual::notes::NoteConsumer;
use crate::Controls;
use nice_plug::prelude::Params;
use std::sync::{Arc, Mutex};

/// Recording spy for the GUI mutation boundary.
#[derive(Default)]
#[allow(dead_code)]
struct Spy {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Spy {
    #[allow(dead_code)]
    fn handle(&self) -> Arc<Mutex<Vec<String>>> {
        self.calls.clone()
    }
    #[allow(dead_code)]
    fn len(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl ParamBoundary for Spy {
    fn begin(&self, id: &str) {
        self.calls.lock().unwrap().push(format!("begin:{id}"));
    }
    fn set_normalized(&self, id: &str, value: f32) {
        self.calls.lock().unwrap().push(format!("set:{id}:{value}"));
    }
    fn end(&self, id: &str) {
        self.calls.lock().unwrap().push(format!("end:{id}"));
    }
}

#[allow(dead_code)]
fn make_panel(spy: Spy) -> (Panel, Arc<Mutex<Vec<String>>>, NoteConsumer) {
    let controls: Arc<Controls> = Arc::default();
    let (note_producer, note_consumer, note_cancel) = super::visual::notes::new_lane();
    let note_producer = Arc::new(Mutex::new(note_producer));
    let active_keys = crate::engine::telemetry::Telemetry::new();
    let handle = spy.handle();
    let panel = Panel::new(controls, Box::new(spy), note_producer, note_cancel, active_keys);
    (panel, handle, note_consumer)
}

#[allow(dead_code)]
fn snapshot(controls: &Controls) -> Vec<f32> {
    #[allow(unused_imports)]
    use nice_plug::prelude::Param;
    controls
        .param_map()
        .iter()
        .map(|(_, ptr, _)| unsafe { ptr.modulated_normalized_value() })
        .collect()
}

/// Every message the view can emit must leave the mutation boundary untouched,
/// including pokes on the original five controls and every new placeholder.
#[test]
fn every_message_variant_leaves_boundary_untouched() {
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    let mut messages: Vec<Message> = vec![Message::Poll];
    for id in ControlId::ALL {
        messages.push(Message::Poke(*id));
    }
    for page in [
        Page::Play,
        Page::Synth,
        Page::Fx,
        Page::Mod,
        Page::Arp,
        Page::Settings,
    ] {
        messages.push(Message::Navigate(NavigationAction::Page(page)));
    }
    messages.push(Message::Navigate(NavigationAction::SettingsOpen));
    messages.push(Message::Navigate(NavigationAction::SettingsClose));
    for scene in SceneId::ALL {
        messages.push(Message::Appearance(AppearanceAction::Scene(scene)));
    }
    for style in VisualizerStyle::ALL {
        messages.push(Message::Appearance(AppearanceAction::VisualizerStyle(style)));
    }
    messages.push(Message::Appearance(AppearanceAction::ReducedMotion(true)));
    messages.push(Message::AudioSettings(AudioSettingsAction::Refresh));
    messages.push(Message::AudioSettings(AudioSettingsAction::Apply));
    messages.push(Message::AudioSettings(AudioSettingsAction::Revert));
    messages.push(Message::Keyboard(KeyboardAction::On { key: 60 }));
    messages.push(Message::Keyboard(KeyboardAction::Off { key: 60 }));
    for message in messages {
        let _ = panel.update(message);
    }
    assert_eq!(
        calls.lock().unwrap().len(),
        0,
        "GUI emitted parameter gestures: {:?}",
        calls.lock().unwrap()
    );
}

/// The 30 host parameters keep their exact IDs and order.
#[test]
fn host_param_inventory_is_thirty_in_order() {
    let controls = Controls::default();
    let map = controls.param_map();
    assert!(map.len() >= 30, "original 30 host parameters preserved");
    let ids: Vec<&str> = map.iter().map(|(id, _, _)| id.as_str()).collect();
    // New stable IDs (lfo_sync/lfo_div) append after the original 30 in order.
    assert!(ids.contains(&"lfo_sync") && ids.contains(&"lfo_div"));
    let orig: Vec<&str> = ids.iter().copied().filter(|i| !i.starts_with("macro_") && !i.starts_with("mod_") && !i.starts_with("arp_") && !matches!(*i, "a_bank" | "b_bank" | "filter_on" | "env_on" | "pitch_range" | "lfo_sync" | "lfo_div" | "chorus_on" | "chorus_rate" | "chorus_depth" | "chorus_mix" | "delay_on" | "delay_time" | "delay_feedback" | "delay_mix" | "reverb_on" | "reverb_size" | "reverb_damp" | "reverb_mix")).collect();
    assert_eq!(
        orig,
        vec![
            "shape",
            "attack",
            "release",
            "tone",
            "level",
            "env_decay",
            "env_sustain",
            "filter_mode",
            "filter_resonance",
            "filter_drive",
            "filter_mix",
            "lfo_on",
            "lfo_shape",
            "lfo_hz",
            "lfo_phase",
            "lfo_smooth",
            "a_on",
            "a_oct",
            "a_semi",
            "a_fine",
            "a_warp",
            "a_uni",
            "a_gain",
            "b_on",
            "b_oct",
            "b_semi",
            "b_fine",
            "b_warp",
            "b_uni",
            "b_gain",
        ]
    );
}

/// Driving the whole message surface changes no parameter value.
#[test]
fn params_unchanged_after_full_message_drive() {
    let controls: Arc<Controls> = Arc::default();
    let before = snapshot(&controls);
    let (mut panel, _calls, _rx) = make_panel(Spy::default());
    for id in ControlId::ALL {
        let _ = panel.update(Message::Poke(*id));
    }
    let _ = panel.update(Message::Poll);
    let after = snapshot(&controls);
    assert_eq!(before, after, "parameter values changed through the GUI");
}

/// The onscreen keyboard still delivers note-on/off and releases outside bounds.
#[test]
fn keyboard_delivers_on_off_and_releases_outside() {
    use nice_plug_iced::iced::{
        Point, Rectangle, Size, event, mouse,
    };
    let active_keys = crate::engine::telemetry::Telemetry::new();
    let keyboard = Keyboard::new(active_keys, &super::theme::Palette::midnight());
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(700.0, 100.0));
    let mut state = None;
    // Press on the white key for MIDI 60 (white index 7 spans x in [350, 400)).
    let press = event::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let cursor_in = mouse::Cursor::Available(Point::new(375.0, 50.0));
    let action = keyboard.update(&mut state, &press, bounds, cursor_in);
    let action = action.expect("press on a key must produce an action");
    let (message, _, _) = action.into_inner();
    assert!(
        matches!(message, Some(Message::Keyboard(KeyboardAction::On { key })) if key == 60),
        "press must publish note-on for key 60, got {message:?}"
    );
    // Release outside the keyboard bounds.
    let release = event::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let cursor_out = mouse::Cursor::Available(Point::new(-40.0, 400.0));
    let action = keyboard.update(&mut state, &release, bounds, cursor_out);
    let (message, _, _) = action.expect("release must produce an action").into_inner();
    assert!(
        matches!(message, Some(Message::Keyboard(KeyboardAction::Off { key })) if key == 60),
        "release outside bounds must publish note-off for key 60, got {message:?}"
    );
    assert_eq!(state, None, "release outside bounds must clear the held key");
}

/// KeyboardAction messages reach the bounded rtrb note lane.
#[test]
fn keyboard_messages_reach_transport() {
    let (mut panel, _calls, mut consumer) = make_panel(Spy::default());
    let _ = panel.update(Message::Keyboard(KeyboardAction::On { key: 60 }));
    let drained = consumer.drain();
    assert_eq!(drained.len(), 1, "expected one note-on");
    assert!(drained[0].on);
    assert_eq!(drained[0].key, 60);
    let _ = panel.update(Message::Keyboard(KeyboardAction::Off { key: 60 }));
    let drained = consumer.drain();
    assert_eq!(drained.len(), 1, "expected one note-off");
    assert!(!drained[0].on);
    assert_eq!(drained[0].key, 60);
}

/// Building the view renders the shell without touching parameters.
#[test]
fn view_builds_and_does_not_mutate_params() {
    let controls: Arc<Controls> = Arc::default();
    let before = snapshot(&controls);
    let (panel, _calls, _rx) = make_panel(Spy::default());
    let _element = panel.view();
    let after = snapshot(&controls);
    assert_eq!(before, after, "view() mutated parameters");
}

/// The catalog covers the original five plus new placeholders, all inert.
#[test]
fn catalog_covers_original_five_and_placeholders() {
    for id in ORIGINAL_FIVE {
        assert!(
            ControlId::ALL.contains(&id),
            "original five control {id:?} missing from catalog"
        );
        assert!(id.inert(), "original five control {id:?} must be inert");
    }
    for id in [
        ControlId::MasterLevel,
        ControlId::OscAOct,
        ControlId::FilterRes,
        ControlId::EnvDecay,
        ControlId::LfoRate,
        ControlId::ChorusRate,
        ControlId::MacroMotion,
        ControlId::ArpRate,
        ControlId::WheelPitch,
        ControlId::PresetPrev,
        ControlId::Favorite,
    ] {
        assert!(
            ControlId::ALL.contains(&id),
            "placeholder control {id:?} missing from catalog"
        );
        assert!(id.inert(), "placeholder {id:?} must be inert");
    }
}
// ------------------------------------------------------------------ prompt 02

use super::theme::compile::builtin_source;
#[allow(unused_imports)]
use nice_plug_iced::iced::widget::text_editor;

#[allow(dead_code)]
fn midnight() -> super::CompiledTheme {
    super::theme::compile(builtin_source(SceneId::MidnightMatrix)).unwrap()
}

/// Appearance and theme messages (including worker/dialog results) never touch
/// the mutation boundary or a host parameter.
#[test]
fn appearance_and_theme_messages_leave_boundary_untouched() {
    let controls: Arc<Controls> = Arc::default();
    let before = snapshot(&controls);
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    let mut messages: Vec<Message> = vec![];
    for quality in Quality::ALL {
        messages.push(Message::Appearance(AppearanceAction::Quality(quality)));
    }
    messages.push(Message::Appearance(AppearanceAction::AnimationPause(true)));
    messages.push(Message::Appearance(AppearanceAction::AnimationPause(false)));
    messages.push(Message::Appearance(AppearanceAction::ThemeEditor(
        text_editor::Action::Edit(text_editor::Edit::Insert('x')),
    )));
    messages.push(Message::Appearance(AppearanceAction::ThemePreviewNow));
    messages.push(Message::Appearance(AppearanceAction::ThemeApply));
    messages.push(Message::Appearance(AppearanceAction::ThemeRevert));
    messages.push(Message::Appearance(AppearanceAction::ThemeResetBuiltin));
    messages.push(Message::Appearance(AppearanceAction::ThemePickUser(
        "no-such-theme".to_string(),
    )));
    messages.push(Message::Appearance(AppearanceAction::ThemeImport));
    messages.push(Message::Appearance(AppearanceAction::ThemeSave));
    messages.push(Message::Appearance(AppearanceAction::ThemeSaveAs));
    messages.push(Message::Appearance(AppearanceAction::ThemeExport));
    let gen_tag = panel.ui.generation;
    let rev = panel.ui.draft.revision;
    messages.push(Message::ThemeIo(ThemeIo::Compiled {
        generation: gen_tag,
        revision: rev,
        source: builtin_source(SceneId::MidnightMatrix).to_string(),
        result: Ok(midnight()),
    }));
    messages.push(Message::ThemeIo(ThemeIo::Compiled {
        generation: gen_tag,
        revision: rev,
        source: builtin_source(SceneId::MidnightMatrix).to_string(),
        result: Err("broken".to_string()),
    }));
    messages.push(Message::ThemeIo(ThemeIo::Loaded {
        generation: gen_tag,
        revision: rev,
        source: builtin_source(SceneId::MidnightMatrix).to_string(),
        origin: ThemeOrigin::User(std::path::PathBuf::from("/tmp/tide-none.css")),
        result: Ok(midnight()),
    }));
    messages.push(Message::ThemeIo(ThemeIo::Dialog {
        generation: gen_tag,
        op: DialogOp::Import,
        path: None,
    }));
    messages.push(Message::ThemeIo(ThemeIo::Written {
        generation: gen_tag,
        op: DialogOp::Save,
        path: None,
        error: Some("disk full".to_string()),
    }));
    messages.push(Message::ThemeIo(ThemeIo::PrefsSaved {
        ok: false,
        message: "nope".to_string(),
    }));
    for message in messages {
        let _ = panel.update(message);
    }
    assert_eq!(
        calls.lock().unwrap().len(),
        0,
        "appearance ops emitted parameter gestures: {:?}",
        calls.lock().unwrap()
    );
    let after = snapshot(&controls);
    assert_eq!(before, after, "appearance ops changed parameters");
}

/// A late compile result cannot revert a newer draft or mutate a closed editor.
#[test]
fn stale_revision_and_generation_are_ignored() {
    let (mut panel, _calls, _rx) = make_panel(Spy::default());
    let gen_tag = panel.ui.generation;
    panel.ui.draft.revision = 7;
    // Stale revision: ignored.
    let _ = panel.update(Message::ThemeIo(ThemeIo::Compiled {
        generation: gen_tag,
        revision: 6,
        source: builtin_source(SceneId::MidnightMatrix).to_string(),
        result: Ok(midnight()),
    }));
    assert!(panel.ui.draft.preview.is_none());
    // Current revision: applied as live preview.
    let _ = panel.update(Message::ThemeIo(ThemeIo::Compiled {
        generation: gen_tag,
        revision: 7,
        source: builtin_source(SceneId::MidnightMatrix).to_string(),
        result: Ok(midnight()),
    }));
    assert!(panel.ui.draft.preview.is_some());
    // Editor closed (generation bumped): late result ignored.
    let _ = panel.update(Message::Navigate(NavigationAction::SettingsClose));
    let _ = panel.update(Message::ThemeIo(ThemeIo::Compiled {
        generation: gen_tag,
        revision: 7,
        source: builtin_source(SceneId::MidnightMatrix).to_string(),
        result: Err("late".to_string()),
    }));
    assert!(panel.ui.draft.diagnostics.is_empty());
    assert!(panel.ui.draft.preview.is_some());
}

/// A broken draft is rejected atomically: the last valid preview palette stays.
#[test]
fn broken_draft_keeps_last_valid_preview() {
    let (mut panel, _calls, _rx) = make_panel(Spy::default());
    let gen_tag = panel.ui.generation;
    let good = midnight();
    panel.ui.draft.revision = 1;
    let _ = panel.update(Message::ThemeIo(ThemeIo::Compiled {
        generation: gen_tag,
        revision: 1,
        source: builtin_source(SceneId::MidnightMatrix).to_string(),
        result: Ok(good.clone()),
    }));
    let palette_after_good = panel.ui.palette;
    assert_eq!(palette_after_good, super::theme::Palette::from_theme(&good));
    // Now a broken draft at the same revision.
    panel.ui.draft.revision = 2;
    let _ = panel.update(Message::ThemeIo(ThemeIo::Compiled {
        generation: gen_tag,
        revision: 2,
        source: builtin_source(SceneId::MidnightMatrix).to_string(),
        result: Err("syntax error".to_string()),
    }));
    assert_eq!(panel.ui.palette, palette_after_good, "broken theme half-applied");
    assert_eq!(panel.ui.draft.diagnostics, "syntax error");
    assert_eq!(panel.ui.committed, good, "committed theme changed");
}

/// Apply commits the preview; Revert restores the committed source and palette.
#[test]
fn apply_commits_and_revert_restores() {
    let (mut panel, _calls, _rx) = make_panel(Spy::default());
    let gen_tag = panel.ui.generation;
    let ivory = super::theme::compile(builtin_source(SceneId::IvoryConsole)).unwrap();
    let ivory_source = builtin_source(SceneId::IvoryConsole).to_string();
    panel.ui.draft.revision = 1;
    let _ = panel.update(Message::ThemeIo(ThemeIo::Compiled {
        generation: gen_tag,
        revision: 1,
        source: ivory_source.clone(),
        result: Ok(ivory.clone()),
    }));
    let _ = panel.update(Message::Appearance(AppearanceAction::ThemeApply));
    assert_eq!(panel.ui.committed, ivory);
    assert_eq!(panel.ui.committed_source, ivory_source);
    assert_eq!(panel.ui.palette, super::theme::Palette::from_theme(&ivory));
    // Revert goes back to the committed source and palette.
    let _ = panel.update(Message::Appearance(AppearanceAction::ThemeRevert));
    assert_eq!(panel.ui.draft.source(), ivory_source);
    assert_eq!(
        panel.ui.palette,
        super::theme::Palette::from_theme(&panel.ui.committed)
    );
}

/// A scene switch releases only a pointer-owned key, through the lane.
#[test]
fn scene_switch_releases_pointer_owned_key() {
    let (mut panel, _calls, mut consumer) = make_panel(Spy::default());
    let _ = panel.update(Message::Keyboard(KeyboardAction::On { key: 60 }));
    let drained = consumer.drain();
    assert_eq!(drained.len(), 1, "expected one note-on");
    assert!(drained[0].on);
    assert_eq!(drained[0].key, 60);
    assert_eq!(panel.ui.pointer_held_key, Some(60));
    let _ = panel.update(Message::Appearance(AppearanceAction::Scene(SceneId::IvoryConsole)));
    let drained = consumer.drain();
    assert_eq!(drained.len(), 1, "expected pointer-key release");
    assert!(!drained[0].on);
    assert_eq!(drained[0].key, 60);
    assert_eq!(panel.ui.pointer_held_key, None);
    assert_eq!(panel.ui.scene, SceneId::IvoryConsole);
}

/// A cancelled dialog (`None`) changes nothing at all.
#[test]
fn cancelled_dialog_changes_nothing() {
    let (mut panel, _calls, _rx) = make_panel(Spy::default());
    let before = panel.ui.draft.clone();
    let gen_tag = panel.ui.generation;
    let _ = panel.update(Message::ThemeIo(ThemeIo::Dialog {
        generation: gen_tag,
        op: DialogOp::SaveAs,
        path: None,
    }));
    assert_eq!(panel.ui.draft.source(), before.source());
    assert!(panel.ui.draft.diagnostics.is_empty());
    assert!(panel.ui.draft.preview.is_none());
}

/// Prompt 17: a live FX knob gesture drives the mutation boundary with a correct
/// begin/set/end automation gesture; double-click reset restores the default.
#[test]
fn param_gesture_drives_boundary_for_live_fx_knob() {
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    let id = ControlId::ChorusMix;
    let _ = panel.update(Message::ParamGesture(id, super::GestureAction::Begin));
    let _ = panel.update(Message::ParamGesture(id, super::GestureAction::Set(0.75)));
    let _ = panel.update(Message::ParamGesture(id, super::GestureAction::End));
    let c = calls.lock().unwrap();
    assert_eq!(c.len(), 3);
    assert_eq!(c[0], "begin:chorus_mix");
    assert!(c[1].starts_with("set:chorus_mix:0.75"));
    assert_eq!(c[2], "end:chorus_mix");
}

#[test]
fn param_gesture_reset_uses_default_and_clamps() {
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    let id = ControlId::ReverbSize;
    let _ = panel.update(Message::ParamGesture(id, super::GestureAction::Reset));
    let c = calls.lock().unwrap();
    assert_eq!(c.len(), 3); // begin/set/end
    assert_eq!(c[0], "begin:reverb_size");
    assert_eq!(c[2], "end:reverb_size");
    // out-of-range set is clamped to [0,1]
    drop(c);
    calls.lock().unwrap().clear();
    let _ = panel.update(Message::ParamGesture(id, super::GestureAction::Set(5.0)));
    let c = calls.lock().unwrap();
    assert!(c[0].starts_with("set:reverb_size:1"));
}

#[test]
fn discrete_control_gesture_is_noop_on_float_boundary() {
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    // OscABank is a UI-only visualization pref (no host param) -> no boundary call
    let _ = panel.update(Message::ParamGesture(ControlId::OscABank, super::GestureAction::Set(1.0)));
    assert_eq!(calls.lock().unwrap().len(), 0);
}

/// Prompt 17 sweep: generic gesture dispatch works for bool/enum/int params by ID.
#[test]
fn toggle_bool_param_by_id() {
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    // reverb_on default false (0) -> toggle to 1
    let _ = panel.update(Message::ParamGestureById("reverb_on".into(), super::GestureAction::Toggle));
    let c = calls.lock().unwrap();
    assert_eq!(c[0], "begin:reverb_on");
    assert!(c[1].starts_with("set:reverb_on:1"));
    assert_eq!(c[2], "end:reverb_on");
}

#[test]
fn step_enum_and_int_param_by_id() {
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    let _ = panel.update(Message::ParamGestureById("filter_mode".into(), super::GestureAction::Step(1)));
    let _ = panel.update(Message::ParamGestureById("a_uni".into(), super::GestureAction::Step(1)));
    let c = calls.lock().unwrap();
    assert!(c.iter().any(|x| x.starts_with("set:filter_mode:")));
    assert!(c.iter().any(|x| x.starts_with("set:a_uni:")));
}

#[test]
fn reset_indexed_mod_row_depth_by_id() {
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    let _ = panel.update(Message::ParamGestureById("mod_depth_3".into(), super::GestureAction::Reset));
    let c = calls.lock().unwrap();
    assert_eq!(c[0], "begin:mod_depth_3");
    assert!(c[1].starts_with("set:mod_depth_3:"));
    assert_eq!(c[2], "end:mod_depth_3");
}

#[test]
fn indexed_mod_row_enable_toggle() {
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    let _ = panel.update(Message::ParamGestureById("mod_en_5".into(), super::GestureAction::Toggle));
    let c = calls.lock().unwrap();
    assert!(c.iter().any(|x| x == "begin:mod_en_5"));
    assert!(c.iter().any(|x| x.starts_with("set:mod_en_5:1")));
}

/// Prompt 17 sweep: pitch wheel springs to center on release; mod wheel latches.
#[test]
fn pitch_wheel_springs_mod_latches() {
    let (mut panel, _calls, _rx) = make_panel(Spy::default());
    let _ = panel.update(Message::Wheel { kind: 0, value: 0.8, released: false });
    assert!((panel.perf.ui_bend() - 0.8).abs() < 1e-6);
    let _ = panel.update(Message::Wheel { kind: 0, value: 0.8, released: true });
    assert!(panel.perf.ui_bend().abs() < 1e-6, "pitch springs to center");
    let _ = panel.update(Message::Wheel { kind: 1, value: 0.6, released: true });
    assert!((panel.perf.mod_wheel() - 0.6).abs() < 1e-6, "mod latches");
}

/// Preset navigation wraps the filtered factory list and applies a patch through
/// the boundary; category/search change the filter without loading.
#[test]
fn preset_navigation_applies_and_filter_does_not_load() {
    let (mut panel, calls, _rx) = make_panel(Spy::default());
    assert_eq!(panel.browser.presets.len(), 13);
    let start = panel.browser.current_id.clone();
    let _ = panel.update(Message::Preset(super::PresetAction::Next));
    assert_ne!(panel.browser.current_id, start);
    assert!(calls.lock().unwrap().iter().any(|c| c.starts_with("set:tone:")), "loading a preset writes params");
    // category change alone does not navigate
    let cur = panel.browser.current_id.clone();
    calls.lock().unwrap().clear();
    let _ = panel.update(Message::Preset(super::PresetAction::Category(crate::patch::Category::Bass)));
    assert_eq!(panel.browser.current_id, cur);
    assert_eq!(panel.browser.filtered().len(), 3);
    assert!(calls.lock().unwrap().is_empty(), "category change must not load");
}

#[test]
fn preset_save_adds_unique_user_patch() {
    let (mut panel, _calls, _rx) = make_panel(Spy::default());
    let before = panel.browser.presets.len();
    let _ = panel.update(Message::Preset(super::PresetAction::Save));
    assert_eq!(panel.browser.presets.len(), before + 1);
}
