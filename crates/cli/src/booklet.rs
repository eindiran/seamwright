//! The PDF: how to print it, what to cut, how to sew it, and the patterns over as many pages as they take.

use seamwright_core::{
    Design, EdgeShape, Instruction, Pattern, Point, Step, Units, Vec2, cut_list, instructions,
    layouts, patterns, worked_lines,
};

use crate::canvas::{
    Anchor, BLUE, Canvas, GRAY, INK, Line, RED, corners, pdf, shortened, text_width, wrapped,
};
use crate::layout;
use crate::sheet::{MARGIN, Medium, OVERLAP, Paper, Sheet, colors, square, square_at};

const THIN: Line = Line {
    color: GRAY,
    width: 0.2,
    dash: "",
};
const WORKED: Line = Line {
    color: RED,
    width: 0.8,
    dash: "",
};
const TEXT: f64 = 3.2;
const LEADING: f64 = 4.8;
/// The width of the drawing beside a step.
const PICTURE: f64 = 56.0;

/// The patterns that are not cut in an easier way.
fn printed(design: &Design) -> Vec<Pattern> {
    let mut all = patterns(design);
    all.retain(|p| p.instead.is_none() && !p.is_strip);
    all
}

/// The patterns for a print shop: a PDF of large sheets, how many there are, and all of them as one SVG.
/// `None` when there is nothing to print.
pub fn for_shop(design: &Design, title: &str) -> anyhow::Result<Option<(usize, Vec<u8>, String)>> {
    let printed = printed(design);
    if printed.is_empty() {
        return Ok(None);
    }
    let sheet = Sheet::new(design, &printed, Paper::A0, Medium::Shop);
    let sheets = sheet.pages().into_iter();
    let sheets = sheets.map(|(name, corner)| tile(&sheet, &format!("sheet {name}"), corner, title));
    let sheets: Vec<Canvas> = sheets.collect();
    let mut whole = sheet.canvas.framed(MARGIN);
    footer(&mut whole, title);
    Ok(Some((sheets.len(), pdf(&sheets)?, whole.svg())))
}

/// The PDF, and how many pages it has.
pub fn booklet(design: &Design, title: &str, paper: Paper) -> anyhow::Result<(usize, Vec<u8>)> {
    let printed = printed(design);
    let mut pages = Pages::new(title, paper);
    if printed.is_empty() {
        pages.name();
    } else {
        let all = Sheet::new(design, &printed, paper, Medium::Screen);
        front(&mut pages, &all, design.units);
    }
    if !design.assumptions.is_empty() {
        pages.heading("Assumed");
        for text in &design.assumptions {
            pages.item("-", text, None);
        }
    }
    pages.heading("Cut");
    for text in cut_list(design) {
        pages.item("-", &text, None);
    }
    for layout in layouts(design) {
        let room = Vec2::new(paper.area().x, paper.height - 5.0 * MARGIN);
        let picture = layout::draw(design, &layout, room);
        pages.figure("Layout, seen from the right side", &picture);
    }
    let steps = instructions(design);
    let picture = |one: &Instruction| picture(design, &design.steps[one.steps.clone()]);
    // On the page of the first step.
    let first = steps.first().and_then(picture);
    pages.need(HEADING + first.map_or(0.0, |p| p.height));
    pages.heading("Sew");
    for one in &steps {
        pages.item(&one.number(), &one.text, picture(one).as_ref());
    }
    let mut all = pages.done;
    all.push(pages.page);
    let sheet = Sheet::new(design, &printed, paper, Medium::Pages);
    for (name, corner) in sheet.pages() {
        all.push(tile(&sheet, &name, corner, title));
    }
    Ok((all.len(), pdf(&all)?))
}

/// The title at the bottom of a page.
fn footer(page: &mut Canvas, title: &str) {
    let text = shortened(title, 2.6, 0.7 * page.width);
    let at = Point::new(page.width - MARGIN, page.height - MARGIN / 2.0);
    page.text(&text, at, 2.6, GRAY, Anchor::End);
}

