//! The symbols of a scene (SPEC-0350). Each symbol is drawn once into an atlas, a picture that
//! covers nothing where no symbol is, and every stamp is one box of it. Another palette draws the
//! atlas again; the stamps stay on the device.

use engine_api::MOST_PATTERNS;
use engine_api::{
    ChartMesh, ChartMeshShape, ChartMeshStamp, ChartMeshSymbol, ChartMeshText, ChartPicture,
    MAX_PICTURE_PIXELS, PictureShape,
};

use crate::RenderError;
use crate::gpu::{FORMAT, Renderer, SAMPLES, device_error, wait};
use crate::scene::{DEPTH, pair, words};
use crate::text::{fonts, lay};

/// The widths tried for an atlas, until its height fits.
const WIDTHS: [u32; 3] = [1024, 2048, MAX_PICTURE_PIXELS];
/// The bytes of a stamp.
const STRIDE: u64 = 52;

/// Where a symbol is: from its pivot, and in the atlas, in pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Slot {
    low: [f32; 2],
    size: [f32; 2],
    from: [f32; 2],
}

/// A text at a pivot, in a colour.
fn words_at(text: &ChartMeshText, at: (f64, f64), [r, g, b]: [u8; 3]) -> PictureShape {
    PictureShape::Text {
        at,
        text: text.text.clone(),
        size: f64::from(text.size),
        colour: [r, g, b],
        across: text.across,
        down: text.down,
        face: text.face,
        turn: 0.0,
    }
}

