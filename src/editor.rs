//! Tide editor: shell composition, message handling and the headless preview.
//!
//! The editor is presentation-only for musical controls (see `catalog` and
//! `boundary`); navigation, Settings, the theme workspace and the onscreen
//! keyboard are the working exceptions. Synthesis stays on the audio thread.
//!
//! Theme editing debounces drafts by 150 ms and tags every worker/dialog result
//! with the editor generation and draft revision, so a late result cannot
//! revert a newer draft or mutate a closed editor. Filesystem work and native
//! dialogs run off the update loop; the committed theme, the draft and the last
//! valid preview stay distinct.

mod bank_scope;
mod boundary;
mod catalog;
mod design;
mod inert_tests;
mod keyboard;
mod layout;
mod model;
mod pages;
mod param_key;
mod shell;
mod theme;
pub mod visual;
mod widgets;

pub use boundary::{HostBoundary, ParamBoundary};
pub use catalog::ControlId;
#[allow(unused_imports)]
#[allow(unused_imports)]
pub use model::{
    AppearanceAction, AudioSettingsAction, DialogOp, KeyboardAction, NavigationAction, Page,
    Quality, SceneId, ThemeIo, ThemeOrigin, UiState, VisualizerStyle,
};
pub use theme::{CompiledTheme, Palette};