/// The height of a heading, with the room below it.
const HEADING: f64 = 12.0;

/// Text that goes on from page to page.
struct Pages<'a> {
    title: &'a str,
    paper: Paper,
    done: Vec<Canvas>,
    page: Canvas,
    y: f64,
}

impl<'a> Pages<'a> {
    fn new(title: &'a str, paper: Paper) -> Self {
        Self {
            title,
            paper,
            done: Vec::new(),
            page: Canvas::new(paper.width, paper.height),
            y: 2.0 * MARGIN,
        }
    }

    /// The title on the first page.
    fn name(&mut self) {
        self.need(0.0);
        for line in wrapped(self.title, 8.0, self.paper.area().x) {
            let at = Point::new(MARGIN, self.y);
            self.page.title(&line, at, 8.0, Anchor::Start);
            self.y += 10.0;
        }
        self.y += 5.0;
    }

    /// Goes to a new page when so much does not fit any more.
    fn need(&mut self, height: f64) {
        if self.y + height > self.paper.height - 1.5 * MARGIN {
            let next = Canvas::new(self.paper.width, self.paper.height);
            self.done.push(std::mem::replace(&mut self.page, next));
            self.y = 2.0 * MARGIN;
        }
        if self.y <= 2.0 * MARGIN {
            footer(&mut self.page, self.title);
        }
    }

    fn heading(&mut self, text: &str) {
        self.need(30.0);
        self.page
            .title(text, Point::new(MARGIN, self.y + 4.0), 5.0, Anchor::Start);
        self.y += HEADING;
    }

    /// A picture as wide as the text, under a heading that it stays with.
    fn figure(&mut self, heading: &str, picture: &Canvas) {
        self.need(HEADING + picture.height);
        self.heading(heading);
        let size = Vec2::new(picture.width, picture.height);
        let at = Point::new(MARGIN, self.y);
        self.page.place(picture, Point::ZERO, size, at, 1.0);
        self.y += picture.height + 8.0;
    }

    fn item(&mut self, mark: &str, text: &str, picture: Option<&Canvas>) {
        /// A text that is higher goes on over the page.
        const TOGETHER: f64 = 100.0;
        let left = MARGIN + 10.0;
        let aside = picture.map_or(0.0, |_| PICTURE + 6.0);
        let lines = wrapped(text, TEXT, self.paper.width - MARGIN - left - aside);
        // The numbers of several steps stand above the text.
        let is_wide = text_width(mark, TEXT) > left - 3.0 - MARGIN;
        let rows = f64::from(u32::try_from(lines.len() + usize::from(is_wide)).unwrap_or(1));
        let height = picture.map_or(0.0, |p| p.height).max(rows * LEADING);
        self.need(height.min(TOGETHER));
        let (top, page) = (self.y, self.done.len());
        if is_wide {
            let at = Point::new(MARGIN, top + 2.0);
            self.page.title(mark, at, TEXT, Anchor::Start);
            self.y += LEADING;
        } else {
            let at = Point::new(left - 3.0, top + 2.0);
            self.page.title(mark, at, TEXT, Anchor::End);
        }
        if let Some(picture) = picture {
            let at = Point::new(self.paper.width - MARGIN - PICTURE, top);
            let size = Vec2::new(picture.width, picture.height);
            self.page.place(picture, Point::ZERO, size, at, 1.0);
        }
        for line in &lines {
            self.need(LEADING);
            let at = Point::new(left, self.y + 2.0);
            self.page.text(line, at, TEXT, INK, Anchor::Start);
            self.y += LEADING;
        }
        if self.done.len() == page {
            self.y = self.y.max(top + height);
        }
        self.y += 3.0;
    }
}

