//! A mesh kept on the device and drawn from any view (SPEC-0323). Nothing is sent again when the
//! view or the colours change but a few shader inputs.

use std::time::{Duration, Instant};

use engine_api::{ChartMesh, ChartView, MAX_PICTURE_PIXELS, TILE_UNITS};

use crate::RenderError;
use crate::gpu::{FORMAT, Renderer, SAMPLES, device_error, wait};
use crate::stamps::Stamps;

pub(crate) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
/// The colours that the shader takes.
const COLOURS: usize = 256;
/// The bytes of the view, before the colours.
const VIEW: usize = 32;

const SHADER: &str = "
struct View {
    offset: vec2<f32>, size: vec2<f32>, scale: f32, world: f32, stamps: vec2<f32>,
    colours: array<vec4<f32>, 256>,
}
@group(0) @binding(0) var<uniform> view: View;

struct Drawn {
    @builtin(position) at: vec4<f32>,
    @location(0) colour: vec4<f32>,
    @location(1) along: f32,
    @location(2) dash: vec2<f32>,
}

// Nothing of what is not meant for so small a scale: its corners are put outside.
fn seen(at: vec4<f32>, from_pixels: f32) -> vec4<f32> {
    return select(at, vec4<f32>(2.0, 2.0, 2.0, 1.0), view.world < from_pixels);
}

fn placed(pixels: vec2<f32>, rank: u32) -> vec4<f32> {
    let clip = pixels / view.size * 2.0 - vec2<f32>(1.0, 1.0);
    // What is drawn later is nearer.
    return vec4<f32>(clip.x, -clip.y, 1.0 - f32(rank + 1u) / 65536.0, 1.0);
}

@vertex fn corner(
    @location(0) at: vec2<f32>,
    @location(1) look: vec2<u32>,
    @location(2) from_pixels: f32,
) -> Drawn {
    let pixels = (at + view.offset) * view.scale;
    let shown = seen(placed(pixels, look.y), from_pixels);
    return Drawn(shown, view.colours[look.x], 0.0, vec2<f32>(0.0, 0.0));
}

// A line is a box of two triangles about its segment, half a width longer at each end.
@vertex fn segment(
    @builtin(vertex_index) index: u32,
    @location(0) ends: vec4<f32>,
    @location(1) along: f32,
    @location(2) width: f32,
    @location(3) dash: vec2<f32>,
    @location(4) look: vec2<u32>,
    @location(5) from_pixels: f32,
) -> Drawn {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let corner = corners[index];
    let start = (ends.xy + view.offset) * view.scale;
    let end = (ends.zw + view.offset) * view.scale;
    let step = end - start;
    let length = length(step);
    let forward = select(vec2<f32>(1.0, 0.0), step / length, length > 0.0);
    let side = vec2<f32>(-forward.y, forward.x);
    let half = width / 2.0;
    let past = (corner.x * 2.0 - 1.0) * half;
    let pixels = mix(start, end, corner.x) + forward * past + side * (corner.y * half);
    let distance = along * view.scale + corner.x * length + past;
    let shown = seen(placed(pixels, look.y), from_pixels);
    return Drawn(shown, view.colours[look.x], distance, dash);
}

@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var nearby: sampler;

struct Stamped {
    @builtin(position) at: vec4<f32>,
    @location(0) texel: vec2<f32>,
}

// A stamp is its symbol's box of the atlas, turned about the pivot.
@vertex fn stamp(
    @builtin(vertex_index) index: u32,
    @location(0) at: vec2<f32>,
    @location(1) offset: vec2<f32>,
    @location(2) turn: f32,
    @location(3) reach: vec4<f32>,
    @location(4) corner_of: vec2<f32>,
    @location(5) look: vec2<u32>,
    @location(6) from_pixels: f32,
) -> Stamped {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let corner = corners[index];
    var pivot = (at + view.stamps) * view.world + offset;
    // An upright symbol is put on whole pixels, as its texels are, to keep it sharp.
    if turn == 0.0 {
        pivot = floor(pivot + vec2<f32>(0.5, 0.5));
    }
    let local = reach.xy + corner * reach.zw;
    let angle = radians(turn);
    let turned = vec2<f32>(
        local.x * cos(angle) - local.y * sin(angle),
        local.x * sin(angle) + local.y * cos(angle),
    );
    let shown = seen(placed(pivot + turned, look.x), from_pixels);
    return Stamped(shown, corner_of + corner * reach.zw);
}

struct Pattern { vectors: vec4<f32>, reach: vec4<f32>, slot: vec4<f32> }
@group(0) @binding(3) var<uniform> patterns: array<Pattern, 64>;

