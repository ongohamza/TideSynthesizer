//! Theme system: typed token metadata, strict Lightning CSS compiler,
//! canonical exporter, palette derivation and bounded atomic persistence.

pub mod compile;
pub mod export;
pub mod palette;
pub mod store;
pub mod tokens;

#[cfg(test)]
mod tests;

pub use compile::{CompiledTheme, builtin, compile};
#[allow(unused_imports)]
pub use export::to_css;
pub use palette::Palette;
#[allow(unused_imports)]
pub use store::AppearancePrefs;