/// How to print and join the pages, with all patterns at a small scale.
fn front(pages: &mut Pages, sheet: &Sheet, units: Units) {
    pages.name();
    let top = pages.y;
    square_at(&mut pages.page, Point::new(MARGIN, top), units);
    let square = square(units).0;
    let beside = MARGIN + square + 8.0;
    let notes = [
        "Print at 100 percent, and measure this square.",
        "Lay the crosses of neighboring pages on each other, and tape them.",
        "Cut on the solid line. The allowance is included. The dashed red line is the seam.",
        "Match the notches, and edges with the same letter.",
    ];
    let mut y = top + 2.0;
    for note in notes {
        for text in wrapped(note, TEXT, pages.paper.width - MARGIN - beside) {
            pages
                .page
                .text(&text, Point::new(beside, y), TEXT, INK, Anchor::Start);
            y += LEADING;
        }
        y += 2.0;
    }
    pages.y = top + square + 10.0;

    let size = Vec2::new(sheet.canvas.width, sheet.canvas.height);
    let step = pages.paper.step();
    let tiles = sheet.pages();
    let far = |of: fn(Vec2) -> f64| {
        let ends = tiles.iter().map(|(_, corner)| of(corner.to_vec2() + step));
        ends.fold(of(size), f64::max)
    };
    let (across, down) = (far(|v| v.x), far(|v| v.y));
    let room = Vec2::new(
        pages.paper.area().x,
        pages.paper.height - pages.y - 2.0 * MARGIN,
    );
    let scale = (room.x / across).min(room.y / down).min(0.5);
    let at = Point::new(MARGIN, pages.y);
    pages
        .page
        .place(&sheet.canvas, Point::ZERO, size, at, scale);
    for (name, corner) in &tiles {
        let edges = [(0.0, 0.0), (step.x, 0.0), (step.x, step.y), (0.0, step.y)];
        let border = edges.map(|(x, y)| at + (corner.to_vec2() + Vec2::new(x, y)) * scale);
        pages.page.line(&border, true, THIN);
        pages.page.text(
            name,
            border[0] + Vec2::new(3.0, 3.0),
            2.6,
            GRAY,
            Anchor::Middle,
        );
    }
    pages.y += down * scale + 10.0;
}

/// One page of the patterns, with a cross at each corner that its neighbors have as well.
fn tile(sheet: &Sheet, name: &str, corner: Point, title: &str) -> Canvas {
    let paper = sheet.paper;
    let mut page = Canvas::new(paper.width, paper.height);
    let origin = Point::new(MARGIN, MARGIN);
    page.place(&sheet.canvas, corner, paper.area(), origin, 1.0);
    let (near, step) = (OVERLAP / 2.0, paper.step());
    for (x, y) in [(0.0, 0.0), (step.x, 0.0), (0.0, step.y), (step.x, step.y)] {
        let at = origin + Vec2::new(near + x, near + y);
        for arm in [Vec2::new(4.0, 0.0), Vec2::new(0.0, 4.0)] {
            page.line(&[at - arm, at + arm], false, THIN);
        }
    }
    let foot = paper.height - MARGIN / 2.0;
    page.title(name, Point::new(MARGIN, foot), 4.0, Anchor::Start);
    footer(&mut page, title);
    page
}

