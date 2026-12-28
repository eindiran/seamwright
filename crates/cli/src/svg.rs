//! SVG at true size, and the same picture as a PNG.

use std::fmt::Write;

use anyhow::{Context, anyhow};
use kurbo::{Affine, BezPath, PathEl, Point};
use resvg::{tiny_skia, usvg};

use crate::drawing::{Drawing, Look, Mark, Stroke};
use crate::style::{Rgb, SvgText};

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
        .replace('"', "&quot;")
}

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn stroke_attributes(stroke: &Stroke) -> String {
    let dash = if stroke.dash_mm.is_empty() {
        String::new()
    } else {
        let parts: Vec<String> = stroke.dash_mm.iter().map(|d| number(*d)).collect();
        format!(" stroke-dasharray=\"{}\"", parts.join(" "))
    };
    format!(
        " stroke=\"{}\" stroke-width=\"{}\"{dash}",
        hex(stroke.color),
        number(stroke.width_mm)
    )
}

/// A path in the coordinates of the picture, where y points down.
fn path_data(path: &BezPath, height_mm: f64) -> String {
    let down = Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, height_mm]);
    let at = |p: Point| format!("{} {}", number(p.x), number(p.y));
    let element = |el: PathEl| match el {
        PathEl::MoveTo(p) => format!("M{}", at(p)),
        PathEl::LineTo(p) => format!("L{}", at(p)),
        PathEl::QuadTo(a, p) => format!("Q{} {}", at(a), at(p)),
        PathEl::CurveTo(a, b, p) => format!("C{} {} {}", at(a), at(b), at(p)),
        PathEl::ClosePath => "Z".to_owned(),
    };
    (down * path.clone())
        .elements()
        .iter()
        .map(|el| element(*el))
        .collect()
}

/// The drawing as the look says, with its texts as outlines or as text.
#[must_use]
pub fn svg(drawing: &Drawing, look: &Look) -> String {
    write(drawing, look, look.style.svg.text)
}

fn write(drawing: &Drawing, look: &Look, text_as: SvgText) -> String {
    let (width, height) = (number(drawing.width_mm), number(drawing.height_mm));
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}mm\" height=\"{height}mm\" viewBox=\"0 0 {width} {height}\">\n"
    );
    if let Some(color) = drawing.background {
        let _ = writeln!(
            out,
            "<rect class=\"page\" width=\"100%\" height=\"100%\" fill=\"{}\"/>",
            hex(color)
        );
    }
    let down = |y: f64| number(drawing.height_mm - y);
    let list = |points: &[Point]| -> String {
        let pairs: Vec<_> = points
            .iter()
            .map(|p| format!("{},{}", number(p.x), down(p.y)))
            .collect();
        pairs.join(" ")
    };
    for (i, mark) in drawing.marks.iter().enumerate() {
        if let Some(group) = drawing.groups.iter().find(|g| g.marks.start == i) {
            let _ = writeln!(
                out,
                "<g id=\"{}\" data-pieces=\"{}\">",
                id(&group.name),
                escape(&group.pieces.join(" "))
            );
        }
        // Writing to a String cannot fail.
        let _ = match mark {
            Mark::Area {
                points,
                class,
                color,
            } => writeln!(
                out,
                "<polygon class=\"{class}\" fill=\"{}\" points=\"{}\"/>",
                hex(*color),
                list(points)
            ),
            Mark::Line {
                points,
                closed,
                class,
                stroke,
            } => {
                let element = if *closed { "polygon" } else { "polyline" };
                writeln!(
                    out,
                    "<{element} class=\"{class}\" fill=\"none\"{} points=\"{}\"/>",
                    stroke_attributes(stroke),
                    list(points)
                )
            }
            Mark::Shape {
                path,
                class,
                fill,
                stroke,
            } => writeln!(
                out,
                "<path class=\"{class}\" fill=\"{}\"{} d=\"{}\"/>",
                fill.map_or_else(|| "none".to_owned(), hex),
                stroke.as_ref().map_or_else(String::new, stroke_attributes),
                path_data(path, drawing.height_mm)
            ),
            Mark::Text { .. } => writeln!(out, "{}", text_element(mark, drawing, look, text_as)),
        };
        if drawing.groups.iter().any(|g| g.marks.end == i + 1) {
            out.push_str("</g>\n");
        }
    }
    out.push_str("</svg>\n");
    out
}

/// A text, as an outline or as letters.
fn text_element(mark: &Mark, drawing: &Drawing, look: &Look, text_as: SvgText) -> String {
    let Mark::Text {
        at,
        angle,
        role,
        size_mm,
        color,
        text,
    } = mark
    else {
        return String::new();
    };
    let font = look.fonts.of(*role);
    let (class, color) = (role.name(), hex(*color));
    if text_as == SvgText::Outlines {
        let shape = font.outline(text, *size_mm, *at, *angle);
        return format!(
            "<path class=\"text {class}\" aria-label=\"{}\" fill=\"{color}\" d=\"{}\"/>",
            escape(text),
            path_data(&shape, drawing.height_mm)
        );
    }
    let (x, y) = (number(at.x), number(drawing.height_mm - at.y));
    let turn = if angle.abs() < 1e-9 {
        String::new()
    } else {
        format!(
            " transform=\"rotate({} {x} {y})\"",
            number(-angle.to_degrees())
        )
    };
    format!(
        "<text class=\"text {class}\" x=\"{x}\" y=\"{y}\"{turn} font-family=\"'{}', sans-serif\" font-weight=\"{}\" font-size=\"{}\" fill=\"{color}\">{}</text>",
        escape(&font.family),
        font.weight,
        number(*size_mm),
        escape(text)
    )
}

/// A name as an id, which has no spaces and signs.
fn id(name: &str) -> String {
    let part = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            c
        } else {
            '-'
        }
    };
    let mut out: String = name.chars().map(part).collect();
    if !out.starts_with(|c: char| c.is_alphabetic() || c == '_') {
        out.insert(0, '_');
    }
    out
}

/// The drawing as a PNG whose longer side has `size_px` pixels.
pub fn png(drawing: &Drawing, look: &Look, size_px: u16) -> anyhow::Result<Vec<u8>> {
    let picture = write(drawing, look, SvgText::Outlines);
    let tree = usvg::Tree::from_data(
        picture.as_bytes(),
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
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
