//! Theme compiler / exporter / store tests (prompt 02).
//!
//! Semantic round trips, partial-default resolution, escaping, rejection cases
//! and atomic-save behaviour. Parsing uses the pinned Lightning CSS parser;
//! nothing here touches audio.

use super::compile::{builtin, compile};
use super::export::to_css;
use super::store;
use super::tokens::{TOKENS, spec};

const MIDNIGHT: &str = include_str!("builtin/midnight-matrix.css");

#[test]
fn all_ten_builtins_compile_with_forty_five_tokens() {
    for (file, scene) in [
        ("graphite-studio", super::super::model::SceneId::GraphiteStudio),
        ("ivory-console", super::super::model::SceneId::IvoryConsole),
        ("midnight-matrix", super::super::model::SceneId::MidnightMatrix),
        ("amber-instrument", super::super::model::SceneId::AmberInstrument),
        ("polar-precision", super::super::model::SceneId::PolarPrecision),
        ("deep-current", super::super::model::SceneId::DeepCurrent),
        ("copper-rack", super::super::model::SceneId::CopperRack),
        ("violet-performance", super::super::model::SceneId::VioletPerformance),
        ("slate-workbench", super::super::model::SceneId::SlateWorkbench),
        ("silver-signal", super::super::model::SceneId::SilverSignal),
    ] {
        let source = match file {
            "graphite-studio" => include_str!("builtin/graphite-studio.css"),
            "ivory-console" => include_str!("builtin/ivory-console.css"),
            "midnight-matrix" => MIDNIGHT,
            "amber-instrument" => include_str!("builtin/amber-instrument.css"),
            "polar-precision" => include_str!("builtin/polar-precision.css"),
            "deep-current" => include_str!("builtin/deep-current.css"),
            "copper-rack" => include_str!("builtin/copper-rack.css"),
            "violet-performance" => include_str!("builtin/violet-performance.css"),
            "slate-workbench" => include_str!("builtin/slate-workbench.css"),
            _ => include_str!("builtin/silver-signal.css"),
        };
        let theme = compile(source).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(theme.scene, scene, "{file} scene mismatch");
        assert_eq!(theme.declared_count(), TOKENS.len(), "{file} token count");
        assert_eq!(theme.id, file, "{file} id");
    }
}

#[test]
fn round_trip_is_identical_for_every_builtin() {
    for source in [
        MIDNIGHT,
        include_str!("builtin/graphite-studio.css"),
        include_str!("builtin/ivory-console.css"),
        include_str!("builtin/amber-instrument.css"),
        include_str!("builtin/polar-precision.css"),
        include_str!("builtin/deep-current.css"),
        include_str!("builtin/copper-rack.css"),
        include_str!("builtin/violet-performance.css"),
        include_str!("builtin/slate-workbench.css"),
        include_str!("builtin/silver-signal.css"),
    ] {
        let theme = compile(source).unwrap();
        let exported = to_css(&theme);
        let recompiled = compile(&exported).unwrap();
        assert_eq!(theme, recompiled, "round trip changed the theme");
    }
}

#[test]
fn round_trip_exotic_values() {
    let source = r#":root {
  --tide-theme-version: 1;
  --tide-theme-id: exotic-test;
  --tide-theme-name: "Quoted \"name\" with éè and ünïcode";
  --tide-scene: midnight-matrix;
  --tide-background: #FFFFFF;
  --tide-panel: #ff0000;
  --tide-raised: #11223344;
  --tide-display: #000000;
  --tide-border: #ABCDEF;
  --tide-text: #F0F0FA;
  --tide-muted: #B0B4CC;
  --tide-accent: #39D8FF;
  --tide-mod-accent: #EF957D;
  --tide-selection: #58404F;
  --tide-selection-text: #FFF0E9;
  --tide-knob-face: #343A51;
  --tide-key-white: #E9EAF1;
  --tide-key-black: #121929;
  --tide-meter-low: #3EDAF5;
  --tide-meter-hot: #F1AF69;
  --tide-danger: #FF6F83;
  --tide-disabled: #62667D;
  --tide-font-size: 13px;
  --tide-font-small: 11px;
  --tide-font-title: 23px;
  --tide-panel-padding: 12px;
  --tide-panel-gap: 10px;
  --tide-panel-radius: 8px;
  --tide-control-radius: 5px;
  --tide-border-width: 1px;
  --tide-knob-diameter: 46px;
  --tide-macro-diameter: 64px;
  --tide-keyboard-height: 112px;
  --tide-sidebar-width: 220px;
  --tide-header-height: 58px;
  --tide-control-height: 30px;
  --tide-glow-strength: 0.38;
  --tide-shadow-strength: 0.36;
  --tide-waveform-opacity: 1;
  --tide-material: anodized;
  --tide-knob-style: metal;
  --tide-waveform-style: wireframe;
  --tide-meter-style: segments;
  --tide-font-family: "Barlow";
  --tide-numeric-font-family: "IBM Plex Mono";
}
"#;
    let theme = compile(source).unwrap();
    let exported = to_css(&theme);
    let recompiled = compile(&exported).unwrap();
    assert_eq!(theme, recompiled);
    // Canonical hex spelling survives: six/eight digit uppercase hex only.
    assert!(exported.contains("--tide-background: #FFFFFF;"));
    assert!(exported.contains("--tide-raised: #11223344;"));
    assert!(exported.contains("--tide-panel: #FF0000;"));
}

