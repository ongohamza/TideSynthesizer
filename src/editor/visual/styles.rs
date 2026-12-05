//! The four Play visualizer styles (VISUALIZER_SPEC "Rendering styles").
//!
//! All four share one analysis model (`VisualSnapshot`) and one bounded WGSL
//! shader with instanced/procedural shapes; the style selects a uniform branch.
//! Renderer-owned resources only: the pipeline is created once per primitive
//! type through the supplied Device/Queue, and `draw` uses the supplied
//! RenderPass. No CPU rebuild of particles per frame, no unbounded allocation.
//!
//! Quality ceilings (Eco 512 / Balanced 2048 / High 4096 decorative instances)
//! and reduced-motion are passed as uniforms; the shader clamps its instance
//! counts to the ceiling.

use super::analysis::{BANDS, VisualSnapshot};

/// The four appearance styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisualStyle {
    #[default]
    SpectralFlow,
    FragmentField,
    SignalLab,
    AuroraRings,
}

impl VisualStyle {
    #[allow(dead_code)]
    pub const ALL: [VisualStyle; 4] = [
        VisualStyle::SpectralFlow,
        VisualStyle::FragmentField,
        VisualStyle::SignalLab,
        VisualStyle::AuroraRings,
    ];

    #[allow(dead_code)]
    pub fn id(self) -> &'static str {
        match self {
            VisualStyle::SpectralFlow => "spectral-flow",
            VisualStyle::FragmentField => "fragment-field",
            VisualStyle::SignalLab => "signal-lab",
            VisualStyle::AuroraRings => "aurora-rings",
        }
    }

    #[allow(dead_code)]
    pub fn name(self) -> &'static str {
        match self {
            VisualStyle::SpectralFlow => "Spectral Flow",
            VisualStyle::FragmentField => "Fragment Field",
            VisualStyle::SignalLab => "Signal Lab",
            VisualStyle::AuroraRings => "Aurora Rings",
        }
    }

    pub fn from_id(id: &str) -> VisualStyle {
        match id {
            "fragment-field" => VisualStyle::FragmentField,
            "signal-lab" => VisualStyle::SignalLab,
            "aurora-rings" => VisualStyle::AuroraRings,
            _ => VisualStyle::SpectralFlow,
        }
    }

    /// Shader branch index.
    pub fn branch(self) -> u32 {
        match self {
            VisualStyle::SpectralFlow => 0,
            VisualStyle::FragmentField => 1,
            VisualStyle::SignalLab => 2,
            VisualStyle::AuroraRings => 3,
        }
    }
}

/// Per-frame uniform block uploaded once per draw (bounded, fixed size).
///
/// The layout mirrors the WGSL `Uniforms` struct exactly: WGSL aligns
/// `vec3<f32>` uniform members to 16 bytes, so the 14 leading scalars (ending
/// at offset 56) are followed by 8 bytes of padding to place `accent` at 64,
/// and each `vec3` is followed by 4 bytes of padding. Total size 192 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VisualUniforms {
    /// Seconds since editor open (wall clock for decorative motion only).
    pub time: f32,
    /// Style branch.
    pub style: u32,
    /// Instance ceiling for this quality mode.
    pub instance_ceiling: u32,
    /// Reduced motion: 1.0 removes fast movement/bloom pulses.
    pub reduced_motion: f32,
    /// Overall RMS (0..1-ish) drives brightness/energy.
    pub rms: f32,
    pub peak: f32,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub centroid: f32,
    pub correlation: f32,
    pub correlation_valid: f32,
    /// Source availability / stale fade.
    pub source_available: f32,
    pub invalid_source: f32,
    /// Aligns `accent` (vec3, 16-byte WGSL uniform alignment) to offset 64.
    _pad0: [f32; 2],
    /// Theme palette (linear-ish sRGB 0..1).
    pub accent: [f32; 3],
    _pad1: f32,
    pub mod_accent: [f32; 3],
    _pad2: f32,
    pub background: [f32; 3],
    _pad3: f32,
    pub text: [f32; 3],
    _pad4: f32,
    /// 128 band levels (dBFS, -90..0) packed as 4 per vec4 => 32 vec4.
    pub bands0: [f32; 4],
    pub bands1: [f32; 4],
    pub bands2: [f32; 4],
    pub bands3: [f32; 4],
}

