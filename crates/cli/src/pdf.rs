//! A PDF for a home printer: a cover sheet, then every pattern at true size across pages.
//!
//! Neighboring pages repeat a strip of the pattern. A cross marks each corner of the area that
//! belongs to the page alone, so two pages are aligned by laying cross on cross.

use kurbo::{Point, Vec2};
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};
use seamwright_kernel::CutPattern;
use seamwright_model::Design;

use crate::describe::{cutting_list, instructions};
use crate::drawing::{self, Anchor, Drawing, Mark, Pen};
use crate::report::assumptions;

const POINTS_PER_MM: f64 = 72.0 / 25.4;
/// Most home printers cannot print closer to the edge than this.
const MARGIN_MM: f64 = 10.0;
const OVERLAP_MM: f64 = 10.0;
/// The side of the square that shows whether the printer kept the scale.
pub(crate) const CALIBRATION_MM: f64 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    A4,
    Letter,
}

impl Paper {
    fn size_mm(self) -> (f64, f64) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::Letter => (215.9, 279.4),
        }
    }
}

struct Page {
    width_mm: f64,
    height_mm: f64,
    content: Content,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "PDF numbers are single precision"
)]
fn points(mm: f64) -> f32 {
    (mm * POINTS_PER_MM) as f32
}

/// Text in the encoding that the font is given: Latin-1, with the usual quotes and dashes.
fn latin(text: &str) -> Vec<u8> {
    let byte = |c: char| match c {
        '\u{20ac}' => 0x80,
        '\u{2026}' => 0x85,
        '\u{2018}' => 0x91,
        '\u{2019}' => 0x92,
        '\u{201c}' => 0x93,
        '\u{201d}' => 0x94,
        '\u{2022}' => 0x95,
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        ' '..='~' | '\u{a0}'..='\u{ff}' => u8::try_from(u32::from(c)).unwrap_or(b'?'),
        _ => b'?',
    };
    text.chars().map(byte).collect()
}

fn draw(content: &mut Content, marks: &[Mark], by: Vec2) {
    for mark in marks {
        match mark {
            Mark::Line {
                points: line,
                closed,
                pen,
            } => {
                content.set_line_width(points(pen.width_mm()));
                match pen.dash_mm() {
                    Some((on, off)) => content.set_dash_pattern([points(on), points(off)], 0.0),
                    None => content.set_dash_pattern([], 0.0),
                };
                for (i, p) in line.iter().enumerate() {
                    let (x, y) = (points(p.x + by.x), points(p.y + by.y));
                    if i == 0 {
                        content.move_to(x, y);
                    } else {
                        content.line_to(x, y);
                    }
                }
                if *closed {
                    content.close_path();
                }
                content.stroke();
            }
            Mark::Text {
                at,
                size_mm,
                text,
                anchor,
            } => {
                let text = latin(text);
                let shift = match anchor {
                    Anchor::Start => 0.0,
                    Anchor::Middle => helvetica_width(&text) * size_mm / 2.0,
                };
                content.begin_text();
                content.set_font(Name(b"F1"), points(*size_mm));
                content.next_line(points(at.x + by.x - shift), points(at.y + by.y));
                content.show(Str(&text));
                content.end_text();
            }
        }
    }
}

/// The width of a text in Helvetica of size 1, close enough to center it.
fn helvetica_width(text: &[u8]) -> f64 {
    let letter = |c: &u8| match c {
        b'i' | b'j' | b'l' | b'\'' => 0.22,
        b' ' | b'.' | b',' | b':' | b'/' | b'f' | b't' | b'I' => 0.28,
        b'r' | b'(' | b')' | b'-' => 0.33,
        b'm' | b'M' | b'W' => 0.83,
        b'A'..=b'Z' | b'w' => 0.7,
        _ => 0.55,
    };
    text.iter().map(letter).sum()
}

