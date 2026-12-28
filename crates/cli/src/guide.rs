//! The pages of the PDF that say how to sew it: each step with a drawing, its text, and what to
//! watch.

use std::collections::BTreeMap;

use kurbo::{Point, Vec2};
use seamwright_model::Ease;

use crate::describe::{capitalized, instructions, sew_heading};
use crate::drawing::{Anchor, Drawing, LINE, Look};
use crate::figure::Figures;
use crate::ink::{Sides, ZIP};
use crate::range::SizeRange;
use crate::repeat::{Repeat, repeats};
use crate::report::Handling;
use crate::style::{BoxStyle, Line, Paint, Rgb, Role};

const MARGIN_MM: f64 = 14.0;
/// The drawings are in a column of their own, on the left.
const FIGURE_MM: Vec2 = Vec2::new(78.0, 50.0);
const BETWEEN_MM: f64 = 9.0;
const GAP_MM: f64 = 5.0;

/// A line of text below others.
struct TextLine {
    role: Role,
    text: String,
    /// How far its baseline is below the one before.
    drop: f64,
}

/// A step in words.
struct Entry {
    number: String,
    lines: Vec<TextLine>,
    height: f64,
}

/// A drawing with the text of its step, and of the steps after it that have none.
struct Block {
    figure: Option<Drawing>,
    entries: Vec<Entry>,
}

impl Block {
    fn height(&self) -> f64 {
        let text: f64 = self.entries.iter().map(|e| e.height).sum();
        self.figure.as_ref().map_or(0.0, |f| f.height_mm).max(text)
    }
}

/// The text of a step, broken into lines, with the ratings that are not natural below it.
fn entry(look: &Look, number: String, text: &str, handling: &[&Handling], width: f64) -> Entry {
    let body = look.style.text.body.size;
    let note = look.style.text.note.size;
    let mut lines: Vec<TextLine> = Vec::new();
    for (i, text) in look.wrap(Role::Body, text, width).into_iter().enumerate() {
        let drop = if i == 0 {
            look.capital(Role::Body)
        } else {
            body * LINE
        };
        lines.push(TextLine {
            role: Role::Body,
            text,
            drop,
        });
    }
    for one in handling {
        let what = match one.ease {
            Ease::Impossible => "Cannot be sewn like this",
            _ => "Take care",
        };
        let sizes = match &one.sizes[..] {
            [] => String::new(),
            some => format!(" (size {})", some.join(", ")),
        };
        let mut said = format!("{what}{sizes}: {}", one.reason);
        if let Some(instead) = &one.instead {
            said = format!("{said}. {}", capitalized(instead));
        }
        for (i, text) in look.wrap(Role::Note, &said, width).into_iter().enumerate() {
            let first = if i == 0 { 0.5 * note } else { 0.0 };
            lines.push(TextLine {
                role: Role::Note,
                text,
                drop: note * LINE + first,
            });
        }
    }
    let height = lines.iter().map(|l| l.drop).sum::<f64>() + 1.1 * body;
    Entry {
        number,
        lines,
        height,
    }
}

/// What the colors in the drawings mean, in rows of this width.
fn key(look: &Look, colors: &BTreeMap<String, Sides>, has_zip: bool, width: f64) -> Drawing {
    let size = look.style.text.note.size;
    let mut samples: Vec<(Option<Rgb>, String)> = Vec::new();
    for (material, sides) in colors {
        if sides.right == sides.wrong {
            samples.push((Some(sides.right), material.clone()));
            continue;
        }
        samples.push((Some(sides.right), format!("{material}, right side")));
        samples.push((Some(sides.wrong), "wrong side".to_owned()));
    }
    if has_zip {
        samples.push((Some(ZIP), "zip".to_owned()));
    }
    samples.push((None, "stitches".to_owned()));
    let (wide, row) = (3.0 * size, 2.0 * size);
    let mut places = Vec::new();
    let mut at = Vec2::ZERO;
    for (_, text) in &samples {
        let needed = wide + 0.7 * size + look.width(Role::Note, text);
        if at.x > 0.0 && at.x + needed > width {
            at = Vec2::new(0.0, at.y + row);
        }
        places.push(at);
        at.x += needed + 2.2 * size;
    }
    let mut out = Drawing {
        width_mm: width,
        height_mm: at.y + row,
        ..Drawing::default()
    };
    for ((color, text), place) in samples.into_iter().zip(places) {
        let middle = Point::new(place.x + wide / 2.0, out.height_mm - place.y - row / 2.0);
        if color.is_some() {
            let sample = BoxStyle {
                fill: Paint(color),
                border: look.style.lines.cut.color,
                border_width: 0.2,
                radius: 0.0,
                padding: 0.0,
            };
            out.boxed(middle, Vec2::new(wide, 1.2 * size), 0.0, &sample, "key");
        } else {
            let half = Vec2::new(wide / 2.0, 0.0);
            let dashed = Line {
                color: look.style.lines.sew.color,
                width: 0.5,
                dash: vec![1.7, 1.0],
            };
            out.line(vec![middle - half, middle + half], false, "key", &dashed);
        }
        let base = middle + Vec2::new(wide / 2.0 + 0.7 * size, -look.capital(Role::Note) / 2.0);
        out.text(look, Role::Note, base, Anchor::Start, 0.0, &text);
    }
    out
}

