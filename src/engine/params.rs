//! Typed parameter registry (Prompt 05).
//!
//! Single source of truth for parameter identity / type / physical range /
//! default / unit, keyed by the stable serialized ID. The existing 30 host IDs
//! and their ranges/defaults are preserved exactly (source facts); new IDs are
//! added only as their functionality exists. GUI readouts and (later) gestures
//! resolve through this registry instead of render order or static catalog
//! values. No GUI gesture is enabled here (P04 wrapper blocker gates bulk
//! controls); this is the engine-side typed contract.

/// Physical domain of a scalar parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Domain {
    /// Linear physical range.
    Linear { min: f32, max: f32 },
    /// Integer stepped range.
    Int { min: i32, max: i32 },
    /// Boolean.
    Bool,
    /// Enumerated (index domain 0..count-1).
    Enum { count: u32 },
}

/// A typed parameter descriptor.
#[derive(Debug, Clone, Copy)]
pub struct ParamDesc {
    pub id: &'static str,
    pub host_id: u32,
    pub name: &'static str,
    pub unit: &'static str,
    pub domain: Domain,
    pub default: f32,
}

/// The original 30 host parameters (IDs/ranges/defaults are source facts).
pub const ORIGINAL_30: [ParamDesc; 30] = [
    ParamDesc { id: "shape", host_id: 109399969, name: "Wavetable position", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 0.5 },
    ParamDesc { id: "attack", host_id: 740224584, name: "Attack", unit: " ms", domain: Domain::Linear { min: 1., max: 500. }, default: 12. },
    ParamDesc { id: "release", host_id: 1090594823, name: "Release", unit: " ms", domain: Domain::Linear { min: 5., max: 1500. }, default: 180. },
    ParamDesc { id: "tone", host_id: 3565938, name: "Low-pass cutoff", unit: " Hz", domain: Domain::Linear { min: 80., max: 18000. }, default: 6000. },
    ParamDesc { id: "level", host_id: 102865796, name: "Master level", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 0.6 },
    ParamDesc { id: "env_decay", host_id: 732782056, name: "Decay", unit: " ms", domain: Domain::Linear { min: 0., max: 2000. }, default: 0. },
    ParamDesc { id: "env_sustain", host_id: 729961681, name: "Sustain", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 1. },
    ParamDesc { id: "filter_mode", host_id: 1257345546, name: "Filter mode", unit: "", domain: Domain::Enum { count: 23 }, default: 0. },
    ParamDesc { id: "filter_resonance", host_id: 530470983, name: "Filter resonance", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 0. },
    ParamDesc { id: "filter_drive", host_id: 314789379, name: "Filter drive", unit: " dB", domain: Domain::Linear { min: 0., max: 24. }, default: 0. },
    ParamDesc { id: "filter_mix", host_id: 594748693, name: "Filter mix", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 1. },
    ParamDesc { id: "lfo_on", host_id: 1042065449, name: "LFO on", unit: "", domain: Domain::Bool, default: 0. },
    ParamDesc { id: "lfo_shape", host_id: 151787799, name: "LFO shape", unit: "", domain: Domain::Enum { count: 5 }, default: 0. },
    ParamDesc { id: "lfo_hz", host_id: 1042065244, name: "LFO rate", unit: " Hz", domain: Domain::Linear { min: 0.01, max: 20. }, default: 1. },
    ParamDesc { id: "lfo_phase", host_id: 149017329, name: "LFO phase", unit: " deg", domain: Domain::Linear { min: 0., max: 360. }, default: 0. },
    ParamDesc { id: "lfo_smooth", host_id: 415488760, name: "LFO smooth", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 0. },
    ParamDesc { id: "a_on", host_id: 2984573, name: "Osc A on", unit: "", domain: Domain::Bool, default: 1. },
    ParamDesc { id: "a_oct", host_id: 92521538, name: "Osc A octave", unit: " oct", domain: Domain::Int { min: -2, max: 2 }, default: 0. },
    ParamDesc { id: "a_semi", host_id: 720805004, name: "Osc A semitone", unit: " semi", domain: Domain::Int { min: -12, max: 12 }, default: 0. },
    ParamDesc { id: "a_fine", host_id: 720421592, name: "Osc A fine", unit: " cents", domain: Domain::Linear { min: -100., max: 100. }, default: 0. },
    ParamDesc { id: "a_warp", host_id: 720920486, name: "Osc A warp", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 0. },
    ParamDesc { id: "a_uni", host_id: 92527634, name: "Osc A unison", unit: "", domain: Domain::Int { min: 1, max: 8 }, default: 1. },
    ParamDesc { id: "a_gain", host_id: 720443549, name: "Osc A gain", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 1. },
    ParamDesc { id: "b_on", host_id: 3014364, name: "Osc B on", unit: "", domain: Domain::Bool, default: 0. },
    ParamDesc { id: "b_oct", host_id: 93445059, name: "Osc B octave", unit: " oct", domain: Domain::Int { min: -2, max: 2 }, default: 0. },
    ParamDesc { id: "b_semi", host_id: 749434155, name: "B semitone", unit: " semi", domain: Domain::Int { min: -12, max: 12 }, default: 0. },
    ParamDesc { id: "b_fine", host_id: 749050743, name: "Osc B fine", unit: " cents", domain: Domain::Linear { min: -100., max: 100. }, default: 0. },
    ParamDesc { id: "b_warp", host_id: 749549637, name: "Osc B warp", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 0. },
    ParamDesc { id: "b_uni", host_id: 93451155, name: "Osc B unison", unit: "", domain: Domain::Int { min: 1, max: 8 }, default: 1. },
    ParamDesc { id: "b_gain", host_id: 749072700, name: "Osc B gain", unit: "", domain: Domain::Linear { min: 0., max: 1. }, default: 1. },
];