/// The pieces of a step, or of a few steps, in rows, as they are cut, each with its name and the lines that it is worked along.
fn picture(design: &Design, steps: &[Step]) -> Option<Canvas> {
    /// More are too small to tell apart.
    const MOST: usize = 16;
    const GAP: f64 = 3.0;
    const NAME: f64 = 2.2;
    /// Below each row, for the names.
    const FOOT: f64 = 5.0;
    /// The height of a single piece, and of all rows.
    const HIGHEST: [f64; 2] = [25.0, 60.0];
    struct Shown {
        name: String,
        outline: Vec<Point>,
        lines: Vec<Vec<Point>>,
        size: Vec2,
        fill: String,
    }
    let colors = colors(design);
    let mut worked: Vec<(String, Vec<Vec<Point>>)> = Vec::new();
    for (piece, lines) in steps
        .iter()
        .flat_map(|s| worked_lines(design, &s.operation))
    {
        match worked.iter_mut().find(|(known, _)| *known == piece) {
            Some((_, all)) => all.extend(lines),
            None => worked.push((piece, lines)),
        }
    }
    let more = worked.len().saturating_sub(MOST);
    let shown = worked.into_iter().take(MOST).filter_map(|(name, lines)| {
        // Seen from its right side, a piece that is cut turned over is drawn turned over.
        let side = if design.pieces[&name].mirrored {
            -1.0
        } else {
            1.0
        };
        let seen = |p: &Point| Point::new(side * p.x, -p.y);
        let panel = design.panel_of(&name)?;
        let edges = panel.outline.iter();
        let edges = edges.filter_map(|edge| EdgeShape::new(panel, &panel.edges[edge]));
        let outline: Vec<Point> = edges.flat_map(|e| e.points).map(|p| seen(&p)).collect();
        let (low, high) = corners(&outline);
        let place = |p: Point| p - low.to_vec2();
        let line = |line: Vec<Point>| line.iter().map(|p| place(seen(p))).collect();
        Some(Shown {
            outline: outline.into_iter().map(place).collect(),
            lines: lines.into_iter().map(line).collect(),
            size: high - low,
            fill: colors[design.pieces[&name].material.as_str()].clone(),
            name: shortened(&name, NAME, PICTURE),
        })
    });
    let shown: Vec<Shown> = shown.collect();
    let highest = shown.iter().map(|s| s.size.y).reduce(f64::max)?;
    // The middle of the top of each piece, and the height of all rows.
    let rows = |scale: f64| {
        let (mut x, mut y, mut high) = (0.0, 0.5, 0.0_f64);
        let mut places = Vec::new();
        for piece in &shown {
            let wide = (piece.size.x * scale).max(text_width(&piece.name, NAME));
            if x > 0.0 && x + wide > PICTURE {
                (x, y, high) = (0.0, y + high + FOOT, 0.0);
            }
            places.push(Point::new(x + wide / 2.0, y));
            x += wide + GAP;
            high = high.max(piece.size.y * scale);
        }
        (places, y + high + FOOT)
    };
    let widest = shown.iter().map(|s| s.size.x).fold(0.0, f64::max);
    let largest = (HIGHEST[0] / highest).min((PICTURE - 1.0) / widest);
    let mut scales = (0..20).map(|i| largest * 0.9_f64.powi(i));
    let scale = scales.find(|scale| rows(*scale).1 <= HIGHEST[1]);
    let scale = scale.unwrap_or(0.1 * largest);
    let (tops, height) = rows(scale);
    let foot = if more > 0 { FOOT } else { 0.0 };
    let mut canvas = Canvas::new(PICTURE, height + foot);
    for (piece, top) in shown.iter().zip(tops) {
        let left = top - Vec2::new(piece.size.x * scale / 2.0, 0.0);
        let placed = |line: &[Point]| -> Vec<Point> {
            line.iter().map(|p| left + p.to_vec2() * scale).collect()
        };
        let outline = placed(&piece.outline);
        canvas.area(&outline, &piece.fill);
        canvas.line(&outline, true, THIN);
        for line in &piece.lines {
            match placed(line)[..] {
                [at] => canvas.dot(at, 0.8, RED),
                ref line => canvas.line(line, false, WORKED),
            }
        }
        let below = top + Vec2::new(0.0, piece.size.y * scale + 3.0);
        canvas.text(&piece.name, below, NAME, BLUE, Anchor::Middle);
    }
    if more > 0 {
        let at = Point::new(0.0, height + foot / 2.0);
        canvas.text(&format!("and {more} more"), at, NAME, BLUE, Anchor::Start);
    }
    Some(canvas)
}
