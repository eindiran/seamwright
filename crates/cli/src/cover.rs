//! The pages before the patterns: how to print, an overview, what to cut, and how to sew it.

use std::collections::BTreeMap;

use kurbo::{Point, Vec2};
use seamwright_kernel::rows;

use seamwright_model::Construction;

use crate::cutting;
use crate::describe::seam_key;
use crate::drawing::{Anchor, Drawing, LINE, Look, pattern};
use crate::guide;
use crate::ink::Sides;
use crate::lists::{cutting_list, fabric_list};
use crate::pdf::{Paper, Plan};
use crate::range::{Nest, SizeRange, Sized};
use crate::report::Handling;
use crate::report::assumptions;
use crate::sheet::{colors, legend, text_height};
use crate::shopping::shopping_list;
use crate::style::{Role, TitleLine};

/// The side of the square that shows whether the printer kept the scale.
pub(crate) const CALIBRATION_MM: f64 = 100.0;
const MARGIN_MM: f64 = 14.0;
const GAP_MM: f64 = 8.0;

/// Pages that text runs on through.
struct Text<'a> {
    look: &'a Look,
    size: Vec2,
    page: Drawing,
    /// The space above the next line, measured from the bottom of the page.
    y: f64,
    done: Vec<Drawing>,
}

impl Text<'_> {
    fn width(&self) -> f64 {
        self.size.x - 2.0 * MARGIN_MM
    }

    fn turn_page(&mut self) {
        self.done.push(std::mem::take(&mut self.page));
        self.y = self.size.y - MARGIN_MM;
    }

    /// Starts a new page unless there is room for a block of this height.
    fn need(&mut self, height: f64) {
        let is_fresh = self.y > self.size.y - MARGIN_MM - 1e-6;
        if self.y - height < MARGIN_MM + 4.0 && !is_fresh {
            self.turn_page();
        }
    }

    fn heading(&mut self, text: &str) {
        let style = self.look.style.text.title.size;
        // A heading stays with what follows it.
        self.need(style * LINE + 20.0);
        self.y -= self.look.capital(Role::Title);
        let at = Point::new(MARGIN_MM, self.y);
        self.page
            .text(self.look, Role::Title, at, Anchor::Start, 0.0, text);
        self.y -= 0.9 * style;
    }

    /// A paragraph beside a number or a dash.
    fn item(&mut self, bullet: &str, text: &str) {
        let size = self.look.style.text.body.size;
        let indent = 3.2 * size;
        let lines = self.look.wrap(Role::Body, text, self.width() - indent);
        self.need(text_height(self.look, Role::Body, lines.len()));
        let mut bullet = Some(bullet);
        for line in lines {
            self.y -= size * LINE;
            let at = Point::new(MARGIN_MM + indent, self.y);
            if let Some(bullet) = bullet.take() {
                let end = at - Vec2::new(0.9 * size, 0.0);
                self.page
                    .text(self.look, Role::Body, end, Anchor::End, 0.0, bullet);
            }
            self.page
                .text(self.look, Role::Body, at, Anchor::Start, 0.0, &line);
        }
        self.y -= 0.45 * size;
    }

    /// The pages, and how much of the last one is free.
    fn finish(mut self) -> (Vec<Drawing>, f64) {
        let y = self.y;
        self.turn_page();
        (self.done, y)
    }

    fn section(&mut self, title: &str, items: &[String], is_numbered: bool) {
        if items.is_empty() {
            return;
        }
        self.heading(title);
        for (i, text) in items.iter().enumerate() {
            let bullet = if is_numbered {
                (i + 1).to_string()
            } else {
                "-".to_owned()
            };
            self.item(&bullet, text);
        }
        self.y -= GAP_MM;
    }
}