/// Look up a descriptor by stable serialized ID.
pub fn lookup(id: &str) -> Option<&'static ParamDesc> {
    ORIGINAL_30.iter().find(|p| p.id == id)
}

/// Normalize a physical value to 0..1 for its domain (host-facing conversion).
pub fn normalize(d: &ParamDesc, physical: f32) -> f32 {
    match d.domain {
        Domain::Linear { min, max } => ((physical - min) / (max - min)).clamp(0., 1.),
        Domain::Int { min, max } => ((physical as i32 - min) as f32 / (max - min) as f32).clamp(0., 1.),
        Domain::Bool => physical.clamp(0., 1.),
        Domain::Enum { count } => (physical / (count as f32 - 1.)).clamp(0., 1.),
    }
}

/// Denormalize a host 0..1 value to the physical domain.
pub fn denormalize(d: &ParamDesc, norm: f32) -> f32 {
    let n = norm.clamp(0., 1.);
    match d.domain {
        Domain::Linear { min, max } => min + n * (max - min),
        Domain::Int { min, max } => (min as f32 + n * (max - min) as f32).round(),
        Domain::Bool => n,
        Domain::Enum { count } => (n * (count as f32 - 1.)).round(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_original_ids_preserved() {
        assert_eq!(ORIGINAL_30.len(), 30);
        assert_eq!(lookup("shape").unwrap().host_id, 109399969);
        assert_eq!(lookup("level").unwrap().host_id, 102865796);
        assert_eq!(lookup("tone").unwrap().host_id, 3565938);
        // tone stays cutoff, level stays master (never reused for macros/gain).
        assert_eq!(lookup("tone").unwrap().name, "Low-pass cutoff");
        assert_eq!(lookup("level").unwrap().name, "Master level");
    }

    #[test]
    fn normalize_denormalize_roundtrip() {
        for p in ORIGINAL_30.iter() {
            let mid = denormalize(p, 0.5);
            let back = normalize(p, mid);
            // Stepped domains quantize: allow half a step of roundtrip error.
            let tol = match p.domain {
                Domain::Int { min, max } => 0.5 / (max - min) as f32 + 1e-3,
                Domain::Enum { count } => 0.5 / (count as f32 - 1.) + 1e-3,
                _ => 0.02,
            };
            assert!((back - 0.5).abs() < tol, "{} roundtrip {}", p.id, back);
        }
    }
}