//! `chart draw`: a picture of installed cells (SPEC-0270, SPEC-0276).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use engine_api::{
    Area, ChartCurrents, ChartLayer, ChartPicture, ChartPictureRequest, ChartPictures,
    DisplayCategory, Distance, Palette, When, utc_text,
};

use crate::say;

/// A picture to draw, and the file to write it to.
pub struct Request {
    picture: ChartPictureRequest,
    to: PathBuf,
}

/// The arguments after `chart`.
pub fn request(rest: &[OsString]) -> Option<Request> {
    let [draw, cell, catalogue, to, options @ ..] = rest else {
        return None;
    };
    if draw != "draw" {
        return None;
    }
    let mut cells = cell.to_str()?.split(',');
    let mut picture = ChartPictureRequest::new(cells.next()?, catalogue);
    picture.cells.extend(cells.map(str::to_owned));
    let mut options = options.iter().map(|option| option.to_str());
    let number = |text: Option<Option<&str>>| {
        text??
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
    };
    let metres = |text| number(text).map(Distance::from_metres);
    while let Some(option) = options.next() {
        match option? {
            "--area" => {
                picture.area = Some(Area {
                    south: number(options.next())?,
                    west: number(options.next())?,
                    north: number(options.next())?,
                    east: number(options.next())?,
                });
            }
            "--width" => picture.width = options.next()??.parse().ok()?,
            "--palette" => {
                picture.palette = match options.next()?? {
                    "day" => Palette::Day,
                    "dusk" => Palette::Dusk,
                    "night" => Palette::Night,
                    _ => return None,
                }
            }
            "--safety-contour" => picture.safety_contour = Some(metres(options.next())?),
            "--shallow-contour" => picture.shallow_contour = Some(metres(options.next())?),
            "--deep-contour" => picture.deep_contour = Some(metres(options.next())?),
            "--four-shades" => picture.four_shades = Some(true),
            "--hide" => {
                for name in options.next()??.split(',') {
                    picture.hidden.push(match name {
                        "soundings" => ChartLayer::Soundings,
                        "lights" => ChartLayer::Lights,
                        "light-sectors" => ChartLayer::LightSectors,
                        "information" => ChartLayer::Information,
                        "restricted-areas" => ChartLayer::RestrictedAreas,
                        "caution-areas" => ChartLayer::CautionAreas,
                        "important-text" => ChartLayer::ImportantText,
                        "names" => ChartLayer::Names,
                        "light-descriptions" => ChartLayer::LightDescriptions,
                        "other-text" => ChartLayer::OtherText,
                        "contour-labels" => ChartLayer::ContourLabels,
                        _ => return None,
                    });
                }
            }
            "--category" => {
                picture.category = match options.next()?? {
                    "base" => DisplayCategory::Base,
                    "standard" => DisplayCategory::Standard,
                    "all" => DisplayCategory::All,
                    _ => return None,
                }
            }
            "--boundaries" => {
                picture.plain_boundaries = Some(match options.next()?? {
                    "plain" => true,
                    "symbolized" => false,
                    _ => return None,
                });
            }
            "--symbols" => {
                picture.simplified_symbols = Some(match options.next()?? {
                    "simplified" => true,
                    "paper" => false,
                    _ => return None,
                });
            }
            "--full-light-lines" => picture.full_light_lines = Some(true),
            "--no-shallow-water-dangers" => picture.shallow_water_dangers = Some(false),
            "--show" => {
                for name in options.next()??.split(',') {
                    let layer = match name {
                        "shallow-pattern" => ChartLayer::ShallowPattern,
                        "data-quality" => ChartLayer::DataQuality,
                        _ => return None,
                    };
                    picture.hidden.retain(|&one| one != layer);
                }
            }
            "--at" => picture.at = Some(options.next()??.parse().ok()?),
            "--until" => picture.until = Some(options.next()??.parse().ok()?),
            "--currents" => {
                picture.currents = Some(ChartCurrents {
                    catalogue: options.next()??.into(),
                    at: options.next()??.parse().ok()?,
                });
            }
            _ => return None,
        }
    }
    Some(Request {
        picture,
        to: to.into(),
    })
}

/// Draws the picture, writes it and says what it leaves out.
pub fn run(data: &Path, request: &Request) -> Result<(), String> {
    let charts = engine::charts(data).map_err(|error| error.to_string())?;
    // Resolved here, so that what is printed is the instant that was drawn.
    let mut asked = request.picture.clone();
    let mut at = None;
    if let Some(currents) = &mut asked.currents {
        let instant = crate::time::instant(data, &currents.at)?;
        currents.at = When::Utc(instant);
        at = Some(instant);
    }
    let picture = charts
        .draw_chart(&asked)
        .map_err(|error| error.to_string())?;
    std::fs::write(&request.to, png(&picture)?)
        .map_err(|error| format!("{}: {error}", request.to.display()))?;
    say(&format!(
        "{}: {} by {}, {} features drawn, {} that the rules could not portray",
        request.to.display(),
        picture.width,
        picture.height,
        picture.features_drawn,
        picture.rules_failed,
    ));
    if let Some(factor) = picture.overscale {
        say(&format!("overscale X{factor:.1} at the middle"));
    }
    if picture.other_day {
        say("not of today: the features are those of the days asked for");
    }
    for (name, count) in &picture.left_out {
        say(&format!("not drawn: {count} {name}"));
    }
    if let Some(at) = at {
        let issued: Vec<String> = picture.issued.iter().map(|&at| utc_text(at)).collect();
        say(&format!(
            "current arrows: {} for {}, from forecasts issued {}",
            picture.arrows,
            utc_text(at),
            if issued.is_empty() {
                "never: no forecast has a value here then".to_owned()
            } else {
                issued.join(", ")
            },
        ));
    }
    say("NOT FOR NAVIGATION");
    Ok(())
}

/// The picture as PNG.
#[cfg(feature = "graphics")]
fn png(picture: &ChartPicture) -> Result<Vec<u8>, String> {
    chart_render::Renderer::new()
        .and_then(|renderer| renderer.png(picture))
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "graphics"))]
fn png(_: &ChartPicture) -> Result<Vec<u8>, String> {
    Err("this build draws no pictures: it was made without the `graphics` feature".to_owned())
}

#[cfg(test)]
mod tests;
