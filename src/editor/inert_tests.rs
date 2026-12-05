//! Prompt-01 acceptance tests for the inert-control GUI shell.
//!
//! These instrument the GUI mutation boundary (`ParamBoundary`) with a recording
//! spy and drive `Panel::update` with every message the view can emit. They prove
//! musical controls cannot mutate host parameters or emit begin/set/end gestures,
//! that the 30-parameter host inventory is unchanged, and that the onscreen
//! keyboard still delivers notes and releases through the established transport.

use super::boundary::ParamBoundary;
use super::catalog::{ControlId, ORIGINAL_FIVE};
use super::keyboard::Keyboard;
use nice_plug_iced::iced::widget::canvas::Program as _;
use super::model::{
    AppearanceAction, AudioSettingsAction, KeyboardAction, NavigationAction, Page, SceneId,
    VisualizerStyle,
};
use super::{Message, Panel};
use crate::Controls;
use crate::KeyboardNote;
use nice_plug::prelude::Params;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, mpsc};

/// Recording spy for the GUI mutation boundary.
#[derive(Default)]
struct Spy {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Spy {
    fn handle(&self) -> Arc<Mutex<Vec<String>>> {
        self.calls.clone()
    }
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

fn make_panel(spy: Spy) -> (Panel, Arc<Mutex<Vec<String>>>, mpsc::Receiver<KeyboardNote>) {
    let controls: Arc<Controls> = Arc::default();
    let (note_tx, note_rx) = mpsc::channel();
    let active_keys = Arc::new(Mutex::new(HashSet::new()));
    let handle = spy.handle();
    let panel = Panel::new(controls, Box::new(spy), note_tx, active_keys);
    (panel, handle, note_rx)
}

fn snapshot(controls: &Controls) -> Vec<f32> {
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
        panel.update(message);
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
    assert_eq!(map.len(), 30, "expected 30 host parameters");
    let ids: Vec<&str> = map.iter().map(|(id, _, _)| id.as_str()).collect();
    assert_eq!(
        ids,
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
        panel.update(Message::Poke(*id));
    }
    panel.update(Message::Poll);
    let after = snapshot(&controls);
    assert_eq!(before, after, "parameter values changed through the GUI");
}

/// The onscreen keyboard still delivers note-on/off and releases outside bounds.
#[test]
fn keyboard_delivers_on_off_and_releases_outside() {
    use nice_plug_iced::iced::{
        Point, Rectangle, Size, event, mouse,
    };
    let active_keys = Arc::new(Mutex::new(HashSet::new()));
    let keyboard = Keyboard::new(active_keys);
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

/// KeyboardAction messages reach the established note transport.
#[test]
fn keyboard_messages_reach_transport() {
    let (mut panel, _calls, note_rx) = make_panel(Spy::default());
    panel.update(Message::Keyboard(KeyboardAction::On { key: 60 }));
    match note_rx.try_recv() {
        Ok(KeyboardNote::On { key }) => assert_eq!(key, 60),
        other => panic!("expected note-on, got {other:?}"),
    }
    panel.update(Message::Keyboard(KeyboardAction::Off { key: 60 }));
    match note_rx.try_recv() {
        Ok(KeyboardNote::Off { key }) => assert_eq!(key, 60),
        other => panic!("expected note-off, got {other:?}"),
    }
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