struct Filled {
    @builtin(position) at: vec4<f32>,
    // Pixels from the level's origin, which the lattice is set from.
    @location(0) within: vec2<f32>,
    @location(1) @interpolate(flat) pattern: u32,
}

@vertex fn patterned(
    @location(0) at: vec2<f32>,
    @location(1) look: vec2<u32>,
    @location(2) from_pixels: f32,
) -> Filled {
    let pixels = (at + view.offset) * view.scale;
    return Filled(seen(placed(pixels, look.y), from_pixels), at * view.scale, look.x);
}

// The repeats about a place: those of the row and the column it is in, and of their neighbours.
@fragment fn filled(filled: Filled) -> @location(0) vec4<f32> {
    let pattern = patterns[filled.pattern];
    let one = pattern.vectors.xy;
    let two = pattern.vectors.zw;
    let det = one.x * two.y - one.y * two.x;
    let p = filled.within;
    let across = floor((p.x * two.y - p.y * two.x) / det);
    let down = floor((one.x * p.y - one.y * p.x) / det);
    let size = vec2<f32>(textureDimensions(atlas));
    var colour = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    for (var j = -1.0; j <= 2.0; j += 1.0) {
        for (var i = -1.0; i <= 2.0; i += 1.0) {
            let local = p - one * (across + i) - two * (down + j) - pattern.reach.xy;
            if all(local >= vec2<f32>(0.0, 0.0)) && all(local < pattern.reach.zw) {
                let uv = (pattern.slot.xy + local) / size;
                let texel = textureSampleLevel(atlas, nearby, uv, 0.0);
                colour = texel + colour * (1.0 - texel.a);
            }
        }
    }
    return colour;
}

// The atlas holds colours multiplied by their cover.
@fragment fn sampled(stamped: Stamped) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(atlas));
    return textureSample(atlas, nearby, stamped.texel / size);
}

@fragment fn colour(drawn: Drawn) -> @location(0) vec4<f32> {
    if drawn.dash.y > 0.0 && fract(drawn.along / drawn.dash.y) * drawn.dash.y > drawn.dash.x {
        discard;
    }
    return drawn.colour;
}
";

struct Level {
    corners: wgpu::Buffer,
    opaque: (wgpu::Buffer, u32),
    translucent: (wgpu::Buffer, u32),
    lines: (wgpu::Buffer, u32),
    patterned: (wgpu::Buffer, u32),
    /// The stamps of the line styles of this level.
    stamped: Option<(wgpu::Buffer, u32)>,
}

/// A mesh on the device.
pub struct Scene {
    /// The mesh without its geometry: what a view is chosen and placed by.
    mesh: ChartMesh,
    levels: Vec<Level>,
    view: wgpu::Buffer,
    bind: wgpu::BindGroup,
    /// Opaque areas, lines, and the areas that let them through.
    pipelines: [wgpu::RenderPipeline; 3],
    stamps: Option<Stamps>,
}

/// What one size of view draws into.
struct Targets {
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolved: wgpu::Texture,
}

pub(crate) fn words(numbers: impl Iterator<Item = [u8; 4]>) -> Vec<u8> {
    numbers.flatten().collect()
}

pub(crate) fn pair(a: u16, b: u16) -> [u8; 4] {
    let ([a0, a1], [b0, b1]) = (a.to_ne_bytes(), b.to_ne_bytes());
    [a0, a1, b0, b1]
}

