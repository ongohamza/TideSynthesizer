//! Canonical theme export.
//!
//! Emits all 45 resolved properties in schema order. Colors are formatted from
//! validated RGBA bytes as exactly `#RRGGBB` / `#RRGGBBAA`; strings use the
//! library's own token serialization/escaping. No post-export optimization is
//! run, so the spelling survives a re-parse under the same strict loader.

use super::compile::CompiledTheme;
use super::tokens::{self, Kind, TOKENS};
use lightningcss::printer::PrinterOptions;
use lightningcss::properties::custom::Token;
use lightningcss::traits::ToCss;
use lightningcss::values::string::CowArcStr;

pub fn to_css(theme: &CompiledTheme) -> String {
    let mut out = String::from(":root {\n");
    for (index, spec) in TOKENS.iter().enumerate() {
        out.push_str("  ");
        out.push_str(spec.name);
        out.push_str(": ");
        out.push_str(&render(theme, index, spec));
        out.push_str(";\n");
    }
    out.push_str("}\n");
    out
}

fn render(theme: &CompiledTheme, index: usize, spec: &tokens::TokenSpec) -> String {
    match spec.kind {
        Kind::Meta => match spec.name {
            "--tide-theme-version" => "1".to_string(),
            "--tide-theme-id" => theme.id.clone(),
            "--tide-theme-name" => escape_string(&theme.name),
            "--tide-scene" => theme.scene.id().to_string(),
            _ => String::new(),
        },
        Kind::Color => format_hex(theme.color[index - 4]),
        Kind::Px => format_px(theme.px[index - 22]),
        Kind::UnitInterval => format_num(theme.interval[index - 36]),
        Kind::EnumIdent => spec
            .enums
            .get(theme.enumer[index - 39] as usize)
            .copied()
            .unwrap_or("flat")
            .to_string(),
        Kind::QuotedEnum => escape_string(
            spec.enums
                .get(theme.font[index - 43] as usize)
                .copied()
                .unwrap_or("Barlow"),
        ),
    }
}

fn format_hex(value: u32) -> String {
    let r = (value >> 24) & 0xff;
    let g = (value >> 16) & 0xff;
    let b = (value >> 8) & 0xff;
    let a = value & 0xff;
    if a == 0xff {
        format!("#{:02X}{:02X}{:02X}", r, g, b)
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", r, g, b, a)
    }
}

fn format_px(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{}px", value as i64)
    } else {
        format!("{}px", value)
    }
}

fn format_num(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{}", value)
    }
}

/// Library string escaping (cssparser quoted-string serialization).
fn escape_string(value: &str) -> String {
    let token = Token::String(CowArcStr::from(value.to_string()));
    token
        .to_css_string(PrinterOptions::default())
        .unwrap_or_else(|_| format!("\"{value}\""))
}