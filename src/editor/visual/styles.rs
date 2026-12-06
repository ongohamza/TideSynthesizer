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
/// Layout map (mirrors the WGSL `Uniforms` struct exactly; WGSL aligns vec3 to
/// 16 bytes and uniform arrays of vec4 have stride 16):
///   0..64    16 scalars (time..aspect)
///   64/80/96/112  accent / mod_accent / background / text (vec3 + 4 pad each)
///   128..640 bands: 128 log-band levels, 4 per vec4 => 32 vec4
///   640..1152 scope: 128 mono waveform points, 4 per vec4 => 32 vec4
/// Total 1152 bytes. Tune the layout here AND in shader.rs together.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VisualUniforms {
    /// Seconds since editor open (wall clock for decorative motion only).
    pub time: f32,
    /// Style branch.
    pub style: u32,
    /// Instance ceiling for this quality mode (a ceiling, not a minimum).
    pub instance_ceiling: u32,
    /// Reduced motion: 1.0 removes fast movement/bloom pulses.
    pub reduced_motion: f32,
    /// Overall RMS (0..1-ish) drives brightness/energy.
    pub rms: f32,
    pub peak: f32,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    /// Spectral centroid in Hz (normalize in-shader for color balance).
    pub centroid: f32,
    pub correlation: f32,
    pub correlation_valid: f32,
    /// Source availability / stale fade.
    pub source_available: f32,
    pub invalid_source: f32,
    /// Animation pause: 1.0 freezes decorative phase, levels stay live.
    pub paused: f32,
    /// Element width/height, injected by the pipeline from its bounds so
    /// rings stay circular on wide viewports.
    pub aspect: f32,
    /// Theme palette in LINEAR light (sRGB-decoded): the wgpu surface is
    /// Rgba8UnormSrgb, so shader output is treated as linear and encoded on
    /// write. Feeding sRGB bytes here washes dark themes out and clips light
    /// themes to white.
    pub accent: [f32; 3],
    _pad1: f32,
    pub mod_accent: [f32; 3],
    _pad2: f32,
    pub background: [f32; 3],
    _pad3: f32,
    pub text: [f32; 3],
    _pad4: f32,
    /// All 128 band levels (dBFS -90..0 normalized to 0..1), 4 per vec4.
    pub bands: [[f32; 4]; 32],
    /// 128 real mono waveform points (-1..1), stride-2 from the 256 L/R scope.
    pub scope: [[f32; 4]; 32],
}

// Layout guards: keep Rust and WGSL in lockstep.
const _: () = assert!(std::mem::size_of::<VisualUniforms>() == 1152);
const _: () = assert!(std::mem::offset_of!(VisualUniforms, accent) == 64);
const _: () = assert!(std::mem::offset_of!(VisualUniforms, bands) == 128);
const _: () = assert!(std::mem::offset_of!(VisualUniforms, scope) == 640);

/// sRGB transfer function -> linear light (inverse of the framebuffer encode).
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

impl VisualUniforms {
    pub fn from_snapshot(
        snap: &VisualSnapshot,
        style: VisualStyle,
        ceiling: u32,
        reduced_motion: bool,
        paused: bool,
        time: f32,
        palette: &super::super::theme::Palette,
    ) -> Self {
        // Pack ALL 128 bands into 32 vec4, normalized -90..0 dBFS -> 0..1.
        // (Uploading only the first 16 froze every style above ~45 Hz.)
        let mut bands = [[0.0f32; 4]; 32];
        for q in 0..BANDS / 4 {
            for i in 0..4 {
                let db = snap.bands[q * 4 + i].clamp(-90.0, 0.0);
                bands[q][i] = (db + 90.0) / 90.0;
            }
        }
        // Pack 128 real mono waveform points (stride-2 over the 256 L/R scope).
        let mut scope = [[0.0f32; 4]; 32];
        for k in 0..BANDS {
            let j = k * 2;
            let mono = (snap.scope[j * 2] + snap.scope[j * 2 + 1]) * 0.5;
            scope[k / 4][k % 4] = mono.clamp(-1.0, 1.0);
        }
        // Palette colors are packed 0xRRGGBBAA; extract sRGB bytes then decode
        // to linear light for the sRGB framebuffer.
        let rgb = |c: u32| -> [f32; 3] {
            [
                srgb_to_linear(((c >> 24) & 0xff) as f32 / 255.0),
                srgb_to_linear(((c >> 16) & 0xff) as f32 / 255.0),
                srgb_to_linear(((c >> 8) & 0xff) as f32 / 255.0),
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
            paused: if paused { 1.0 } else { 0.0 },
            aspect: 1.0, // overwritten by VisualPipeline::prepare from bounds
            accent: rgb(palette.accent),
            _pad1: 0.0,
            mod_accent: rgb(palette.mod_accent),
            _pad2: 0.0,
            background: rgb(palette.background),
            _pad3: 0.0,
            text: rgb(palette.text),
            _pad4: 0.0,
            bands,
            scope,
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
        snap.bands[127] = 0.0; // the top band must reach the GPU too
        snap.scope[0] = 0.5;
        snap.scope[1] = 0.5;
        snap.rms = 0.5;
        let palette = super::super::super::theme::Palette::midnight();
        let u = VisualUniforms::from_snapshot(
            &snap,
            VisualStyle::SpectralFlow,
            2048,
            false,
            false,
            1.0,
            &palette,
        );
        assert_eq!(u.style, 0);
        assert_eq!(u.instance_ceiling, 2048);
        assert_eq!(u.reduced_motion, 0.0);
        assert!((u.bands[0][0] - 1.0).abs() < 1e-6);
        assert!(u.bands[0][1].abs() < 1e-6);
        assert!((u.bands[31][3] - 1.0).abs() < 1e-6);
        assert!((u.scope[0][0] - 0.5).abs() < 1e-6);
        // sRGB-decoded: midnight background 17/255 sRGB is ~0.0056 linear.
        assert!(u.background[0] < 0.01, "palette must be linear, got {:?}", u.background);
        assert!(u.accent[2] > 0.5);
    }

    #[test]
    fn srgb_decode_matches_transfer_function() {
        assert!((srgb_to_linear(0.0) - 0.0).abs() < 1e-9);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_to_linear(0.5) - 0.2140).abs() < 1e-3);
    }
}
