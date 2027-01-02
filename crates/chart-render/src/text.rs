//! The texts of a picture, drawn with glyphon from the font that is committed (SPEC-0289,
//! ADR-0053). The fonts of the machine are never read.

use std::sync::Arc;

use engine_api::{ChartPicture, PictureShape, TextAcross, TextDown, TextFace};
use glyphon::{
    Attrs, Buffer, Cache, Color, ColorMode, Family, FontSystem, Metrics, Resolution, Shaping,
    Style, SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Weight, fontdb,
};

use crate::RenderError;

/// The faces of Noto Sans, then the fonts of the scripts it lacks (SPEC-0303), with their
/// licences in `fonts/`.
const FONTS: [&[u8]; 16] = [
    include_bytes!("../fonts/NotoSans-Regular.ttf"),
    include_bytes!("../fonts/NotoSans-Italic.ttf"),
    include_bytes!("../fonts/NotoSans-Light.ttf"),
    include_bytes!("../fonts/NotoSansArabic-Regular.ttf"),
    include_bytes!("../fonts/NotoSansArmenian-Regular.ttf"),
    include_bytes!("../fonts/NotoSansBengali-Regular.ttf"),
    include_bytes!("../fonts/NotoSansDevanagari-Regular.ttf"),
    include_bytes!("../fonts/NotoSansGeorgian-Regular.ttf"),
    include_bytes!("../fonts/NotoSansHebrew-Regular.ttf"),
    include_bytes!("../fonts/NotoSansKhmer-Regular.ttf"),
    include_bytes!("../fonts/NotoSansMyanmar-Regular.ttf"),
    include_bytes!("../fonts/NotoSansSinhala-Regular.ttf"),
    include_bytes!("../fonts/NotoSansTamil-Regular.ttf"),
    include_bytes!("../fonts/NotoSansThai-Regular.ttf"),
    include_bytes!("../fonts/DroidSansFallbackFull.ttf"),
    include_bytes!("../fonts/NanumGothic-Regular.ttf"),
];
const FAMILY: &str = "Noto Sans";

/// The largest font, in pixels.
const LARGEST: f64 = 256.0;
/// The largest coordinate kept, in pixels: far past the widest picture.
const FAR: f64 = 1.0e6;
/// The most characters of one text.
const MAX_TEXT: usize = 256;

/// What a renderer of text is made from.
pub(crate) struct Gpu<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub cache: &'a Cache,
    pub format: wgpu::TextureFormat,
    pub multisample: wgpu::MultisampleState,
    pub depth_stencil: wgpu::DepthStencilState,
}

/// The runs of texts of one picture, ready to be drawn.
pub(crate) struct Writer {
    atlas: TextAtlas,
    viewport: Viewport,
    runs: Vec<TextRenderer>,
}

/// A text laid out, with the corner it starts at.
pub(crate) struct Laid {
    pub(crate) buffer: Buffer,
    pub(crate) left: f32,
    pub(crate) top: f32,
    /// Its width and height.
    pub(crate) size: (f32, f32),
    colour: Color,
}

pub(crate) fn fonts() -> FontSystem {
    let mut db = fontdb::Database::new();
    for font in FONTS {
        db.load_font_source(fontdb::Source::Binary(Arc::new(font)));
    }
    FontSystem::new_with_locale_and_db("en-US".to_owned(), db)
}

/// Lays out a text; none for one that cannot be drawn.
pub(crate) fn lay(fonts: &mut FontSystem, shape: &PictureShape) -> Option<Laid> {
    let PictureShape::Text {
        at,
        text,
        size,
        colour,
        across,
        down,
        face,
        turn: _,
    } = shape
    else {
        return None;
    };
    if !(*size > 0.0 && *size <= LARGEST && at.0.abs() <= FAR && at.1.abs() <= FAR) {
        return None;
    }
    let text: String = text.chars().take(MAX_TEXT).collect();
    #[allow(clippy::cast_possible_truncation)]
    let (size, at) = (*size as f32, (at.0 as f32, at.1 as f32));
    let mut buffer = Buffer::new(fonts, Metrics::new(size, size * 1.2));
    buffer.set_size(None, None);
    let attrs = Attrs::new().family(Family::Name(FAMILY));
    let attrs = match face {
        TextFace::Regular => attrs,
        TextFace::Italic => attrs.style(Style::Italic),
        TextFace::Light => attrs.weight(Weight::LIGHT),
    };
    buffer.set_text(&text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(fonts, false);
    let (width, height) = buffer
        .layout_runs()
        .fold((0.0_f32, 0.0_f32), |found, line| {
            (found.0.max(line.line_w), found.1 + line.line_height)
        });
    let left = at.0
        - match across {
            TextAcross::Start => 0.0,
            TextAcross::Centre => width / 2.0,
            TextAcross::End => width,
        };
    let top = at.1
        - match down {
            TextDown::Top => 0.0,
            TextDown::Centre => height / 2.0,
            TextDown::Bottom => height,
        };
    let [r, g, b] = *colour;
    Some(Laid {
        buffer,
        left,
        top,
        size: (width, height),
        colour: Color::rgb(r, g, b),
    })
}

fn failed(error: impl std::fmt::Display) -> RenderError {
    RenderError::Device(error.to_string())
}

impl Writer {
    /// Lays out and uploads the runs, each the places of its texts in the shapes.
    pub(crate) fn prepare(
        gpu: &Gpu<'_>,
        picture: &ChartPicture,
        runs: &[Vec<usize>],
    ) -> Result<Self, RenderError> {
        let mut atlas = TextAtlas::with_color_mode(
            gpu.device,
            gpu.queue,
            gpu.cache,
            gpu.format,
            ColorMode::Web,
        );
        let mut viewport = Viewport::new(gpu.device, gpu.cache);
        viewport.update(
            gpu.queue,
            Resolution {
                width: picture.width,
                height: picture.height,
            },
        );
        let bounds = TextBounds {
            left: 0,
            top: 0,
            right: i32::try_from(picture.width).unwrap_or(i32::MAX),
            bottom: i32::try_from(picture.height).unwrap_or(i32::MAX),
        };
        // The font is read only for a picture that has text.
        let mut fonts = (!runs.is_empty()).then(fonts);
        let mut swash = SwashCache::new();
        let mut renderers = Vec::new();
        for run in runs {
            let Some(fonts) = fonts.as_mut() else {
                break;
            };
            let laid: Vec<Laid> = run
                .iter()
                .filter_map(|&at| lay(fonts, picture.shapes.get(at)?))
                .collect();
            let areas = laid.iter().map(|one| TextArea {
                buffer: &one.buffer,
                left: one.left,
                top: one.top,
                scale: 1.0,
                bounds,
                default_color: one.colour,
                custom_glyphs: &[],
            });
            let mut renderer = TextRenderer::new(
                &mut atlas,
                gpu.device,
                gpu.multisample,
                Some(gpu.depth_stencil.clone()),
            );
            renderer
                .prepare(
                    gpu.device, gpu.queue, fonts, &mut atlas, &viewport, areas, &mut swash,
                )
                .map_err(failed)?;
            renderers.push(renderer);
        }
        Ok(Self {
            atlas,
            viewport,
            runs: renderers,
        })
    }

    /// Draws a run into a pass.
    pub(crate) fn draw(
        &self,
        run: u32,
        pass: &mut wgpu::RenderPass<'_>,
    ) -> Result<(), RenderError> {
        let Some(renderer) = self.runs.get(run as usize) else {
            return Ok(());
        };
        renderer
            .render(&self.atlas, &self.viewport, pass)
            .map_err(failed)
    }
}

#[cfg(test)]
mod tests;
