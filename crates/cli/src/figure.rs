//! A small drawing of each step: the pieces as they lie on the table, with the stitching.
//!
//! The upper layers are cut away, so that those below are seen. The full color is the right side of
//! a fabric, and the pale one its wrong side.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Affine, Point, Rect, Vec2};
use seamwright_kernel::{
    PleatLines, fabric_layers, insertion, pleats, seam_letters, stack_layers, stitched_down,
    strap_on_line,
};
use seamwright_model::{
    Attached, Design, EdgeName, Face, Finish, Made, Operation, Seam, SeamKind, StripFold, Target,
};

use crate::drawing::{Drawing, Look};
use crate::ink::{Page, Part, Sides, WHITE, ZIP};
use crate::lay::{Flat, Join, Table};
use crate::scene::lies;
use crate::style::{Paint, Rgb, mixed};

/// Pieces lie as they are drawn, unless the largest one is so many times as long as wide and
/// would stand upright.
const LONG: f64 = 3.0;

pub(crate) struct Figures<'a> {
    look: &'a Look,
    colors: BTreeMap<String, Sides>,
    letters: BTreeMap<String, String>,
    table: Table<'a>,
    /// The width of a drawing, and its height at most.
    size: Vec2,
    /// The first pass of a French seam shows each piece from its other side.
    is_inverted: Cell<bool>,
}

impl<'a> Figures<'a> {
    pub fn new(
        design: &'a Design,
        look: &'a Look,
        colors: BTreeMap<String, Sides>,
        size: Vec2,
    ) -> Self {
        Self {
            look,
            colors,
            letters: seam_letters(design),
            table: Table::new(design),
            size,
            is_inverted: Cell::new(false),
        }
    }

    /// A drawing for each step that one helps with.
    pub fn all(mut self) -> Vec<Option<Drawing>> {
        let steps = &self.table.design.steps;
        let high = self.size.y;
        let each = steps.iter().enumerate().map(|(i, step)| {
            // Where nothing lies on anything else, a small drawing is enough.
            let share = match &step.operation {
                Operation::Sew { seam } if self.table.design.seams[seam].kind.is_within_piece() => {
                    0.8
                }
                Operation::Sew { .. } => 1.0,
                Operation::Topstitch { .. } => 0.9,
                Operation::Turn { .. }
                | Operation::Stuff { .. }
                | Operation::InsertPad { .. }
                | Operation::Close { .. } => 0.62,
                _ => 0.8,
            };
            self.size.y = share * high;
            let parts = self.parts(i, &step.operation);
            self.table.done(&step.operation);
            parts
                .filter(|p| !p.is_empty())
                .map(|p| Page::draw(p, self.look, self.size))
        });
        each.collect()
    }

    fn parts(&self, step: usize, operation: &Operation) -> Option<Vec<Part>> {
        match operation {
            Operation::Sew { seam } => {
                let kind = self.table.design.seams[seam].kind;
                self.is_inverted.set(kind == SeamKind::French);
                let parts = self.sew(seam);
                self.is_inverted.set(false);
                parts
            }
            Operation::Make { trim } => self.strap(trim),
            Operation::Insert { .. } => self.insert(step),
            Operation::Topstitch {
                target: Target::Seam { seam },
            } if self.table.design.seams[seam].zip.is_some() => self.beside_zip(seam),
            Operation::Topstitch {
                target: Target::Seam { seam },
            } => self.beside_seam(seam, false, step),
            Operation::Zip { seam, .. } => self.beside_seam(seam, true, step),
            Operation::Finish { edges } => {
                self.finish(edges, stitched_down(self.table.design, step).is_none())
            }
            Operation::SewOn { piece, onto, .. } => self.sew_on(operation, piece, onto),
            Operation::Turn { through } => self.through(through, Some(1.0), false),
            Operation::Stuff { through, .. } | Operation::InsertPad { through, .. } => {
                self.through(through, Some(-1.0), true)
            }
            Operation::Close { seam } => {
                self.through(&Target::Seam { seam: seam.clone() }, None, true)
            }
            Operation::Stack { .. } | Operation::Fuse { .. } => self.pile(step),
            Operation::Attach { what, piece, mark } => {
                let is_on_line = strap_on_line(self.table.design, operation).is_some();
                self.attach(what, piece, mark, is_on_line)
            }
            Operation::StitchLine { piece, marks } => self.stitch_lines(piece, marks),
            Operation::Embroider { piece, at, .. } => {
                self.dotted(piece, Point::new(at.x_mm, at.y_mm))
            }
            _ => None,
        }
    }

    fn color(&self, piece: usize, is_right_up: bool) -> Rgb {
        let panel = self.table.design.panel_of(&self.table.rings[piece].piece);
        let sides = panel.and_then(|p| self.colors.get(&p.material)).copied();
        let sides = sides.unwrap_or_else(|| Sides::new(Paint(None)));
        if is_right_up == self.is_inverted.get() {
            sides.wrong
        } else {
            sides.right
        }
    }

    /// Pieces where they lie, cut away on one side. Names go where nothing covers them later:
    /// `seen` is a place and the direction of what stays uncovered.
    fn lay(
        &self,
        flat: &Flat,
        cut: Option<(Point, Vec2)>,
        seen: Option<(Point, Vec2)>,
        out: &mut Vec<Part>,
    ) {
        let mut names = Vec::new();
        for (piece, lay) in flat {
            let mut points = self.table.outline(*piece, *lay);
            if let Some((at, way)) = cut {
                points = clipped(&points, at, way);
            }
            if points.len() < 3 {
                continue;
            }
            let mut inside = points.clone();
            if let Some((at, way)) = seen {
                inside = clipped(&points, at, -way);
            }
            names.push(Part::Name {
                inside,
                text: self.table.rings[*piece].piece.clone(),
                on: self.color(*piece, lay.determinant() > 0.0),
            });
            out.push(Part::Fabric {
                points,
                color: self.color(*piece, lay.determinant() > 0.0),
                cut,
            });
        }
        out.extend(names);
    }

    /// The zips that were sewn to some pieces before.
    fn zips_in(&self, flat: &Flat, out: &mut Vec<Part>) {
        for seam in &self.table.sewn {
            let is_here = |p: &usize| flat.contains_key(p);
            if self.table.design.seams[*seam].zip.is_some()
                && self.table.layer(seam, 0).iter().all(is_here)
            {
                out.push(Part::Zip(self.table.line(seam, 0, flat)));
            }
        }
    }

