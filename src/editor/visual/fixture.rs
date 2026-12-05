//! Prompt-03 task-1 shader fixture: the smallest possible iced shader
//! `Primitive`/`Pipeline` compiled through the *existing* renderer-owned wgpu
//! device/queue (no independent GPU device, window or winit loop).
//!
//! Ownership table (spec section "Signal ownership"):
//! - processing side (audio callback): PCM tap producer + keyboard lane producer.
//! - analysis worker: PCM consumer, FFT planner/scratch, snapshot producer.
//! - editor/UI: snapshot consumer + shader primitive (renderer-owned resources).
//! - teardown: ring endpoints and worker joins happen outside the callback.

use iced_widget::renderer::wgpu::wgpu;
use iced_widget::shader::{Pipeline, Primitive, Viewport};

/// Per-instance frame data uploaded once per draw.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FixtureUniforms {
    pub time: f32,
    pub energy: f32,
    pub _pad: [f32; 2],
}

/// A single full-screen-ish triangle-strip quad driven by one uniform buffer.
#[derive(Debug)]
#[allow(dead_code)]
pub struct FixturePrimitive {
    pub uniforms: FixtureUniforms,
}

#[derive(Debug)]
#[allow(dead_code)]
pub struct FixturePipeline {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Pipeline for FixturePipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tide.fixture.shader"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(
                r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: vec4<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    // Fullscreen triangle from three vertices.
    var out: VsOut;
    let x = f32(i32(index) - 1);
    let y = f32(i32(index & 1u) * 2 - 1);
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let t = uniforms.x;
    let e = uniforms.y;
    let wave = 0.5 + 0.5 * sin(in.uv.x * 12.0 + t * 2.0) * (0.2 + e);
    let teal = vec3<f32>(0.22, 0.85, 0.95);
    let coral = vec3<f32>(0.94, 0.58, 0.49);
    let mix = clamp(wave, 0.0, 1.0);
    let col = mix(teal, coral, in.uv.y * 0.4);
    return vec4<f32>(col * (0.35 + 0.65 * mix), 1.0);
}
"#,
            )),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tide.fixture.layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tide.fixture.pipeline-layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tide.fixture.uniforms"),
            size: std::mem::size_of::<FixtureUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tide.fixture.bind-group"),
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
            label: Some("tide.fixture.pipeline"),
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

impl Primitive for FixturePrimitive {
    type Pipeline = FixturePipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &nice_plug_iced::iced::Rectangle,
        _viewport: &Viewport,
    ) {
        let _ = device;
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
