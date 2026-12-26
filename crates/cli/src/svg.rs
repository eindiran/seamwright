//! SVG at true size, and the same picture as a PNG.

use std::fmt::Write;

use anyhow::{Context, anyhow};
use resvg::{tiny_skia, usvg};

use crate::drawing::{Anchor, Drawing, Mark};

/// Four decimals are a ten-thousandth of a millimeter, and keep the output the same everywhere.
fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[must_use]
pub fn svg(drawing: &Drawing) -> String {
    let (width, height) = (number(drawing.width_mm), number(drawing.height_mm));
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}mm\" height=\"{height}mm\" viewBox=\"0 0 {width} {height}\">\n<rect width=\"100%\" height=\"100%\" fill=\"white\"/>\n<g fill=\"none\" stroke=\"black\">\n"
    );
    let down = |y: f64| number(drawing.height_mm - y);
    let mut texts = String::new();
    for mark in &drawing.marks {
        // Writing to a String cannot fail.
        let _ = match mark {
            Mark::Line {
                points,
                closed,
                pen,
            } => {
                let points: Vec<_> = points
                    .iter()
                    .map(|p| format!("{},{}", number(p.x), down(p.y)))
                    .collect();
                let element = if *closed { "polygon" } else { "polyline" };
                let dash = pen.dash_mm().map_or(String::new(), |(on, off)| {
                    format!(" stroke-dasharray=\"{} {}\"", number(on), number(off))
                });
                let class = format!("{pen:?}").to_lowercase();
                writeln!(
                    out,
                    "<{element} class=\"{class}\" stroke-width=\"{}\"{dash} points=\"{}\"/>",
                    number(pen.width_mm()),
                    points.join(" ")
                )
            }
            Mark::Text {
                at,
                size_mm,
                text,
                anchor,
            } => {
                let anchor = match anchor {
                    Anchor::Start => "start",
                    Anchor::Middle => "middle",
                };
                writeln!(
                    texts,
                    "<text x=\"{}\" y=\"{}\" font-size=\"{}\" text-anchor=\"{anchor}\">{}</text>",
                    number(at.x),
                    down(at.y),
                    number(*size_mm),
                    escape(text)
                )
            }
        };
    }
    out.push_str("</g>\n<g font-family=\"Helvetica, Arial, sans-serif\">\n");
    out.push_str(&texts);
    out.push_str("</g>\n</svg>\n");
    out
}

/// The drawing as a PNG whose longer side has `size_px` pixels.
pub fn png(drawing: &Drawing, size_px: u16) -> anyhow::Result<Vec<u8>> {
    let fonts = usvg::FontdbResolver::system();
    let resolvers = usvg::Resolvers {
        font: &fonts,
        ..usvg::Resolvers::default()
    };
    let tree = usvg::Tree::from_data(
        svg(drawing).as_bytes(),
        &usvg::Options::default(),
        &resolvers,
    )
    .context("reading the drawing back")?;
    let size = tree.size();
    let scale = f32::from(size_px) / size.width().max(size.height());
    let scaled = size
        .to_int_size()
        .scale_by(scale)
        .ok_or_else(|| anyhow!("the drawing is empty"))?;
    let mut pixels = tiny_skia::Pixmap::new(scaled.width(), scaled.height())
        .ok_or_else(|| anyhow!("no room for a picture of this size"))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    pixels.encode_png().context("writing the PNG")
}
