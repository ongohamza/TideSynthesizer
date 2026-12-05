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
mod play_fixture;
mod shell;
mod theme;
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

use super::{Controls, KeyboardNote, presets::PRESETS};
use keyboard::Keyboard;
#[allow(unused_imports)]
use nice_plug::prelude::*;
use nice_plug_iced::iced::{
    self, Element, Fill, Font, Subscription, Task, widget::space::Space,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use iced::futures::{SinkExt as _, StreamExt as _};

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
    /// switch). Externally held MIDI notes are untouched.
    fn release_pointer_key(&mut self) {
        if let Some(key) = self.ui.pointer_held_key.take() {
            let _ = self.note_tx.send(KeyboardNote::Off { key });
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
        }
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

    pub fn update(&mut self, m: Message) -> Task<Message> {
        match m {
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
            // Audio device settings are structured only until prompt 04.
            Message::AudioSettings(_) => {}
            // Onscreen keyboard: forward to the established note transport.
            Message::Keyboard(KeyboardAction::On { key }) => {
                self.ui.pointer_held_key = Some(key);
                let _ = self.note_tx.send(KeyboardNote::On { key });
            }
            Message::Keyboard(KeyboardAction::Off { key }) => {
                if self.ui.pointer_held_key == Some(key) {
                    self.ui.pointer_held_key = None;
                }
                let _ = self.note_tx.send(KeyboardNote::Off { key });
            }
            Message::Keyboard(KeyboardAction::Glide { from, to }) => {
                if self.ui.pointer_held_key == Some(from) {
                    self.ui.pointer_held_key = Some(to);
                }
                let _ = self.note_tx.send(KeyboardNote::Off { key: from });
                let _ = self.note_tx.send(KeyboardNote::On { key: to });
            }
            // Musical controls are inert: a poke changes nothing.
            Message::Poke(_) => {}
            Message::Poll => {}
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

    pub fn view(&self) -> Element<'_, Message> {
        let p = &self.ui.palette;
        let layout = self.ui.scene.layout();
        let settings_open = self.ui.settings_open || self.ui.page == Page::Settings;
        let page_el: Element<'_, Message> = if settings_open {
            shell::settings(p, &self.ui, &self.controls)
        } else {
            match self.ui.page {
                Page::Play => pages::play(p, &self.ui, &self.controls),
                Page::Synth => pages::synth(p, &self.controls, layout.synth),
                Page::Fx => pages::fx(p),
                Page::Mod => pages::mod_page(p),
                Page::Arp => pages::arp(p),
                Page::Settings => shell::settings(p, &self.ui, &self.controls),
            }
        };
        let body: Element<'_, Message> = match layout.browser {
            layout::BrowserPlacement::TopStrip => nice_plug_iced::iced::widget::column![
                shell::browser_top(p),
                nice_plug_iced::iced::widget::scrollable(page_el).height(Fill),
            ]
            .spacing(p.panel_gap)
            .into(),
            layout::BrowserPlacement::LeftSidebar => nice_plug_iced::iced::widget::row![
                shell::browser_sidebar(p),
                nice_plug_iced::iced::widget::scrollable(page_el).height(Fill),
            ]
            .spacing(p.panel_gap)
            .into(),
            layout::BrowserPlacement::RightSidebar => nice_plug_iced::iced::widget::row![
                nice_plug_iced::iced::widget::scrollable(page_el).height(Fill),
                shell::browser_sidebar(p),
            ]
            .spacing(p.panel_gap)
            .into(),
        };
        let keyboard_row = nice_plug_iced::iced::widget::row![
            widgets::wheel(p, ControlId::WheelPitch),
            Space::new().width(4),
            widgets::wheel(p, ControlId::WheelMod),
            Space::new().width(8),
            nice_plug_iced::iced::widget::canvas(Keyboard::new(
                self.active_keys.clone(),
                p
            ))
            .width(Fill)
            .height(p.keyboard_height),
        ]
        .spacing(8)
        .padding([0u16, p.panel_padding as u16]);
        nice_plug_iced::iced::widget::container(
            nice_plug_iced::iced::widget::column![
                shell::header(p, &self.ui, &self.controls),
                shell::nav(p, &self.ui),
                body,
                keyboard_row,
                shell::footer(p, &self.ui),
            ]
            .spacing(p.panel_gap),
        )
        .width(Fill)
        .height(Fill)
        .style(move |_| {
            let background = p.background;
            nice_plug_iced::iced::widget::container::Style::default()
                .background(widgets::color(background))
        })
        .into()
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
                let (note_tx, _note_rx) = mpsc::channel();
                let active_keys = Arc::new(Mutex::new(HashSet::new()));
                let mut panel = Panel::new(controls, Box::new(NullBoundary), note_tx, active_keys);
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