    /// The right side of the work at a zip that a seam holds: the fabric, the zip, and the fabric
    /// at its other side when that is sewn on. The lining lies behind them.
    fn beside_zip(&self, name: &str) -> Option<Vec<Part>> {
        let zip = self.table.design.seams[name].zip.as_ref()?;
        let zipper = &self.table.design.zippers[&zip.zipper];
        let own: BTreeSet<usize> = self.table.layer(name, 0).into_iter().collect();
        let flat = self.table.flat(*own.first()?, &own)?;
        let line = self.table.line(name, 0, &flat);
        let inward = self.inward(name, &flat, &line);
        let length = long(&line);
        let far = shifted(&line, inward, -zipper.visible_mm());
        let mut out = Vec::new();
        self.lay(&flat, None, None, &mut out);
        let is_other = |s: &&&str| {
            let other = self.table.design.seams[**s].zip.as_ref();
            **s != name && other.is_some_and(|z| z.zipper == zip.zipper)
        };
        if let Some(other) = self.table.sewn.iter().find(is_other) {
            let own: BTreeSet<usize> = self.table.layer(other, 0).into_iter().collect();
            let beyond = self.table.flat(*own.first()?, &own)?;
            let edge = self.table.line(other, 0, &beyond);
            let there = [far[far.len() - 1], far[0]];
            let by = brought([edge[0], edge[edge.len() - 1]], there);
            let beyond: Flat = beyond.into_iter().map(|(p, lay)| (p, by * lay)).collect();
            self.lay(&beyond, None, None, &mut out);
        }
        let points = line.iter().chain(far.iter().rev()).copied().collect();
        out.push(Part::Band { points, color: ZIP });
        out.push(Part::Stitches(shifted(&line, inward, 0.022 * length)));
        Some(out)
    }

    fn sew(&self, name: &str) -> Option<Vec<Part>> {
        let seam = &self.table.design.seams[name];
        if seam.kind.is_within_piece() {
            return self.dart(name);
        }
        let mut join = self.table.join(name)?;
        self.level(&mut join);
        let mut out = Vec::new();
        match &join {
            Join::Apart(flats) => {
                self.apart(name, flats, &mut out);
                return Some(out);
            }
            Join::Folded { lower, upper, fold } => {
                let half = (fold.0, fold.1.turn_90() * -1.0);
                let line = self.table.line(name, 0, lower);
                let cut = self.cut_at(&line, upper, 0, 1);
                let below = |flat: &Flat, out: &mut Vec<Part>, cut: Option<(Point, Vec2)>, seen| {
                    for (piece, lay) in flat {
                        let mut points = clipped(&self.table.outline(*piece, *lay), half.0, half.1);
                        if let Some((at, way)) = cut {
                            points = clipped(&points, at, way);
                        }
                        let inside = match seen {
                            Some((at, way)) => clipped(&points, at, way),
                            None => points.clone(),
                        };
                        let color = self.color(*piece, lay.determinant() > 0.0);
                        out.push(Part::Fabric { points, color, cut });
                        let text = self.table.rings[*piece].piece.clone();
                        out.push(Part::Name {
                            inside,
                            text,
                            on: color,
                        });
                    }
                };
                below(lower, &mut out, None, Some((cut.0, -cut.1)));
                below(upper, &mut out, Some(cut), None);
            }
            Join::Stacked(flats) => {
                let line = self.table.line(name, 0, &flats[0]);
                let count = flats.len() - 1;
                let cuts: Vec<_> = (0..count)
                    .map(|i| self.cut_at(&line, &flats[i + 1], i, count))
                    .collect();
                let mut hidden = Vec::new();
                for (i, flat) in flats.iter().enumerate() {
                    let cut = i.checked_sub(1).map(|i| cuts[i]);
                    self.lay(flat, cut, cuts.get(i).copied(), &mut out);
                    if i == 0 {
                        hidden = self.between(name, seam, &flats[0], &line, &mut out);
                    }
                }
                out.extend(hidden);
                self.zips_in(&flats[0], &mut out);
            }
        }
        let base = match &join {
            Join::Stacked(flats) => &flats[0],
            Join::Folded { lower, .. } => lower,
            Join::Apart(_) => return Some(out),
        };
        let line = self.table.line(name, 0, base);
        self.stitch(name, seam, &line, base, &mut out);
        Some(out)
    }