impl Renderer {
    /// A buffer that holds the bytes, and at least one word.
    pub(crate) fn stored(
        &self,
        bytes: &[u8],
        usage: wgpu::BufferUsages,
    ) -> Result<wgpu::Buffer, RenderError> {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes.len().max(4) as u64,
            usage,
            mapped_at_creation: true,
        });
        if !bytes.is_empty() {
            buffer
                .get_mapped_range_mut(..)
                .map_err(device_error)?
                .copy_from_slice(bytes);
        }
        buffer.unmap();
        Ok(buffer)
    }

    /// Puts a mesh on the device.
    ///
    /// # Errors
    ///
    /// The device fails, or has no room for it.
    pub fn scene(&self, mesh: &ChartMesh) -> Result<Scene, RenderError> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let mut levels = Vec::new();
        for level in &mesh.levels {
            let bytes_of = |corners: &[engine_api::ChartMeshCorner]| {
                words(corners.iter().flat_map(|corner| {
                    let [x, y] = corner.at.map(f32::to_ne_bytes);
                    let from = corner.from_pixels.to_ne_bytes();
                    [x, y, pair(corner.colour, corner.rank), from]
                }))
            };
            let corners = bytes_of(&level.corners);
            let patterned = bytes_of(&level.patterned);
            let lines = words(level.lines.iter().flat_map(|line| {
                let [fx, fy] = line.from.map(f32::to_ne_bytes);
                let [tx, ty] = line.to.map(f32::to_ne_bytes);
                let [dash, whole] = line.dash.map(f32::to_ne_bytes);
                let along = line.along.to_ne_bytes();
                let width = line.width.to_ne_bytes();
                let look = pair(line.colour, line.rank);
                let from = line.from_pixels.to_ne_bytes();
                [fx, fy, tx, ty, along, width, dash, whole, look, from]
            }));
            let indices = |indices: &[u32]| {
                let bytes = words(indices.iter().map(|i| i.to_ne_bytes()));
                let count = u32::try_from(indices.len()).unwrap_or(0);
                Ok::<_, RenderError>((self.stored(&bytes, wgpu::BufferUsages::INDEX)?, count))
            };
            levels.push(Level {
                corners: self.stored(&corners, wgpu::BufferUsages::VERTEX)?,
                opaque: indices(&level.opaque)?,
                translucent: indices(&level.translucent)?,
                lines: (
                    self.stored(&lines, wgpu::BufferUsages::VERTEX)?,
                    u32::try_from(level.lines.len()).unwrap_or(0),
                ),
                stamped: None,
                patterned: (
                    self.stored(&patterned, wgpu::BufferUsages::VERTEX)?,
                    u32::try_from(level.patterned.len()).unwrap_or(0),
                ),
            });
        }
        let view = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (VIEW + COLOURS * 16) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shader = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
        let layout = self
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        let shared = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
        let corner = wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint16x2, 2 => Float32];
        let segment = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32, 2 => Float32, 3 => Float32x2, 4 => Uint16x2,
            5 => Float32
        ];
        let pipeline = |entry, attributes, stride, step_mode, write| {
            self.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: None,
                    layout: Some(&shared),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(entry),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: stride,
                            step_mode,
                            attributes,
                        })],
                    },
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH,
                        depth_write_enabled: Some(write),
                        depth_compare: Some(wgpu::CompareFunction::LessEqual),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState {
                        count: SAMPLES,
                        ..wgpu::MultisampleState::default()
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("colour"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: FORMAT,
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        };
        let vertex = wgpu::VertexStepMode::Vertex;
        let instance = wgpu::VertexStepMode::Instance;
        let pipelines = [
            pipeline("corner", &corner, 16, vertex, true),
            pipeline("segment", &segment, 40, instance, true),
            pipeline("corner", &corner, 16, vertex, false),
        ];
        if let Some(error) = wait(scope.pop()) {
            return Err(device_error(error));
        }
        let stamps = Stamps::new(self, &shader, &view, mesh)?;
        if let Some(stamps) = &stamps {
            for (level, buffers) in mesh.levels.iter().zip(&mut levels) {
                buffers.stamped = Some(stamps.instances_of(self, &level.stamps)?);
            }
        }
        let mut scene = Scene {
            stamps,
            mesh: ChartMesh {
                background: mesh.background,
                colours: Vec::new(),
                levels: mesh
                    .levels
                    .iter()
                    .map(|level| engine_api::ChartMeshLevel {
                        zoom: level.zoom,
                        origin: level.origin,
                        ..engine_api::ChartMeshLevel::default()
                    })
                    .collect(),
                symbols: mesh.symbols.clone(),
                patterns: Vec::new(),
                stamps: Vec::new(),
                stamp_origin: mesh.stamp_origin,
                bounds: mesh.bounds,
                left_out: mesh.left_out.clone(),
            },
            levels,
            view,
            bind,
            pipelines,
        };
        self.set_colours(&mut scene, mesh.background, &mesh.colours)?;
        Ok(scene)
    }

    /// Other colours in the places of the mesh's, such as another palette's.
    ///
    /// # Errors
    ///
    /// The device fails to draw the symbols in them; their old colours are then kept.
    pub fn set_colours(
        &self,
        scene: &mut Scene,
        background: [u8; 3],
        colours: &[[u8; 4]],
    ) -> Result<(), RenderError> {
        scene.mesh.background = background;
        let bytes = words(
            colours
                .iter()
                .take(COLOURS)
                .flat_map(|colour| colour.map(|part| (f32::from(part) / 255.0).to_ne_bytes())),
        );
        self.queue.write_buffer(&scene.view, VIEW as u64, &bytes);
        match &mut scene.stamps {
            Some(stamps) => stamps.paint(self, &scene.mesh.symbols, colours),
            None => Ok(()),
        }
    }

    fn targets(&self, view: &ChartView) -> Result<Targets, RenderError> {
        let sides = 1..=MAX_PICTURE_PIXELS;
        if !(sides.contains(&view.width) && sides.contains(&view.height)) {
            return Err(RenderError::Size);
        }
        let texture = |format, samples, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: view.width,
                    height: view.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let shown = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        let on =
            |texture: wgpu::Texture| texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Targets {
            samples: on(texture(FORMAT, SAMPLES, attachment)),
            depth: on(texture(DEPTH, SAMPLES, attachment)),
            resolved: texture(FORMAT, 1, attachment | shown),
        })
    }

    fn encode(&self, scene: &Scene, view: &ChartView, targets: &Targets) {
        let level = scene.mesh.level_for(view.pixels);
        let at = level.and_then(|level| {
            let at = scene
                .mesh
                .levels
                .iter()
                .position(|one| one.zoom == level.zoom)?;
            Some((level, scene.levels.get(at)?))
        });
        if let Some((level, _)) = at {
            let units = f64::from(1_u32 << level.zoom.min(30)) * TILE_UNITS;
            // Worked out in full precision here: the shader sees small numbers only.
            let numbers = [
                ((level.origin[0] - view.origin[0]) * units) as f32,
                ((level.origin[1] - view.origin[1]) * units) as f32,
                view.width as f32,
                view.height as f32,
                (view.pixels / units) as f32,
                view.pixels as f32,
                (scene.mesh.stamp_origin[0] - view.origin[0]) as f32,
                (scene.mesh.stamp_origin[1] - view.origin[1]) as f32,
            ];
            let bytes = words(numbers.iter().map(|number| number.to_ne_bytes()));
            self.queue.write_buffer(&scene.view, 0, &bytes);
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let [r, g, b] = scene.mesh.background.map(|part| f64::from(part) / 255.0);
            let resolved = targets
                .resolved
                .create_view(&wgpu::TextureViewDescriptor::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.samples,
                    depth_slice: None,
                    resolve_target: Some(&resolved),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..wgpu::RenderPassDescriptor::default()
            });
            if let Some((_, buffers)) = at {
                let [opaque, line, translucent] = &scene.pipelines;
                pass.set_bind_group(0, &scene.bind, &[]);
                let areas = |pass: &mut wgpu::RenderPass<'_>,
                             pipeline,
                             (indices, count): &(wgpu::Buffer, u32)| {
                    pass.set_pipeline(pipeline);
                    pass.set_vertex_buffer(0, buffers.corners.slice(..));
                    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..*count, 0, 0..1);
                };
                areas(&mut pass, opaque, &buffers.opaque);
                pass.set_pipeline(line);
                pass.set_vertex_buffer(0, buffers.lines.0.slice(..));
                pass.draw(0..6, 0..buffers.lines.1);
                areas(&mut pass, translucent, &buffers.translucent);
                if let Some(stamps) = &scene.stamps {
                    stamps.fill(&mut pass, &buffers.patterned.0, buffers.patterned.1);
                    if let Some((instances, count)) = &buffers.stamped {
                        stamps.draw_these(&mut pass, instances, *count);
                    }
                    stamps.draw(&mut pass);
                }
            }
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Draws a view of the scene, row by row from the top.
    ///
    /// # Errors
    ///
    /// The size is out of range, or the device fails.
    pub fn view_pixels(
        &self,
        scene: &Scene,
        view: &ChartView,
    ) -> Result<Vec<[u8; 3]>, RenderError> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let targets = self.targets(view)?;
        self.encode(scene, view, &targets);
        if let Some(error) = wait(scope.pop()) {
            return Err(device_error(error));
        }
        self.read(&targets.resolved, view.width)
    }

    /// A view of the scene as PNG.
    ///
    /// # Errors
    ///
    /// As for [`Renderer::view_pixels`].
    pub fn view_png(&self, scene: &Scene, view: &ChartView) -> Result<Vec<u8>, RenderError> {
        let pixels = self.view_pixels(scene, view)?;
        crate::png::write(view.width, view.height, &pixels).map_err(device_error)
    }

    /// The times of `frames` frames of a view that moves a pixel east with each, from the start
    /// of a frame until the device has drawn it.
    ///
    /// # Errors
    ///
    /// As for [`Renderer::view_pixels`].
    pub fn frame_times(
        &self,
        scene: &Scene,
        view: &ChartView,
        frames: u32,
    ) -> Result<Vec<Duration>, RenderError> {
        let targets = self.targets(view)?;
        let mut moved = *view;
        let mut times = Vec::new();
        for _ in 0..frames {
            moved.origin[0] += 1.0 / moved.pixels;
            let start = Instant::now();
            self.encode(scene, &moved, &targets);
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(device_error)?;
            times.push(start.elapsed());
        }
        Ok(times)
    }
}
