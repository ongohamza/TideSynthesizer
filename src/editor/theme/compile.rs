//! Typed theme compiler: strict Lightning CSS parse + semantic validation.
//!
//! One top-level `:root` rule, custom-property declarations only, no recovery,
//! no duplicates, no `!important`, no functions/URLs, bounded input. Accepted
//! values are copied into an owned immutable [`CompiledTheme`]; optional tokens
//! resolve from the declared scene's built-in, never from a previous theme.

use super::super::model::SceneId;
use super::tokens::{self, Kind, TokenSpec, TOKENS};
use lightningcss::declaration::DeclarationBlock;
use lightningcss::printer::PrinterOptions;
use lightningcss::properties::custom::{CustomPropertyName, Token, TokenOrValue};
use lightningcss::properties::Property;
use lightningcss::rules::CssRule;
use lightningcss::stylesheet::{ParserFlags, ParserOptions, StyleSheet};
use std::sync::OnceLock;

pub const MAX_UTF8_BYTES: usize = 64 * 1024;
pub const MAX_DECLARATIONS: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub struct ThemeError {
    pub message: String,
}

impl ThemeError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ThemeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

/// One resolved token value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TokVal {
    Color(u32),
    Px(f32),
    Interval(f32),
    Enum(u8),
    Font(u8),
}

/// An owned, immutable compiled theme: all 45 tokens resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledTheme {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub scene: SceneId,
    pub color: [u32; tokens::N_COLOR],
    pub px: [f32; tokens::N_PX],
    pub interval: [f32; tokens::N_INTERVAL],
    pub enumer: [u8; tokens::N_ENUM],
    pub font: [u8; tokens::N_FONT],
    /// Number of declarations present in the source (45 for complete themes).
    pub source_declarations: usize,
}

impl CompiledTheme {
    #[allow(dead_code)]
    pub fn declared_count(&self) -> usize {
        self.source_declarations
    }
    #[allow(dead_code)]
    pub fn name(&self) -> &str {
        &self.name
    }
    #[allow(dead_code)]
    pub fn accent(&self) -> u32 {
        self.color[tokens::IDX_COLOR_ACCENT]
    }
    #[allow(dead_code)]
    pub fn panel(&self) -> u32 {
        self.color[tokens::IDX_COLOR_PANEL]
    }
    #[allow(dead_code)]
    pub fn knob_diameter(&self) -> f32 {
        self.px[tokens::IDX_PX_KNOB_DIAMETER]
    }
    pub fn value(&self, index: usize) -> TokVal {
        let spec = &TOKENS[index];
        match spec.kind {
            Kind::Color => TokVal::Color(self.color[color_index(index)]),
            Kind::Px => TokVal::Px(self.px[px_index(index)]),
            Kind::UnitInterval => TokVal::Interval(self.interval[iv_index(index)]),
            Kind::EnumIdent => TokVal::Enum(self.enumer[enum_index(index)]),
            Kind::QuotedEnum => TokVal::Font(self.font[font_index(index)]),
            Kind::Meta => TokVal::Px(0.0),
        }
    }
    pub fn set(&mut self, index: usize, value: TokVal) {
        let spec = &TOKENS[index];
        match (spec.kind, value) {
            (Kind::Color, TokVal::Color(c)) => self.color[color_index(index)] = c,
            (Kind::Px, TokVal::Px(p)) => self.px[px_index(index)] = p,
            (Kind::UnitInterval, TokVal::Interval(i)) => self.interval[iv_index(index)] = i,
            (Kind::EnumIdent, TokVal::Enum(e)) => self.enumer[enum_index(index)] = e,
            (Kind::QuotedEnum, TokVal::Font(f)) => self.font[font_index(index)] = f,
            _ => {}
        }
    }
}

fn color_index(token_index: usize) -> usize {
    token_index - 4
}
fn px_index(token_index: usize) -> usize {
    token_index - 22
}
fn iv_index(token_index: usize) -> usize {
    token_index - 36
}
fn enum_index(token_index: usize) -> usize {
    token_index - 39
}
fn font_index(token_index: usize) -> usize {
    token_index - 43
}