    /// The turn that lets a long piece lie level. It goes by the largest piece, so that the same
    /// one lies the same way in every step.
    fn turn<'f>(&self, flats: impl IntoIterator<Item = &'f Flat>) -> Affine {
        let own = |piece: usize| bounds(self.table.outline(piece, Affine::IDENTITY));
        let areas = flats.into_iter().flatten();
        let areas = areas.map(|(piece, lay)| (own(*piece), lay));
        let largest = areas.max_by(|a, b| a.0.area().total_cmp(&b.0.area()));
        let is_upright = largest.is_some_and(|(own, lay)| {
            let axis = if own.height() > LONG * own.width() {
                Vec2::new(0.0, 1.0)
            } else if own.width() > LONG * own.height() {
                Vec2::new(1.0, 0.0)
            } else {
                return false;
            };
            let axis = *lay * axis.to_point() - *lay * Point::ZERO;
            axis.y.abs() > axis.x.abs()
        });
        if is_upright {
            Affine::rotate(-std::f64::consts::FRAC_PI_2)
        } else {
            Affine::IDENTITY
        }
    }

    /// Turns the whole drawing where its pieces are long.
    fn level(&self, join: &mut Join) {
        let flats: Vec<&mut Flat> = match join {
            Join::Stacked(flats) => flats.iter_mut().collect(),
            Join::Apart(flats) => flats.iter_mut().map(|(flat, _)| flat).collect(),
            Join::Folded { .. } => return,
        };
        let turn = self.turn(flats.iter().map(|flat| &**flat));
        for flat in flats {
            for lay in flat.values_mut() {
                *lay = turn * *lay;
            }
        }
    }

    /// Where an upper layer is cut away: across the seam, each one further back than the one below.
    fn cut_at(&self, line: &[Point], flat: &Flat, layer: usize, count: usize) -> (Point, Vec2) {
        let chord = line
            .last()
            .zip(line.first())
            .map_or(Vec2::ZERO, |(b, a)| *b - *a);
        let length: f64 = long(line);
        // Along the seam, but straight on the page.
        let is_upright = chord.hypot() > 0.3 * length && chord.y.abs() > 1.2 * chord.x.abs();
        let way = if is_upright {
            Vec2::new(0.0, -1.0)
        } else {
            Vec2::new(1.0, 0.0)
        };
        let along = |p: &Point| p.to_vec2().dot(way);
        let points: Vec<Point> = flat
            .iter()
            .flat_map(|(p, lay)| self.table.outline(*p, *lay))
            .collect();
        let low = points.iter().map(along).fold(f64::INFINITY, f64::min);
        let high = points.iter().map(along).fold(f64::NEG_INFINITY, f64::max);
        let shares: &[f64] = match count {
            1 => &[0.6],
            2 => &[0.68, 0.36],
            _ => &[0.76, 0.52, 0.28],
        };
        let share = shares[layer.min(shares.len() - 1)];
        ((way * (low + share * (high - low))).to_point(), way)
    }

    /// What lies between the first layer and the next: a zip, or the ends of straps.
    fn between(
        &self,
        name: &str,
        seam: &Seam,
        base: &Flat,
        line: &[Point],
        out: &mut Vec<Part>,
    ) -> Vec<Part> {
        /// How far a zip sticks out, and how much of a strap is drawn, in millimeters at true size.
        const OUT_MM: f64 = 15.0;
        let inward = self.inward(name, base, line);
        if let Some(zip) = &seam.zip {
            let zipper = &self.table.design.zippers[&zip.zipper];
            let mut long = line.to_vec();
            if let ([a, b, ..], [.., y, z]) = (line, line) {
                long.insert(0, *a - unit(*b - *a) * OUT_MM);
                long.push(*z + unit(*z - *y) * OUT_MM);
            }
            let outer = shifted(&long, inward, -zipper.allowance_mm);
            let inner = shifted(&long, inward, zipper.width_mm - zipper.allowance_mm);
            let points = outer.into_iter().chain(inner.into_iter().rev()).collect();
            out.push(Part::Band { points, color: ZIP });
        }
        let length = long(line);
        let mut hidden = Vec::new();
        for caught in &seam.caught {
            let trim = &self.table.design.trims[&caught.trim];
            let Some((at, along)) = place_on(line, caught.at) else {
                continue;
            };
            let into = if inward > 0.0 {
                along.turn_90()
            } else {
                -along.turn_90()
            };
            let half = along * (trim.width_mm / 2.0).max(0.006 * length);
            let long = into * (0.45 * trim.length_mm).min(0.3 * length).max(20.0);
            let foot = at - into * 8.0;
            let points = vec![foot - half, foot + half, at + long + half, at + long - half];
            let own = self.table.number(&caught.trim);
            let color = own.map_or(mixed(ZIP, WHITE, 0.45), |p| self.color(p, true));
            let color = mixed(color, [0; 3], 0.16);
            hidden.push(Part::Hidden(points.clone()));
            out.push(Part::Band { points, color });
        }
        hidden
    }

    /// 1 when the pieces lie to the left of the line, and -1 when they lie to its right.
    fn inward(&self, seam: &str, base: &Flat, line: &[Point]) -> f64 {
        let Some((at, along)) = place_on(line, 0.37) else {
            return 1.0;
        };
        let own = self.table.layer(seam, 0);
        let is_in = |p: Point| {
            own.iter().any(|piece| {
                let points = self.table.rings[*piece].points.len();
                let ring = (0..points).map(|i| base[piece] * self.table.point((*piece, i)));
                crate::room::is_inside(&ring.collect::<Vec<_>>(), p)
            })
        };
        if is_in(at + along.turn_90() * 2.0) {
            1.0
        } else {
            -1.0
        }
    }

    /// The line of stitches with its letter. The opening of a seam stays without any.
    fn stitch(&self, name: &str, seam: &Seam, line: &[Point], base: &Flat, out: &mut Vec<Part>) {
        let inward = self.inward(name, base, line);
        if let Some((from, to)) = seam.opening
            && let Some((at, along)) = place_on(line, f64::midpoint(from, to))
        {
            let into = along.turn_90() * inward;
            let widest = seam.layers.iter().map(|l| l.allowance_mm);
            let edge = at - into * widest.fold(0.0, f64::max);
            out.push(Part::Gap { at, edge, into });
        }
        let runs = sewn_runs(&self.table.seams[name].at, line, seam.opening);
        let long = |run: &Vec<Point>| run.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
        let longest = runs
            .iter()
            .max_by(|a, b| long(a).total_cmp(&long(b)))
            .cloned();
        out.extend(runs.into_iter().map(Part::Stitches));
        if let Some((at, along)) = longest.and_then(|run| place_on(&run, 0.5)) {
            let out_of = -along.turn_90() * inward;
            out.push(Part::Letter {
                at,
                out: out_of,
                text: self.letters.get(name).cloned().unwrap_or_default(),
            });
        }
    }

    /// Pieces that cannot lie on each other, beside each other with the edges that meet.
    fn apart(&self, name: &str, each: &[(Flat, Vec<usize>)], out: &mut Vec<Part>) {
        let flats: Vec<Flat> = each.iter().map(|(flat, _)| flat.clone()).collect();
        let flats = self.in_a_row(&flats, &[]);
        for flat in &flats {
            self.lay(flat, None, None, out);
        }
        for (flat, (_, layers)) in flats.iter().zip(each) {
            for layer in layers {
                let line = self.table.line(name, *layer, flat);
                let seam = &self.table.design.seams[name];
                let at = self.table.places_along(name, *layer, flat);
                out.extend(
                    sewn_runs(&at, &line, seam.opening)
                        .into_iter()
                        .map(Part::Edge),
                );
                out.push(Part::Dot(line[0]));
                let gap: Vec<Point> = at
                    .iter()
                    .zip(&line)
                    .filter(|(at, _)| {
                        seam.opening
                            .is_some_and(|(from, to)| from - 1e-9 <= **at && **at <= to + 1e-9)
                    })
                    .map(|(_, point)| *point)
                    .collect();
                if let Some((at, along)) = place_on(&gap, 0.5) {
                    let side = if self.is_left(flat, at, along) {
                        1.0
                    } else {
                        -1.0
                    };
                    let into = along.turn_90() * side;
                    let edge = at - into * seam.layers[*layer].allowance_mm;
                    out.push(Part::Gap { at, edge, into });
                }
                if let Some((at, along)) = place_on(&line, 0.5) {
                    let side = if self.is_left(flat, at, along) {
                        -1.0
                    } else {
                        1.0
                    };
                    let text = self.letters.get(name).cloned().unwrap_or_default();
                    let out_of = along.turn_90() * side;
                    out.push(Part::Letter {
                        at,
                        out: out_of,
                        text,
                    });
                }
            }
        }
    }

    /// Pieces beside each other or below each other, upright or lying, as they are largest. Some of
    /// their edges can be folded.
    fn in_a_row(&self, flats: &[Flat], folded: &[(usize, usize)]) -> Vec<Flat> {
        const APART: f64 = 0.12;
        let area = |flat: &Flat, by: Affine| {
            let points = flat.iter();
            bounds(points.flat_map(|(p, lay)| self.table.outline_without(*p, by * *lay, folded)))
        };
        let by = self.turn(flats);
        let areas: Vec<Rect> = flats.iter().map(|f| area(f, by)).collect();
        let mut best: Option<(f64, Vec<Flat>)> = None;
        for is_row in [true, false] {
            let long = |r: &Rect| if is_row { r.width() } else { r.height() };
            let wide = |r: &Rect| if is_row { r.height() } else { r.width() };
            let total: f64 = areas.iter().map(long).sum();
            #[expect(clippy::cast_precision_loss, reason = "a few layers")]
            let gap = APART * total / (flats.len().max(2) - 1) as f64;
            let most = areas.iter().map(wide).fold(0.0, f64::max);
            let along = (1.0 + if flats.len() > 1 { APART } else { 0.0 }) * total;
            let (x, y) = if is_row { (along, most) } else { (most, along) };
            let scale = (self.size.x / x).min(self.size.y / y);
            if best.as_ref().is_some_and(|(known, _)| *known >= scale) {
                continue;
            }
            let mut at = 0.0;
            let placed = flats.iter().zip(&areas).map(|(flat, area)| {
                let shift = if is_row {
                    (at - area.x0, -area.center().y)
                } else {
                    (-area.center().x, at - area.y1)
                };
                at += if is_row {
                    area.width() + gap
                } else {
                    -area.height() - gap
                };
                let by = Affine::translate(shift) * by;
                flat.iter().map(|(p, lay)| (*p, by * *lay)).collect()
            });
            let placed = placed.collect();
            best = Some((scale, placed));
        }
        best.map_or_else(Vec::new, |(_, placed)| placed)
    }

    /// True when some pieces lie to the left of a place on their edge.
    fn is_left(&self, flat: &Flat, at: Point, along: Vec2) -> bool {
        let probe = at + along.turn_90() * 2.0;
        flat.iter().any(|(piece, lay)| {
            let count = self.table.rings[*piece].points.len();
            let ring = (0..count).map(|i| *lay * self.table.point((*piece, i)));
            crate::room::is_inside(&ring.collect::<Vec<_>>(), probe)
        })
    }

    /// A dart or a pleat, from the wrong side, with an arrow from one leg to the other.
    fn dart(&self, name: &str) -> Option<Vec<Part>> {
        let piece = *self.table.layer(name, 0).first()?;
        let flat = Flat::from([(piece, Affine::scale_non_uniform(-1.0, 1.0))]);
        let mut out = Vec::new();
        self.lay(&flat, None, None, &mut out);
        if self.table.design.seams[name].kind == SeamKind::Pleat {
            out.extend(self.pleat(name, piece, flat[&piece]));
            return Some(out);
        }
        let lines = [0, 1].map(|layer| self.table.line(name, layer, &flat));
        let [from, to] = [&lines[0], &lines[1]].map(|l| place_on(l, 0.3).map(|p| p.0));
        if let Some((from, to)) = from.zip(to) {
            out.push(Part::Arrow {
                at: from.midpoint(to),
                way: to - from,
            });
        }
        out.extend(lines.into_iter().map(Part::Stitches));
        Some(out)
    }

    /// The line to fold along, the one that it is laid onto, and arrows from one to the other.
    fn pleat(&self, name: &str, piece: usize, lay: Affine) -> Vec<Part> {
        let design = self.table.design;
        let ring = &self.table.rings[piece];
        let all = design.panel_of(&ring.piece).map_or_default(pleats);
        // The lines are as drawn, and the ring has the right side up.
        let seen = if design.pieces[&ring.piece].mirrored {
            lay * Affine::scale_non_uniform(-1.0, 1.0)
        } else {
            lay
        };
        let at = self.table.line(name, 0, &Flat::from([(piece, lay)]));
        let away = |pleat: &PleatLines| {
            let ends = pleat.fold.iter().chain(&pleat.onto);
            let ends = ends.map(|p| (seen * *p).distance(at[0]));
            ends.fold(f64::INFINITY, f64::min)
        };
        let nearest = all.into_iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        let Some(pleat) = nearest else {
            return Vec::new();
        };
        let [fold, onto] = [pleat.fold, pleat.onto].map(|line| line.map(|p| seen * p));
        let arrow = |share: f64| {
            let (from, tip) = (fold[0].lerp(fold[1], share), onto[0].lerp(onto[1], share));
            Part::Arrow {
                at: from.midpoint(tip),
                way: tip - from,
            }
        };
        vec![
            Part::Edge(fold.to_vec()),
            Part::Hidden(onto.to_vec()),
            arrow(0.25),
            arrow(0.75),
        ]
    }

    /// The two sides of a seam opened out, with a line of stitches beside it, or a zip in its
    /// opening.
    fn beside_seam(&self, name: &str, is_zip: bool, step: usize) -> Option<Vec<Part>> {
        let mut opened = self.table.opened(name)?;
        // A lining that was put into its shell is behind it.
        let behind = self.behind(step);
        let design = self.table.design;
        let layers = fabric_layers(design, &design.seams[name]).into_iter();
        let layers: Vec<usize> = layers.map(|(i, _)| i).collect();
        let is_seen = |layer: &usize| {
            let own = self.table.layer(name, *layer);
            own.iter()
                .all(|p| opened.contains_key(p) && !behind.contains(p))
        };
        let seen = layers.iter().copied().find(is_seen);
        if seen.is_some() {
            opened.retain(|piece, _| !behind.contains(piece));
        }
        let layer = seen.unwrap_or(layers[0]);
        let mut join = Join::Stacked(vec![opened]);
        self.level(&mut join);
        let Join::Stacked(flats) = &join else {
            return None;
        };
        let flat = &flats[0];
        let mut out = Vec::new();
        self.lay(flat, None, None, &mut out);
        let line = self.table.line(name, layer, flat);
        let middle = place_on(&line, 0.37);
        let is_left = middle.is_none_or(|(at, along)| self.is_left(flat, at, along));
        let inward = if is_left { 1.0 } else { -1.0 };
        let length = long(&line);
        if is_zip {
            let (from, to) = self.table.design.seams[name].opening?;
            let line = part_of(&line, from, to);
            let half = 0.02 * length;
            let sides = [shifted(&line, 1.0, half), shifted(&line, 1.0, -half)];
            let [one, other] = sides;
            let points = one.into_iter().chain(other.into_iter().rev()).collect();
            out.push(Part::Band { points, color: ZIP });
        } else {
            out.push(Part::Edge(line.clone()));
            out.push(Part::Stitches(shifted(&line, inward, 0.022 * length)));
        }
        Some(out)
    }

    /// The pieces that were put into others before a step.
    fn behind(&self, step: usize) -> BTreeSet<usize> {
        let design = self.table.design;
        let inner = (0..step).filter_map(|i| insertion(design, i));
        let names = inner.flat_map(|parts| parts.inner);
        names.filter_map(|name| self.table.number(name)).collect()
    }

    /// The two parts of the work opened out at the seam between them, with an arrow from the one that goes
    /// in to the other one.
    fn insert(&self, step: usize) -> Option<Vec<Part>> {
        let parts = insertion(self.table.design, step).filter(|parts| parts.is_joined)?;
        let numbers = |names: &[&str]| -> BTreeSet<usize> {
            let numbers = names.iter().filter_map(|name| self.table.number(name));
            numbers.collect()
        };
        let (inner, outer) = (numbers(&parts.inner), numbers(&parts.outer));
        let joins = |name: &&&str| {
            let layers = 0..self.table.design.seams[**name].layers.len();
            let own: Vec<usize> = layers.flat_map(|l| self.table.layer(name, l)).collect();
            own.iter().any(|p| inner.contains(p)) && own.iter().any(|p| outer.contains(p))
        };
        let seam = self.table.sewn.iter().find(joins)?;
        let mut join = Join::Stacked(vec![self.table.opened(seam)?]);
        self.level(&mut join);
        let Join::Stacked(flats) = &join else {
            return None;
        };
        let flat = &flats[0];
        let mut out = Vec::new();
        self.lay(flat, None, None, &mut out);
        let middle = |of: &BTreeSet<usize>| {
            let here = flat.iter().filter(|(p, _)| of.contains(p));
            bounds(here.flat_map(|(p, lay)| self.table.outline(*p, *lay))).center()
        };
        let (from, to) = (middle(&inner), middle(&outer));
        out.push(Part::Arrow {
            at: from.lerp(to, 0.35),
            way: (to - from) * 0.45,
        });
        Some(out)
    }

    /// The strip that a strap is made of, with the lines that it is folded along, and the strap below it.
    fn strap(&self, name: &str) -> Option<Vec<Part>> {
        /// A longer one is drawn shorter.
        const LONG: f64 = 11.0;
        let trim = &self.table.design.trims[name];
        let piece = self.table.number(name)?;
        let Made::Fabric {
            fold, allowance_mm, ..
        } = &trim.made
        else {
            return None;
        };
        let wide = trim.width_mm;
        let is_in_four = *fold == StripFold::InFour;
        let strip = if is_in_four {
            4.0 * wide
        } else {
            2.0 * (wide + allowance_mm)
        };
        let half = trim.length_mm.min(LONG * wide) / 2.0;
        let level = |y: f64| vec![Point::new(-half, y), Point::new(half, y)];
        let sheet = |low: f64, high: f64, is_right_up: bool| Part::Fabric {
            points: vec![
                Point::new(-half, low),
                Point::new(half, low),
                Point::new(half, high),
                Point::new(-half, high),
            ],
            color: self.color(piece, is_right_up),
            cut: None,
        };
        let arrow = |x: f64, from: f64, to: f64| Part::Arrow {
            at: Point::new(x, f64::midpoint(from, to)),
            way: Vec2::new(0.0, to - from),
        };
        let edge = strip / 2.0;
        let mut out = vec![sheet(-edge, edge, false), Part::Hidden(level(0.0))];
        if is_in_four {
            out.push(Part::Hidden(level(wide)));
            out.push(Part::Hidden(level(-wide)));
            for x in [-0.55 * half, 0.55 * half] {
                out.push(arrow(x, 1.9 * wide, 0.1 * wide));
                out.push(arrow(x, -1.9 * wide, -0.1 * wide));
            }
        } else {
            out.push(arrow(0.0, 0.9 * edge, -0.9 * edge));
            out.push(Part::Stitches(level(allowance_mm - edge)));
        }
        let (low, high) = (-edge - 2.0 * wide, -edge - wide);
        out.push(sheet(low, high, true));
        if is_in_four {
            out.push(Part::Stitches(level(low + 0.12 * wide)));
            out.push(Part::Stitches(level(high - 0.12 * wide)));
        }
        Some(out)
    }

    /// Edges with a hem or another finish, from the wrong side.
    /// `is_stitched` is false for a hem that is only pressed by now.
    fn finish(&self, edges: &[EdgeName], is_stitched: bool) -> Option<Vec<Part>> {
        let parts = |edge: &EdgeName| self.table.edge_parts(&edge.piece, &edge.edge);
        let folded: Vec<(usize, usize)> = edges.iter().flat_map(parts).collect();
        let pieces: BTreeSet<usize> = folded.iter().map(|p| p.0).collect();
        let whole = self.table.flat(*pieces.first()?, &pieces);
        let whole = whole.filter(|f| f.len() == pieces.len()).map(|f| vec![f]);
        let each = || {
            pieces
                .iter()
                .map(|p| Flat::from([(*p, Affine::IDENTITY)]))
                .collect()
        };
        let over = Affine::scale_non_uniform(-1.0, 1.0);
        let turned =
            |flat: Flat| -> Flat { flat.into_iter().map(|(p, lay)| (p, over * lay)).collect() };
        let flats: Vec<Flat> = whole.unwrap_or_else(each).into_iter().map(turned).collect();
        let flats = self.in_a_row(&flats, &folded);
        let (mut out, mut names) = (Vec::new(), Vec::new());
        for (piece, lay) in flats.iter().flatten() {
            let points = self.table.outline_without(*piece, *lay, &folded);
            names.push(Part::Name {
                inside: points.clone(),
                text: self.table.rings[*piece].piece.clone(),
                on: self.color(*piece, false),
            });
            out.push(Part::Fabric {
                points,
                color: self.color(*piece, false),
                cut: None,
            });
        }
        for edge in edges {
            let parts = parts(edge);
            let Some(number) = parts.first().map(|p| p.0) else {
                continue;
            };
            let Some(lay) = flats.iter().find_map(|f| f.get(&number)) else {
                continue;
            };
            let line = self.table.edge_line(&parts, *lay);
            let finish = self.table.design.pieces[&edge.piece]
                .finishes
                .get(&edge.edge);
            // Turned over, the piece lies to the right of its edge.
            if let Some(Finish::Hem { depth_mm, .. }) = finish {
                let inner = shifted(&line, -1.0, *depth_mm);
                let points = line.iter().chain(inner.iter().rev()).copied().collect();
                out.push(Part::Band {
                    points,
                    color: self.color(number, true),
                });
                if is_stitched {
                    out.push(Part::Stitches(shifted(&line, -1.0, 0.86 * depth_mm)));
                }
            } else {
                out.push(Part::Edge(line));
            }
        }
        out.extend(names);
        Some(out)
    }

    fn sew_on(&self, operation: &Operation, piece: &str, onto: &str) -> Option<Vec<Part>> {
        let (patch, below) = (self.table.number(piece)?, self.table.number(onto)?);
        let points = lies(self.table.design, &self.table.rings, operation)?;
        let flat = Flat::from([(below, Affine::IDENTITY)]);
        let flat = self.in_a_row(&[flat], &[]).pop()?;
        let points = points
            .iter()
            .map(|p| flat[&below] * Point::new(p.x_mm, p.y_mm));
        let points: Vec<Point> = points.collect();
        let mut out = Vec::new();
        self.lay(&flat, None, None, &mut out);
        out.push(Part::Fabric {
            points: points.clone(),
            color: mixed(self.color(patch, true), [0; 3], 0.12),
            cut: None,
        });
        let Operation::SewOn { edges, .. } = operation else {
            return None;
        };
        let count = points.len();
        for edge in edges {
            let parts = self.table.edge_parts(&edge.piece, &edge.edge);
            let ends = parts
                .iter()
                .flat_map(|(_, i)| [points[*i], points[(i + 1) % count]]);
            let mut line: Vec<Point> = ends.collect();
            line.dedup_by(|a, b| a.distance(*b) < 1e-6);
            out.push(Part::Stitches(line));
        }
        out.push(Part::Name {
            inside: points,
            text: piece.to_owned(),
            on: self.color(patch, true),
        });
        Some(out)
    }

    /// A piece with a place on it.
    /// A piece with stitches along some of its marks.
    fn stitch_lines(&self, piece: &str, marks: &[String]) -> Option<Vec<Part>> {
        let number = self.table.number(piece)?;
        let flat = Flat::from([(number, Affine::IDENTITY)]);
        let flat = self.in_a_row(&[flat], &[]).pop()?;
        let way = if self.table.design.pieces[piece].mirrored {
            -1.0
        } else {
            1.0
        };
        let known = &self.table.design.panel_of(piece)?.marks;
        let mut out = Vec::new();
        self.lay(&flat, None, None, &mut out);
        for line in marks.iter().filter_map(|mark| known.get(mark)) {
            let line = line
                .iter()
                .map(|p| flat[&number] * Point::new(way * p.x_mm, p.y_mm));
            out.push(Part::Stitches(line.collect()));
        }
        Some(out)
    }

    fn dotted(&self, piece: &str, at: Point) -> Option<Vec<Part>> {
        let number = self.table.number(piece)?;
        let flat = Flat::from([(number, Affine::IDENTITY)]);
        let flat = self.in_a_row(&[flat], &[]).pop()?;
        let is_mirrored = self.table.design.pieces[piece].mirrored;
        let way = if is_mirrored { -1.0 } else { 1.0 };
        let place = flat[&number] * Point::new(way * at.x, at.y);
        let mut out = Vec::new();
        self.lay(&flat, None, None, &mut out);
        out.push(Part::Dot(place));
        Some(out)
    }

    /// The pieces at a gap, with an arrow through it: out of the work, or into it.
    fn through(&self, through: &Target, way: Option<f64>, is_right_up: bool) -> Option<Vec<Part>> {
        let side = if is_right_up { 1.0 } else { -1.0 };
        let lay = Affine::scale_non_uniform(side, 1.0);
        let mut folded = Vec::new();
        let (flat, line) = match through {
            Target::Seam { seam } => {
                let (from, to) = self.table.design.seams[seam].opening?;
                let (from, to) = (from, to);
                let all = &self.table.seams[seam];
                let near = |f: f64| {
                    let rows = all.at.iter().enumerate();
                    rows.min_by(|a, b| (a.1 - f).abs().total_cmp(&(b.1 - f).abs()))
                        .map(|r| r.0)
                };
                let rows = &all.places[near(from)?..=near(to)?];
                let piece = rows[rows.len() / 2][0].0;
                let rows = rows.iter().map(|r| r[0]).filter(|p| p.0 == piece);
                let line: Vec<Point> = rows.map(|p| lay * self.table.point(p)).collect();
                (Flat::from([(piece, lay)]), line)
            }
            Target::Edges { edges } => {
                let piece = &edges.first()?.piece;
                let own = edges.iter().filter(|e| e.piece == *piece);
                folded = own
                    .flat_map(|e| self.table.edge_parts(piece, &e.edge))
                    .collect();
                let line = self.table.edge_line(&folded, lay);
                (Flat::from([(folded.first()?.0, lay)]), line)
            }
            Target::Piece { .. } => return None,
        };
        let (piece, before) = flat.first_key_value()?;
        let flats = self.in_a_row(std::slice::from_ref(&flat), &folded);
        let by = flats[0][piece] * before.inverse();
        let line: Vec<Point> = line.into_iter().map(|p| by * p).collect();
        let flat = &flats[0];
        let points = self.table.outline_without(*piece, flat[piece], &folded);
        let color = self.color(*piece, is_right_up);
        let mut out = vec![
            Part::Fabric {
                points: points.clone(),
                color,
                cut: None,
            },
            Part::Name {
                inside: points,
                text: self.table.rings[*piece].piece.clone(),
                on: color,
            },
        ];
        let (at, along) = place_on(&line, 0.5)?;
        let outward = if self.is_left(flat, at, along) {
            -along.turn_90()
        } else {
            along.turn_90()
        };
        match way {
            Some(way) => {
                out.push(Part::Edge(line));
                out.push(Part::Arrow {
                    at,
                    way: outward * way,
                });
            }
            None => out.push(Part::Stitches(line)),
        }
        Some(out)
    }

    /// Layers on each other, from the bottom, with their middles in one place.
    /// The layers of a stack, each lying as the instructions say.
    fn pile(&self, step: usize) -> Option<Vec<Part>> {
        let design = self.table.design;
        let turned = |is_so: bool| Affine::scale_non_uniform(if is_so { -1.0 } else { 1.0 }, 1.0);
        let drawn = |piece: &str| turned(design.pieces[piece].mirrored);
        let layers = stack_layers(design, step);
        let middle = |piece: usize, lay| bounds(self.table.outline(piece, lay)).center();
        let mut lays: BTreeMap<&str, (usize, Affine)> = BTreeMap::new();
        let mut center = None;
        for layer in &layers {
            let Some(side) = layer.side else { continue };
            let number = self.table.number(layer.piece)?;
            let lay = turned(side == Face::Down);
            let own = middle(number, lay);
            let center = *center.get_or_insert(own);
            lays.insert(layer.piece, (number, Affine::translate(center - own) * lay));
        }
        let flats = layers.iter().map(|layer| {
            let (number, lay) = match layer.on {
                Some((host, at)) => {
                    let (_, below) = lays.get(host)?;
                    let own = Affine::translate(at) * drawn(layer.piece);
                    (self.table.number(layer.piece)?, *below * drawn(host) * own)
                }
                None => match lays.get(layer.piece) {
                    Some(lay) => *lay,
                    None => (self.table.number(layer.piece)?, Affine::IDENTITY),
                },
            };
            Some(Flat::from([(number, lay)]))
        });
        let mut flats = flats.collect::<Option<Vec<Flat>>>()?;
        let turn = self.turn(&flats);
        for lay in flats.iter_mut().flat_map(|flat| flat.values_mut()) {
            *lay = turn * *lay;
        }
        let first = bounds(
            flats[0]
                .iter()
                .flat_map(|(p, lay)| self.table.outline(*p, *lay)),
        );
        let line = [
            Point::new(first.x0, first.y0),
            Point::new(first.x1, first.y0),
        ];
        let count = flats.len() - 1;
        let cuts: Vec<_> = (0..count)
            .map(|i| self.cut_at(&line, &flats[i + 1], i, count))
            .collect();
        let mut out = Vec::new();
        for (i, flat) in flats.iter().enumerate() {
            let cut = i.checked_sub(1).map(|i| cuts[i]);
            self.lay(flat, cut, cuts.get(i).copied(), &mut out);
        }
        Some(out)
    }

    fn attach(
        &self,
        what: &Attached,
        piece: &str,
        mark: &str,
        is_on_line: bool,
    ) -> Option<Vec<Part>> {
        let number = self.table.number(piece)?;
        let design = self.table.design;
        let is_mirrored = design.pieces[piece].mirrored;
        let seen = |p: &seamwright_model::Point| {
            Point::new(if is_mirrored { -p.x_mm } else { p.x_mm }, p.y_mm)
        };
        let mark = design.panel_of(piece)?.marks.get(mark)?;
        let mut line: Vec<Point> = mark.iter().map(seen).collect();
        let at = *line.first()?;
        let name = match what {
            Attached::Trim { trim: name, .. }
            | Attached::Bow { bow: name }
            | Attached::Form { piece: name, .. } => name,
        };
        let mut out = Vec::new();
        let mut flat = Flat::from([(number, Affine::IDENTITY)]);
        if is_on_line {
            let turn = self.turn([&flat]);
            flat.insert(number, turn);
            for p in &mut line {
                *p = turn * *p;
            }
        }
        self.lay(&flat, None, None, &mut out);
        if let (true, Some(strap)) = (is_on_line, design.trims.get(name)) {
            let side = |way: f64| shifted(&line, way, strap.width_mm / 2.0);
            let points = side(1.0).into_iter().chain(side(-1.0).into_iter().rev());
            out.push(Part::Band {
                points: points.collect(),
                color: ZIP,
            });
            out.push(Part::Letter {
                at: line[line.len() / 2],
                out: unit(line[line.len() - 1] - line[0]).turn_90(),
                text: name.clone(),
            });
            return Some(out);
        }
        out.push(Part::Dot(at));
        out.push(Part::Letter {
            at,
            out: Vec2::new(0.0, 1.0),
            text: name.clone(),
        });
        Some(out)
    }
}