#[test]
fn partial_defaults_come_from_scene_not_previous_theme() {
    let first = compile(MIDNIGHT).unwrap();
    let partial = r#":root {
  --tide-theme-version: 1;
  --tide-theme-id: partial-one;
  --tide-theme-name: "Partial";
  --tide-scene: ivory-console;
  --tide-accent: #123456;
}
"#;
    let second = compile(partial).unwrap();
    let ivory_builtin = builtin(super::super::model::SceneId::IvoryConsole);
    let midnight_builtin = builtin(super::super::model::SceneId::MidnightMatrix);
    // The declared token wins. Colors pack as 0xRRGGBBAA, so 6-digit hex gets
    // an opaque alpha byte.
    assert_eq!(second.accent(), 0x123456FF);
    // Undeclared optionals resolve from the declared scene's built-in, and the
    // two scenes differ, so a leak from the previous theme would be visible.
    assert_ne!(ivory_builtin.panel(), midnight_builtin.panel());
    assert_eq!(second.panel(), ivory_builtin.panel());
    assert_eq!(second.knob_diameter(), ivory_builtin.knob_diameter());
    assert_eq!(second.name(), "Partial");
    assert_eq!(first.name(), "Midnight Matrix");
}

#[test]
fn rejects_bad_inputs() {
    // Bad version.
    assert!(compile(&MIDNIGHT.replace("--tide-theme-version: 1;", "--tide-theme-version: 2;")).is_err());
    // Bad scene.
    assert!(compile(&MIDNIGHT.replace("--tide-scene: midnight-matrix;", "--tide-scene: nope;")).is_err());
    // Missing metadata.
    assert!(compile(&MIDNIGHT.replace("--tide-theme-name: \"Midnight Matrix\";", "")).is_err());
    // Unknown token.
    assert!(compile(&format!("{MIDNIGHT} --tide-bogus: 1px;")).is_err()
        || compile(&MIDNIGHT.replace("--tide-panel: #24263D;", "--tide-panel: #24263D;\n  --tide-bogus: 1px;")).is_err());
    // Duplicate declaration.
    assert!(compile(&MIDNIGHT.replace("--tide-panel: #24263D;", "--tide-panel: #24263D;\n  --tide-panel: #24263D;")).is_err());
    // !important.
    assert!(compile(&MIDNIGHT.replace("--tide-panel: #24263D;", "--tide-panel: #24263D !important;")).is_err());
    // Function / url value.
    assert!(compile(&MIDNIGHT.replace("--tide-accent: #39D8FF;", "--tide-accent: url(x.png);")).is_err());
    assert!(compile(&MIDNIGHT.replace("--tide-accent: #39D8FF;", "--tide-accent: var(--x);")).is_err());
    // Out of range.
    assert!(compile(&MIDNIGHT.replace("--tide-knob-diameter: 46px;", "--tide-knob-diameter: 900px;")).is_err());
    assert!(compile(&MIDNIGHT.replace("--tide-glow-strength: 0.38;", "--tide-glow-strength: 4;")).is_err());
    // Grouped / other selector.
    assert!(compile(&MIDNIGHT.replace(":root {", ".a, :root {")).is_err());
    // At-rule.
    assert!(compile(&format!("@media all {{ {MIDNIGHT} }}")).is_err());
    // Malformed syntax.
    assert!(compile(&MIDNIGHT.replace("--tide-panel: #24263D;", "--tide-panel: #24263")).is_err());
    // Ordinary CSS property.
    assert!(compile(&MIDNIGHT.replace("--tide-panel: #24263D;", "--tide-panel: #24263D;\n  color: red;")).is_err());
}