/// The bundled built-in theme for a scene.
pub fn builtin(scene: SceneId) -> CompiledTheme {
    static CACHE: OnceLock<Vec<CompiledTheme>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        SceneId::ALL
            .iter()
            .map(|s| {
                let source = builtin_source(*s);
                // No defaults here: the built-in file must declare every token,
                // and this path never re-enters `builtin` (no OnceLock re-entry).
                let sheet = parse_source(source)
                    .unwrap_or_else(|e| panic!("built-in theme {} is invalid: {e}", s.id()));
                let block = root_block(&sheet)
                    .unwrap_or_else(|e| panic!("built-in theme {} is invalid: {e}", s.id()));
                compile_with_block(block, None)
                    .unwrap_or_else(|e| panic!("built-in theme {} is invalid: {e}", s.id()))
            })
            .collect()
    });
    cache
        .iter()
        .find(|t| t.scene == scene)
        .cloned()
        .expect("every scene has a built-in theme")
}

/// The bundled built-in CSS source for a scene (the starter file, verbatim).
pub fn builtin_source(scene: SceneId) -> &'static str {
    match scene {
        SceneId::GraphiteStudio => include_str!("builtin/graphite-studio.css"),
        SceneId::IvoryConsole => include_str!("builtin/ivory-console.css"),
        SceneId::MidnightMatrix => include_str!("builtin/midnight-matrix.css"),
        SceneId::AmberInstrument => include_str!("builtin/amber-instrument.css"),
        SceneId::PolarPrecision => include_str!("builtin/polar-precision.css"),
        SceneId::DeepCurrent => include_str!("builtin/deep-current.css"),
        SceneId::CopperRack => include_str!("builtin/copper-rack.css"),
        SceneId::VioletPerformance => include_str!("builtin/violet-performance.css"),
        SceneId::SlateWorkbench => include_str!("builtin/slate-workbench.css"),
        SceneId::SilverSignal => include_str!("builtin/silver-signal.css"),
    }
}

/// Compile a theme source. Optional tokens resolve from the declared scene's
/// built-in, never from a previously active theme.
pub fn compile(source: &str) -> Result<CompiledTheme, ThemeError> {
    let sheet = parse_source(source)?;
    let block = root_block(&sheet)?;
    let (_version, _id, _name, scene) = extract_meta(block)?;
    let built = builtin(scene);
    compile_with_block(block, Some(&built))
}

/// Bounded structural parse: size limit, strict Lightning CSS parse, one
/// top-level `:root` style rule, no `!important`, declaration count limit.
fn parse_source<'a>(source: &'a str) -> Result<StyleSheet<'a>, ThemeError> {
    if source.len() > MAX_UTF8_BYTES {
        return Err(ThemeError::new(format!(
            "theme exceeds the {MAX_UTF8_BYTES} byte limit ({} bytes)",
            source.len()
        )));
    }
    let options = ParserOptions {
        filename: "tide-theme.css".into(),
        css_modules: None,
        source_index: 0,
        error_recovery: false,
        warnings: None,
        flags: ParserFlags::empty(),
    };
    StyleSheet::parse(source, options)
        .map_err(|e| ThemeError::new(format!("syntax error: {e}")))
}