/// How many pages of a printable length cover a pattern.
fn pages_across(pattern_mm: f64, printable_mm: f64) -> u32 {
    let step = printable_mm - OVERLAP_MM;
    let mut count = 1;
    while f64::from(count) * step + OVERLAP_MM < pattern_mm {
        count += 1;
    }
    count
}

fn pattern_pages(pattern: &CutPattern, paper: Paper, out: &mut Vec<Page>) {
    let drawn = drawing::pattern(pattern);
    let (short, long) = paper.size_mm();
    let grid = |(width, height): (f64, f64)| {
        let across = pages_across(drawn.width_mm, width - 2.0 * MARGIN_MM);
        (
            across,
            pages_across(drawn.height_mm, height - 2.0 * MARGIN_MM),
        )
    };
    let (upright, sideways) = (grid((short, long)), grid((long, short)));
    let (page_size, (across, up)) = if sideways.0 * sideways.1 < upright.0 * upright.1 {
        ((long, short), sideways)
    } else {
        ((short, long), upright)
    };
    // Rows from the top, as they lie on the table.
    for row in 0..up {
        for column in 0..across {
            out.push(tile(
                pattern,
                &drawn,
                page_size,
                (across, up),
                (column, row),
            ));
        }
    }
}

fn tile(
    pattern: &CutPattern,
    drawn: &Drawing,
    (width_mm, height_mm): (f64, f64),
    (across, up): (u32, u32),
    (column, row): (u32, u32),
) -> Page {
    let area = Vec2::new(width_mm - 2.0 * MARGIN_MM, height_mm - 2.0 * MARGIN_MM);
    let step = area - Vec2::new(OVERLAP_MM, OVERLAP_MM);
    let corner = Vec2::new(f64::from(column) * step.x, f64::from(up - 1 - row) * step.y);
    let mut content = Content::new();
    content.save_state();
    content.rect(
        points(MARGIN_MM),
        points(MARGIN_MM),
        points(area.x),
        points(area.y),
    );
    content.clip_nonzero();
    content.end_path();
    draw(
        &mut content,
        &drawn.marks,
        Vec2::new(MARGIN_MM, MARGIN_MM) - corner,
    );
    content.restore_state();

    let mut frame = Drawing::default();
    if across * up > 1 {
        // The crosses are at whole steps, so the same cross is on up to four pages.
        let half = OVERLAP_MM / 2.0;
        for x in [half, half + step.x] {
            for y in [half, half + step.y] {
                let at = Point::new(MARGIN_MM + x, MARGIN_MM + y);
                for arm in [Vec2::new(3.0, 0.0), Vec2::new(0.0, 3.0)] {
                    frame.line(vec![at - arm, at + arm], false, Pen::Thin);
                }
            }
        }
    }
    let label = format!(
        "{}: row {} of {up}, column {} of {across}",
        pattern.panel,
        row + 1,
        column + 1
    );
    frame.text(
        Point::new(MARGIN_MM, MARGIN_MM - 5.0),
        3.0,
        Anchor::Start,
        label,
    );
    draw(&mut content, &frame.marks, Vec2::ZERO);
    Page {
        width_mm,
        height_mm,
        content,
    }
}

/// Breaks a text into lines of at most `limit` letters, at spaces.
fn wrap(text: &str, limit: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.len() - 1;
        if !lines[last].is_empty() && lines[last].len() + 1 + word.len() > limit {
            lines.push(format!("   {word}"));
        } else {
            if !lines[last].is_empty() {
                lines[last].push(' ');
            }
            lines[last].push_str(word);
        }
    }
    lines
}

