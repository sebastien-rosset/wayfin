//! The device that draws, without a window.

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use engine_api::{ChartPicture, MAX_PICTURE_PIXELS};

use crate::mesh::{Mesh, Step, Vertex};
use crate::text::{Gpu, Writer};
use crate::turned::outlined;

/// The samples of each pixel, for softened edges.
pub(crate) const SAMPLES: u32 = 4;
pub(crate) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const STENCIL: wgpu::TextureFormat = wgpu::TextureFormat::Stencil8;
/// The corners of one buffer: a whole number of triangles, under the smallest limit.
const CORNERS: usize = 3 * 1_000_000;

/// The bit of the stencil that the rings of a fill turn.
const FILL: u32 = 0x01;
/// The bit that the rings of a pattern's cut turn.
const CUT: u32 = 0x80;

const SHADER: &str = "
struct Corner { @builtin(position) at: vec4<f32>, @location(0) colour: vec4<f32> }
@vertex fn corner(@location(0) at: vec2<f32>, @location(1) colour: vec4<f32>) -> Corner {
    return Corner(vec4<f32>(at, 0.0, 1.0), colour);
}
@fragment fn colour(corner: Corner) -> @location(0) vec4<f32> {
    return corner.colour;
}
";

/// The steps that have a pipeline.
const STEPS: [Step; 8] = [
    Step::Stencil,
    Step::Cover,
    Step::Paint,
    Step::Clip,
    Step::InnerStencil,
    Step::InnerCover,
    Step::InnerPaint,
    Step::Unclip,
];

/// Why nothing was drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// The machine has no graphics adapter, and why none was found. On Linux, Mesa's drivers
    /// give one that runs on the processor.
    NoAdapter(String),
    /// The width or the height is nothing or over [`MAX_PICTURE_PIXELS`].
    Size,
    /// The device failed.
    Device(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoAdapter(why) => write!(f, "no graphics adapter to draw with: {why}"),
            Self::Size => write!(f, "the picture's size is out of range"),
            Self::Device(why) => write!(f, "drawing failed: {why}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Waits for a future. Those of wgpu on a machine's own drivers are ready at once or when the
/// device is polled.
pub(crate) fn wait<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(done) = future.as_mut().poll(&mut context) {
            return done;
        }
        std::thread::yield_now();
    }
}

/// A device with what it needs to draw pictures.
pub struct Renderer {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    /// In the order of [`STEPS`].
    pipelines: Vec<wgpu::RenderPipeline>,
    glyphs: glyphon::Cache,
}

fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    step: Step,
) -> wgpu::RenderPipeline {
    // The stencil has two bits: one turned by the rings of a fill, one by those of the cut of
    // a pattern. Inside the cut, the reference is both.
    let (colour, cut) = (wgpu::ColorWrites::ALL, CUT);
    let none = wgpu::ColorWrites::empty();
    let keep = wgpu::StencilOperation::Keep;
    let zero = wgpu::StencilOperation::Zero;
    let invert = wgpu::StencilOperation::Invert;
    let always = wgpu::CompareFunction::Always;
    let equal = wgpu::CompareFunction::Equal;
    let (compare, fail_op, pass_op, read_mask, write_mask, writes) = match step {
        Step::Stencil | Step::InnerStencil => (always, keep, invert, FILL, FILL, none),
        Step::Cover => (
            wgpu::CompareFunction::NotEqual,
            keep,
            zero,
            FILL,
            FILL,
            colour,
        ),
        // What was turned outside the cut is cleared as well.
        Step::InnerCover => (equal, zero, zero, FILL | cut, FILL, colour),
        Step::Paint | Step::Text(_) => (always, keep, keep, 0, 0, colour),
        Step::InnerPaint => (equal, keep, keep, cut, 0, colour),
        Step::Clip => (always, keep, invert, cut, cut, none),
        Step::Unclip => (always, keep, zero, cut, cut, none),
    };
    let face = wgpu::StencilFaceState {
        compare,
        fail_op,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op,
    };
    let attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("corner"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attributes,
            })],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: STENCIL,
            depth_write_enabled: None,
            depth_compare: None,
            stencil: wgpu::StencilState {
                front: face,
                back: face,
                read_mask,
                write_mask,
            },
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: SAMPLES,
            ..wgpu::MultisampleState::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("colour"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: writes,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn device_error(error: impl std::fmt::Display) -> RenderError {
    RenderError::Device(error.to_string())
}

impl Renderer {
    /// Opens a graphics adapter of the machine.
    ///
    /// # Errors
    ///
    /// The machine has none, or it does not give a device.
    pub fn new() -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = wait(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .map_err(|error| RenderError::NoAdapter(error.to_string()))?;
        let (device, queue) = wait(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..wgpu::DeviceDescriptor::default()
        }))
        .map_err(device_error)?;
        Ok(Self::with_device(device, queue))
    }

    /// Draws with a device that something else opened, such as a screen's, so that what is
    /// drawn can be shown without a copy (SPEC-0290).
    #[must_use]
    pub fn with_device(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipelines = STEPS
            .iter()
            .map(|&step| pipeline(&device, &shader, step))
            .collect();
        let glyphs = glyphon::Cache::new(&device);
        Self {
            glyphs,
            device,
            queue,
            pipelines,
        }
    }

    /// The device and queue drawn with.
    #[must_use]
    pub fn device(&self) -> (&wgpu::Device, &wgpu::Queue) {
        (&self.device, &self.queue)
    }

    /// The picture as PNG.
    ///
    /// # Errors
    ///
    /// As for [`Renderer::pixels`].
    pub fn png(&self, picture: &ChartPicture) -> Result<Vec<u8>, RenderError> {
        let pixels = self.pixels(picture)?;
        crate::png::write(picture.width, picture.height, &pixels).map_err(device_error)
    }

    /// Draws the picture into a texture of its size, which can be read back or shown by a
    /// screen that shares the device.
    ///
    /// # Errors
    ///
    /// The size is out of range, or the device fails.
    pub fn texture(&self, picture: &ChartPicture) -> Result<wgpu::Texture, RenderError> {
        let sides = 1..=MAX_PICTURE_PIXELS;
        if !(sides.contains(&picture.width) && sides.contains(&picture.height)) {
            return Err(RenderError::Size);
        }
        self.texture_over(picture, 1.0)
    }

    /// As [`Renderer::texture`], over a background that covers so much. With a cover of nothing
    /// and a black background, the colours of what is drawn are multiplied by their cover.
    pub(crate) fn texture_over(
        &self,
        picture: &ChartPicture,
        cover: f64,
    ) -> Result<wgpu::Texture, RenderError> {
        let sides = 1..=MAX_PICTURE_PIXELS;
        if !(sides.contains(&picture.width) && sides.contains(&picture.height)) {
            return Err(RenderError::Size);
        }
        let picture = outlined(picture);
        let picture = picture.as_ref();
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let size = wgpu::Extent3d {
            width: picture.width,
            height: picture.height,
            depth_or_array_layers: 1,
        };
        let texture = |format, samples, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let samples = texture(FORMAT, SAMPLES, attachment);
        let stencil = texture(STENCIL, SAMPLES, attachment);
        let shown = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        let resolved = texture(FORMAT, 1, attachment | shown);
        let view =
            |texture: &wgpu::Texture| texture.create_view(&wgpu::TextureViewDescriptor::default());
        let (samples, stencil, target) = (view(&samples), view(&stencil), view(&resolved));

        let mesh = Mesh::of(picture);
        let multisample = wgpu::MultisampleState {
            count: SAMPLES,
            ..wgpu::MultisampleState::default()
        };
        // A text takes no part in the stencil.
        let ignored = wgpu::DepthStencilState {
            format: STENCIL,
            depth_write_enabled: None,
            depth_compare: None,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };
        let writer = Writer::prepare(
            &Gpu {
                device: &self.device,
                queue: &self.queue,
                cache: &self.glyphs,
                format: FORMAT,
                multisample,
                depth_stencil: ignored,
            },
            picture,
            &mesh.texts,
        )?;
        let buffers: Vec<wgpu::Buffer> = mesh
            .vertices
            .chunks(CORNERS)
            .map(|corners| self.buffer(corners))
            .collect::<Result<_, _>>()?;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let [r, g, b] = picture.background.map(|part| f64::from(part) / 255.0);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &samples,
                    depth_slice: None,
                    resolve_target: Some(&target),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: cover }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &stencil,
                    depth_ops: None,
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                ..wgpu::RenderPassDescriptor::default()
            });
            let mut from = 0;
            for &(step, to) in &mesh.steps {
                if let Step::Text(run) = step {
                    writer.draw(run, &mut pass)?;
                    continue;
                }
                let inner = matches!(step, Step::InnerCover | Step::InnerPaint);
                pass.set_stencil_reference(if inner { FILL | CUT } else { 0 });
                let Some(pipeline) = STEPS
                    .iter()
                    .position(|&one| one == step)
                    .and_then(|at| self.pipelines.get(at))
                else {
                    continue;
                };
                pass.set_pipeline(pipeline);
                // A run may go on from one buffer into the next.
                let (mut from_here, to) = (from as usize, to as usize);
                while from_here < to {
                    let buffer = from_here / CORNERS;
                    let first = buffer * CORNERS;
                    let end = to.min(first + CORNERS);
                    let Some(buffer) = buffers.get(buffer) else {
                        break;
                    };
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    #[allow(clippy::cast_possible_truncation)]
                    pass.draw((from_here - first) as u32..(end - first) as u32, 0..1);
                    from_here = end;
                }
                from = u32::try_from(to).unwrap_or(u32::MAX);
            }
        }
        self.queue.submit([encoder.finish()]);
        if let Some(error) = wait(scope.pop()) {
            return Err(device_error(error));
        }
        Ok(resolved)
    }

    /// Draws the picture, row by row from the top.
    ///
    /// # Errors
    ///
    /// The size is out of range, or the device fails.
    pub fn pixels(&self, picture: &ChartPicture) -> Result<Vec<[u8; 3]>, RenderError> {
        let resolved = self.texture(picture)?;
        self.read(&resolved, picture.width)
    }

    /// The pixels of a drawn texture, row by row from the top.
    pub(crate) fn read(
        &self,
        resolved: &wgpu::Texture,
        width: u32,
    ) -> Result<Vec<[u8; 3]>, RenderError> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let read = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row) * u64::from(resolved.height()),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            resolved.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            resolved.size(),
        );
        self.queue.submit([encoder.finish()]);
        if let Some(error) = wait(scope.pop()) {
            return Err(device_error(error));
        }

        let (done, mapped) = std::sync::mpsc::channel();
        read.map_async(wgpu::MapMode::Read, .., move |result| {
            // The receiver waits below.
            let _ = done.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(device_error)?;
        mapped.recv().map_err(device_error)?.map_err(device_error)?;
        let data = read.get_mapped_range(..).map_err(device_error)?;
        Ok(data
            .chunks_exact(row as usize)
            .flat_map(|line| line.as_chunks::<4>().0.iter().take(width as usize))
            .map(|&[r, g, b, _]| [r, g, b])
            .collect())
    }

    /// A buffer that holds the corners.
    fn buffer(&self, corners: &[Vertex]) -> Result<wgpu::Buffer, RenderError> {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of_val(corners) as u64,
            usage: wgpu::BufferUsages::VERTEX,
            mapped_at_creation: true,
        });
        let bytes: Vec<u8> = corners
            .as_flattened()
            .iter()
            .flat_map(|number| number.to_ne_bytes())
            .collect();
        buffer
            .get_mapped_range_mut(..)
            .map_err(device_error)?
            .copy_from_slice(&bytes);
        buffer.unmap();
        Ok(buffer)
    }
}
