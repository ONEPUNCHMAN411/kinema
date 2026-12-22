//! GPU compositing tier.
//!
//! The CPU tier (`kinema-raster`, the `strict` tier) is the reference. This tier composites
//! layer bitmaps that the CPU has already rasterised: the GPU does compositing, mattes,
//! motion-blur accumulation, blur and grading, and the result is read back as a `Canvas`.
//!
//! Every op mirrors the CPU formula, including where the CPU quantises to 8 bits, so the two
//! tiers agree to within a few levels. Working values are `f32` in 0..1 on an `Rgba32Float`
//! target; each op snaps its result to k/255 the way the CPU writes a `u8`.
//!
//! Usage:
//! ```no_run
//! # use kinema_gpu::Gpu;
//! # use kinema_raster::{Blend, Canvas, Rgba};
//! let gpu = Gpu::new()?;
//! let layer = Canvas::new(64, 64);
//! let mut f = gpu.frame(320, 180)?;
//! f.fill(Rgba::opaque(0, 0, 0))?;
//! f.composite(&layer, 10.0, 20.0, 1.0, Blend::Screen)?;
//! let out = f.read()?;
//! # let _ = out;
//! # Ok::<(), kinema_gpu::GpuError>(())
//! ```

pub mod film;
pub mod render;

pub use render::{render_frame, render_pixels};

use kinema_raster::{Blend, Canvas, Rgba};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::mpsc;
use std::sync::Mutex;
use wgpu::util::DeviceExt;

const COMPOSITE_SRC: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/composite.wgsl")
);
const ACCUMULATE_SRC: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/accumulate.wgsl")
);
const BLUR_SRC: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/blur.wgsl")
);
const GRADE_SRC: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/grade.wgsl")
);
const MODIFY_SRC: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/modify.wgsl")
);

/// One grade step, as the CPU applies one of the adjustment modifiers.
#[derive(Debug, Clone, Copy)]
pub enum Grade {
    /// Linear-light gain (`2^stops`).
    Gain(f64),
    /// Linear-light contrast about mid grey.
    Contrast(f64),
    /// Linear-light saturation towards luma.
    Saturate(f64),
}
const OUTPUT_SRC: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/output.wgsl")
);

/// A GPU failure, shaped like the other tiers' errors so the CLI can print it the same way.
#[derive(Debug, Clone)]
pub struct GpuError {
    pub code: &'static str,
    pub message: String,
    pub hint: &'static str,
}

impl GpuError {
    fn unavailable(message: impl Into<String>) -> Self {
        GpuError {
            code: "gpu-unavailable",
            message: message.into(),
            hint: "no usable GPU adapter was found; the CPU tier (strict) renders the same frames",
        }
    }

    fn failed(message: impl Into<String>) -> Self {
        GpuError {
            code: "gpu-failed",
            message: message.into(),
            hint: "the GPU rejected an operation; retry on the CPU tier if it persists",
        }
    }

    fn too_large(width: u32, height: u32, max: u32) -> Self {
        GpuError {
            code: "gpu-too-large",
            message: format!(
                "a {width}x{height} canvas exceeds the device limit of {max} px per side"
            ),
            hint: "render a smaller canvas, or use the CPU tier",
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "message": self.message,
            "hint": self.hint,
            "fix_op": null,
            "doc": "docs/PLAN.md#build",
        })
    }
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {} ({})", self.code, self.message, self.hint)
    }
}

impl std::error::Error for GpuError {}

/// Texture classes kept in the pool. Each has one fixed format and usage.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    /// Float working frame and blur planes.
    Work,
    /// An uploaded layer bitmap.
    Layer,
    /// The 8-bit readback target.
    Out,
}

type PoolKey = (u32, u32, Kind);