/// The pages, drawn in the design's base size. The texts have the numbers of every size.
pub(crate) fn pages(
    range: &SizeRange,
    look: &Look,
    colors: &BTreeMap<String, Sides>,
    handling: &[Handling],
    size: Vec2,
) -> Vec<Drawing> {
    let design = &range.base().design;
    let texts = range.list(|s| instructions(&s.design));
    if texts.is_empty() {
        return Vec::new();
    }
    let (left, right) = (MARGIN_MM + FIGURE_MM.x + BETWEEN_MM, size.x - MARGIN_MM);
    let indent = 3.1 * look.style.text.body.size;
    let figures = Figures::new(design, look, colors.clone(), FIGURE_MM).all();
    let mut blocks: Vec<Block> = Vec::new();
    let repeats = repeats(range);
    for (i, text) in texts.iter().enumerate() {
        let repeat = repeats.iter().find(|r| r.steps.contains(&i));
        if repeat.is_some_and(|r| r.steps.start != i) {
            continue;
        }
        let number = repeat.map_or_else(|| (i + 1).to_string(), Repeat::numbers);
        let again = repeat.map(|r| format!("{}.", r.text));
        // What is difficult about a repeat stands at the steps that it repeats.
        let is_rated_here = |h: &&Handling| repeat.is_none() && h.step == i + 1;
        let here: Vec<&Handling> = handling.iter().filter(is_rated_here).collect();
        let text = again.as_ref().unwrap_or(text);
        let entry = entry(look, number, text, &here, right - left - indent);
        // Sizes can differ in their steps, and then only the texts are shown.
        let is_same = texts.len() == figures.len();
        let is_drawn = is_same && repeat.is_none();
        let figure = figures.get(i).cloned().flatten().filter(|_| is_drawn);
        let is_full = |b: &Block| b.height() + entry.height > size.y - 4.0 * MARGIN_MM;
        match blocks.last_mut() {
            Some(last) if figure.is_none() && !is_full(last) => last.entries.push(entry),
            _ => blocks.push(Block {
                figure,
                entries: vec![entry],
            }),
        }
    }

    let warning = warning(look);
    let mut out = Vec::new();
    let mut page = Drawing::default();
    let mut y = size.y - MARGIN_MM - look.capital(Role::Title);
    let title = Point::new(MARGIN_MM, y);
    page.text(
        look,
        Role::Title,
        title,
        Anchor::Start,
        0.0,
        &sew_heading(design.make),
    );
    let width = size.x - 2.0 * MARGIN_MM;
    let key = key(look, colors, !design.zippers.is_empty(), width);
    y -= key.height_mm + 3.5;
    page.place(key, 1.0, Vec2::new(MARGIN_MM, y));
    y -= GAP_MM;
    let rule = Line {
        color: look.style.lines.grain.color,
        width: 0.08,
        dash: Vec::new(),
    };
    let mut is_first = true;
    for block in blocks {
        let height = block.height();
        if !is_first && y - height < MARGIN_MM {
            out.push(std::mem::take(&mut page));
            y = size.y - MARGIN_MM;
        } else if !is_first {
            let at = y + GAP_MM / 2.0;
            let ends = vec![Point::new(MARGIN_MM, at), Point::new(right, at)];
            page.line(ends, false, "rule", &rule);
        }
        is_first = false;
        if let Some(figure) = block.figure {
            let at = Vec2::new(MARGIN_MM, y - figure.height_mm);
            page.place(figure, 1.0, at);
        }
        let mut below = y;
        for entry in block.entries {
            let at = Point::new(left, below);
            draw_entry([look, &warning], &entry, at, indent, &mut page);
            below -= entry.height;
        }
        y -= height + GAP_MM;
    }
    out.push(page);
    out
}

/// The look of ratings, in the color of the stitches, and of the numbers of the steps.
fn warning(look: &Look) -> Look {
    let mut style = look.style.clone();
    style.text.note.color = style.lines.sew.color;
    style.text.title.size = 1.15 * style.text.body.size;
    Look {
        style,
        fonts: look.fonts.clone(),
    }
}

/// `at` is the upper left corner.
fn draw_entry(
    [look, warning]: [&Look; 2],
    entry: &Entry,
    at: Point,
    indent: f64,
    page: &mut Drawing,
) {
    let first = at.y - look.capital(Role::Body);
    let number = Point::new(at.x + indent - 0.9 * look.style.text.body.size, first);
    page.text(
        warning,
        Role::Title,
        number,
        Anchor::End,
        0.0,
        &entry.number,
    );
    let mut y = at.y;
    for line in &entry.lines {
        y -= line.drop;
        let at = Point::new(at.x + indent, y);
        let look = if line.role == Role::Note {
            warning
        } else {
            look
        };
        page.text(look, line.role, at, Anchor::Start, 0.0, &line.text);
    }
}