fn cover_pages(design: &Design, patterns: &[CutPattern], paper: Paper, out: &mut Vec<Page>) {
    const LINE_MM: f64 = 5.0;
    let (width_mm, height_mm) = paper.size_mm();
    let mut lines: Vec<String> = Vec::new();
    let mut section = |title: &str, body: Vec<String>, numbered: bool| {
        if body.is_empty() {
            return;
        }
        lines.push(String::new());
        lines.push(title.to_owned());
        for (i, text) in body.iter().enumerate() {
            let text = if numbered {
                format!("{}. {text}", i + 1)
            } else {
                text.clone()
            };
            lines.extend(wrap(&text, 100));
        }
    };
    section("Cut", cutting_list(patterns), false);
    section(
        "Assumed, and not confirmed by anyone",
        assumptions(design),
        false,
    );
    section("Sew", instructions(design), true);

    let mut page = Drawing::default();
    let top = height_mm - MARGIN_MM;
    page.text(
        Point::new(MARGIN_MM, top - 8.0),
        8.0,
        Anchor::Start,
        design.name.clone(),
    );
    let square = Point::new(MARGIN_MM, top - 20.0 - CALIBRATION_MM);
    let side = Vec2::new(CALIBRATION_MM, 0.0);
    let rise = Vec2::new(0.0, CALIBRATION_MM);
    page.line(
        vec![square, square + side, square + side + rise, square + rise],
        true,
        Pen::Cut,
    );
    let notes = [
        "Print at 100 percent, without \"fit to page\".",
        "This square has to measure 100 mm on every side.",
        "Allowances are included: cut on the solid line, sew on the dashed one.",
        "Lay the crosses of neighboring pages on each other and tape.",
    ];
    let mut at = square + rise + Vec2::new(4.0, -7.0);
    for part in notes.iter().flat_map(|note| wrap(note, 48)) {
        page.text(at, 3.4, Anchor::Start, part);
        at.y -= LINE_MM;
    }
    let mut y = square.y - 4.0;
    for line in lines {
        if y < MARGIN_MM + LINE_MM {
            out.push(text_page(&std::mem::take(&mut page), width_mm, height_mm));
            y = top - LINE_MM;
        }
        page.text(Point::new(MARGIN_MM, y), 3.4, Anchor::Start, line);
        y -= LINE_MM;
    }
    out.push(text_page(&page, width_mm, height_mm));
}

fn text_page(drawing: &Drawing, width_mm: f64, height_mm: f64) -> Page {
    let mut content = Content::new();
    draw(&mut content, &drawing.marks, Vec2::ZERO);
    Page {
        width_mm,
        height_mm,
        content,
    }
}

/// The whole design as a PDF. The design must have no errors.
#[must_use]
pub fn pdf(design: &Design, patterns: &[CutPattern], paper: Paper) -> Vec<u8> {
    let mut pages = Vec::new();
    cover_pages(design, patterns, paper, &mut pages);
    for pattern in patterns {
        pattern_pages(pattern, paper, &mut pages);
    }
    let (catalog, tree, font) = (Ref::new(1), Ref::new(2), Ref::new(3));
    let ids: Vec<(Ref, Ref)> = (0_i32..)
        .step_by(2)
        .map(|i| (Ref::new(4 + i), Ref::new(5 + i)))
        .take(pages.len())
        .collect();
    let mut out = Pdf::new();
    out.catalog(catalog).pages(tree);
    let count = i32::try_from(pages.len()).expect("a design has fewer than two billion pages");
    out.pages(tree)
        .kids(ids.iter().map(|(page, _)| *page))
        .count(count);
    for (page, (page_id, content_id)) in pages.into_iter().zip(ids) {
        let mut writer = out.page(page_id);
        writer.media_box(Rect::new(
            0.0,
            0.0,
            points(page.width_mm),
            points(page.height_mm),
        ));
        writer.parent(tree).contents(content_id);
        writer.resources().fonts().pair(Name(b"F1"), font);
        writer.finish();
        out.stream(content_id, &page.content.finish());
    }
    let mut helvetica = out.type1_font(font);
    helvetica
        .base_font(Name(b"Helvetica"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    helvetica.finish();
    out.finish()
}