pub(crate) fn unit(v: Vec2) -> Vec2 {
    v / v.hypot().max(1e-9)
}

fn long(line: &[Point]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The motion that turns and moves one line onto another one.
fn brought([a, b]: [Point; 2], [c, d]: [Point; 2]) -> Affine {
    let turn = (d - c).atan2() - (b - a).atan2();
    let middles = (a.midpoint(b).to_vec2(), c.midpoint(d).to_vec2());
    Affine::translate(middles.1) * Affine::rotate(turn) * Affine::translate(-middles.0)
}

pub(crate) fn bounds(points: impl IntoIterator<Item = Point>) -> Rect {
    let mut points = points.into_iter();
    let first = points.next().unwrap_or_default();
    points.fold(Rect::from_points(first, first), |area, p| area.union_pt(p))
}

/// The parts of a line outside of an opening. `at` says where its points are along the seam.
fn sewn_runs(at: &[f64], line: &[Point], opening: Option<(f64, f64)>) -> Vec<Vec<Point>> {
    let is_gap = |a: f64, b: f64| {
        let middle = f64::midpoint(a, b);
        opening.is_some_and(|(from, to)| from < middle && middle < to)
    };
    let mut runs: Vec<Vec<Point>> = Vec::new();
    let mut is_open = true;
    for (pair, points) in at.windows(2).zip(line.windows(2)) {
        if is_gap(pair[0], pair[1]) {
            is_open = true;
            continue;
        }
        if std::mem::take(&mut is_open) {
            runs.push(vec![points[0]]);
        }
        runs.last_mut().expect("a run has begun").push(points[1]);
    }
    runs
}

/// A place at a fraction of a line, with the direction of the line there.
fn place_on(line: &[Point], share: f64) -> Option<(Point, Vec2)> {
    let total: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = share * total;
    for pair in line.windows(2) {
        let length = pair[0].distance(pair[1]);
        if length >= left && length > 1e-9 {
            return Some((
                pair[0].lerp(pair[1], left / length),
                unit(pair[1] - pair[0]),
            ));
        }
        left -= length;
    }
    None
}

/// The part of a line between two fractions of it.
fn part_of(line: &[Point], from: f64, to: f64) -> Vec<Point> {
    const PARTS: u32 = 24;
    let at = |i: u32| from + (to - from) * f64::from(i) / f64::from(PARTS);
    (0..=PARTS)
        .filter_map(|i| place_on(line, at(i)).map(|p| p.0))
        .collect()
}

/// A line beside another one, to its left where `side` is 1 and to its right where it is -1.
fn shifted(line: &[Point], side: f64, by: f64) -> Vec<Point> {
    let count = line.len();
    let way = |i: usize| {
        let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(count - 1)]);
        unit(b - a).turn_90() * side * by
    };
    (0..count).map(|i| line[i] + way(i)).collect()
}