/// The slots of the symbols, in rows, and the size of the atlas. A symbol that is empty or too
/// large for any atlas has a slot without a size.
fn pack(symbols: &[ChartMeshSymbol]) -> (Vec<Slot>, u32, u32) {
    // The font is read only for a mesh that has text.
    let mut fonts = symbols.iter().any(|one| one.text.is_some()).then(fonts);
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
            if let Some(text) = &symbol.text
                && let Some(fonts) = fonts.as_mut()
                && let Some(laid) = lay(fonts, &words_at(text, (0.0, 0.0), [0; 3]))
            {
                // Slanted letters reach a little past their line.
                let lean = text.size / 4.0;
                let (left, top) = (laid.left - lean, laid.top);
                let (right, bottom) = (laid.left + laid.size.0 + lean, laid.top + laid.size.1);
                let [w, n, e, s] = bounds.unwrap_or([left, top, right, bottom]);
                bounds = Some([w.min(left), n.min(top), e.max(right), s.max(bottom)]);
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
    let mut packed = (Vec::new(), 1, 1);
    for width in WIDTHS {
        let width = width.max(widest.unwrap_or(0));
        let (slots, height) = rows(&boxes, width);
        packed = (slots, width, height);
        if height <= MAX_PICTURE_PIXELS {
            break;
        }
    }
    packed
}

/// The boxes side by side in rows of a width, and the height that takes.
fn rows(boxes: &[Option<([f32; 2], [f32; 2])>], width: u32) -> (Vec<Slot>, u32) {
    let (mut x, mut y, mut row) = (0.0_f32, 0.0_f32, 0.0_f32);
    let slots = boxes
        .iter()
        .map(|&one| {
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
    (slots, (y + row).max(1.0) as u32)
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

/// The stamps as the shader takes them; those of a symbol without a slot are left out.
fn instance_bytes(slots: &[Slot], stamps: &[ChartMeshStamp]) -> Vec<u8> {
    words(
        stamps
            .iter()
            .filter_map(|stamp| {
                let slot = slots.get(stamp.symbol as usize)?;
                (slot.size[0] > 0.0).then_some((stamp, *slot))
            })
            .flat_map(|(stamp, slot)| {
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
                all.push(stamp.from_pixels.to_ne_bytes());
                all
            }),
    )
}

pub(crate) struct Stamps {
    slots: Vec<Slot>,
    size: (u32, u32),
    instances: wgpu::Buffer,
    count: u32,
    pipeline: wgpu::RenderPipeline,
    /// The areas with a pattern, and the patterns as shader inputs.
    filling: wgpu::RenderPipeline,
    patterns: wgpu::Buffer,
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
        let along = mesh.levels.iter().any(|level| !level.stamps.is_empty());
        if mesh.stamps.is_empty() && mesh.patterns.is_empty() && !along {
            return Ok(None);
        }
        let (slots, width, height) = pack(&mesh.symbols);
        if height > MAX_PICTURE_PIXELS {
            return Err(RenderError::Device(
                "the symbols do not fit in one atlas".to_owned(),
            ));
        }
        let bytes = instance_bytes(&slots, &mesh.stamps);
        let count = u32::try_from(bytes.len() / STRIDE as usize).unwrap_or(0);
        let instances = renderer.stored(&bytes, wgpu::BufferUsages::VERTEX)?;
        // The size of the shader's array, whatever the mesh holds.
        let mut patterns = vec![0.0_f32; MOST_PATTERNS * 12];
        for (inputs, pattern) in patterns
            .as_chunks_mut::<12>()
            .0
            .iter_mut()
            .zip(&mesh.patterns)
        {
            let slot = slots
                .get(pattern.symbol as usize)
                .copied()
                .unwrap_or_default();
            // Vectors along one line make no lattice.
            let lattice = pattern.v1[0] * pattern.v2[1] - pattern.v1[1] * pattern.v2[0];
            if lattice.abs() < 1.0 {
                continue;
            }
            let [a, b] = pattern.v1;
            let [c, d] = pattern.v2;
            let [x, y] = slot.low;
            let [w, h] = slot.size;
            let [u, v] = slot.from;
            inputs.copy_from_slice(&[a, b, c, d, x, y, w, h, u, v, 0.0, 0.0]);
        }
        let bytes = words(patterns.iter().map(|number| number.to_ne_bytes()));
        let patterns = renderer.stored(&bytes, wgpu::BufferUsages::UNIFORM)?;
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
                entry(
                    3,
                    fragment,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let shared = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });

        let pipeline = |entries: [&str; 2], attributes, stride, step_mode| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&shared),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some(entries[0]),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: stride,
                        step_mode,
                        attributes,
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
                    entry_point: Some(entries[1]),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMAT,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let stamped = wgpu::vertex_attr_array![
            0 => Float32x2, 1 => Float32x2, 2 => Float32, 3 => Float32x4, 4 => Float32x2,
            5 => Uint16x2,
            6 => Float32
        ];
        let corner = wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint16x2, 2 => Float32];
        let instance = wgpu::VertexStepMode::Instance;
        let filling = pipeline(
            ["patterned", "filled"],
            &corner,
            16,
            wgpu::VertexStepMode::Vertex,
        );
        let pipeline = pipeline(["stamp", "sampled"], &stamped, STRIDE, instance);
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
            filling,
            patterns,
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
                let text = symbol.text.as_ref().and_then(|text| {
                    let &[r, g, b, _] = colours.get(usize::from(text.colour))?;
                    let pivot = (slot.from[0] - slot.low[0], slot.from[1] - slot.low[1]);
                    Some(words_at(text, (pivot.0.into(), pivot.1.into()), [r, g, b]))
                });
                symbol
                    .shapes
                    .iter()
                    .filter_map(move |one| shape(one, slot, colours))
                    .chain(text)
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
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: self.patterns.as_entire_binding(),
                },
            ],
        });
        if let Some(error) = wait(scope.pop()) {
            return Err(device_error(error));
        }
        self.bind = Some(bind);
        Ok(())
    }

    /// The patterns over the areas of one level, whose corners these are.
    pub(crate) fn fill(&self, pass: &mut wgpu::RenderPass<'_>, corners: &wgpu::Buffer, count: u32) {
        if let Some(bind) = &self.bind
            && count > 0
        {
            pass.set_pipeline(&self.filling);
            pass.set_bind_group(0, bind, &[]);
            pass.set_vertex_buffer(0, corners.slice(..));
            pass.draw(0..count, 0..1);
        }
    }

    /// Other stamps of the same symbols on the device, and how many.
    pub(crate) fn instances_of(
        &self,
        renderer: &Renderer,
        stamps: &[ChartMeshStamp],
    ) -> Result<(wgpu::Buffer, u32), RenderError> {
        let bytes = instance_bytes(&self.slots, stamps);
        let count = u32::try_from(bytes.len() / STRIDE as usize).unwrap_or(0);
        let instances = renderer.stored(&bytes, wgpu::BufferUsages::VERTEX)?;
        Ok((instances, count))
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_these(pass, &self.instances, self.count);
    }

    pub(crate) fn draw_these(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instances: &wgpu::Buffer,
        count: u32,
    ) {
        if let Some(bind) = &self.bind
            && count > 0
        {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.set_vertex_buffer(0, instances.slice(..));
            pass.draw(0..6, 0..count);
        }
    }
}
