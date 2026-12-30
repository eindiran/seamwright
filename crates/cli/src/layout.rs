//! A picture of a patchwork: which piece goes where, in the colors of the fabrics.

use seamwright_core::{Design, Layout, Point, Vec2};

use crate::canvas::{Anchor, BLUE, Canvas, GRAY, INK, Line, corners, text_width};
use crate::sheet::colors;

/// Draws it as large as fits in a box.
pub fn draw(design: &Design, layout: &Layout, room: Vec2) -> Canvas {
    let flipped = |p: &Point| Point::new(p.x, -p.y);
    let all: Vec<Point> = layout
        .pieces
        .iter()
        .flat_map(|(_, line)| line)
        .map(flipped)
        .collect();
    let (low, high) = corners(&all);
    let size = high - low;
    let scale = (room.x / size.x).min(room.y / size.y);
    let place = |p: &Point| Point::ORIGIN + (flipped(p) - low) * scale;
    let placed = layout.pieces.iter().map(|(piece, line)| {
        let line: Vec<Point> = line.iter().map(place).collect();
        let (low, high) = corners(&line);
        (piece, line, low.midpoint(high), high - low)
    });
    let placed: Vec<_> = placed.collect();
    // One size of letters, which fits into every piece.
    let fits = |(piece, _, _, size): &(&String, Vec<Point>, Point, Vec2)| {
        (0.8 * size.x / text_width(piece, 1.0)).min(0.4 * size.y)
    };
    let letters = placed.iter().map(fits).fold(0.02 * room.x, f64::min);
    let border = Line {
        color: GRAY,
        width: 0.001 * room.x,
        dash: "",
    };
    let colors = colors(design);
    let mut canvas = Canvas::new(size.x * scale, size.y * scale);
    for (piece, line, ..) in &placed {
        let material = design
            .pieces
            .get(*piece)
            .map_or("", |p| p.material.as_str());
        canvas.area(line, colors.get(material).map_or("#ffffff", String::as_str));
        canvas.line(line, true, border);
    }
    let stitching = Line {
        color: BLUE,
        width: 0.002 * room.x,
        dash: "2 1.5",
    };
    for line in &layout.stitching {
        let line: Vec<Point> = line.iter().map(place).collect();
        canvas.line(&line, false, stitching);
    }
    for (piece, _, middle, _) in &placed {
        canvas.text(piece, *middle, letters, INK, Anchor::Middle);
    }
    canvas
}
