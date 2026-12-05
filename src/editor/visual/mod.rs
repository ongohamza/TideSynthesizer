//! Play visualizer: output observer, analysis worker, snapshot model and the
//! four shader styles. See `reference/VISUALIZER_SPEC.md`.

pub mod fixture;
pub mod notes;
pub mod analysis;
pub mod observer;
pub mod shader;
pub mod widget;

#[cfg(test)]
mod isolation_tests;
pub mod styles;