struct Pipelines {
    composite: wgpu::RenderPipeline,
    mask: wgpu::RenderPipeline,
    accumulate: wgpu::RenderPipeline,
    average: wgpu::RenderPipeline,
    premul: wgpu::RenderPipeline,
    hblur: wgpu::RenderPipeline,
    vblur: wgpu::RenderPipeline,
    unpremul: wgpu::RenderPipeline,
    grade: wgpu::RenderPipeline,
    shadow_src: wgpu::RenderPipeline,
    shadow_comp: wgpu::RenderPipeline,
    out: wgpu::RenderPipeline,
    load: wgpu::RenderPipeline,
}

/// A device, a queue and every pipeline, created once and shared by all frames.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    info: wgpu::AdapterInfo,
    max_dim: u32,
    bgl: wgpu::BindGroupLayout,
    pipes: Pipelines,
    pool: Mutex<HashMap<PoolKey, Vec<wgpu::Texture>>>,
}

fn texture_spec(kind: Kind) -> (wgpu::TextureFormat, wgpu::TextureUsages) {
    match kind {
        Kind::Work => (
            wgpu::TextureFormat::Rgba32Float,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        ),
        Kind::Layer => (
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        ),
        Kind::Out => (
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        ),
    }
}

fn make_module(device: &wgpu::Device, label: &str, src: &'static str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(src)),
    })
}

fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    fs: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn pack_i(v: i32) -> u32 {
    v as u32
}

fn pack_f(v: f32) -> u32 {
    v.to_bits()
}

fn blend_index(mode: Blend) -> u32 {
    match mode {
        Blend::Normal => 0,
        Blend::Screen => 1,
        Blend::Multiply => 2,
        Blend::Overlay => 3,
        Blend::Add => 4,
    }
}