/// The single `:root` declaration block, with selector/important/count checks.
fn root_block<'a, 'b>(sheet: &'b StyleSheet<'a>) -> Result<&'b DeclarationBlock<'a>, ThemeError> {
    let rules = &sheet.rules.0;
    if rules.len() != 1 {
        return Err(ThemeError::new(format!(
            "expected exactly one top-level :root rule, found {}",
            rules.len()
        )));
    }
    let CssRule::Style(style) = &rules[0] else {
        return Err(ThemeError::new(
            "only a single top-level :root style rule is allowed (no at-rules, nesting or other rules)",
        ));
    };
    if style.selectors.0.len() != 1 {
        return Err(ThemeError::new(
            "grouped or multiple selectors are not allowed",
        ));
    }
    // The selector must serialize to exactly `:root`. parcel's Selector keeps
    // its components private, so verify through the library's own serialization:
    // a grouped or foreign selector would print a different prefix.
    let printed = sheet
        .to_css(PrinterOptions::default())
        .map_err(|e| ThemeError::new(format!("selector serialization failed: {e}")))?;
    if !printed.code.starts_with(":root {") && !printed.code.starts_with(":root{") {
        return Err(ThemeError::new(
            "the selector must be exactly :root",
        ));
    }
    let block: &DeclarationBlock = &style.declarations;
    if !block.important_declarations.is_empty() {
        return Err(ThemeError::new(
            "!important declarations are not allowed",
        ));
    }
    if block.declarations.len() > MAX_DECLARATIONS {
        return Err(ThemeError::new(format!(
            "more than {MAX_DECLARATIONS} declarations"
        )));
    }
    Ok(block)
}

/// Resolve a validated block into an owned theme. `defaults` supplies missing
/// optionals; `None` (the built-in path) requires a complete file.
fn compile_with_block(
    block: &DeclarationBlock,
    defaults: Option<&CompiledTheme>,
) -> Result<CompiledTheme, ThemeError> {
    let (version, id, name, scene) = extract_meta(block)?;
    let declared = collect_declared(block)?;
    let mut theme = CompiledTheme {
        version,
        id,
        name,
        scene,
        color: [0; tokens::N_COLOR],
        px: [0.0; tokens::N_PX],
        interval: [0.0; tokens::N_INTERVAL],
        enumer: [0; tokens::N_ENUM],
        font: [0; tokens::N_FONT],
        source_declarations: block.declarations.len(),
    };
    for (index, value) in declared.into_iter().enumerate() {
        let spec = &TOKENS[index];
        if spec.required {
            continue;
        }
        match value {
            Some(value) => theme.set(index, value),
            None => match defaults {
                Some(defaults) => theme.set(index, defaults.value(index)),
                None => {
                    return Err(ThemeError::new(format!(
                        "built-in theme is incomplete: missing {}",
                        spec.name
                    )))
                }
            },
        }
    }
    Ok(theme)
}

fn collect_declared(block: &DeclarationBlock) -> Result<Vec<Option<TokVal>>, ThemeError> {
    let mut declared: Vec<Option<TokVal>> = (0..TOKENS.len()).map(|_| None).collect();
    let mut seen: Vec<usize> = Vec::new();
    for property in &block.declarations {
        let Property::Custom(custom) = property else {
            return Err(ThemeError::new(
                "ordinary CSS properties are not allowed; only --tide-* custom properties",
            ));
        };
        let name = match &custom.name {
            CustomPropertyName::Custom(dashed) => dashed.0.to_string(),
            CustomPropertyName::Unknown(ident) => {
                return Err(ThemeError::new(format!(
                    "unknown property `{ident}`"
                )))
            }
        };
        let Some(spec_index) = tokens::index_of(&name) else {
            return Err(ThemeError::new(format!(
                "unknown token `{name}`"
            )));
        };
        if seen.contains(&spec_index) {
            return Err(ThemeError::new(format!(
                "duplicate declaration `{name}`"
            )));
        }
        seen.push(spec_index);
        let spec = &TOKENS[spec_index];
        let value = extract_value(spec, &custom.value.0)?;
        declared[spec_index] = Some(value);
    }
    Ok(declared)
}

