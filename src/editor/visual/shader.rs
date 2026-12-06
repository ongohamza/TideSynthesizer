//! The Play visualizer shader primitive: one bounded WGSL program with four
//! style branches, driven by `VisualUniforms`. Renderer-owned resources only.
//!
//! `prepare` uploads the uniform block through the supplied Queue; `draw` uses
//! the supplied RenderPass (no separate GPU device/queue/window/winit loop).

use super::styles::VisualUniforms;
use iced_widget::renderer::wgpu::wgpu;
use iced_widget::shader::{Pipeline, Primitive, Viewport};

/// Fullscreen-quad vertex/fragment program with four style branches.
#[derive(Debug)]
pub struct VisualPrimitive {
    pub uniforms: VisualUniforms,
}

#[derive(Debug)]
pub struct VisualPipeline {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

const WGSL: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// Mirrors VisualUniforms in styles.rs (1152 bytes). All colours arrive in
// LINEAR light; the sRGB framebuffer encodes on write.
struct Uniforms {
    time: f32,
    style: u32,
    ceiling: u32,
    reduced: f32,
    rms: f32,
    peak: f32,
    low: f32,
    mid: f32,
    high: f32,
    centroid: f32,
    corr: f32,
    corr_valid: f32,
    source: f32,
    invalid: f32,
    paused: f32,
    aspect: f32,
    accent: vec3<f32>,
    mod_accent: vec3<f32>,
    background: vec3<f32>,
    text: vec3<f32>,
    bands: array<vec4<f32>, 32>,
    scope: array<vec4<f32>, 32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

// Tuning knobs (linear-light units):
//   GAIN      ink coverage strength on light themes
//   GAIN_DARK additive glow strength on dark themes
//   INK       ink darken factor for light themes (lower = deeper ink)
//   LUMA_LO/HI background-luminance crossover between the two composites
const GAIN: f32 = 1.2;
const GAIN_DARK: f32 = 1.5;
const INK: f32 = 0.55;
const LUMA_LO: f32 = 0.35;
const LUMA_HI: f32 = 0.62;

// All 128 bands are uploaded; index them directly (4 per vec4).
fn band(i: i32) -> f32 {
    let b = clamp(i, 0, 127);
    return u.bands[b / 4][b % 4];
}

// Real mono waveform, linearly interpolated across the 128 uploaded points.
fn scope(x: f32) -> f32 {
    let f = clamp(x, 0.0, 1.0) * 127.0;
    let i = i32(f);
    let j = min(i + 1, 127);
    let fr = f - f32(i);
    return mix(u.scope[i / 4][i % 4], u.scope[j / 4][j % 4], fr);
}

// Decorative phase: pause freezes geometry (levels stay live); reduced motion
// drops drift to ~10% so it reads as slow/static rather than animated.
fn mt() -> f32 {
    return u.time * (1.0 - u.paused) * (1.0 - 0.9 * u.reduced);
}

// Instance counts scale with the quality ceiling (ceilings, not minimums).
fn count(base: f32, lo: f32, hi: f32) -> f32 {
    return clamp(base * f32(u.ceiling) / 2048.0, lo, hi);
}

// Aspect-corrected centered coords so rings stay circular on wide viewports.
fn ap(uv: vec2<f32>) -> vec2<f32> {
    return (uv - 0.5) * vec2<f32>(u.aspect, 1.0);
}

// Each style returns vec4(rgb = emitted linear colour, w = geometric coverage).
// Coverage is independent of colour brightness so a dark saturated accent on a
// light theme still gets full ink coverage (legibility), while dark themes use
// the rgb additively for glow. uv.y = 0 at TOP, so "bottom" anchors use 1-uv.y.

// Spectral Flow: 8-16 layered ribbons shaped by real band energy, a subtle
// spectrum ridge, and coral flux particles.
fn spectral_flow(uv: vec2<f32>) -> vec4<f32> {
    let t = mt();
    var col = vec3<f32>(0.0);
    var cov = 0.0;
    let ribbons = count(12.0, 8.0, 16.0);
    for (var i = 0.0; i < ribbons; i += 1.0) {
        let fi = i / ribbons;
        let energy = band(i32(fi * 127.0));
        let y = 0.5 + 0.26 * sin(uv.x * 6.0 + t * (0.6 + fi) + fi * 6.283)
                    * (0.3 + energy) + 0.08 * sin(uv.x * 13.0 - t * 0.4);
        let d = abs(uv.y - y);
        // Tight core plus a soft glow halo (halo damped under reduced motion).
        let core = smoothstep(0.010, 0.0, d);
        let glow = smoothstep(0.05, 0.0, d) * mix(0.35, 0.18, u.reduced);
        let line = (core + glow) * (0.30 + energy);
        col += mix(u.accent, u.mod_accent, fi * 0.6) * line;
        cov += line;
    }
    // Subtle spectrum ridge near the bottom (thin outline, real bands).
    let ridge_y = 1.0 - (0.10 + band(i32(uv.x * 127.0)) * 0.16);
    let ridge = smoothstep(0.008, 0.0, abs(uv.y - ridge_y));
    col += u.accent * ridge * 0.35;
    cov += ridge * 0.35;
    // Coral particle accents from flux; hash phase frozen under reduced motion.
    let flux = band(100);
    let pt = mix(t, 0.0, u.reduced);
    let p = fract(sin(uv.x * 91.7 + uv.y * 47.3 + pt) * 43758.5453);
    let dot = smoothstep(0.985, 1.0, p) * flux;
    col += vec3<f32>(0.87, 0.26, 0.17) * dot * 0.6;
    cov += dot * 0.6;
    return vec4<f32>(col, cov);
}

// Fragment Field: bounded translucent shards + particle stream, real bands.
fn fragment_field(uv: vec2<f32>) -> vec4<f32> {
    let t = mt();
    var col = vec3<f32>(0.0);
    var cov = 0.0;
    let shards = count(12.0, 6.0, 24.0);
    for (var i = 0.0; i < shards; i += 1.0) {
        let fi = i / shards;
        let e = band(i32(fi * 127.0));
        let cx = fract(fi * 7.13 + t * 0.05);
        let cy = 0.5 + 0.3 * sin(fi * 6.283 + t * 0.3);
        let w = 0.02 + 0.03 * e;
        let d = max(abs(uv.x - cx) / w, abs(uv.y - cy) / 0.18);
        // Crisp translucent shard with a bright rim.
        let body = smoothstep(1.0, 0.55, d);
        let rim = smoothstep(0.75, 0.55, d) * smoothstep(0.4, 0.55, d);
        let shard = body * (0.25 + 0.5 * e) + rim * 0.5;
        col += mix(u.accent, u.mod_accent, fi) * shard;
        cov += shard;
    }
    let stream = band(60);
    let sy = 0.5 + 0.2 * sin(uv.x * 9.0 + t);
    let s = smoothstep(0.03, 0.0, abs(uv.y - sy)) * stream;
    col += u.accent * s;
    cov += s;
    return vec4<f32>(col, cov);
}

// Signal Lab: real spectrum bars + the REAL mono waveform + correlation mark.
fn signal_lab(uv: vec2<f32>) -> vec4<f32> {
    var col = vec3<f32>(0.0);
    var cov = 0.0;
    // Spectrum bars rising from the BOTTOM (uv.y=1), level in 0..1.
    let bars = count(96.0, 48.0, 128.0);
    let bi = floor(uv.x * bars);
    let lvl = clamp(band(i32(bi * 127.0 / bars)), 0.0, 1.0);
    let inbar = step(1.0 - lvl, uv.y) * step(0.0, lvl);
    col += u.accent * inbar * 0.5;
    cov += inbar * 0.8;
    // Bar top edge highlight (at uv.y = 1-lvl).
    let edge = smoothstep(0.01, 0.0, abs(uv.y - (1.0 - lvl))) * step(0.02, lvl);
    col += u.mod_accent * edge * 0.4;
    cov += edge * 0.4;
    // Real waveform polyline (was a synthetic sine before).
    let wy = 0.5 + scope(uv.x) * 0.35;
    let wave = smoothstep(0.006, 0.0, abs(uv.y - wy));
    col += u.text * wave * 0.5;
    cov += wave * 0.6;
    // Correlation marker (centered for mono-duplicated stereo), top strip.
    if u.corr_valid > 0.5 {
        let cx = 0.5 + 0.5 * u.corr;
        let mark = smoothstep(0.02, 0.0, abs(uv.x - cx)) * step(uv.y, 0.1);
        col += u.mod_accent * mark * 0.6;
        cov += mark * 0.6;
    }
    return vec4<f32>(col, cov);
}

// Aurora Rings: circular nested rings driven by real rms/bands/centroid, plus
// a RESTRAINED spectral terrain (ridge outline + faint confined fill at the
// bottom, not a solid bar slab).
fn aurora_rings(uv: vec2<f32>) -> vec4<f32> {
    let t = mt();
    let r = length(ap(uv)) * 2.0;
    var col = vec3<f32>(0.0);
    var cov = 0.0;
    let rings = count(6.0, 4.0, 10.0);
    // Centroid is Hz; normalize for color balance.
    let cen = clamp(u.centroid / 4000.0, 0.0, 1.0);
    for (var i = 0.0; i < rings; i += 1.0) {
        let fi = i / rings;
        let e = band(i32(fi * 127.0));
        let rad = 0.14 + fi * 0.34 + 0.05 * sin(t * 0.5 + fi * 6.283) * (0.3 + u.rms)
                    + 0.06 * e;
        let d = abs(r - rad);
        let core = smoothstep(0.016, 0.0, d);
        let glow = smoothstep(0.06, 0.0, d) * mix(0.3, 0.15, u.reduced);
        let ring = (core + glow) * (0.30 + e);
        let bal = clamp(fi + (cen - 0.5) * 0.4, 0.0, 1.0);
        col += mix(u.accent, u.mod_accent, bal) * ring;
        cov += ring;
    }
    // Restrained terrain at the BOTTOM: thin ridge outline + faint fill below.
    let terr = 0.06 + band(i32(uv.x * 127.0)) * 0.14;
    let ridge_y = 1.0 - terr;
    let ridge = smoothstep(0.006, 0.0, abs(uv.y - ridge_y));
    col += u.accent * ridge * 0.45;
    cov += ridge * 0.45;
    let fill = smoothstep(ridge_y, ridge_y + 0.02, uv.y);
    col += u.accent * fill * 0.10;
    cov += fill * 0.10;
    return vec4<f32>(col, cov);
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    var out: VsOut;
    // Full-screen oversized triangle: (-1,-1), (3,-1), (-1,3). The visible
    // clip square [-1,1]^2 maps to uv [0,1]^2 (uv.y flipped: 0 at top).
    let x = f32(i32(index & 1u) * 4 - 1);
    let y = f32(i32(index >> 1u) * 4 - 1);
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    var light = vec4<f32>(0.0);
    if u.style == 0 { light = spectral_flow(uv); }
    else if u.style == 1 { light = fragment_field(uv); }
    else if u.style == 2 { light = signal_lab(uv); }
    else { light = aurora_rings(uv); }
    // Source/stale fade: truthful idle when no source.
    light *= mix(0.25, 1.0, u.source);
    // Invalid source: desaturate toward gray, keep coverage (report, don't mask).
    let g = dot(light.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    light = vec4<f32>(mix(light.rgb, vec3<f32>(g), u.invalid * 0.8), light.w);
    // Hue of the emitted light; coverage is geometric (independent of how dark
    // the accent is), so light themes get full-strength ink.
    let m = max(light.r, max(light.g, light.b));
    let hue = select(vec3<f32>(0.0), light.rgb / max(m, 1e-5), m > 1e-5);
    let a = clamp(light.w * GAIN, 0.0, 1.0);
    // Dark themes: additive luminous glow. Light themes: saturated ink
    // alpha-over so ribbons stay legible on near-white backgrounds.
    let lum = dot(u.background, vec3<f32>(0.2126, 0.7152, 0.0722));
    let light_mode = smoothstep(LUMA_LO, LUMA_HI, lum);
    let dark = u.background + light.rgb * GAIN_DARK;
    let lite = mix(u.background, hue * INK, a);
    let col = mix(dark, lite, light_mode);
    return vec4<f32>(min(col, vec3<f32>(1.0)), 1.0);
}
"#;

impl Pipeline for VisualPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tide.visual.shader"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(WGSL)),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tide.visual.layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tide.visual.pipeline-layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tide.visual.uniforms"),
            size: std::mem::size_of::<VisualUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tide.visual.bind-group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: None,
                }),
            }],
        });
        let targets = [Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tide.visual.pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &targets,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview: None,
            cache: None,
        });
        Self {
            pipeline,
            buffer,
            bind_group,
        }
    }
}