impl Gpu {
    /// Find a high-performance adapter and build every pipeline once.
    ///
    /// Returns `gpu-unavailable` when there is no adapter; it never panics for that case.
    pub fn new() -> Result<Gpu, GpuError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .map_err(|e| GpuError::unavailable(format!("no GPU adapter: {e}")))?;
        let info = adapter.get_info();
        let limits = adapter.limits();
        let max_dim = limits.max_texture_dimension_2d;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("kinema-gpu"),
            required_features: wgpu::Features::empty(),
            required_limits: limits,
            experimental_features: Default::default(),
            memory_hints: Default::default(),
            trace: Default::default(),
        }))
        .map_err(|e| GpuError::failed(format!("device request failed: {e}")))?;

        let entry = |binding: u32, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let tex = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kinema-gpu bgl"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, tex),
                entry(2, tex),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kinema-gpu layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let float = wgpu::TextureFormat::Rgba32Float;
        let unorm = wgpu::TextureFormat::Rgba8Unorm;
        let m_comp = make_module(&device, "composite", COMPOSITE_SRC);
        let m_acc = make_module(&device, "accumulate", ACCUMULATE_SRC);
        let m_blur = make_module(&device, "blur", BLUR_SRC);
        let m_grade = make_module(&device, "grade", GRADE_SRC);
        let m_modify = make_module(&device, "modify", MODIFY_SRC);
        let m_out = make_module(&device, "output", OUTPUT_SRC);
        let pipes = Pipelines {
            composite: make_pipeline(&device, &layout, &m_comp, "fs_composite", float),
            mask: make_pipeline(&device, &layout, &m_comp, "fs_mask", float),
            accumulate: make_pipeline(&device, &layout, &m_acc, "fs_accumulate", float),
            average: make_pipeline(&device, &layout, &m_acc, "fs_average", float),
            premul: make_pipeline(&device, &layout, &m_blur, "fs_premul", float),
            hblur: make_pipeline(&device, &layout, &m_blur, "fs_hblur", float),
            vblur: make_pipeline(&device, &layout, &m_blur, "fs_vblur", float),
            unpremul: make_pipeline(&device, &layout, &m_blur, "fs_unpremul", float),
            grade: make_pipeline(&device, &layout, &m_grade, "fs_grade_step", float),
            shadow_src: make_pipeline(&device, &layout, &m_modify, "fs_shadow_src", float),
            shadow_comp: make_pipeline(&device, &layout, &m_modify, "fs_shadow_comp", float),
            out: make_pipeline(&device, &layout, &m_out, "fs_out", unorm),
            load: make_pipeline(&device, &layout, &m_out, "fs_out", float),
        };

        Ok(Gpu {
            device,
            queue,
            info,
            max_dim,
            bgl,
            pipes,
            pool: Mutex::new(HashMap::new()),
        })
    }

    /// Adapter name, backend, device type and driver, for `kin` diagnostics.
    pub fn info(&self) -> Value {
        json!({
            "name": self.info.name,
            "backend": format!("{:?}", self.info.backend),
            "device_type": format!("{:?}", self.info.device_type),
            "driver": self.info.driver,
            "driver_info": self.info.driver_info,
            "max_texture_dimension_2d": self.max_dim,
        })
    }

    /// Start a frame holding `c` exactly, uploaded as the working texture.
    pub fn frame_from(&self, c: &Canvas) -> Result<Frame<'_>, GpuError> {
        let layer = self.upload(c)?;
        let cur = self.take(c.width, c.height, Kind::Work);
        {
            let lv = Frame::view(&layer);
            let cv = Frame::view(&cur);
            self.run(&self.pipes.load, [0; 8], &lv, &lv, &cv);
        }
        self.give(c.width, c.height, Kind::Layer, layer);
        Ok(Frame {
            gpu: self,
            width: c.width,
            height: c.height,
            cur: Some(cur),
            acc: None,
        })
    }

    /// Start a frame of `width` x `height` pixels, cleared to transparent black like
    /// `Canvas::new`.
    pub fn frame(&self, width: u32, height: u32) -> Result<Frame<'_>, GpuError> {
        if width == 0 || height == 0 {
            return Err(GpuError::failed(
                "a frame needs a non-zero width and height",
            ));
        }
        if width > self.max_dim || height > self.max_dim {
            return Err(GpuError::too_large(width, height, self.max_dim));
        }
        let cur = self.take(width, height, Kind::Work);
        let mut f = Frame {
            gpu: self,
            width,
            height,
            cur: Some(cur),
            acc: None,
        };
        f.fill(Rgba::new(0, 0, 0, 0))?;
        Ok(f)
    }

    fn take(&self, width: u32, height: u32, kind: Kind) -> wgpu::Texture {
        let pooled = self
            .pool
            .lock()
            .ok()
            .and_then(|mut p| p.get_mut(&(width, height, kind)).and_then(|v| v.pop()));
        if let Some(t) = pooled {
            return t;
        }
        let (format, usage) = texture_spec(kind);
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kinema-gpu texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    }

    fn give(&self, width: u32, height: u32, kind: Kind, tex: wgpu::Texture) {
        if let Ok(mut p) = self.pool.lock() {
            p.entry((width, height, kind)).or_default().push(tex);
        }
    }

    fn upload(&self, c: &Canvas) -> Result<wgpu::Texture, GpuError> {
        if c.width == 0 || c.height == 0 {
            return Err(GpuError::failed("a layer needs a non-zero size"));
        }
        if c.width > self.max_dim || c.height > self.max_dim {
            return Err(GpuError::too_large(c.width, c.height, self.max_dim));
        }
        if c.data.len() != (c.width as usize) * (c.height as usize) * 4 {
            return Err(GpuError::failed(
                "layer buffer does not match its width and height",
            ));
        }
        let tex = self.take(c.width, c.height, Kind::Layer);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &c.data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(c.width * 4),
                rows_per_image: Some(c.height),
            },
            wgpu::Extent3d {
                width: c.width,
                height: c.height,
                depth_or_array_layers: 1,
            },
        );
        Ok(tex)
    }

    /// Record one full-viewport pass: `pipe` reads `params` and up to two input views and
    /// writes every pixel of `target`.
    fn run(
        &self,
        pipe: &wgpu::RenderPipeline,
        params: [u32; 8],
        a: &wgpu::TextureView,
        b: &wgpu::TextureView,
        target: &wgpu::TextureView,
    ) {
        let buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("kinema-gpu params"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kinema-gpu bind"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(a),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(b),
                },
            ],
        });
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kinema-gpu pass"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kinema-gpu pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(enc.finish()));
    }
}