fn extract_meta(
    block: &DeclarationBlock,
) -> Result<(u32, String, String, SceneId), ThemeError> {
    let mut version: Option<u32> = None;
    let mut id: Option<String> = None;
    let mut name: Option<String> = None;
    let mut scene: Option<SceneId> = None;
    for property in &block.declarations {
        let Property::Custom(custom) = property else {
            continue;
        };
        let name_str = match &custom.name {
            CustomPropertyName::Custom(dashed) => dashed.0.to_string(),
            CustomPropertyName::Unknown(_) => continue,
        };
        let tokens = &custom.value.0;
        let single = single_token(tokens)?;
        match name_str.as_str() {
            "--tide-theme-version" => match single {
                Some(TokenOrValue::Token(Token::Number { value, .. }))
                    if value.is_finite() && (*value - 1.0).abs() < f32::EPSILON =>
                {
                    version = Some(1)
                }
                _ => return Err(ThemeError::new("--tide-theme-version must be 1")),
            },
            "--tide-theme-id" => {
                if let Some(TokenOrValue::Token(Token::Ident(ident))) = single {
                    let ident = ident.to_string();
                    if valid_id(&ident) {
                        id = Some(ident);
                    } else {
                        return Err(ThemeError::new(format!(
                            "--tide-theme-id `{ident}` must match ^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$ (max 64)"
                        )));
                    }
                } else if single.is_some() {
                    return Err(ThemeError::new(
                        "--tide-theme-id must be an unquoted lowercase identifier",
                    ));
                }
            }
            "--tide-theme-name" => {
                if let Some(TokenOrValue::Token(Token::String(s))) = single {
                    let s = s.to_string();
                    if !s.is_empty() && s.chars().count() <= 96 && s.chars().all(|c| !c.is_control())
                    {
                        name = Some(s);
                    } else {
                        return Err(ThemeError::new(
                            "--tide-theme-name must be a nonempty quoted string (max 96 chars, no control characters)",
                        ));
                    }
                }
            }
            "--tide-scene" => {
                if let Some(TokenOrValue::Token(Token::Ident(ident))) = single {
                    let ident = ident.to_string();
                    scene = SceneId::ALL
                        .iter()
                        .copied()
                        .find(|s| s.id() == ident);
                    if scene.is_none() {
                        return Err(ThemeError::new(format!(
                            "--tide-scene `{ident}` is not one of the ten scene identifiers"
                        )));
                    }
                }
            }
            _ => {}
        }
    }
    let version = version.ok_or_else(|| ThemeError::new("missing required --tide-theme-version"))?;
    let id = id.ok_or_else(|| ThemeError::new("missing required --tide-theme-id"))?;
    let name = name.ok_or_else(|| ThemeError::new("missing required --tide-theme-name"))?;
    let scene = scene.ok_or_else(|| ThemeError::new("missing required --tide-scene"))?;
    Ok((version, id, name, scene))
}

fn single_token<'a>(
    list: &'a [TokenOrValue<'a>],
) -> Result<Option<&'a TokenOrValue<'a>>, ThemeError> {
    let mut kept: Option<&TokenOrValue> = None;
    for item in list {
        match item {
            TokenOrValue::Token(Token::WhiteSpace(_)) | TokenOrValue::Token(Token::Comment(_)) => {}
            other => {
                if kept.is_some() {
                    return Err(ThemeError::new(
                        "value must be a single token (functions, var()/url() and multi-token values are not allowed)",
                    ));
                }
                kept = Some(other);
            }
        }
    }
    Ok(kept)
}