/// How to print, beside the square that tells whether it worked.
fn first_page(
    range: &SizeRange,
    nests: &[Nest],
    look: &Look,
    (plans, tiles): (&[Plan], usize),
    size: Vec2,
) -> Drawing {
    let mut page = Drawing::default();
    let body = look.style.text.body.size;
    let mut y = size.y - MARGIN_MM - look.capital(Role::Header);
    page.text(
        look,
        Role::Header,
        Point::new(MARGIN_MM, y),
        Anchor::Start,
        0.0,
        &range.title(),
    );
    let pieces = range.base().design.pieces.len();
    let summary = format!(
        "{pieces} pieces, {} patterns, {tiles} pages at true size",
        nests.len()
    );
    y -= 2.0 * body;
    page.text(
        look,
        Role::Body,
        Point::new(MARGIN_MM, y),
        Anchor::Start,
        0.0,
        &summary,
    );

    let top = y - 1.6 * body;
    let square = Point::new(MARGIN_MM, top - CALIBRATION_MM);
    let (along, rise) = (
        Vec2::new(CALIBRATION_MM, 0.0),
        Vec2::new(0.0, CALIBRATION_MM),
    );
    let corners = vec![square, square + along, square + along + rise, square + rise];
    page.line(corners, true, "square", &look.style.lines.cut);
    let middle = square + (along + rise) / 2.0;
    page.text(
        look,
        Role::Title,
        middle,
        Anchor::Middle,
        0.0,
        "100 \u{d7} 100 mm",
    );
    let below = middle - Vec2::new(0.0, 1.8 * body);
    page.text(
        look,
        Role::Body,
        below,
        Anchor::Middle,
        0.0,
        "Measure this square",
    );

    let left = MARGIN_MM + CALIBRATION_MM + GAP_MM;
    let width = size.x - MARGIN_MM - left;
    let mut y = top;
    let cut = if range.sizes.len() > 1 {
        "Find the line of your size in the key, and cut on it all the way around. The seam allowance is included."
    } else {
        "Cut on the solid line. The seam allowance is included."
    };
    for note in [
        "Print at 100 percent, without \"fit to page\". The square has to measure 100 mm on every side.",
        cut,
        "Lay the crosses of neighboring pages on each other, and tape. Pages are named by column and row, as in the overview.",
        "Match the small triangles when you sew. A dot on the sewing line is where a seam starts or stops.",
    ] {
        for (i, line) in look.wrap(Role::Body, note, width).into_iter().enumerate() {
            y -= if i == 0 {
                look.capital(Role::Body)
            } else {
                body * LINE
            };
            page.text(
                look,
                Role::Body,
                Point::new(left, y),
                Anchor::Start,
                0.0,
                &line,
            );
        }
        y -= 1.5 * body;
    }
    let key = legend(nests, look, width);
    let bottom = square.y.min(y - key.height_mm);
    page.place(key, 1.0, Vec2::new(left, bottom));

    let top = bottom.min(square.y);
    let area = Vec2::new(size.x - 2.0 * MARGIN_MM, top - 2.0 * GAP_MM - MARGIN_MM);
    let overview = overview(range, nests, look, plans, area);
    let corner = Vec2::new(
        MARGIN_MM + (area.x - overview.width_mm) / 2.0,
        top - 1.5 * GAP_MM - overview.height_mm,
    );
    page.place(overview, 1.0, corner);
    page
}

/// Every pattern in small, with the pages that it is printed on.
fn overview(range: &SizeRange, nests: &[Nest], look: &Look, plans: &[Plan], area: Vec2) -> Drawing {
    let gap = 6.0;
    let sizes: Vec<Vec2> = plans.iter().map(Plan::size).collect();
    let mut scale: f64 = 0.4;
    let layout = loop {
        let small: Vec<Vec2> = sizes.iter().map(|s| *s * scale).collect();
        let rows = rows(&small, area.x, gap);
        if (rows.size.x <= area.x && rows.size.y <= area.y) || scale < 0.01 {
            break rows;
        }
        scale *= 0.96;
    };
    // Only the names, at a size that can be read when everything is small.
    let mut style = look.style.scaled(0.75 / scale);
    style.show.letters = false;
    style.show.notes = false;
    style.show.marks = false;
    style.show.grain = false;
    style.show.sizes = false;
    style.show.edges = false;
    style.title.lines = vec![TitleLine::Name];
    style.text.title = style.text.body.clone();
    style.boxes.title.padding *= 0.5;
    let small = Look {
        style,
        fonts: look.fonts.clone(),
    };
    let colors = colors(nests, &look.style);
    let mut out = Drawing {
        width_mm: layout.size.x,
        height_mm: layout.size.y,
        ..Drawing::default()
    };
    let title = range.title();
    for ((nest, plan), corner) in nests.iter().zip(plans).zip(layout.corners) {
        let mut drawn = pattern(nest, &small, colors[&nest.base().material], &title);
        if plan.pages() > 0 {
            plan.draw_grid(&small, &mut drawn);
        }
        let height = plan.size().y * scale;
        out.place(
            drawn,
            scale,
            Vec2::new(corner.x, out.height_mm - corner.y - height),
        );
    }
    out
}