#[test]
fn rejects_oversize_and_overdeclared() {
    let big = format!("{MIDNIGHT}{}", "/* pad */\n".repeat(9000));
    assert!(big.len() > 65536);
    assert!(compile(&big).is_err());
    let mut many = String::from(":root {\n  --tide-theme-version: 1;\n  --tide-theme-id: many;\n  --tide-theme-name: \"Many\";\n  --tide-scene: midnight-matrix;\n");
    for i in 0..130 {
        many.push_str(&format!("  --tide-panel-gap: {i}px;\n"));
    }
    many.push_str("}\n");
    assert!(compile(&many).is_err());
}

#[test]
fn export_is_canonical_and_strict() {
    let theme = compile(MIDNIGHT).unwrap();
    let css = to_css(&theme);
    // Exactly one :root rule, 45 declarations, stable order.
    assert_eq!(css.matches(":root {").count(), 1);
    assert_eq!(css.matches("--tide-").count(), TOKENS.len());
    // No short hex, no named colors, no functions.
    for bad in ["#fff", "#FFF ", "rgb(", "hsl(", "var(", "url(", "!important"] {
        assert!(!css.contains(bad), "canonical export contains {bad:?}");
    }
    // Re-parse under the same strict rules.
    assert!(compile(&css).is_ok());
}

#[test]
fn store_atomic_save_and_load() {
    let dir = std::env::temp_dir().join(format!("tide-theme-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("appearance.json");
    let prefs = store::AppearancePrefs::default();
    store::save_prefs_atomic(&path, &prefs).unwrap();
    let loaded = store::load_prefs(&path).unwrap();
    assert_eq!(loaded, prefs);
    // Failed write (parent is a file, not a directory) retains the previous file.
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"x").unwrap();
    let bad = blocker.join("appearance.json");
    assert!(store::save_prefs_atomic(&bad, &prefs).is_err());
    assert!(!bad.exists());
    // The previously saved file is untouched.
    assert_eq!(store::load_prefs(&path).unwrap(), prefs);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn token_metadata_is_single_source() {
    assert_eq!(TOKENS.len(), 45);
    assert!(spec("--tide-background").is_some());
    assert!(spec("--tide-nope").is_none());
    let scene = spec("--tide-scene").unwrap();
    assert_eq!(scene.enums.len(), 10);
    let material = spec("--tide-material").unwrap();
    assert_eq!(material.enums.len(), 5);
}
#[test]
fn every_builtin_theme_meets_wcag_on_its_fill_text_pairs() {
    use super::super::model::SceneId;
    use super::palette::{wcag_contrast, Palette};
    for scene in SceneId::ALL {
        let p = Palette::from_theme(&builtin(scene));
        // Primary text on panel and on the display well must be readable.
        assert!(
            wcag_contrast(p.panel, p.text) >= 4.5,
            "{scene:?} panel/text {:.2}",
            wcag_contrast(p.panel, p.text)
        );
        assert!(
            wcag_contrast(p.display, p.display_text) >= 4.5,
            "{scene:?} display/display_text {:.2}",
            wcag_contrast(p.display, p.display_text)
        );
        assert!(
            wcag_contrast(p.selection, p.selection_text) >= 4.5,
            "{scene:?} selection/selection_text {:.2}",
            wcag_contrast(p.selection, p.selection_text)
        );
        // Secondary well ink at least 3.0.
        assert!(
            wcag_contrast(p.display, p.display_muted) >= 3.0,
            "{scene:?} display/display_muted {:.2}",
            wcag_contrast(p.display, p.display_muted)
        );
    }
}

#[test]
fn silver_dark_well_gets_a_light_display_ink() {
    use super::super::model::SceneId;
    use super::palette::{wcag_contrast, Palette};
    let p = Palette::from_theme(&builtin(SceneId::SilverSignal));
    // The raw page text is dark-on-dark here; the derived ink must fix it.
    assert!(wcag_contrast(p.display, p.text) < 4.5);
    assert!(wcag_contrast(p.display, p.display_text) >= 4.5);
    assert_ne!(p.display_text, p.text);
}