use super::{Controls, presets::PRESETS};
use keyboard::Keyboard;
use visual::notes::{CancelState, NoteProducer};
#[allow(unused_imports)]
use nice_plug::prelude::*;
use nice_plug_iced::iced::{
    self, Element, Fill, Font, Subscription, Task, widget::space::Space,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::futures::{SinkExt as _, StreamExt as _};

thread_local! {
    static FRAME_PAL: std::cell::RefCell<Option<Box<Palette>>> = std::cell::RefCell::new(None);
}

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 800;
pub const BODY: Font = Font::with_name("Barlow");
pub const FONTS: [&[u8]; 3] = [
    include_bytes!("editor/fonts/Barlow-Regular.ttf"),
    include_bytes!("editor/fonts/Barlow-Bold.ttf"),
    include_bytes!("editor/fonts/IBMPlexMono-Regular.ttf"),
];

/// Debounce for CSS draft edits (prompt 02 requirement).
const DEBOUNCE: Duration = Duration::from_millis(150);

/// The editor message surface. Musical controls emit `Poke` (a no-op); nothing
/// here carries a parameter value or a numeric parameter index.
#[derive(Debug, Clone)]
pub enum Message {
    Navigate(NavigationAction),
    Appearance(AppearanceAction),
    ThemeIo(ThemeIo),
    #[allow(dead_code)]
    AudioSettings(AudioSettingsAction),
    Keyboard(KeyboardAction),
    #[allow(dead_code)]
    Poke(ControlId),
    /// A continuous control gesture (drag/wheel/double-click) on a live knob.
    ParamGesture(ControlId, GestureAction),
    /// A gesture on any host param by stable ID (covers indexed MOD rows, enums,
    /// ints, bools — every live control).
    ParamGestureById(String, GestureAction),
    /// Performance wheel: kind 0=pitch (spring center on release), 1=mod (latch).
    Wheel { kind: u8, value: f32, released: bool },
    /// Preset browser action.
    Preset(PresetAction),
    /// Result of the preset-folder browse dialog (None = cancelled).
    PresetFolderPicked(Option<std::path::PathBuf>),
    /// Select oscillator bank (0=seed, 1=tuned); shared by both oscs.
    SetBank(u32),
    /// Cycle a UI display pref: 0=wave A, 1=wave B, 2=env scale.
    CycleUiPref(u8),
    /// Toggle the Pigments-style preset dropdown overlay.
    TogglePresetMenu,
    /// Edit an ARP piano-roll cell (step, midi note, on).
    ArpPattern { step: usize, note: u8, on: bool },
    /// Joystick XY drag (normalized 0..1).
    JoyXY { x: f32, y: f32 },
    /// Set user UI zoom (0.5..2.0).
    SetZoom(f32),
    /// Custom borderless title-bar / edge-resize actions (standalone only).
    #[cfg(feature = "standalone")]
    TitleBar(TitleBarAction),
    Poll,
}

/// Window chrome actions for the custom borderless title bar.
#[cfg(feature = "standalone")]
#[derive(Debug, Clone, Copy)]
pub enum TitleBarAction {
    Drag,
    Minimize,
    Maximize,
    Close,
    /// Edge resize: EWMH/Win32 direction (0..7).
    Resize(u8),
}

/// Continuous-control gesture phase. Set carries a normalized [0,1] target.
#[derive(Debug, Clone, Copy)]
pub enum GestureAction {
    Begin,
    Set(f32),
    End,
    Reset,
    /// Bool toggle: flip 0<->1.
    Toggle,
    /// Discrete step (enum/int): +1 / -1 via the param's normalized step API.
    Step(i32),
}

/// Preset browser/header actions.
#[derive(Debug, Clone)]
pub enum PresetAction {
    Prev,
    Next,
    Favorite,
    Select(String),
    Category(String),
    Search(String),
    Save,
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
    /// Bounded keyboard lane producer (GUI side). The editor is the only
    /// producer; serialized GUI updates make the mutex uncontended in practice.
    note_producer: Arc<Mutex<NoteProducer>>,
    /// Shared UI-origin cancellation state (generation + acknowledgement).
    note_cancel: Arc<CancelState>,
    telemetry: Arc<crate::engine::telemetry::Telemetry>,
    /// Snapshot queue fed by the analysis worker (UI consumes, never waits).
    pub snapshots: Arc<visual::analysis::SnapshotQueue>,
    /// True when the renderer exposes the wgpu shader path; false => Canvas
    /// fallback (reported, never silently pretends the GPU ran).
    pub shader_ok: bool,
    /// Deterministic development fixture: when set, the fixture snapshot is
    /// republished on each poll so the Play visualizer keeps a stable source
    /// for captures/assertions without a live host. Never a live fallback.
    #[cfg(feature = "standalone")]
    fixture: Option<visual::analysis::VisualSnapshot>,
    /// Standalone audio settings UI state (vendor controller seam). None in
    /// CLAP builds, where audio is host-managed.
    #[cfg(feature = "standalone")]
    pub audio: Option<crate::audio_settings::AudioSettingsUi>,
    /// Observed engine sample rate (shared with the plugin's activate hook) so
    /// the CLAP path can show safely observed values without enumerating
    /// devices.
    pub clock: Arc<crate::engine::telemetry::Clock>,
    pub ui: UiState,
    /// GUI -> engine transient wheel input (shared with the plugin adapter).
    pub perf: Arc<crate::engine::telemetry::PerfInput>,
    /// Real preset browser state (factory list, filter, favorites, dirty).
    pub browser: crate::patch::Browser,
}

impl Drop for Panel {
    /// Editor close: best-effort release of any pointer-owned UI note so a
    /// held key cannot stay stuck across a close/reopen. The producer slot and
    /// cancel state are shared with the plugin (non-audio owner), so the lane
    /// itself survives; host MIDI notes are never touched here.
    fn drop(&mut self) {
        self.release_pointer_key();
    }
}

impl Panel {
    pub fn new(
        controls: Arc<Controls>,
        boundary: Box<dyn ParamBoundary>,
        note_producer: Arc<Mutex<NoteProducer>>,
        note_cancel: Arc<CancelState>,
        telemetry: Arc<crate::engine::telemetry::Telemetry>,
    ) -> Self {
        Self {
            controls,
            boundary,
            note_producer,
            note_cancel,
            telemetry,
            snapshots: visual::analysis::SnapshotQueue::new(),
            shader_ok: true,
            #[cfg(feature = "standalone")]
            fixture: None,
            #[cfg(feature = "standalone")]
            audio: None,
            clock: crate::engine::telemetry::Clock::new(48000),
            ui: UiState::default(),
            perf: crate::engine::telemetry::PerfInput::new(),
            browser: crate::patch::Browser::new(),
        }
    }

    /// Active preset folder (preference or default).
    fn preset_dir(&self) -> std::path::PathBuf {
        crate::preset_store::resolve_preset_dir(&self.ui.preset_folder)
    }

    /// Rescan the active preset folder into the browser (keeps current selection).
    fn rescan_presets(&mut self) {
        let dir = self.preset_dir();
        let _ = crate::preset_store::seed_factory_presets(&dir);
        let current = self.browser.current_id.clone();
        let favorites = self.browser.favorites.clone();
        self.browser = crate::patch::Browser::with_presets(crate::preset_store::scan_presets(&dir));
        self.browser.favorites = favorites;
        if let Some(id) = current {
            self.browser.select(&id);
        }
    }

    /// Push a UI-origin note through the bounded lane. Returns false when the
    /// lane is full or the UI origin is suspended (a lost release); the caller
    /// keeps the pointer-owned key tracked so a later scene switch can release
    /// it. Host MIDI never flows through this path.
    fn push_note(&self, on: bool, key: u8, token: u64) -> bool {
        self.note_producer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(on, key, token)
    }

    /// Allocate the next UI note token (unique per press/glissando/release).
    fn next_note_token(&self) -> u64 {
        self.note_producer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .next_token()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        iced::poll_events().map(|_| Message::Poll)
    }

    // ---------------------------------------------------------------- appearance

    /// Commit a scene's built-in theme as the committed theme and draft source.
    fn commit_builtin(&mut self, scene: SceneId) {
        let committed = theme::builtin(scene);
        self.ui.committed_source = theme::compile::builtin_source(scene).to_string();
        self.ui.committed_origin = ThemeOrigin::Builtin(scene);
        self.ui.committed = committed.clone();
        self.ui.palette = Palette::from_theme(&committed);
        self.ui.draft.set_source(
            &self.ui.committed_source,
            ThemeOrigin::Builtin(scene),
        );
    }

    /// Release a pointer-owned key when its interaction is canceled (scene
    /// switch, editor close). Externally held MIDI notes are untouched. The
    /// release carries the press's UI token so a stale off cannot release a
    /// newer note. If the release cannot be enqueued (lane full or a lost
    /// release already suspended the origin), invalidate the UI generation so
    /// the stale queued note is discarded and the origin resets.
    fn release_pointer_key(&mut self) {
        if let Some(key) = self.ui.pointer_held_key.take() {
            let token = self.ui.pointer_held_token.take().unwrap_or(0);
            if !self.push_note(false, key, token) {
                self.note_cancel.invalidate();
            }
        }
    }

    fn persist_prefs(&self) -> Task<Message> {
        let prefs = theme::store::AppearancePrefs {
            scene: self.ui.scene.id().to_string(),
            visualizer: self.ui.visualizer.id().to_string(),
            quality: self.ui.quality.id().to_string(),
            reduced_motion: self.ui.reduced_motion,
            animation_pause: self.ui.animation_pause,
            committed_source: self.ui.committed_source.clone(),
            committed_id: self.ui.committed.id.clone(),
            preset_folder: self.ui.preset_folder.clone(),
        };
        let path = theme::store::prefs_path();
        let (mut tx, mut rx) = iced::futures::channel::mpsc::channel(1);
        std::thread::spawn(move || {
            let result = theme::store::save_prefs_atomic(&path, &prefs);
            let message = Message::ThemeIo(ThemeIo::PrefsSaved {
                ok: result.is_ok(),
                message: match result {
                    Ok(()) => String::new(),
                    Err(e) => format!("preferences not persisted: {e}"),
                },
            });
            let _ = tx.send(message);
        });
        Task::perform(async move { rx.next().await.unwrap_or(Message::Poll) }, |m| m)
    }

    /// Load the draft source and compile it now (no debounce): used for picks,
    /// resets and loads where the user expects an immediate result.
    fn compile_draft_now(&mut self) {
        let source = self.ui.draft.source();
        match theme::compile(&source) {
            Ok(t) => {
                self.ui.draft.preview = Some(t.clone());
                self.ui.draft.preview_source = source;
                self.ui.draft.diagnostics.clear();
                self.ui.palette = Palette::from_theme(&t);
            }
            Err(e) => {
                self.ui.draft.preview = None;
                self.ui.draft.diagnostics = e.message;
            }
        }
    }

    /// Debounced compile: a worker thread sleeps `DEBOUNCE` then compiles; the
    /// result carries the generation/revision it was requested for.
    fn schedule_draft_compile(&mut self) -> Task<Message> {
        let source = self.ui.draft.source();
        let (gen_tag, rev) = (self.ui.generation, self.ui.draft.revision);
        let (mut tx, mut rx) = iced::futures::channel::mpsc::channel(1);
        std::thread::spawn(move || {
            std::thread::sleep(DEBOUNCE);
            let result = theme::compile(&source).map_err(|e| e.message);
            let _ = tx.send(Message::ThemeIo(ThemeIo::Compiled {
                generation: gen_tag,
                revision: rev,
                source: source.clone(),
                result,
            }));
        });
        Task::perform(async move { rx.next().await.unwrap_or(Message::Poll) }, |m| m)
    }

    fn appearance(&mut self, action: AppearanceAction) -> Task<Message> {
        match action {
            AppearanceAction::Scene(scene) => {
                self.release_pointer_key();
                self.ui.scene = scene;
                self.commit_builtin(scene);
                self.persist_prefs()
            }
            AppearanceAction::VisualizerStyle(style) => {
                self.ui.visualizer = style;
                self.persist_prefs()
            }
            AppearanceAction::Quality(quality) => {
                self.ui.quality = quality;
                self.persist_prefs()
            }
            AppearanceAction::ReducedMotion(on) => {
                self.ui.reduced_motion = on;
                self.persist_prefs()
            }
            AppearanceAction::AnimationPause(on) => {
                self.ui.animation_pause = on;
                self.persist_prefs()
            }
            AppearanceAction::ThemeEditor(edit) => {
                self.ui.draft.content.perform(edit);
                self.ui.draft.revision += 1;
                self.schedule_draft_compile()
            }
            AppearanceAction::ThemePreviewNow => {
                self.compile_draft_now();
                Task::none()
            }
            AppearanceAction::ThemeApply => {
                match self.ui.draft.preview.clone() {
                    Some(preview) => {
                        self.ui.committed = preview.clone();
                        self.ui.committed_source = self.ui.draft.preview_source.clone();
                        self.ui.committed_origin = self.ui.draft.origin.clone();
                        self.ui.palette = Palette::from_theme(&preview);
                        self.ui.draft.diagnostics.clear();
                        self.persist_prefs()
                    }
                    None => {
                        self.ui.draft.diagnostics =
                            "nothing valid to apply: the draft has no successful compile"
                                .to_string();
                        Task::none()
                    }
                }
            }
            AppearanceAction::ThemeRevert => {
                self.ui.draft.set_source(
                    &self.ui.committed_source,
                    self.ui.committed_origin.clone(),
                );
                self.ui.palette = Palette::from_theme(&self.ui.committed);
                self.compile_draft_now();
                Task::none()
            }
            AppearanceAction::ThemeResetBuiltin => {
                self.ui.draft.set_source(
                    theme::compile::builtin_source(self.ui.scene),
                    ThemeOrigin::Builtin(self.ui.scene),
                );
                self.compile_draft_now();
                Task::none()
            }
            AppearanceAction::ThemePickUser(id) => {
                let found = theme::store::list_user_themes()
                    .into_iter()
                    .find(|u| u.id == id);
                match found {
                    Some(user) => match theme::store::read_theme_source_bounded(&user.path) {
                        Ok(source) => {
                            self.ui.draft.set_source(&source, ThemeOrigin::User(user.path));
                            self.compile_draft_now();
                        }
                        Err(e) => {
                            self.ui.draft.diagnostics = format!("read failed: {e}");
                        }
                    },
                    None => {
                        self.ui.draft.diagnostics = format!("no user theme with id `{id}`");
                    }
                }
                Task::none()
            }
            AppearanceAction::ThemeImport => self.open_dialog(DialogOp::Import, false),
            AppearanceAction::ThemeSave => match self.ui.draft.origin.clone() {
                ThemeOrigin::User(path) => self.write_draft_to(path),
                // Bundled themes are protected: Save falls through to Save As.
                ThemeOrigin::Builtin(_) | ThemeOrigin::Unsaved => {
                    self.open_dialog(DialogOp::SaveAs, true)
                }
            },
            AppearanceAction::ThemeSaveAs => self.open_dialog(DialogOp::SaveAs, true),
            AppearanceAction::ThemeExport => self.open_dialog(DialogOp::Export, false),
            AppearanceAction::PresetFolder(path) => {
                self.ui.preset_folder = path;
                Task::none()
            }
            AppearanceAction::PresetFolderBrowse => self.open_folder_dialog(),
            AppearanceAction::PresetFolderApply => {
                self.rescan_presets();
                self.persist_prefs()
            }
        }
    }

    /// Browse for a preset folder (rfd pick_folder, off-RT async).
    fn open_folder_dialog(&mut self) -> Task<Message> {
        let start = self.preset_dir();
        Task::perform(
            async move {
                rfd::AsyncFileDialog::new()
                    .set_title("Choose preset folder")
                    .set_directory(start)
                    .pick_folder()
                    .await
            },
            |handle| Message::PresetFolderPicked(handle.map(|h| h.path().to_path_buf())),
        )
    }

    fn open_dialog(&mut self, op: DialogOp, suggest: bool) -> Task<Message> {
        let gen_tag = self.ui.generation;
        let suggested = format!("{}.css", self.draft_id_for_dialog());
        Task::perform(
            async move {
                let mut dialog = rfd::AsyncFileDialog::new()
                    .add_filter("Tide theme", &["css"])
                    .set_title(match op {
                        DialogOp::Import => "Import theme",
                        DialogOp::Save | DialogOp::SaveAs => "Save theme",
                        DialogOp::Export => "Export theme",
                    });
                if suggest {
                    dialog = dialog.set_file_name(suggested);
                }
                match op {
                    DialogOp::Import => dialog.pick_file().await,
                    _ => dialog.save_file().await,
                }
            },
            move |handle| {
                Message::ThemeIo(ThemeIo::Dialog {
                    generation: gen_tag,
                    op,
                    path: handle.map(|h| h.path().to_path_buf()),
                })
            },
        )
    }

    fn draft_id_for_dialog(&self) -> String {
        self.ui
            .draft
            .preview
            .as_ref()
            .map(|t| t.id.clone())
            .unwrap_or_else(|| self.ui.committed.id.clone())
    }

    fn write_draft_to(&mut self, path: PathBuf) -> Task<Message> {
        self.spawn_write(DialogOp::Save, path, self.ui.draft.source())
    }

    fn refresh_user_themes(&mut self) {
        self.ui.user_themes = theme::store::list_user_themes();
    }

    // ------------------------------------------------------------------- update

    #[cfg(feature = "standalone")]
    fn title_bar_action(&mut self, action: TitleBarAction) -> Task<Message> {
        use iced::window::{self, Direction, Id};
        let id = Id::unique();
        match action {
            TitleBarAction::Drag => window::drag(id),
            TitleBarAction::Minimize => window::minimize(id, true),
            TitleBarAction::Maximize => window::toggle_maximize(id),
            TitleBarAction::Close => window::close(id),
            TitleBarAction::Resize(dir) => {
                let direction = match dir {
                    0 => Direction::NorthWest,
                    1 => Direction::North,
                    2 => Direction::NorthEast,
                    3 => Direction::East,
                    4 => Direction::SouthEast,
                    5 => Direction::South,
                    6 => Direction::SouthWest,
                    _ => Direction::West,
                };
                window::drag_resize(id, direction)
            }
        }
    }

    pub fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            #[cfg(feature = "standalone")]
            Message::TitleBar(action) => return self.title_bar_action(action),
            Message::Navigate(NavigationAction::Page(page)) => {
                self.ui.page = page;
                self.ui.settings_open = false;
            }
            Message::Navigate(NavigationAction::SettingsOpen) => {
                self.ui.settings_open = true;
                self.ui.generation += 1;
                self.refresh_user_themes();
            }
            Message::Navigate(NavigationAction::SettingsClose) => {
                self.ui.settings_open = false;
                self.ui.generation += 1;
            }
            Message::Appearance(action) => return self.appearance(action),
            Message::ThemeIo(io) => return self.theme_io(io),
            // Standalone audio settings: draft lives in the UI; the manager
            // thread owns enumeration/Apply. On Apply, cancel UI-owned audition
            // notes through the bounded generation path and stop accepting new
            // ones while Applying.
            Message::AudioSettings(action) => {
                #[cfg(feature = "standalone")]
                {
                    // Cancel UI-owned audition notes through the bounded
                    // generation path before the manager starts Applying.
                    if matches!(action, AudioSettingsAction::Apply) {
                        self.release_pointer_key();
                        self.note_cancel.invalidate();
                        // The apply may stop the stream (no callback will drain
                        // the release); clear observed held state off-audio so
                        // the keyboard cannot freeze lit.
                        self.telemetry.clear_held();
                    }
                    if let Some(audio) = self.audio.as_mut() {
                        match action {
                            AudioSettingsAction::Refresh => audio.refresh(),
                            AudioSettingsAction::Apply => audio.apply(),
                            AudioSettingsAction::Revert => audio.revert(),
                            AudioSettingsAction::Backend(id) => {
                                audio.set_backend(
                                    nice_plug::wrapper::standalone::controller::BackendId::from_id(
                                        &id,
                                    ),
                                );
                            }
                            AudioSettingsAction::Device(name) => {
                                audio.set_device(if name.is_empty() {
                                    None
                                } else {
                                    Some(name)
                                });
                            }
                            AudioSettingsAction::Channels(ch) => audio.set_channels(ch),
                            AudioSettingsAction::Rate(rate) => audio.set_rate(rate),
                            AudioSettingsAction::Buffer(frames) => {
                                audio.set_buffer(if frames == 0 {
                                    nice_plug::wrapper::standalone::controller::BufferRequest::Automatic
                                } else {
                                    nice_plug::wrapper::standalone::controller::BufferRequest::Fixed(
                                        frames,
                                    )
                                });
                            }
                        }
                    }
                }
                #[cfg(not(feature = "standalone"))]
                let _ = action;
            }
            // Onscreen keyboard: forward through the bounded rtrb lane. Each
            // press binds a UI-owned token; a release only cancels that token.
            Message::Keyboard(KeyboardAction::On { key }) => {
                // While an Apply is in flight the UI stops accepting audition
                // notes (the manager cancels UI-owned notes via the generation).
                #[cfg(feature = "standalone")]
                if self
                    .audio
                    .as_ref()
                    .is_some_and(|a| a.applying())
                {
                    return Task::none();
                }
                let token = self.next_note_token();
                self.ui.pointer_held_key = Some(key);
                self.ui.pointer_held_token = Some(token);
                self.push_note(true, key, token);
            }
            Message::Keyboard(KeyboardAction::Off { key }) => {
                // Read the bound token BEFORE clearing it, so the release cancels
                // exactly the pressed UI note (token 0 would match nothing).
                let token = self.ui.pointer_held_token.unwrap_or(0);
                if self.ui.pointer_held_key == Some(key) {
                    self.ui.pointer_held_key = None;
                    self.ui.pointer_held_token = None;
                }
                self.push_note(false, key, token);
            }
            Message::Keyboard(KeyboardAction::Glide { from, to }) => {
                let from_token = self.ui.pointer_held_token.unwrap_or(0);
                if self.ui.pointer_held_key == Some(from) {
                    self.ui.pointer_held_key = Some(to);
                }
                let to_token = self.next_note_token();
                self.ui.pointer_held_token = Some(to_token);
                self.push_note(false, from, from_token);
                self.push_note(true, to, to_token);
            }
            // Musical controls are inert: a poke changes nothing.
            Message::ParamGesture(id, action) => {
                if let Some(pid) = id.param_id() {
                    self.apply_gesture(pid, action);
                }
            }
            Message::ParamGestureById(id, action) => {
                self.apply_gesture(&id, action);
            }
            Message::Wheel { kind, value, released } => {
                if kind == 0 {
                    // pitch wheel springs to center on release/cancel
                    self.perf.set_ui_bend(if released { 0.0 } else { value });
                } else {
                    // mod wheel latches (no spring)
                    self.perf.set_mod_wheel(value);
                }
            }
            Message::Preset(action) => {
                self.handle_preset(action);
            }
            Message::PresetFolderPicked(path) => {
                if let Some(p) = path {
                    self.ui.preset_folder = p.to_string_lossy().to_string();
                    self.rescan_presets();
                    return self.persist_prefs();
                }
            }
            Message::SetBank(b) => {
                self.perf.set_bank(b);
            }
            Message::TogglePresetMenu => {
                self.ui.preset_open = !self.ui.preset_open;
            }
            Message::SetZoom(z) => {
                self.ui.zoom = z.clamp(0.5, 2.0);
            }
            Message::JoyXY { x, y } => {
                for (id, v) in [("joy_x", x), ("joy_y", y)] {
                    self.boundary.begin(id);
                    self.boundary.set_normalized(id, v.clamp(0.0, 1.0));
                    self.boundary.end(id);
                }
            }
            Message::ArpPattern { step, note, on } => {
                if step < 16 {
                    let vel = 200u32;
                    let packed = (on as u32) | ((note as u32 & 0x7f) << 1) | (vel << 8);
                    self.perf.set_arp_step(step, packed);
                }
            }
            Message::CycleUiPref(which) => {
                match which {
                    0 => self.ui.wave_a_mode = (self.ui.wave_a_mode + 1) % 2,
                    1 => self.ui.wave_b_mode = (self.ui.wave_b_mode + 1) % 2,
                    2 => self.ui.wave_c_mode = (self.ui.wave_c_mode + 1) % 2,
                    3 => self.ui.wave_d_mode = (self.ui.wave_d_mode + 1) % 2,
                    _ => self.ui.env_scale = (self.ui.env_scale + 1) % 3,
                }
            }
            Message::Poke(_) => {}
            Message::Poll => {
                #[cfg(feature = "standalone")]
                if let Some(audio) = self.audio.as_mut() {
                    audio.poll();
                }
                // Deterministic development fixture: republish the stored
                // fixture snapshot so the Play visualizer keeps a stable source
                // across poll-driven redraws (the UI consumes-and-drops). Never
                // a live fallback; only active when TIDE_CAPTURE_FIXTURE is set.
                #[cfg(feature = "standalone")]
                if let Some(fx) = self.fixture.clone() {
                    let _ = self.snapshots.publish(fx);
                }
            }
        }
        // The boundary is intentionally never driven by the view in prompt 02.
        let _ = &self.boundary;
        Task::none()
    }

    fn theme_io(&mut self, io: ThemeIo) -> Task<Message> {
        match io {
            ThemeIo::Compiled {
                generation,
                revision,
                source,
                result,
            } => {
                // A late result cannot revert a newer draft or mutate a closed
                // editor.
                if generation != self.ui.generation || revision != self.ui.draft.revision {
                    return Task::none();
                }
                match result {
                    Ok(theme) => {
                        self.ui.draft.preview = Some(theme.clone());
                        self.ui.draft.preview_source = source;
                        self.ui.draft.diagnostics.clear();
                        // Live preview: the shell paints with the preview palette.
                        self.ui.palette = Palette::from_theme(&theme);
                    }
                    Err(message) => {
                        // Atomic rejection: keep the last valid preview palette.
                        self.ui.draft.preview = None;
                        self.ui.draft.diagnostics = message;
                    }
                }
                Task::none()
            }
            ThemeIo::Loaded {
                generation,
                revision,
                source,
                origin,
                result,
            } => {
                if generation != self.ui.generation || revision != self.ui.draft.revision {
                    return Task::none();
                }
                match result {
                    Ok(theme) => {
                        self.ui.draft.set_source(&source, origin);
                        self.ui.draft.revision = revision;
                        self.ui.draft.preview = Some(theme.clone());
                        self.ui.draft.preview_source = source.clone();
                        self.ui.draft.diagnostics.clear();
                        self.ui.palette = Palette::from_theme(&theme);
                        self.refresh_user_themes();
                    }
                    Err(message) => {
                        // Atomic rejection: the previous draft stays untouched.
                        self.ui.draft.preview = None;
                        self.ui.draft.diagnostics = message;
                    }
                }
                Task::none()
            }
            ThemeIo::Dialog { generation, op, path } => {
                if generation != self.ui.generation {
                    return Task::none();
                }
                // `None` is no selection: changes nothing.
                let Some(path) = path else { return Task::none() };
                match op {
                    DialogOp::Import => {
                        let gen_tag = self.ui.generation;
                        let rev = self.ui.draft.revision + 1;
                        let (mut tx, mut rx) = iced::futures::channel::mpsc::channel(1);
                        std::thread::spawn(move || {
                            let loaded = theme::store::read_theme_source_bounded(&path)
                                .map_err(|e| e.to_string())
                                .and_then(|source| {
                                    theme::compile(&source)
                                        .map(|theme| (source, theme))
                                        .map_err(|e| e.message)
                                });
                            let (source, result) = match loaded {
                                Ok((source, theme)) => (source, Ok(theme)),
                                Err(e) => (String::new(), Err(e)),
                            };
                            let _ = tx.send(Message::ThemeIo(ThemeIo::Loaded {
                                generation: gen_tag,
                                revision: rev,
                                source,
                                origin: ThemeOrigin::User(path),
                                result,
                            }));
                        });
                        Task::perform(
                            async move { rx.next().await.unwrap_or(Message::Poll) },
                            |m| m,
                        )
                    }
                    DialogOp::Save | DialogOp::SaveAs | DialogOp::Export => {
                        self.spawn_write(op, path, self.ui.draft.source())
                    }
                }
            }
            ThemeIo::Written {
                generation,
                op,
                path,
                error,
            } => {
                if generation != self.ui.generation {
                    return Task::none();
                }
                match (path, error) {
                    (Some(path), None) => {
                        match op {
                            DialogOp::Save | DialogOp::SaveAs => {
                                self.ui.draft.origin = ThemeOrigin::User(path.clone());
                                self.refresh_user_themes();
                            }
                            DialogOp::Export => {}
                            DialogOp::Import => {}
                        }
                        self.ui.draft.diagnostics = match op {
                            DialogOp::Export => {
                                format!("exported to {}", path.display())
                            }
                            _ => format!("saved to {}", path.display()),
                        };
                    }
                    (None, Some(error)) => {
                        // Failed write: previous file and UI state retained.
                        self.ui.draft.diagnostics = format!("write failed: {error}");
                    }
                    _ => {}
                }
                Task::none()
            }
            ThemeIo::PrefsSaved { ok, message } => {
                if !ok {
                    self.ui.draft.diagnostics = message;
                }
                Task::none()
            }
        }
    }

    /// Worker-side theme file write. `SaveAs` recompiles with a fresh unique id
    /// so bundled themes are protected; `Export` writes the canonical form.
    fn spawn_write(&mut self, op: DialogOp, path: PathBuf, source: String) -> Task<Message> {
        let gen_tag = self.ui.generation;
        let base_id = self.draft_id_for_dialog();
        let (mut tx, mut rx) = iced::futures::channel::mpsc::channel(1);
        std::thread::spawn(move || {
            let payload = match op {
                DialogOp::SaveAs => theme::compile(&source).map(|mut compiled| {
                    compiled.id = unique_theme_id(&base_id);
                    theme::export::to_css(&compiled)
                }),
                DialogOp::Export => {
                    theme::compile(&source).map(|compiled| theme::export::to_css(&compiled))
                }
                _ => Ok(source),
            };
            let result = match payload {
                Ok(css) => theme::store::write_theme_atomic(&path, &css)
                    .map(|()| path.clone())
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let (written_path, error) = match result {
                Ok(path) => (Some(path), None),
                Err(e) => (None, Some(e)),
            };
            let _ = tx.send(Message::ThemeIo(ThemeIo::Written {
                generation: gen_tag,
                op,
                path: written_path,
                error,
            }));
        });
        Task::perform(async move { rx.next().await.unwrap_or(Message::Poll) }, |m| m)
    }

    // --------------------------------------------------------------------- view

    /// Resolve any host param by stable ID to its ParamPtr (covers all 86 params).
    fn resolve_ptr(&self, id: &str) -> Option<nice_plug::params::internals::ParamPtr> {
        self.controls.param_map().into_iter().find(|(pid, _, _)| pid == id).map(|(_, ptr, _)| ptr)
    }

    /// Preset browser/header actions. Navigation wraps the filtered list; loading
    /// a patch applies its scalar base values through the host boundary (coherent
    /// commit). Category/search change the filter only (never load).
    fn handle_preset(&mut self, action: PresetAction) {
        match action {
            PresetAction::Prev => {
                if let Some(id) = self.browser.navigate(false) { self.load_preset_by_id(&id); }
            }
            PresetAction::Next => {
                if let Some(id) = self.browser.navigate(true) { self.load_preset_by_id(&id); }
            }
            PresetAction::Favorite => {
                if let Some(id) = self.browser.current_id.clone() { self.browser.toggle_favorite(&id); }
            }
            PresetAction::Select(id) => {
                if self.browser.select(&id) { self.load_preset_by_id(&id); }
                self.ui.preset_open = false;
            }
            PresetAction::Category(c) => { self.browser.category = c; }
            PresetAction::Search(q) => { self.browser.query = q; }
            PresetAction::Save => {
                let patch = self.capture_current_patch();
                let name = self.browser.current().map(|p| p.name.clone()).unwrap_or_else(|| "User".into());
                if let Ok(id) = self.browser.save_as(patch, &name) {
                    // Persist the saved preset to the user folder (off-RT).
                    if let Some(p) = self.browser.presets.iter().find(|p| p.id == id).cloned() {
                        let _ = crate::preset_store::save_preset_v2(&self.preset_dir(), &p);
                    }
                }
            }
        }
    }

    fn load_preset_by_id(&mut self, id: &str) {
        if let Some(patch) = self.browser.presets.iter().find(|p| p.id == id).cloned() {
            let mut v1 = patch.to_v1();
            // Resolve Serum wavetable paths to runtime bank indices (off-RT).
            // Missing tables fall back to bank 0 (the coverage badge notes it).
            let reg = crate::engine::wavetables::shared_banks();
            let content = crate::engine::content::shared_content();
            let mut bank_idx = [0u8; 4];
            for i in 0..4 {
                if patch.osc_wt[i].is_empty() { continue; }
                if let Ok(wt) = content.resolve_wt(&patch.osc_wt[i]) {
                    let name: std::sync::Arc<str> = std::sync::Arc::from(patch.osc_wt[i].as_str());
                    let idx = reg.index_of(&name).unwrap_or_else(|| {
                        reg.append(vec![crate::engine::wavetables::Bank::from_wt(name.clone(), &wt)]);
                        reg.len() - 1
                    });
                    bank_idx[i] = idx.min(255) as u8;
                }
            }
            v1.osc_c.bank = bank_idx[2];
            v1.osc_d.bank = bank_idx[3];
            self.apply_patch_scalars(&v1);
            self.set_param_plain("a_bank", bank_idx[0] as f32);
            self.set_param_plain("b_bank", bank_idx[1] as f32);
            // Rebuild + swap the immutable engine snapshot off-RT (non-param state).
            self.controls.patch_state.set_doc(crate::patch::PatchDoc::from_v2(&patch));
            self.perf.set_bank(0);
            self.browser.current_id = Some(id.into());
            self.browser.clear_dirty();
        }
    }

    /// Set one host param by ID through the boundary (plain value).
    fn set_param_plain(&mut self, id: &str, plain: f32) {
        if let Some(ptr) = self.resolve_ptr(id) {
            let norm = unsafe { ptr.preview_normalized(plain) };
            self.boundary.begin(id);
            self.boundary.set_normalized(id, norm);
            self.boundary.end(id);
        }
    }

    /// Capture the live controls into a v2 patch (for Save).
    fn capture_current_patch(&self) -> crate::patch::PatchV2 {
        let mut patch = crate::patch::Patch::default();
        patch.id = "user".into();
        patch.name = "User".into();
        let sp = &mut patch.params;
        let map = self.controls.param_map();
        let get = |id: &str| -> f32 {
            map.iter().find(|(i, _, _)| i == id)
                .map(|(_, ptr, _)| unsafe { ptr.modulated_plain_value() })
                .unwrap_or(0.0)
        };
        sp.shape = get("shape"); sp.attack = get("attack"); sp.release = get("release");
        sp.tone = get("tone"); sp.level = get("level"); sp.env_decay = get("env_decay");
        sp.env_sustain = get("env_sustain"); sp.filter_resonance = get("filter_resonance");
        sp.filter_drive = get("filter_drive"); sp.filter_mix = get("filter_mix");
        sp.lfo_hz = get("lfo_hz"); sp.lfo_phase = get("lfo_phase"); sp.lfo_smooth = get("lfo_smooth");
        sp.a_oct = get("a_oct"); sp.a_semi = get("a_semi"); sp.a_fine = get("a_fine");
        sp.a_warp = get("a_warp"); sp.a_gain = get("a_gain");
        sp.b_oct = get("b_oct"); sp.b_semi = get("b_semi"); sp.b_fine = get("b_fine");
        sp.b_warp = get("b_warp"); sp.b_gain = get("b_gain");
        sp.chorus_rate = get("chorus_rate"); sp.chorus_depth = get("chorus_depth"); sp.chorus_mix = get("chorus_mix");
        sp.delay_time = get("delay_time"); sp.delay_feedback = get("delay_feedback"); sp.delay_mix = get("delay_mix");
        sp.reverb_size = get("reverb_size"); sp.reverb_damp = get("reverb_damp"); sp.reverb_mix = get("reverb_mix");
        sp.macro_motion = get("macro_motion"); sp.macro_tone = get("macro_tone");
        sp.macro_space = get("macro_space"); sp.macro_texture = get("macro_texture");
        sp.macro5 = get("macro5"); sp.macro6 = get("macro6");
        sp.macro7 = get("macro7"); sp.macro8 = get("macro8");
        // Discrete + structural params (the inverse of apply_patch_scalars) so a
        // saved preset reloads with its warp/unison/routes/arp/osc C-D intact.
        sp.a_on = get("a_on") > 0.5; sp.b_on = get("b_on") > 0.5;
        sp.filter_mode = get("filter_mode") as u8;
        sp.lfo_on = get("lfo_on") > 0.5; sp.lfo_shape = get("lfo_shape") as u8;
        sp.lfo_sync = get("lfo_sync") > 0.5; sp.lfo_div = get("lfo_div") as u8;
        sp.a_uni = get("a_uni") as u8; sp.b_uni = get("b_uni") as u8;
        sp.chorus_on = get("chorus_on") > 0.5; sp.delay_on = get("delay_on") > 0.5; sp.reverb_on = get("reverb_on") > 0.5;
        sp.delay_sync = get("delay_sync") > 0.5; sp.delay_div = get("delay_div") as u8;
        sp.reverb_sync = get("reverb_sync") > 0.5; sp.reverb_div = get("reverb_div") as u8;
        sp.pitch_range = get("pitch_range") as u8;
        let ob = |pre: &str| crate::engine::osc::OscBase {
            on: get(&format!("{pre}_on")) > 0.5, oct: get(&format!("{pre}_oct")),
            semi: get(&format!("{pre}_semi")), fine: get(&format!("{pre}_fine")),
            bank: get(&format!("{pre}_bank")) as u8, pos: get(&format!("{pre}_pos")),
            warp: get(&format!("{pre}_warp")), unison: get(&format!("{pre}_uni")) as u8,
            gain: get(&format!("{pre}_gain")),
            osc_type: get(&format!("{pre}_type")) as u8,
            shape: get(&format!("{pre}_shape")) as u8,
        };
        patch.osc_c = ob("c"); patch.osc_d = ob("d");
        for (i, pre) in ["a", "b", "c", "d"].iter().enumerate() {
            patch.oscx[i] = crate::engine::osc::OscExtra {
                warp_mode: get(&format!("{pre}_wmode")) as u8,
                unison_mode: get(&format!("{pre}_umode")) as u8,
                stack: get(&format!("{pre}_stack")) as u8,
                width: get(&format!("{pre}_width")), detune: get(&format!("{pre}_detune")),
                blend: get(&format!("{pre}_blend")), phase: get(&format!("{pre}_phase")),
                pan: get(&format!("{pre}_pan")), random_phase: get(&format!("{pre}_rphase")) > 0.5,
                warp2_mode: get(&format!("{pre}_wmode2")) as u8, warp2: get(&format!("{pre}_warp2")),
            };
        }
        for i in 0..8 {
            patch.routes[i] = crate::patch::Route {
                enabled: get(&format!("mod_en_{i}")) > 0.5,
                source: get(&format!("mod_src_{i}")) as u8,
                dest: get(&format!("mod_dst_{i}")) as u8,
                depth: get(&format!("mod_depth_{i}")),
            };
        }
        patch.arp = crate::patch::ArpState {
            on: get("arp_on") > 0.5, dir: get("arp_dir") as u8, div: get("arp_div") as u8,
            oct: get("arp_oct") as u8, gate: get("arp_gate"), mode: get("arp_mode") as u8,
            route: get("arp_route") as u8, pattern: self.perf.arp_pattern(),
            swing: get("arp_swing"), latch: get("arp_latch") > 0.5,
        };
        patch.joy_x = get("joy_x"); patch.joy_y = get("joy_y");
        patch.joy_xsrc = get("joy_xsrc") as u8; patch.joy_ysrc = get("joy_ysrc") as u8;
        self.controls.patch_state.doc().apply_to_v1(&mut patch);
        let mut v2 = crate::patch::PatchV2::from_v1(&patch);
        let doc = self.controls.patch_state.doc();
        v2.content = doc.content;
        v2.modules = doc.modules;
        if let Some(cur) = self.browser.current() {
            v2.osc_wt = cur.osc_wt.clone();
            v2.category = cur.category.clone();
            v2.coverage = cur.coverage.clone();
            v2.author = cur.author.clone();
        }
        v2
    }

    /// Apply a patch's scalar base values through the host boundary (one coherent
    /// begin/set/end per param). Structural routes/arp applied by ID too.
    fn apply_patch_scalars(&mut self, patch: &crate::patch::Patch) {
        let sp = &patch.params;
        let pairs: &[(&str, f32)] = &[
            ("shape", sp.shape), ("attack", sp.attack), ("release", sp.release),
            ("tone", sp.tone), ("level", sp.level), ("env_decay", sp.env_decay),
            ("env_sustain", sp.env_sustain), ("filter_resonance", sp.filter_resonance),
            ("filter_drive", sp.filter_drive), ("filter_mix", sp.filter_mix),
            ("lfo_hz", sp.lfo_hz), ("lfo_phase", sp.lfo_phase), ("lfo_smooth", sp.lfo_smooth),
            ("a_oct", sp.a_oct), ("a_semi", sp.a_semi), ("a_fine", sp.a_fine),
            ("a_warp", sp.a_warp), ("a_gain", sp.a_gain),
            ("b_oct", sp.b_oct), ("b_semi", sp.b_semi), ("b_fine", sp.b_fine),
            ("b_warp", sp.b_warp), ("b_gain", sp.b_gain),
            ("chorus_rate", sp.chorus_rate), ("chorus_depth", sp.chorus_depth), ("chorus_mix", sp.chorus_mix),
            ("delay_time", sp.delay_time), ("delay_feedback", sp.delay_feedback), ("delay_mix", sp.delay_mix),
            ("reverb_size", sp.reverb_size), ("reverb_damp", sp.reverb_damp), ("reverb_mix", sp.reverb_mix),
            ("macro_motion", sp.macro_motion), ("macro_tone", sp.macro_tone),
            ("macro_space", sp.macro_space), ("macro_texture", sp.macro_texture),
            ("macro5", sp.macro5), ("macro6", sp.macro6),
            ("macro7", sp.macro7), ("macro8", sp.macro8),
        ];
        for (id, plain) in pairs {
            if let Some(ptr) = self.resolve_ptr(id) {
                let norm = unsafe { ptr.preview_normalized(*plain) };
                self.boundary.begin(id);
                self.boundary.set_normalized(id, norm);
                self.boundary.end(id);
            }
        }
        // bool/enum/int params by normalized step from plain value
        let discrete: &[(&str, f32)] = &[
            ("a_on", sp.a_on as u8 as f32), ("b_on", sp.b_on as u8 as f32),
            ("lfo_on", sp.lfo_on as u8 as f32), ("lfo_sync", sp.lfo_sync as u8 as f32),
            ("filter_mode", sp.filter_mode as f32), ("lfo_shape", sp.lfo_shape as f32),
            ("a_uni", sp.a_uni as f32), ("b_uni", sp.b_uni as f32),
            ("chorus_on", sp.chorus_on as u8 as f32), ("delay_on", sp.delay_on as u8 as f32),
            ("delay_sync", sp.delay_sync as u8 as f32), ("delay_div", sp.delay_div as f32),
            ("reverb_sync", sp.reverb_sync as u8 as f32), ("reverb_div", sp.reverb_div as f32),
            ("reverb_on", sp.reverb_on as u8 as f32), ("filter_on", true as u8 as f32),
            ("env_on", true as u8 as f32), ("pitch_range", sp.pitch_range as f32),
            ("arp_on", patch.arp.on as u8 as f32), ("arp_dir", patch.arp.dir as f32),
            ("arp_div", patch.arp.div as f32), ("arp_oct", patch.arp.oct as f32),
            ("arp_gate", patch.arp.gate), ("arp_mode", patch.arp.mode as f32),
            ("arp_route", patch.arp.route as f32),
            ("arp_swing", patch.arp.swing), ("arp_latch", patch.arp.latch as u8 as f32),
        ];
        for (id, plain) in discrete {
            if let Some(ptr) = self.resolve_ptr(id) {
                let norm = unsafe { ptr.preview_normalized(*plain) };
                self.boundary.begin(id);
                self.boundary.set_normalized(id, norm);
                self.boundary.end(id);
            }
        }
        for i in 0..16 {
            self.perf.set_arp_step(i, patch.arp.pattern[i]);
        }
        let ob = |b: &crate::engine::osc::OscBase, pre: &str| -> Vec<(String, f32)> {
            vec![
                (format!("{pre}_on"), b.on as u8 as f32), (format!("{pre}_oct"), b.oct),
                (format!("{pre}_semi"), b.semi), (format!("{pre}_fine"), b.fine),
                (format!("{pre}_bank"), b.bank as f32), (format!("{pre}_pos"), b.pos),
                (format!("{pre}_warp"), b.warp), (format!("{pre}_uni"), b.unison as f32),
                (format!("{pre}_gain"), b.gain),
                (format!("{pre}_type"), b.osc_type as f32), (format!("{pre}_shape"), b.shape as f32),
            ]
        };
        let ox = |x: &crate::engine::osc::OscExtra, pre: &str| -> Vec<(String, f32)> {
            vec![
                (format!("{pre}_wmode"), x.warp_mode as f32), (format!("{pre}_wmode2"), x.warp2_mode as f32), (format!("{pre}_warp2"), x.warp2), (format!("{pre}_umode"), x.unison_mode as f32),
                (format!("{pre}_stack"), x.stack as f32), (format!("{pre}_width"), x.width),
                (format!("{pre}_detune"), x.detune), (format!("{pre}_blend"), x.blend),
                (format!("{pre}_phase"), x.phase), (format!("{pre}_pan"), x.pan), (format!("{pre}_rphase"), x.random_phase as u8 as f32),
            ]
        };
        let mut extra_pairs = ob(&patch.osc_c, "c");
        extra_pairs.extend(ob(&patch.osc_d, "d"));
        for (i, pre) in ["a", "b", "c", "d"].iter().enumerate() {
            extra_pairs.extend(ox(&patch.oscx[i], pre));
        }
        extra_pairs.push(("joy_x".into(), patch.joy_x));
        extra_pairs.push(("joy_y".into(), patch.joy_y));
        extra_pairs.push(("joy_xsrc".into(), patch.joy_xsrc as f32));
        extra_pairs.push(("joy_ysrc".into(), patch.joy_ysrc as f32));
        for (id, plain) in extra_pairs {
            if let Some(ptr) = self.resolve_ptr(&id) {
                let norm = unsafe { ptr.preview_normalized(plain) };
                self.boundary.begin(&id);
                self.boundary.set_normalized(&id, norm);
                self.boundary.end(&id);
            }
        }
        for i in 0..8 {
            let r = &patch.routes[i];
            for (id, plain) in [
                (format!("mod_en_{i}"), r.enabled as u8 as f32),
                (format!("mod_src_{i}"), r.source as f32),
                (format!("mod_dst_{i}"), r.dest as f32),
                (format!("mod_depth_{i}"), r.depth),
            ] {
                if let Some(ptr) = self.resolve_ptr(&id) {
                    let norm = unsafe { ptr.preview_normalized(plain) };
                    self.boundary.begin(&id);
                    self.boundary.set_normalized(&id, norm);
                    self.boundary.end(&id);
                }
            }
        }
    }

    /// Unified live-control gesture dispatch through the host boundary. Works for
    /// float (drag/set), bool (toggle), enum/int (step), and reset-to-default.
    /// The standalone setter path is a lock-free queue (no audio-callback lock).
    fn apply_gesture(&mut self, id: &str, action: GestureAction) {
        match action {
            GestureAction::Begin => self.boundary.begin(id),
            GestureAction::Set(v) => self.boundary.set_normalized(id, v.clamp(0.0, 1.0)),
            GestureAction::End => self.boundary.end(id),
            GestureAction::Reset => {
                if let Some(ptr) = self.resolve_ptr(id) {
                    let d = unsafe { ptr.default_normalized_value() };
                    self.boundary.begin(id);
                    self.boundary.set_normalized(id, d);
                    self.boundary.end(id);
                }
            }
            GestureAction::Toggle => {
                if let Some(ptr) = self.resolve_ptr(id) {
                    let cur = unsafe { ptr.unmodulated_normalized_value() };
                    let next = if cur > 0.5 { 0.0 } else { 1.0 };
                    self.boundary.begin(id);
                    self.boundary.set_normalized(id, next);
                    self.boundary.end(id);
                }
            }
            GestureAction::Step(delta) => {
                if let Some(ptr) = self.resolve_ptr(id) {
                    let cur = unsafe { ptr.unmodulated_normalized_value() };
                    let next = if delta >= 0 {
                        unsafe { ptr.next_normalized_step(cur, false) }
                    } else {
                        unsafe { ptr.previous_normalized_step(cur, false) }
                    };
                    self.boundary.begin(id);
                    self.boundary.set_normalized(id, next);
                    self.boundary.end(id);
                }
            }
        }
    }

    /// Default normalized value for a continuous param ID (for double-click reset).
    fn default_normalized(&self, id: &str) -> Option<f32> {
        use nice_plug::params::Param;
        let c = &self.controls;
        let f: &nice_plug::params::FloatParam = match id {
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
            "macro5" => &c.macro5, "macro6" => &c.macro6,
            "macro7" => &c.macro7, "macro8" => &c.macro8,
            _ => return None,
        };
        Some(f.default_normalized_value())
    }

    pub fn view(&self) -> Element<'_, Message> {
        if self.ui.settings_open || self.ui.page == Page::Settings {
            return self.view_inner(&self.ui.palette);
        }
        let zoom = self.ui.zoom;
        let design_h = match self.ui.page {
            Page::Synth => 1300.0,
            Page::Play => 760.0,
            _ => 700.0,
        };
        nice_plug_iced::iced::widget::responsive(move |size| {
            #[cfg(feature = "standalone")]
            let chrome = 176.0; // header/nav/footer/keyboard + custom title bar
            #[cfg(not(feature = "standalone"))]
            let chrome = 150.0;
            let avail = (size.height - chrome).max(200.0);
            let auto = (size.width / 1280.0).min(avail / design_h).clamp(0.5, 2.0);
            let scale = (auto * zoom).clamp(0.5, 2.5);
            FRAME_PAL.with(|c| *c.borrow_mut() = Some(Box::new(self.ui.palette.scaled(scale))));
            // GUI is single-threaded; the frame palette lives until the next view.
            let p: &'static Palette = FRAME_PAL.with(|c| {
                let b = c.borrow();
                unsafe { &*(b.as_ref().unwrap().as_ref() as *const Palette) }
            });
            self.view_inner(p)
        })
        .into()
    }

    fn view_inner<'a>(&'a self, p: &'a Palette) -> Element<'a, Message> {
        let layout = self.ui.scene.layout();
        let settings_open = self.ui.settings_open || self.ui.page == Page::Settings;
        #[cfg(feature = "standalone")]
        let audio_ref = self.audio.as_ref();
        #[cfg(not(feature = "standalone"))]
        let audio_ref: shell::AudioUiRef<'_> = None;
        let page_el: Element<'_, Message> = if settings_open {
            shell::settings(p, &self.ui, &self.controls, audio_ref, self.clock.rate())
        } else {
            match self.ui.page {
                Page::Play => pages::play(p, &self.ui, &self.controls, &self.snapshots, self.shader_ok),
                Page::Synth => pages::synth(p, &self.controls, layout.synth, self.ui.wave_a_mode, self.ui.wave_b_mode, self.ui.wave_c_mode, self.ui.wave_d_mode, self.ui.env_scale),
                Page::Fx => pages::fx(p, &self.controls),
                Page::Mod => pages::mod_page(p, &self.controls),
                Page::Arp => pages::arp(p, &self.controls, &self.perf),
                Page::Settings => shell::settings(
                    p,
                    &self.ui,
                    &self.controls,
                    audio_ref,
                    self.clock.rate(),
                ),
            }
        };
        // The PLAY visualizer fits the window exactly (no scrollbar); other pages
        // scroll when their content exceeds the available height.
        let page_wrapped: Element<'_, Message> = if self.ui.page == Page::Play && !settings_open {
            nice_plug_iced::iced::widget::container(page_el).width(Fill).height(Fill).into()
        } else {
            nice_plug_iced::iced::widget::scrollable(page_el).height(Fill).into()
        };
        // Persistent browser strip/sidebars removed: presets live in the header
        // dropdown overlay (Pigments-style), keeping the main area clean.
        let body: Element<'_, Message> = page_wrapped;
        let keyboard_row = nice_plug_iced::iced::widget::row![
            widgets::wheel(p, ControlId::WheelPitch, self.perf.ui_bend()),
            Space::new().width(4),
            widgets::wheel(p, ControlId::WheelMod, self.perf.mod_wheel()),
            Space::new().width(8),
            nice_plug_iced::iced::widget::canvas(Keyboard::new(
                self.telemetry.clone(),
                p
            ))
            .width(Fill)
            .height(p.keyboard_height),
        ]
        .spacing(8)
        .padding([0u16, p.panel_padding as u16]);
        // Divider line separating the piano from the controls above.
        let divider: Element<'_, Message> = nice_plug_iced::iced::widget::container(
            Space::new().width(Fill).height(1),
        )
        .style(move |_| {
            nice_plug_iced::iced::widget::container::Style::default()
                .background(widgets::color(p.border))
        })
        .into();
        let base = nice_plug_iced::iced::widget::container(
            nice_plug_iced::iced::widget::column![
                {
                    let m = self.telemetry.read_metrics();
                    shell::header(p, &self.ui, &self.controls, &self.browser, m.1, m.2)
                },
                shell::nav(p, &self.ui),
                body,
                divider,
                keyboard_row,
                shell::footer(p, &self.ui, {
                    let (voices, peak_l, peak_r, rms_l, rms_r, clip, cpu) = self.telemetry.read_metrics();
                    shell::FooterData { voices, peak_l, peak_r, rms_l, rms_r, cpu, clip, tempo: self.clock.tempo() }
                }),
            ]
            .spacing(p.panel_gap),
        )
        .width(Fill)
        .height(Fill)
        .style(move |_| {
            let background = p.background;
            nice_plug_iced::iced::widget::container::Style::default()
                .background(widgets::color(background))
        });
        // Standalone: prepend the custom borderless title bar above the header.
        #[cfg(feature = "standalone")]
        let base: Element<'_, Message> = nice_plug_iced::iced::widget::column![
            shell::title_bar(p),
            base,
        ]
        .into();
        let framed: Element<'_, Message> = if self.ui.preset_open && !settings_open {
            let overlay: Element<'_, Message> = nice_plug_iced::iced::widget::container(
                nice_plug_iced::iced::widget::opaque(shell::preset_menu(p, &self.browser)),
            )
            .width(Fill)
            .height(Fill)
            .align_x(nice_plug_iced::iced::Alignment::Center)
            .align_y(nice_plug_iced::iced::Alignment::Start)
            .padding(nice_plug_iced::iced::Padding::new(0.0).top(96))
            .into();
            nice_plug_iced::iced::widget::stack![base, overlay].into()
        } else {
            base.into()
        };
        // Standalone: overlay thin edge/corner resize grips on the borderless window.
        #[cfg(feature = "standalone")]
        let framed: Element<'_, Message> =
            nice_plug_iced::iced::widget::stack![framed, shell::resize_grips(p)].into();
        framed
    }

    /// Load persisted appearance preferences (scene, visualizer, quality,
    /// motion, committed theme source). Falls back to defaults on any failure.
    pub fn load_appearance(&mut self) {
        let path = theme::store::prefs_path();
        let prefs = match theme::store::load_prefs(&path) {
            Ok(prefs) => prefs,
            Err(_) => return,
        };
        if let Some(scene) = SceneId::ALL.iter().find(|s| s.id() == prefs.scene) {
            self.ui.scene = *scene;
        }
        self.ui.visualizer = VisualizerStyle::from_id(&prefs.visualizer);
        self.ui.quality = Quality::from_id(&prefs.quality);
        self.ui.reduced_motion = prefs.reduced_motion;
        self.ui.animation_pause = prefs.animation_pause;
        self.ui.preset_folder = prefs.preset_folder.clone();
        // Installer-written folder override (Windows) when no explicit pref.
        if self.ui.preset_folder.trim().is_empty() {
            if let Some(dir) = crate::preset_store::read_folder_override(&theme::store::config_dir()) {
                self.ui.preset_folder = dir;
            }
        }
        // Load the browser from the persisted preset folder (off-RT).
        self.rescan_presets();
        match theme::compile(&prefs.committed_source) {
            Ok(committed) => {
                let origin = ThemeOrigin::Unsaved;
                self.ui.committed_origin = origin;
                self.ui.committed_source = prefs.committed_source.clone();
                self.ui.committed = committed.clone();
                self.ui.palette = Palette::from_theme(&committed);
                self.ui
                    .draft
                    .set_source(&prefs.committed_source, ThemeOrigin::Unsaved);
            }
            Err(e) => {
                self.ui.draft.diagnostics = format!("stored theme invalid: {e}");
            }
        }
    }

    /// Capture aid for native scene screenshots (standalone builds only):
    /// `TIDE_CAPTURE_SCENE` / `TIDE_CAPTURE_PAGE` set the initial state.
    #[cfg(feature = "standalone")]
    pub fn apply_capture_env(&mut self) {
        if let Ok(scene) = std::env::var("TIDE_CAPTURE_SCENE")
            && let Some(found) = SceneId::ALL.iter().find(|s| s.id() == scene)
        {
            self.ui.scene = *found;
            self.commit_builtin(*found);
        }
        if let Ok(page) = std::env::var("TIDE_CAPTURE_PAGE") {
            self.ui.page = match page.as_str() {
                "synth" => Page::Synth,
                "fx" => Page::Fx,
                "mod" => Page::Mod,
                "arp" => Page::Arp,
                "settings" => Page::Settings,
                _ => Page::Play,
            };
            // The Settings view is gated on `settings_open` OR the page; set
            // both so a capture of the settings page shows the workspace.
            if self.ui.page == Page::Settings {
                self.ui.settings_open = true;
            }
        }
        if let Ok(style) = std::env::var("TIDE_CAPTURE_STYLE")
            && let Some(found) =
                VisualizerStyle::ALL.iter().find(|v| v.id() == style)
        {
            self.ui.visualizer = *found;
        }
        // Capture aid: reduced-motion opening state for the visual matrix.
        if std::env::var("TIDE_CAPTURE_REDUCED").is_ok() {
            self.ui.reduced_motion = true;
        }
        // Capture aids: pause / quality opening state for the visual matrix.
        if std::env::var("TIDE_CAPTURE_PAUSE").is_ok() {
            self.ui.animation_pause = true;
        }
        if let Ok(q) = std::env::var("TIDE_CAPTURE_QUALITY") {
            self.ui.quality = Quality::from_id(&q);
        }
        // Deterministic development fixture: TIDE_CAPTURE_FIXTURE publishes a
        // fixed synthetic snapshot (silence / bin-centered sine / two tones /
        // noise / identical-opposite stereo) so the four styles can be captured
        // and asserted without a live host. Labelled development preview/test
        // only; never an automatic live fallback.
        if let Ok(fx) = std::env::var("TIDE_CAPTURE_FIXTURE") {
            self.apply_capture_fixture(&fx);
        }
    }

    /// Publish a deterministic fixture snapshot into the shared queue.
    #[cfg(feature = "standalone")]
    fn apply_capture_fixture(&mut self, kind: &str) {
        use visual::analysis::{Analyzer, HOP, VisualSnapshot};
        let rate = 48000u32;
        let mut analyzer = Analyzer::new(rate, 1);
        // Feed enough contiguous HOP windows to fill the FFT history, then take
        // the newest snapshot.
        let mut snap: Option<VisualSnapshot> = None;
        let frames = 4096usize;
        let mut off = 0;
        while off + HOP <= frames {
            let mut left = [0.0f32; HOP];
            let mut right = [0.0f32; HOP];
            for i in 0..HOP {
                let t = (off + i) as f32 / rate as f32;
                let (l, r) = match kind {
                    "sine" => {
                        let s = (t * 440.0 * std::f32::consts::TAU).sin() * 0.5;
                        (s, s)
                    }
                    "two-tone" => {
                        let a = (t * 220.0 * std::f32::consts::TAU).sin() * 0.35;
                        let b = (t * 3300.0 * std::f32::consts::TAU).sin() * 0.35;
                        (a, b)
                    }
                    "noise" => {
                        // Deterministic pseudo-noise (no RNG state needed).
                        let n = ((off + i) as f32 * 12.9898).sin() * 43758.5453;
                        let v = (n - n.floor()) * 2.0 - 1.0;
                        (v * 0.3, v * 0.3)
                    }
                    "opposite" => {
                        let s = (t * 440.0 * std::f32::consts::TAU).sin() * 0.5;
                        (s, -s)
                    }
                    _ => (0.0, 0.0), // silence
                };
                left[i] = l;
                right[i] = r;
            }
            if let Some(s) = analyzer.push(&left, &right) {
                snap = Some(s);
            }
            off += HOP;
        }
        if let Some(snap) = snap {
            // Store the fixture so it can be republished on each poll (the UI
            // consumes-and-drops, so a one-shot publish would blank after the
            // first draw). Republishing keeps a stable source for captures.
            self.fixture = Some(snap);
            if let Some(fx) = self.fixture.clone() {
                let _ = self.snapshots.publish(fx);
            }
        }
    }
}