#[cfg(test)]
mod tests {
    /// Parse + validate the WGSL with naga (no GPU needed) so a shader syntax or
    /// validation error fails here with a precise message instead of panicking
    /// at pipeline creation with "unable to find entry point".
    #[test]
    fn visual_wgsl_parses_and_validates() {
        use iced_widget::renderer::wgpu::wgpu::naga;
        let module = naga::front::wgsl::parse_str(super::WGSL).expect("WGSL parse");
        // Both stages must survive parsing (a dropped @vertex once caused a
        // runtime "unable to find entry point" panic).
        let stages: Vec<_> = module.entry_points.iter().map(|e| e.stage).collect();
        assert!(stages.contains(&naga::ShaderStage::Vertex), "vertex entry point missing");
        assert!(stages.contains(&naga::ShaderStage::Fragment), "fragment entry point missing");
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator.validate(&module).expect("WGSL validate");
    }

    /// Reproduce full pipeline creation on a headless device so a wgpu
    /// validation error surfaces here (skip gracefully when no adapter).
    #[test]
    fn visual_pipeline_creates_headless() {
        use iced_widget::renderer::wgpu::wgpu;
        use iced_widget::shader::Pipeline;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let Ok(adapter) = pollster_block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        })) else {
            eprintln!("no adapter; skipping headless pipeline test");
            return;
        };
        let Ok((device, queue)) = pollster_block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("tide.visual.test"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults(),
            ..Default::default()
        })) else {
            eprintln!("no device; skipping headless pipeline test");
            return;
        };
        let _pipeline = super::VisualPipeline::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    }

    fn pollster_block_on<F: std::future::Future>(f: F) -> F::Output {
        // Minimal block-on (no extra dep): the request futures resolve promptly.
        use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
        fn noop(_: *const ()) {}
        fn clone(p: *const ()) -> RawWaker {
            RawWaker::new(p, &VTABLE)
        }
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut fut = Box::pin(f);
        loop {
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(v) => return v,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }
}

impl Primitive for VisualPrimitive {
    type Pipeline = VisualPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &iced_widget::core::Rectangle,
        _viewport: &Viewport,
    ) {
        // Inject the element aspect from the bounds (previously discarded) so
        // circular geometry stays circular on wide viewports.
        let mut uniforms = self.uniforms;
        uniforms.aspect = (bounds.width / bounds.height.max(1.0)).max(0.001);
        queue.write_buffer(
            &pipeline.buffer,
            0,
            bytemuck::cast_slice(std::slice::from_ref(&uniforms)),
        );
    }

    fn draw(
        &self,
        pipeline: &Self::Pipeline,
        render_pass: &mut wgpu::RenderPass<'_>,
    ) -> bool {
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_bind_group(0, &pipeline.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}