/// The pages before the patterns. The first look is for paper, and the second one has the colors of
/// the fabrics.
pub(crate) fn pages(
    range: &SizeRange,
    nests: &[Nest],
    [look, colored]: [&Look; 2],
    (plans, tiles): (&[Plan], usize),
    paper: Paper,
    handling: &[Handling],
) -> Vec<Drawing> {
    let size = Vec2::from(paper.size_mm());
    let first = first_page(range, nests, look, (plans, tiles), size);
    let text = |scale: f64| {
        let smaller = Look {
            style: look.style.scaled(scale),
            fonts: look.fonts.clone(),
        };
        let mut text = Text {
            look: &smaller,
            size,
            page: Drawing::default(),
            y: size.y - MARGIN_MM,
            done: Vec::new(),
        };
        if range.sizes.len() == 1 {
            text.section("Asked for, and how it comes out", &finished(range), false);
        }
        let mut sizes = range.measurements();
        if range.sizes.len() > 1 {
            sizes.insert(0, slashes(range));
        }
        text.section("Sizes", &sizes, false);
        let cut = range.list(|s| cutting_list(&s.patterns));
        text.section("Cut", &cut, false);
        let fabric = range.list(|s| fabric_list(&[(&s.design, &s.patterns)]));
        text.section("Fabric", &fabric, false);
        let seams = range.list(|s| seam_key(&s.design));
        text.section("Seams, by their letters on the patterns", &seams, false);
        let buy = range.list(|s| shopping_list(&[&s.design]));
        text.section("Buy, besides the fabric", &buy, false);
        let assumed = range.list(|s| assumptions(&s.design));
        text.section("Assumed, and not confirmed by anyone", &assumed, false);
        text.finish()
    };
    // Slightly smaller letters save a page that would hold only a few lines.
    let (usual, smaller) = (text(1.0), text(0.93));
    let mut pages = vec![first];
    let is_shorter = smaller.0.len() < usual.0.len();
    let (mut lists, below) = if is_shorter { smaller } else { usual };
    let sides = sides(nests, &[range.base()], colored);
    // A page with a few lines has room for the layout.
    let above = lists.pop().map(|page| (page, below));
    pages.extend(lists);
    pages.extend(cutting::pages(&[range.base()], look, &sides, size, above));
    pages.extend(guide::pages(range, look, &sides, handling, size));
    for page in &mut pages {
        (page.width_mm, page.height_mm) = paper.size_mm();
    }
    pages
}

/// The colors of both sides of each fabric.
fn sides(nests: &[Nest], designs: &[&Sized], colored: &Look) -> BTreeMap<String, Sides> {
    let sides = colors(nests, &colored.style).into_iter();
    let sides = sides.map(|(name, color)| {
        let mut fabrics = designs.iter().filter_map(|s| s.design.materials.get(&name));
        let own = fabrics.find_map(|m| m.color).filter(|_| color.0.is_some());
        let mut both = own.map_or_else(|| Sides::new(color), Sides::of);
        let mut fabrics = designs.iter().filter_map(|s| s.design.materials.get(&name));
        // Batting and felt are the same on both.
        if fabrics.all(|m| m.construction == Construction::Nonwoven) {
            both.wrong = both.right;
        }
        (name, both)
    });
    sides.collect()
}

/// What to buy for some designs together, and how to cut it.
pub(crate) fn shared_pages(
    lists: &[(&str, Vec<String>)],
    nests: &[Nest],
    designs: &[&Sized],
    [look, colored]: [&Look; 2],
    paper: Paper,
) -> Vec<Drawing> {
    let size = Vec2::from(paper.size_mm());
    let mut text = Text {
        look,
        size,
        page: Drawing::default(),
        y: size.y - MARGIN_MM,
        done: Vec::new(),
    };
    for (title, lines) in lists {
        text.section(title, lines, false);
    }
    text.turn_page();
    let mut pages = text.done;
    let sides = sides(nests, designs, colored);
    pages.extend(cutting::pages(designs, look, &sides, size, None));
    for page in &mut pages {
        (page.width_mm, page.height_mm) = paper.size_mm();
    }
    pages
}

/// What the design was asked to measure, as it came out.
fn finished(range: &SizeRange) -> Vec<String> {
    let all = range.base().design.requirements.iter();
    all.map(|r| format!("{}: {}", r.name, r.actual)).collect()
}

/// What a number such as "80 / 84 / 88" means.
pub(crate) fn slashes(range: &SizeRange) -> String {
    format!(
        "Numbers with slashes are for the sizes {}",
        range.names().join(" / ")
    )
}