/// A fresh user-theme id: `<base>`, `<base>-2`, `<base>-3`, ...
fn unique_theme_id(base: &str) -> String {
    let taken: Vec<String> = theme::store::list_user_themes()
        .into_iter()
        .map(|u| u.id)
        .collect();
    if !taken.iter().any(|id| id == base) {
        return base.to_string();
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{base}-{n}");
        if !taken.iter().any(|id| *id == candidate) {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(feature = "preview")]
pub fn render_preview() {
    use self::boundary::NullBoundary;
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
    // Render every scene and page at the preferred size AND the small minimum
    // bounds so text-overflow / clipping regressions are caught at both sizes.
    let sizes = [(WIDTH, HEIGHT), (960, 600)];
    for scene in SceneId::ALL {
        for (name, page) in pages {
            for (w, h) in sizes {
                let controls: Arc<Controls> = Arc::default();
                let (note_producer, _note_consumer, note_cancel) = visual::notes::new_lane();
                let note_producer = Arc::new(Mutex::new(note_producer));
                let active_keys = crate::engine::telemetry::Telemetry::new();
                let mut panel = Panel::new(
                    controls,
                    Box::new(NullBoundary),
                    note_producer,
                    note_cancel,
                    active_keys,
                );
                panel.ui.scene = scene;
                panel.commit_builtin(scene);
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
                    widgets::color(panel.ui.palette.background),
                );
                let suffix = if (w, h) == (WIDTH, HEIGHT) {
                    String::new()
                } else {
                    format!("-{w}x{h}")
                };
                std::fs::write(format!("{}-{}{suffix}.rgba", scene.id(), name), rgba)
                    .expect("write preview");
            }
        }
    }
}