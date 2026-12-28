//! The PDF: how to print it, what to cut, how to sew it, and the patterns over as many pages as they take.

use seamwright_core::{Design, Operation, Point, Vec2, cut_list, instructions, worked_lines};

use crate::canvas::{
    Anchor, BLUE, Canvas, GRAY, INK, Line, RED, corners, pdf, shortened, text_width, wrapped,
};
use crate::sheet::{MARGIN, OVERLAP, Paper, Sheet, colors};

const THIN: Line = Line {
    color: GRAY,
    width: 0.2,
    dash: "",
};
const TEXT: f64 = 3.2;
const LEADING: f64 = 4.8;
/// The width and height of the drawing beside a step.
const PICTURE: Vec2 = Vec2::new(56.0, 30.0);

pub fn booklet(design: &Design, title: &str, paper: Paper) -> anyhow::Result<Vec<u8>> {
    let mut pages = Pages::new(title, paper);
    front(&mut pages, design);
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
    pages.heading("Sew");
    for (i, text) in instructions(design).iter().enumerate() {
        let picture = picture(design, &design.steps[i].operation);
        pages.item(&(i + 1).to_string(), text, picture.as_ref());
    }
    let mut all = pages.done;
    all.push(pages.page);
    let sheet = Sheet::new(design, paper, false);
    for (name, corner) in sheet.pages() {
        all.push(tile(&sheet, &name, corner, title));
    }
    pdf(&all)
}

/// The title at the bottom of a page.
fn footer(page: &mut Canvas, title: &str) {
    let text = shortened(title, 2.6, 0.7 * page.width);
    let at = Point::new(page.width - MARGIN, page.height - MARGIN / 2.0);
    page.text(&text, at, 2.6, GRAY, Anchor::End);
}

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
        self.y += 12.0;
    }

    fn item(&mut self, mark: &str, text: &str, picture: Option<&Canvas>) {
        /// A text that is higher goes on over the page.
        const TOGETHER: f64 = 100.0;
        let left = MARGIN + 10.0;
        let aside = picture.map_or(0.0, |_| PICTURE.x + 6.0);
        let lines = wrapped(text, TEXT, self.paper.width - MARGIN - left - aside);
        let rows = f64::from(u32::try_from(lines.len()).unwrap_or(1));
        let height = picture.map_or(0.0, |p| p.height).max(rows * LEADING);
        self.need(height.min(TOGETHER));
        let (top, page) = (self.y, self.done.len());
        let at = Point::new(left - 3.0, top + 2.0);
        self.page.title(mark, at, TEXT, Anchor::End);
        if let Some(picture) = picture {
            let at = Point::new(self.paper.width - MARGIN - PICTURE.x, top);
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
fn front(pages: &mut Pages, design: &Design) {
    const SQUARE: f64 = 100.0;
    pages.need(0.0);
    let mut top = 2.0 * MARGIN;
    for line in wrapped(pages.title, 8.0, pages.paper.area().x) {
        let at = Point::new(MARGIN, top);
        pages.page.title(&line, at, 8.0, Anchor::Start);
        top += 10.0;
    }
    top += 5.0;
    let corners = [(0.0, 0.0), (SQUARE, 0.0), (SQUARE, SQUARE), (0.0, SQUARE)];
    let square = corners.map(|(x, y)| Point::new(MARGIN + x, top + y));
    let line = Line {
        color: INK,
        width: 0.4,
        dash: "",
    };
    pages.page.line(&square, true, line);
    let middle = square[0] + Vec2::new(SQUARE, SQUARE) / 2.0;
    pages
        .page
        .title("100 x 100 mm", middle, 5.0, Anchor::Middle);
    let beside = MARGIN + SQUARE + 8.0;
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
    pages.y = top + SQUARE + 10.0;

    let sheet = Sheet::new(design, pages.paper, true);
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

/// The pieces of a step, as they are cut, with the lines that it is worked along.
fn picture(design: &Design, step: &Operation) -> Option<Canvas> {
    const MOST: usize = 4;
    const GAP: f64 = 3.0;
    const NAME: f64 = 2.2;
    let worked = worked_lines(design, step);
    let colors = colors(design);
    let line = |piece: &str| -> Option<Vec<Point>> {
        let panel = design.panel_of(piece)?;
        let edges = panel.outline.iter().filter_map(|name| {
            let shape = seamwright_core::EdgeShape::new(panel, &panel.edges[name])?;
            Some(shape.points)
        });
        Some(edges.flatten().collect())
    };
    let shown: Vec<_> = worked
        .iter()
        .take(MOST)
        .filter_map(|(piece, lines)| Some((piece, line(piece)?, lines)))
        .collect();
    if shown.is_empty() {
        return None;
    }
    // Seen from its right side, a piece that is cut turned over is drawn turned over.
    let seen = |piece: &str, p: &Point| {
        Point::new(
            if design.pieces[piece].mirrored {
                -p.x
            } else {
                p.x
            },
            -p.y,
        )
    };
    let boxes: Vec<(Point, Vec2)> = shown
        .iter()
        .map(|(piece, outline, _)| {
            let points: Vec<Point> = outline.iter().map(|p| seen(piece, p)).collect();
            let (low, high) = corners(&points);
            (low, high - low)
        })
        .collect();
    let count = f64::from(u32::try_from(boxes.len()).unwrap_or(1));
    let wide: f64 = boxes.iter().map(|b| b.1.x).sum();
    let high = boxes.iter().map(|b| b.1.y).fold(0.0, f64::max);
    let scale = ((PICTURE.x - (count - 1.0) * GAP - 1.0) / wide).min((PICTURE.y - 5.0) / high);
    let mut canvas = Canvas::new(PICTURE.x, high * scale + 6.0);
    let (mut x, mut named) = (0.5, 0.0);
    for ((piece, outline, lines), (low, size)) in shown.into_iter().zip(boxes) {
        let place = |p: &Point| Point::new(x, 0.5) + (seen(piece, p) - low) * scale;
        let outline: Vec<Point> = outline.iter().map(place).collect();
        let material = &design.panel_of(piece)?.material;
        canvas.area(&outline, &colors[material.as_str()]);
        canvas.line(&outline, true, THIN);
        for line in lines {
            let line: Vec<Point> = line.iter().map(place).collect();
            match line[..] {
                [at] => canvas.dot(at, 0.8, RED),
                _ => canvas.line(
                    &line,
                    false,
                    Line {
                        color: RED,
                        width: 0.8,
                        dash: "",
                    },
                ),
            }
        }
        // The text of the step names the pieces in the same order, so a name without room is left out.
        let half = text_width(piece, NAME) / 2.0;
        let middle = (x + size.x * scale / 2.0).clamp(half, (PICTURE.x - half).max(half));
        if middle - half >= named {
            let below = Point::new(middle, high * scale + 3.5);
            canvas.text(piece, below, NAME, BLUE, Anchor::Middle);
            named = middle + half + 1.0;
        }
        x += size.x * scale + GAP;
    }
    Some(canvas)
}