/// What of a polygon lies behind a line, seen in a direction.
fn clipped(points: &[Point], at: Point, way: Vec2) -> Vec<Point> {
    let ahead = |p: Point| (p - at).dot(way);
    let next = points.iter().cycle().skip(1);
    let mut out = Vec::new();
    for (a, b) in points.iter().zip(next) {
        let (here, there) = (ahead(*a), ahead(*b));
        if here <= 0.0 {
            out.push(*a);
        }
        if (here < 0.0 && there > 0.0) || (here > 0.0 && there < 0.0) {
            out.push(a.lerp(*b, here / (here - there)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::Mark;

    fn figures(example: &str) -> (Design, Vec<Option<Drawing>>) {
        let file = format!(
            "{}/../../examples/{example}.star",
            env!("CARGO_MANIFEST_DIR")
        );
        let source = std::fs::read_to_string(&file).unwrap();
        let design = seamwright_lang::evaluate(&file, &source).unwrap();
        let look = Look::load("studio").unwrap();
        let sides = |name: &String| (name.clone(), Sides::of([120, 150, 170]));
        let colors = design.materials.keys().map(sides).collect();
        let all = Figures::new(&design, &look, colors, Vec2::new(78.0, 50.0)).all();
        (design, all)
    }

    fn classes(drawing: &Drawing) -> Vec<&str> {
        let class = |mark: &Mark| match mark {
            Mark::Line { class, .. } => Some(*class),
            _ => None,
        };
        drawing.marks.iter().filter_map(class).collect()
    }

    #[test]
    fn every_seam_has_a_drawing_inside_its_place() {
        for example in [
            "bunny",
            "glasses_case",
            "mask",
            "pencil_case",
            "shirt",
            "skirt",
            "top",
        ] {
            let (design, all) = figures(example);
            assert_eq!(all.len(), design.steps.len());
            for (step, drawing) in design.steps.iter().zip(&all) {
                let is_drawn = matches!(
                    step.operation,
                    Operation::Sew { .. } | Operation::Turn { .. } | Operation::Finish { .. }
                );
                assert!(
                    drawing.is_some() || !is_drawn,
                    "{example}: {:?}",
                    step.operation
                );
                let Some(drawing) = drawing else { continue };
                assert!(drawing.height_mm <= 50.0 + 1e-6);
                for mark in &drawing.marks {
                    let (Mark::Line { points, .. } | Mark::Area { points, .. }) = mark else {
                        continue;
                    };
                    let is_in = |p: &Point| {
                        (-0.5..=78.5).contains(&p.x)
                            && (-0.5..=drawing.height_mm + 0.5).contains(&p.y)
                    };
                    assert!(points.iter().all(is_in), "{example}: {:?}", step.operation);
                }
            }
        }
    }

    /// Layers that lie flat on each other show their stitches, and a sleeve lies beside its armhole.
    #[test]
    fn layers_lie_on_each_other_where_they_can() {
        let (design, all) = figures("top");
        let of = |seam: &str| {
            let is_it = |o: &Operation| matches!(o, Operation::Sew { seam: s } if s == seam);
            let place = design.steps.iter().position(|s| is_it(&s.operation));
            all[place.expect("a step for the seam")].as_ref().unwrap()
        };
        assert!(classes(of("shoulder_right")).contains(&"stitches"));
        assert!(!classes(of("armhole_right")).contains(&"stitches"));
    }

    /// Both sides of a box corner are on the same two pieces. Each is shown where it is straight.
    #[test]
    fn a_box_corner_is_opened_along_both_of_its_seams() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/pouch.star");
        let source = std::fs::read_to_string(file).unwrap();
        let mut design = seamwright_lang::evaluate(file, &source).unwrap();
        let is_corner =
            |o: &Operation| matches!(o, Operation::Sew { seam } if seam == "shell_corner_r");
        let place = design
            .steps
            .iter()
            .position(|s| is_corner(&s.operation))
            .unwrap();
        design.steps.truncate(place);
        let mut table = Table::new(&design);
        for step in &design.steps {
            table.done(&step.operation);
        }
        let Some(Join::Apart(flats)) = table.join("shell_corner_r") else {
            panic!("a corner does not lie flat");
        };
        assert_eq!(flats.len(), 2);
        for (flat, layers) in &flats {
            let line = table.line("shell_corner_r", layers[0], flat);
            let ends = line[0].distance(line[line.len() - 1]);
            assert!((ends - long(&line)).abs() < 1e-6, "straight: {line:?}");
        }
    }
}
