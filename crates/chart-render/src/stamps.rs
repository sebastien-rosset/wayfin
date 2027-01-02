//! The symbols of a scene (SPEC-0350). Each symbol is drawn once into an atlas, a picture that
//! covers nothing where no symbol is, and every stamp is one box of it. Another palette draws the
//! atlas again; the stamps stay on the device.

use engine_api::{
    ChartMesh, ChartMeshShape, ChartMeshSymbol, ChartPicture, MAX_PICTURE_PIXELS, PictureShape,
};

use crate::RenderError;
use crate::gpu::{FORMAT, Renderer, SAMPLES, device_error, wait};
use crate::scene::{DEPTH, pair, words};

/// The width of an atlas, unless a symbol is wider.
const WIDTH: u32 = 1024;
/// The bytes of a stamp.
const STRIDE: u64 = 48;

/// Where a symbol is: from its pivot, and in the atlas, in pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Slot {
    low: [f32; 2],
    size: [f32; 2],
    from: [f32; 2],
}

/// The slots of the symbols, in rows, and the size of the atlas. A symbol that is empty or too
/// large for any atlas has a slot without a size.
fn pack(symbols: &[ChartMeshSymbol]) -> (Vec<Slot>, u32, u32) {
    let most = MAX_PICTURE_PIXELS as f32;
    let boxes: Vec<Option<([f32; 2], [f32; 2])>> = symbols
        .iter()
        .map(|symbol| {
            let mut bounds: Option<[f32; 4]> = None;
            for shape in &symbol.shapes {
                let half = shape.width / 2.0;
                for &[x, y] in shape.runs.iter().flatten() {
                    let [w, n, e, s] = bounds.unwrap_or([x, y, x, y]);
                    bounds = Some([
                        w.min(x - half),
                        n.min(y - half),
                        e.max(x + half),
                        s.max(y + half),
                    ]);
                }
            }
            // A pixel more on each side for the softened edges.
            let [w, n, e, s] = bounds?;
            let low = [w.floor() - 1.0, n.floor() - 1.0];
            let size = [e.ceil() + 1.0 - low[0], s.ceil() + 1.0 - low[1]];
            size.iter()
                .all(|&side| side > 0.0 && side <= most)
                .then_some((low, size))
        })
        .collect();
    let widest = boxes.iter().flatten().map(|one| one.1[0] as u32).max();
    let width = widest.unwrap_or(0).max(WIDTH);
    let (mut x, mut y, mut row) = (0.0_f32, 0.0_f32, 0.0_f32);
    let slots = boxes
        .into_iter()
        .map(|one| {
            let Some((low, size)) = one else {
                return Slot::default();
            };
            if x + size[0] > width as f32 {
                (x, y, row) = (0.0, y + row, 0.0);
            }
            let slot = Slot {
                low,
                size,
                from: [x, y],
            };
            x += size[0];
            row = row.max(size[1]);
            slot
        })
        .collect();
    (slots, width, (y + row).max(1.0) as u32)
}

/// A shape of a symbol in its slot, in a colour of the table.
fn shape(shape: &ChartMeshShape, slot: Slot, colours: &[[u8; 4]]) -> Option<PictureShape> {
    let &[r, g, b, cover] = colours.get(usize::from(shape.colour))?;
    let place = |&[x, y]: &[f32; 2]| {
        (
            f64::from(x - slot.low[0] + slot.from[0]),
            f64::from(y - slot.low[1] + slot.from[1]),
        )
    };
    let runs = shape.runs.iter();
    Some(if shape.width > 0.0 {
        PictureShape::Stroke {
            segments: runs
                .flat_map(|run| run.windows(2).map(|two| [place(&two[0]), place(&two[1])]))
                .collect(),
            width: f64::from(shape.width),
            colour: [r, g, b],
        }
    } else {
        PictureShape::Fill {
            rings: runs.map(|run| run.iter().map(place).collect()).collect(),
            colour: [r, g, b],
            cover: f64::from(cover) / 255.0,
            soft: true,
        }
    })
}

pub(crate) struct Stamps {
    slots: Vec<Slot>,
    size: (u32, u32),
    instances: wgpu::Buffer,
    count: u32,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    view: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// The view and the atlas in the colours last painted.
    bind: Option<wgpu::BindGroup>,
}

impl Stamps {
    /// The stamps of a mesh on the device, not yet painted; none when it has none.
    pub(crate) fn new(
        renderer: &Renderer,
        shader: &wgpu::ShaderModule,
        view: &wgpu::Buffer,
        mesh: &ChartMesh,
    ) -> Result<Option<Self>, RenderError> {
        if mesh.stamps.is_empty() {
            return Ok(None);
        }
        let (slots, width, height) = pack(&mesh.symbols);
        if height > MAX_PICTURE_PIXELS {
            return Err(RenderError::Device(
                "the symbols do not fit in one atlas".to_owned(),
            ));
        }
        let mut count = 0;
        let bytes = words(
            mesh.stamps
                .iter()
                .filter_map(|stamp| {
                    let slot = slots.get(stamp.symbol as usize)?;
                    (slot.size[0] > 0.0).then_some((stamp, *slot))
                })
                .flat_map(|(stamp, slot)| {
                    count += 1;
                    let numbers = [
                        stamp.at[0],
                        stamp.at[1],
                        stamp.offset[0],
                        stamp.offset[1],
                        stamp.turn,
                        slot.low[0],
                        slot.low[1],
                        slot.size[0],
                        slot.size[1],
                        slot.from[0],
                        slot.from[1],
                    ];
                    let mut all = numbers.map(f32::to_ne_bytes).to_vec();
                    all.push(pair(stamp.rank, 0));
                    all
                }),
        );
        let instances = renderer.stored(&bytes, wgpu::BufferUsages::VERTEX)?;
        let device = &renderer.device;
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let (vertex, fragment) = (wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    vertex,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    fragment,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    fragment,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let shared = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x2, 1 => Float32x2, 2 => Float32, 3 => Float32x4, 4 => Float32x2,
            5 => Uint16x2
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&shared),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("stamp"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: STRIDE,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            // A symbol lies under what is drawn over it, and hides nothing by its box.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..wgpu::MultisampleState::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("sampled"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        // Texels are pixels for an upright symbol; a turned one is read between them.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        Ok(Some(Self {
            slots,
            size: (width, height),
            instances,
            count,
            pipeline,
            layout,
            view: view.clone(),
            sampler,
            bind: None,
        }))
    }

    /// Draws the atlas in the colours.
    pub(crate) fn paint(
        &mut self,
        renderer: &Renderer,
        symbols: &[ChartMeshSymbol],
        colours: &[[u8; 4]],
    ) -> Result<(), RenderError> {
        let shapes = symbols
            .iter()
            .zip(&self.slots)
            .filter(|(_, slot)| slot.size[0] > 0.0)
            .flat_map(|(symbol, &slot)| {
                symbol
                    .shapes
                    .iter()
                    .filter_map(move |one| shape(one, slot, colours))
            })
            .collect();
        let (width, height) = self.size;
        let picture = ChartPicture {
            width,
            height,
            background: [0; 3],
            shapes,
            ..ChartPicture::default()
        };
        let atlas = renderer.texture_over(&picture, 0.0)?;
        let device = &renderer.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.view.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &atlas.create_view(&wgpu::TextureViewDescriptor::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        if let Some(error) = wait(scope.pop()) {
            return Err(device_error(error));
        }
        self.bind = Some(bind);
        Ok(())
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(bind) = &self.bind {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..6, 0..self.count);
        }
    }
}