fn extract_value(spec: &TokenSpec, list: &[TokenOrValue<'_>]) -> Result<TokVal, ThemeError> {
    let single = single_token(list)?
        .ok_or_else(|| ThemeError::new(format!("{} has no value", spec.name)))?;
    match spec.kind {
        Kind::Color => match single {
            TokenOrValue::Color(lightningcss::values::color::CssColor::RGBA(rgba)) => {
                Ok(TokVal::Color(
                    ((rgba.red as u32) << 24)
                        | ((rgba.green as u32) << 16)
                        | ((rgba.blue as u32) << 8)
                        | rgba.alpha as u32,
                ))
            }
            TokenOrValue::Token(Token::Hash(hex)) => {
                let hex = hex.to_string();
                parse_hex_color(&hex)
                    .map(TokVal::Color)
                    .ok_or_else(|| {
                        ThemeError::new(format!(
                            "{} must be #RRGGBB or #RRGGBBAA, got `#{hex}`",
                            spec.name
                        ))
                    })
            }
            other => Err(ThemeError::new(format!(
                "{} must be a hex color, got {other:?}",
                spec.name
            ))),
        },
        Kind::Px => {
            let value = match single {
                TokenOrValue::Length(lightningcss::values::length::LengthValue::Px(v)) => *v,
                TokenOrValue::Token(Token::Dimension { unit, value, .. })
                    if unit.as_ref() == "px" =>
                {
                    *value
                }
                other => {
                    return Err(ThemeError::new(format!(
                        "{} must be a px length, got {other:?}",
                        spec.name
                    )))
                }
            };
            if !value.is_finite() || value < spec.min || value > spec.max {
                return Err(ThemeError::new(format!(
                    "{} must be between {} and {} px, got {value}px",
                    spec.name, spec.min, spec.max
                )));
            }
            Ok(TokVal::Px(value))
        }
        Kind::UnitInterval => match single {
            TokenOrValue::Token(Token::Number { value, .. }) => {
                let value = *value;
                if !value.is_finite() || value < 0.0 || value > 1.0 {
                    return Err(ThemeError::new(format!(
                        "{} must be within [0, 1], got {value}",
                        spec.name
                    )));
                }
                Ok(TokVal::Interval(value))
            }
            other => Err(ThemeError::new(format!(
                "{} must be a number within [0, 1], got {other:?}",
                spec.name
            ))),
        },
        Kind::EnumIdent => match single {
            TokenOrValue::Token(Token::Ident(ident)) => {
                let ident = ident.to_string();
                spec.enums
                    .iter()
                    .position(|e| *e == ident)
                    .map(|p| TokVal::Enum(p as u8))
                    .ok_or_else(|| {
                        ThemeError::new(format!(
                            "{} must be one of {:?}, got `{ident}`",
                            spec.name, spec.enums
                        ))
                    })
            }
            other => Err(ThemeError::new(format!(
                "{} must be an identifier, got {other:?}",
                spec.name
            ))),
        },
        Kind::QuotedEnum => match single {
            TokenOrValue::Token(Token::String(s)) => {
                let s = s.to_string();
                spec.enums
                    .iter()
                    .position(|e| *e == s)
                    .map(|p| TokVal::Font(p as u8))
                    .ok_or_else(|| {
                        ThemeError::new(format!(
                            "{} must be one of {:?}, got `{s}`",
                            spec.name, spec.enums
                        ))
                    })
            }
            other => Err(ThemeError::new(format!(
                "{} must be a quoted string, got {other:?}",
                spec.name
            ))),
        },
        Kind::Meta => match single {
            TokenOrValue::Token(Token::Number { value, .. })
                if (*value - 1.0).abs() < f32::EPSILON =>
            {
                Ok(TokVal::Px(1.0))
            }
            TokenOrValue::Token(Token::Ident(ident)) => Ok(TokVal::Enum(
                spec.enums
                    .iter()
                    .position(|e| *e == ident.to_string())
                    .unwrap_or(0) as u8,
            )),
            TokenOrValue::Token(Token::String(_)) => Ok(TokVal::Font(0)),
            other => Err(ThemeError::new(format!(
                "{} has an unsupported value {other:?}",
                spec.name
            ))),
        },
    }
}

fn valid_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 64 {
        return false;
    }
    let bytes = id.as_bytes();
    if !bytes[0].is_ascii_lowercase() {
        return false;
    }
    let mut prev_dash = false;
    for b in &bytes[1..] {
        let ok = b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-';
        if !ok {
            return false;
        }
        if *b == b'-' {
            if prev_dash {
                return false;
            }
            prev_dash = true;
        } else {
            prev_dash = false;
        }
    }
    !prev_dash
}

fn parse_hex_color(hex: &str) -> Option<u32> {
    let bytes = hex.as_bytes();
    let digits = match bytes.len() {
        6 | 8 => bytes,
        _ => return None,
    };
    let mut value: u32 = 0;
    for b in digits {
        let d = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => return None,
        };
        value = value * 16 + d as u32;
    }
    Some(if bytes.len() == 6 {
        (value << 8) | 0xff
    } else {
        value
    })
}