impl VisualUniforms {
    pub fn from_snapshot(
        snap: &VisualSnapshot,
        style: VisualStyle,
        ceiling: u32,
        reduced_motion: bool,
        time: f32,
        palette: &super::super::theme::Palette,
    ) -> Self {
        let mut bands = [0.0f32; BANDS];
        bands.copy_from_slice(&snap.bands);
        // Pack 128 bands into 32 vec4 (4 bands each), normalized -90..0 -> 0..1.
        let pack = |start: usize| -> [f32; 4] {
            let mut v = [0.0f32; 4];
            for i in 0..4 {
                let db = bands[start + i].clamp(-90.0, 0.0);
                v[i] = (db + 90.0) / 90.0;
            }
            v
        };
        // Palette colors are packed 0xRRGGBBAA (see `parse_hex_color` and
        // `widgets::color`), so extract R/G/B from the high bytes.
        let rgb = |c: u32| -> [f32; 3] {
            [
                ((c >> 24) & 0xff) as f32 / 255.0,
                ((c >> 16) & 0xff) as f32 / 255.0,
                ((c >> 8) & 0xff) as f32 / 255.0,
            ]
        };
        Self {
            time,
            style: style.branch(),
            instance_ceiling: ceiling,
            reduced_motion: if reduced_motion { 1.0 } else { 0.0 },
            rms: snap.rms,
            peak: snap.peak,
            low: snap.low,
            mid: snap.mid,
            high: snap.high,
            centroid: snap.centroid,
            correlation: snap.correlation,
            correlation_valid: if snap.correlation_valid { 1.0 } else { 0.0 },
            source_available: if snap.source_available { 1.0 } else { 0.0 },
            invalid_source: if snap.invalid_source { 1.0 } else { 0.0 },
            _pad0: [0.0; 2],
            accent: rgb(palette.accent),
            _pad1: 0.0,
            mod_accent: rgb(palette.mod_accent),
            _pad2: 0.0,
            background: rgb(palette.background),
            _pad3: 0.0,
            text: rgb(palette.text),
            _pad4: 0.0,
            bands0: pack(0),
            bands1: pack(4),
            bands2: pack(8),
            bands3: pack(12),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_ids_and_branches_are_stable() {
        assert_eq!(VisualStyle::ALL.len(), 4);
        for s in VisualStyle::ALL {
            assert_eq!(VisualStyle::from_id(s.id()), s);
        }
        let mut branches = [false; 4];
        for s in VisualStyle::ALL {
            let b = s.branch() as usize;
            assert!(!branches[b], "branch collision");
            branches[b] = true;
        }
    }

    #[test]
    fn uniforms_pack_bands_and_palette() {
        let mut snap = VisualSnapshot::blank(1);
        snap.bands[0] = 0.0;
        snap.bands[1] = -90.0;
        snap.rms = 0.5;
        let palette = super::super::super::theme::Palette::midnight();
        let u = VisualUniforms::from_snapshot(
            &snap,
            VisualStyle::SpectralFlow,
            2048,
            false,
            1.0,
            &palette,
        );
        assert_eq!(u.style, 0);
        assert_eq!(u.instance_ceiling, 2048);
        assert_eq!(u.reduced_motion, 0.0);
        assert!((u.bands0[0] - 1.0).abs() < 1e-6);
        assert!(u.bands0[1].abs() < 1e-6);
        assert!(u.accent[0] > 0.0);
    }
}