/// A frame being built on the GPU. Ops chain without reading back; only `read` copies to the
/// host. Textures come from the `Gpu` pool and go back to it when the frame is dropped.
pub struct Frame<'g> {
    gpu: &'g Gpu,
    width: u32,
    height: u32,
    cur: Option<wgpu::Texture>,
    /// Motion-blur accumulator, premultiplied, on the 0..1 scale.
    acc: Option<wgpu::Texture>,
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        if let Some(t) = self.cur.take() {
            self.gpu.give(self.width, self.height, Kind::Work, t);
        }
        if let Some(t) = self.acc.take() {
            self.gpu.give(self.width, self.height, Kind::Work, t);
        }
    }
}

impl Frame<'_> {
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    fn cur(&self) -> &wgpu::Texture {
        self.cur
            .as_ref()
            .expect("a frame always holds its working texture")
    }

    /// Replace the working texture with `next`, returning the old one to the pool.
    fn swap_cur(&mut self, next: wgpu::Texture) {
        if let Some(old) = self.cur.replace(next) {
            self.gpu.give(self.width, self.height, Kind::Work, old);
        }
    }

    pub(crate) fn view(t: &wgpu::Texture) -> wgpu::TextureView {
        t.create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Fill the whole frame with one colour, replacing what was there (as `Canvas::fill`).
    pub fn fill(&mut self, color: Rgba) -> Result<(), GpuError> {
        let to_f = |v: u8| v as f64 / 255.0;
        let mut enc = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kinema-gpu fill"),
            });
        {
            let view = Self::view(self.cur());
            let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kinema-gpu fill"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: to_f(color.r),
                            g: to_f(color.g),
                            b: to_f(color.b),
                            a: to_f(color.a),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
        self.gpu.queue.submit(Some(enc.finish()));
        Ok(())
    }

    /// Composite `src` with its top-left at (`dx`, `dy`), as `Canvas::composite_at`.
    pub fn composite(
        &mut self,
        src: &Canvas,
        dx: f64,
        dy: f64,
        alpha: f64,
        mode: Blend,
    ) -> Result<(), GpuError> {
        let layer = self.gpu.upload(src)?;
        let params = [
            pack_i(dx.round() as i32),
            pack_i(dy.round() as i32),
            pack_i(src.width as i32),
            pack_i(src.height as i32),
            pack_f(alpha as f32),
            blend_index(mode),
            0,
            0,
        ];
        let next = self.gpu.take(self.width, self.height, Kind::Work);
        let (lv, cv, nv) = (
            Self::view(&layer),
            Self::view(self.cur()),
            Self::view(&next),
        );
        self.gpu
            .run(&self.gpu.pipes.composite, params, &cv, &lv, &nv);
        self.swap_cur(next);
        self.gpu.give(src.width, src.height, Kind::Layer, layer);
        Ok(())
    }

    /// Composite a same-sized canvas at full coverage, as `Canvas::composite_from`.
    pub fn composite_full(&mut self, src: &Canvas, mode: Blend) -> Result<(), GpuError> {
        self.composite(src, 0.0, 0.0, 1.0, mode)
    }

    /// Keep only where `matte` has coverage: its alpha, or with `luma` its brightness times
    /// its alpha. Colour is untouched (straight alpha), as `Canvas::mask_by`.
    pub fn mask_by(&mut self, matte: &Canvas, luma: bool) -> Result<(), GpuError> {
        if matte.width != self.width || matte.height != self.height {
            return Err(GpuError::failed(format!(
                "matte is {}x{} but the frame is {}x{}",
                matte.width, matte.height, self.width, self.height
            )));
        }
        let layer = self.gpu.upload(matte)?;
        let params = [0, 0, 0, 0, 0, u32::from(luma), 0, 0];
        let next = self.gpu.take(self.width, self.height, Kind::Work);
        let (lv, cv, nv) = (
            Self::view(&layer),
            Self::view(self.cur()),
            Self::view(&next),
        );
        self.gpu.run(&self.gpu.pipes.mask, params, &cv, &lv, &nv);
        self.swap_cur(next);
        self.gpu.give(matte.width, matte.height, Kind::Layer, layer);
        Ok(())
    }

    /// Add the current frame to the motion-blur accumulator, as `accumulate` does on the CPU.
    /// The frame itself is unchanged, so the next subframe can be drawn over a fresh `fill`.
    pub fn accumulate_subframe(&mut self) -> Result<(), GpuError> {
        let next = self.gpu.take(self.width, self.height, Kind::Work);
        let has_prev = self.acc.is_some();
        let params = [0, 0, 0, 0, 0, u32::from(has_prev), 0, 0];
        {
            let cv = Self::view(self.cur());
            let prev_tex = self.acc.as_ref().unwrap_or_else(|| self.cur());
            let pv = Self::view(prev_tex);
            let nv = Self::view(&next);
            self.gpu
                .run(&self.gpu.pipes.accumulate, params, &cv, &pv, &nv);
        }
        if let Some(old) = self.acc.replace(next) {
            self.gpu.give(self.width, self.height, Kind::Work, old);
        }
        Ok(())
    }

    /// Divide the accumulator by `samples` and make the result the frame, as `average`.
    /// Clears the accumulator. With nothing accumulated the frame becomes transparent.
    pub fn average(&mut self, samples: u32) -> Result<(), GpuError> {
        let k = samples.max(1) as f32;
        let Some(acc) = self.acc.take() else {
            return self.fill(Rgba::new(0, 0, 0, 0));
        };
        let next = self.gpu.take(self.width, self.height, Kind::Work);
        let params = [0, 0, 0, 0, pack_f(k), 0, 0, 0];
        {
            let cv = Self::view(self.cur());
            let av = Self::view(&acc);
            let nv = Self::view(&next);
            self.gpu.run(&self.gpu.pipes.average, params, &cv, &av, &nv);
        }
        self.gpu.give(self.width, self.height, Kind::Work, acc);
        self.swap_cur(next);
        Ok(())
    }

    /// Separable Gaussian-like blur of the whole frame, as the CPU blur modifier.
    ///
    /// The box radius is `round(max(radius, 1) / 3)`, applied twice, on premultiplied colour
    /// with zero padding. The CPU only touches its layer box grown by `radius`; that box
    /// contains the whole blur support, so for a layer's own canvas the results agree.
    pub fn blur(&mut self, radius: f64) -> Result<(), GpuError> {
        self.blur_rect([0, 0, self.width, self.height], radius)
    }

    /// The blur of [`Frame::blur`] limited to a rectangle `[x0, y0, x1, y1)`, as the CPU's
    /// `blur_region`: pixels outside it are untouched, and it sees them as transparent.
    pub fn blur_rect(&mut self, rect: [u32; 4], radius: f64) -> Result<(), GpuError> {
        let Some([x0, y0, x1, y1]) = self.clip(rect) else {
            return Ok(());
        };
        let r = (radius.max(1.0) / 3.0).round().max(1.0) as i32;
        let (w, h) = (self.width, self.height);
        let p = &self.gpu.pipes;
        let plane_a = self.gpu.take(w, h, Kind::Work);
        let plane_b = self.gpu.take(w, h, Kind::Work);
        let (va, vb) = (Self::view(&plane_a), Self::view(&plane_b));
        let cv = Self::view(self.cur());
        let dummy = &cv;
        let hp = [
            pack_i(r),
            pack_i(w as i32),
            pack_i(h as i32),
            pack_i(x0),
            pack_i(y0),
            pack_i(x1),
            pack_i(y1),
            0,
        ];
        self.gpu.run(&p.premul, hp, dummy, dummy, &va);
        self.gpu.run(&p.hblur, hp, &va, dummy, &vb);
        self.gpu.run(&p.vblur, hp, &vb, dummy, &va);
        self.gpu.run(&p.hblur, hp, &va, dummy, &vb);
        self.gpu.run(&p.vblur, hp, &vb, dummy, &va);
        let next = self.gpu.take(w, h, Kind::Work);
        let nv = Self::view(&next);
        self.gpu.run(&p.unpremul, hp, &va, dummy, &nv);
        self.gpu.give(w, h, Kind::Work, plane_a);
        self.gpu.give(w, h, Kind::Work, plane_b);
        self.swap_cur(next);
        Ok(())
    }

    /// Clip a rectangle to the frame; `None` when nothing is left.
    fn clip(&self, rect: [u32; 4]) -> Option<[i32; 4]> {
        let x0 = rect[0].min(self.width) as i32;
        let y0 = rect[1].min(self.height) as i32;
        let x1 = rect[2].min(self.width) as i32;
        let y1 = rect[3].min(self.height) as i32;
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some([x0, y0, x1, y1])
    }

    /// One grade step over a rectangle, as one CPU grade modifier does over its box.
    pub fn grade_rect(&mut self, rect: [u32; 4], step: Grade) -> Result<(), GpuError> {
        let Some([x0, y0, x1, y1]) = self.clip(rect) else {
            return Ok(());
        };
        let (kind, value) = match step {
            Grade::Gain(g) => (0u32, g),
            Grade::Contrast(k) => (1u32, k),
            Grade::Saturate(a) => (2u32, a),
        };
        let params = [
            kind,
            pack_f(value as f32),
            pack_i(x0),
            pack_i(y0),
            pack_i(x1),
            pack_i(y1),
            0,
            0,
        ];
        let next = self.gpu.take(self.width, self.height, Kind::Work);
        {
            let cv = Self::view(self.cur());
            let nv = Self::view(&next);
            self.gpu.run(&self.gpu.pipes.grade, params, &cv, &cv, &nv);
        }
        self.swap_cur(next);
        Ok(())
    }

    /// Composite another GPU frame of the same size, with its top-left at (`dx`, `dy`): the
    /// GPU form of `Canvas::composite_at`, for a layer that was drawn on the GPU.
    pub fn composite_frame(
        &mut self,
        src: &Frame<'_>,
        dx: f64,
        dy: f64,
        alpha: f64,
        mode: Blend,
    ) -> Result<(), GpuError> {
        let params = [
            pack_i(dx.round() as i32),
            pack_i(dy.round() as i32),
            pack_i(src.width as i32),
            pack_i(src.height as i32),
            pack_f(alpha as f32),
            blend_index(mode),
            0,
            0,
        ];
        let next = self.gpu.take(self.width, self.height, Kind::Work);
        {
            let (lv, cv, nv) = (
                Self::view(src.cur()),
                Self::view(self.cur()),
                Self::view(&next),
            );
            self.gpu
                .run(&self.gpu.pipes.composite, params, &cv, &lv, &nv);
        }
        self.swap_cur(next);
        Ok(())
    }

    /// Glow and drop-shadow: lay a blurred copy of `src`'s coverage under this frame, as the
    /// CPU's `silhouette_shadow`. Only `rect` is touched. `radius` is the blur radius and
    /// `offset` the shift, both already in pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn silhouette_from(
        &mut self,
        src: &Frame<'_>,
        rect: [u32; 4],
        radius: f64,
        strength: f64,
        color: Rgba,
        offset: [f64; 2],
        mode: Blend,
    ) -> Result<(), GpuError> {
        if strength <= 0.0 {
            return Ok(());
        }
        let Some([x0, y0, x1, y1]) = self.clip(rect) else {
            return Ok(());
        };
        let (w, h) = (self.width, self.height);
        let r = (radius.max(1.0) / 3.0).round().max(1.0) as i32;
        let (dx, dy) = (offset[0].round() as i32, offset[1].round() as i32);
        let p = &self.gpu.pipes;
        let ta = self.gpu.take(w, h, Kind::Work);
        let tb = self.gpu.take(w, h, Kind::Work);
        let cv = Self::view(self.cur());
        let (va, vb) = (Self::view(&ta), Self::view(&tb));
        let sp = [
            pack_i(dx),
            pack_i(dy),
            pack_i(x0),
            pack_i(y0),
            pack_i(x1),
            pack_i(y1),
            pack_i(src.width as i32),
            pack_i(src.height as i32),
        ];
        let own = Self::view(src.cur());
        self.gpu.run(&p.shadow_src, sp, &own, &cv, &va);
        let hp = [
            pack_i(r),
            pack_i(w as i32),
            pack_i(h as i32),
            pack_i(x0),
            pack_i(y0),
            pack_i(x1),
            pack_i(y1),
            0,
        ];
        // Three box iterations, each H then V twice: as `silhouette_shadow`.
        for _ in 0..3 {
            self.gpu.run(&p.hblur, hp, &va, &cv, &vb);
            self.gpu.run(&p.vblur, hp, &vb, &cv, &va);
            self.gpu.run(&p.hblur, hp, &va, &cv, &vb);
            self.gpu.run(&p.vblur, hp, &vb, &cv, &va);
        }
        let cp = [
            pack_i(x0),
            pack_i(y0),
            pack_i(x1),
            pack_i(y1),
            ((color.r as u32) << 16) | ((color.g as u32) << 8) | color.b as u32,
            pack_f(strength as f32),
            blend_index(mode),
            0,
        ];
        let next = self.gpu.take(w, h, Kind::Work);
        let nv = Self::view(&next);
        self.gpu.run(&p.shadow_comp, cp, &cv, &va, &nv);
        self.gpu.give(w, h, Kind::Work, ta);
        self.gpu.give(w, h, Kind::Work, tb);
        self.swap_cur(next);
        Ok(())
    }

    /// Exposure (in stops), contrast and saturation, applied in that order in linear light,
    /// with the same per-step 8-bit rounding as the CPU grade modifiers.
    pub fn grade(&mut self, exposure: f64, contrast: f64, saturate: f64) -> Result<(), GpuError> {
        let full = [0, 0, self.width, self.height];
        self.grade_rect(full, Grade::Gain(2f64.powf(exposure)))?;
        self.grade_rect(full, Grade::Contrast(contrast))?;
        self.grade_rect(full, Grade::Saturate(saturate))
    }

    /// Copy the frame back to the host as a straight RGBA8 `Canvas`.
    pub fn read(&mut self) -> Result<Canvas, GpuError> {
        let (w, h) = (self.width, self.height);
        let gpu = self.gpu;
        let out = gpu.take(w, h, Kind::Out);
        {
            let cv = Self::view(self.cur());
            let ov = Self::view(&out);
            gpu.run(&gpu.pipes.out, [0; 8], &cv, &cv, &ov);
        }
        // Rows in a buffer copy must be a multiple of 256 bytes.
        let row = w * 4;
        let padded = row.div_ceil(256) * 256;
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kinema-gpu readback"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kinema-gpu readback"),
            });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &out,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit(Some(enc.finish()));

        let slice = buf.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        gpu.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .map_err(|e| GpuError::failed(format!("poll failed: {e}")))?;
        rx.recv()
            .map_err(|e| GpuError::failed(format!("map callback lost: {e}")))?
            .map_err(|e| GpuError::failed(format!("buffer map failed: {e}")))?;

        let mut data = Vec::with_capacity((row as usize) * (h as usize));
        {
            let mapped = slice
                .get_mapped_range()
                .map_err(|e| GpuError::failed(format!("mapped range: {e}")))?;
            for y in 0..h as usize {
                let start = y * padded as usize;
                data.extend_from_slice(&mapped[start..start + row as usize]);
            }
        }
        buf.unmap();
        gpu.give(w, h, Kind::Out, out);
        Ok(Canvas {
            width: w,
            height: h,
            data,
        })
    }
}
