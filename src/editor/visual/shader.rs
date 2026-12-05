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
    accent: vec3<f32>,
    mod_accent: vec3<f32>,
    background: vec3<f32>,
    text: vec3<f32>,
    bands0: vec4<f32>,
    bands1: vec4<f32>,
    bands2: vec4<f32>,
    bands3: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

fn band(i: i32) -> f32 {
    let b = clamp(i, 0, 127);
    let q = f32(b) / 4.0;
    let idx = i32(q);
    let f = q - f32(idx);
    var v = 0.0;
    if idx == 0 { v = mix(u.bands0.x, u.bands0.y, f); }
    else if idx == 1 { v = mix(u.bands0.z, u.bands0.w, f); }
    else if idx == 2 { v = mix(u.bands1.x, u.bands1.y, f); }
    else if idx == 3 { v = mix(u.bands1.z, u.bands1.w, f); }
    else if idx == 4 { v = mix(u.bands2.x, u.bands2.y, f); }
    else if idx == 5 { v = mix(u.bands2.z, u.bands2.w, f); }
    else if idx == 6 { v = mix(u.bands3.x, u.bands3.y, f); }
    else { v = mix(u.bands3.z, u.bands3.w, f); }
    return v;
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

// Spectral Flow: layered thin luminous ribbons + coral particles.
fn spectral_flow(uv: vec2<f32>) -> vec4<f32> {
    let t = u.time * (1.0 - 0.7 * u.reduced);
    var col = vec3<f32>(0.0);
    let ribbons = 10.0;
    for (var i = 0.0; i < ribbons; i += 1.0) {
        let fi = i / ribbons;
        let energy = band(i32(fi * 127.0));
        let y = 0.5 + 0.28 * sin(uv.x * 6.0 + t * (0.6 + fi) + fi * 6.283)
                    * (0.3 + energy) + 0.1 * sin(uv.x * 13.0 - t * 0.4);
        let d = abs(uv.y - y);
        // Thin luminous ribbon: a tight core plus a soft glow halo.
        let core = smoothstep(0.012, 0.0, d);
        let glow = smoothstep(0.06, 0.0, d) * 0.35;
        let line = (core + glow) * (0.35 + energy);
        col += u.accent * line;
        col += u.mod_accent * line * 0.3 * fi;
    }
    // Coral particle accents from flux (high band).
    let flux = band(100);
    let p = fract(sin(uv.x * 91.7 + uv.y * 47.3 + t) * 43758.5453);
    let dot = smoothstep(0.985, 1.0, p) * flux;
    col += vec3<f32>(0.94, 0.55, 0.45) * dot * 0.6;
    return vec4<f32>(col, 1.0);
}

// Fragment Field: bounded translucent shards + particle stream.
fn fragment_field(uv: vec2<f32>) -> vec4<f32> {
    let t = u.time * (1.0 - 0.7 * u.reduced);
    var col = vec3<f32>(0.0);
    let shards = 12.0;
    for (var i = 0.0; i < shards; i += 1.0) {
        let fi = i / shards;
        let cx = fract(fi * 7.13 + t * 0.05);
        let cy = 0.5 + 0.3 * sin(fi * 6.283 + t * 0.3);
        let w = 0.02 + 0.02 * band(i32(fi * 127.0));
        let d = max(abs(uv.x - cx) / w, abs(uv.y - cy) / 0.18);
        // Crisp translucent shard with a bright rim.
        let body = smoothstep(1.0, 0.55, d);
        let rim = smoothstep(0.75, 0.55, d) * smoothstep(0.4, 0.55, d);
        let shard = body * (0.25 + 0.5 * band(i32(fi * 127.0))) + rim * 0.5;
        col += mix(u.accent, u.mod_accent, fi) * shard;
    }
    let stream = band(60);
    let sy = 0.5 + 0.2 * sin(uv.x * 9.0 + t);
    col += u.accent * smoothstep(0.03, 0.0, abs(uv.y - sy)) * stream;
    return vec4<f32>(col, 1.0);
}

// Signal Lab: real spectrum bars + waveform + correlation, thin curves.
fn signal_lab(uv: vec2<f32>) -> vec4<f32> {
    var col = vec3<f32>(0.0);
    // Spectrum: 64 bars rising from the bottom, level in 0..1 (uv.y up).
    let bars = 64.0;
    let bi = floor(uv.x * bars);
    let lvl = clamp(band(i32(bi * 2.0)), 0.0, 1.0);
    let inbar = step(1.0 - uv.y, lvl) * step(0.0, lvl);
    col += u.accent * inbar * 0.85;
    // Bar top edge highlight.
    col += u.mod_accent * smoothstep(0.01, 0.0, abs((1.0 - uv.y) - lvl)) * step(0.02, lvl) * 0.6;
    // Waveform: mid band sine trace.
    let wy = 0.5 + 0.3 * u.rms * sin(uv.x * 40.0 + u.time * 2.0);
    col += u.text * smoothstep(0.012, 0.0, abs(uv.y - wy)) * 0.6;
    // Correlation marker.
    if u.corr_valid > 0.5 {
        let cx = 0.5 + 0.5 * u.corr;
        col += u.mod_accent * smoothstep(0.02, 0.0, abs(uv.x - cx)) * step(0.9, uv.y) * 0.8;
    }
    return vec4<f32>(col, 1.0);
}

// Aurora Rings: nested luminous rings + spectral terrain.
fn aurora_rings(uv: vec2<f32>) -> vec4<f32> {
    let t = u.time * (1.0 - 0.7 * u.reduced);
    let c = uv - 0.5;
    let r = length(c) * 2.0;
    var col = vec3<f32>(0.0);
    let rings = 6.0;
    for (var i = 0.0; i < rings; i += 1.0) {
        let fi = i / rings;
        let rad = 0.15 + fi * 0.35 + 0.05 * sin(t * 0.5 + fi * 6.283) * (0.3 + u.rms);
        let d = abs(r - rad);
        // Thin luminous ring with a soft glow.
        let core = smoothstep(0.02, 0.0, d);
        let glow = smoothstep(0.07, 0.0, d) * 0.3;
        let ring = (core + glow) * (0.35 + band(i32(fi * 127.0)));
        col += mix(u.accent, u.mod_accent, fi) * ring;
    }
    // Terrain: band-driven vertical ridges at the bottom.
    let terr = band(i32(uv.x * 127.0));
    col += u.accent * smoothstep(terr, terr - 0.02, uv.y) * step(0.15, uv.y) * 0.3;
    return vec4<f32>(col, 1.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    // Additive light over the theme background: empty space stays the
    // background colour and ribbons/bars/particles read as luminous.
    var light = vec3<f32>(0.0);
    if u.style == 0 { light = spectral_flow(uv).rgb; }
    else if u.style == 1 { light = fragment_field(uv).rgb; }
    else if u.style == 2 { light = signal_lab(uv).rgb; }
    else { light = aurora_rings(uv).rgb; }
    // Source/stale fade: truthful idle when no source.
    light *= mix(0.25, 1.0, u.source);
    // Additive light over the dark theme background, amplified so the thin
    // ribbons/bars read clearly; empty space stays the background colour.
    let col = u.background + light * 2.4;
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

impl Primitive for VisualPrimitive {
    type Pipeline = VisualPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &iced_widget::core::Rectangle,
        _viewport: &Viewport,
    ) {
        queue.write_buffer(
            &pipeline.buffer,
            0,
            bytemuck::cast_slice(std::slice::from_ref(&self.uniforms)),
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
