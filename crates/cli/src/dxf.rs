//! A part to cut as DXF release 12, which nearly every program reads: one closed outline in millimeters, and
//! nothing else.

use std::fmt::{Display, Write};

use seamwright_core::Point;

const LAYER: &str = "CUT";

/// Pairs of a group code and a value. Old programs on Windows expect both characters at the end of a line.
fn pair(out: &mut String, code: u16, value: impl Display) {
    let _ = write!(out, "{code:>3}\r\n{value}\r\n"); // A String takes everything.
}

fn point(out: &mut String, p: Point) {
    // No minus in front of a zero.
    let rounded = |v: f64| (v * 1000.0).round() / 1000.0 + 0.0;
    pair(out, 10, format_args!("{:.3}", rounded(p.x)));
    pair(out, 20, format_args!("{:.3}", rounded(p.y)));
    pair(out, 30, "0.0");
}

pub fn dxf(outline: &[Point]) -> String {
    let mut out = String::new();
    let head = [
        (0, "SECTION"),
        (2, "HEADER"),
        (9, "$ACADVER"),
        (1, "AC1009"),
        // Millimeters.
        (9, "$INSUNITS"),
        (70, "4"),
        (9, "$MEASUREMENT"),
        (70, "1"),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "TABLES"),
        (0, "TABLE"),
        (2, "LTYPE"),
        (70, "1"),
        (0, "LTYPE"),
        (2, "CONTINUOUS"),
        (70, "0"),
        (3, "Solid line"),
        (72, "65"),
        (73, "0"),
        (40, "0.0"),
        (0, "ENDTAB"),
        (0, "TABLE"),
        (2, "LAYER"),
        (70, "1"),
        (0, "LAYER"),
        (2, LAYER),
        (70, "0"),
        (62, "1"),
        (6, "CONTINUOUS"),
        (0, "ENDTAB"),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "ENTITIES"),
        (0, "POLYLINE"),
        (8, LAYER),
        (66, "1"),
    ];
    for (code, value) in head {
        pair(&mut out, code, value);
    }
    point(&mut out, Point::ZERO);
    // Closed.
    pair(&mut out, 70, 1);
    for (i, p) in outline.iter().enumerate() {
        // A point that comes twice stops some cutters.
        if i > 0 && p.distance(outline[i - 1]) < 0.002 {
            continue;
        }
        pair(&mut out, 0, "VERTEX");
        pair(&mut out, 8, LAYER);
        point(&mut out, *p);
    }
    for (code, value) in [(0, "SEQEND"), (8, LAYER), (0, "ENDSEC"), (0, "EOF")] {
        pair(&mut out, code, value);
    }
    out
}
