//! The work after some of its steps: what is joined, turned, and still open.

mod early;
pub(crate) mod form;
pub(crate) mod nest;
pub(crate) mod order;
pub(crate) mod plan;
pub(crate) mod rim;
mod search;
pub(crate) mod stack;

use std::collections::{BTreeMap, BTreeSet};

use crate::check::fit::{sides, turn};
use crate::geometry::joined::{Stretch, joined_by, stretches};
use crate::geometry::outline::EdgeShape;
use crate::geometry::path::{Leg, edge_names, open_length, paths};
use crate::geometry::trim::{holding as holding_zip, seam_length};
use crate::work::form::Form;
use crate::work::nest::Meeting;
use crate::work::order::{facing, holding};
use crate::{
    Code, Design, Diagnostic, EdgeName, EdgeRun, Layer, Operation, Seam, Smocking, Target,
};

/// A way into the work, to turn it or to stuff it through.
pub(crate) struct WayIn<'a> {
    /// A piece of the form that it opens.
    pub piece: &'a str,
    pub gap_mm: f64,
    /// Where it is, for a message.
    pub place: String,
    /// Whether it leads through the middle of a folded band, such as a brim.
    pub is_through_fold: bool,
}

#[derive(Clone)]
pub(crate) struct Work<'a> {
    pub design: &'a Design,
    pub sewn: BTreeSet<&'a str>,
    pub closed: BTreeSet<&'a str>,
    pub finished: BTreeSet<(&'a str, &'a str)>,
    /// Pieces with the same number are joined.
    pub group: BTreeMap<&'a str, usize>,
    /// Pieces that something other than a seam holds together, such as a patch and what it lies on.
    pub ties: Vec<BTreeSet<&'a str>>,
    /// Seams that were sewn with right sides together and not turned since.
    pub inside_out: BTreeSet<&'a str>,
    /// Seams that were sewn with right sides together, and have them outside since a turn.
    pub right_out: BTreeSet<&'a str>,
    /// Seams whose right sides a second turn brought back inside.
    pub turned_back: BTreeSet<&'a str>,
    /// Seams that were reported to end inside out.
    pub told: BTreeSet<&'a str>,
    /// Edges that were closed by sewing them onto something by hand.
    pub by_hand: BTreeSet<(&'a str, &'a str)>,
    /// Pieces of work that something was put into, and the seams that were sewn on it after that.
    pub filled: BTreeSet<&'a str>,
    /// The pieces that were put into others, with those others, and the sides that meet.
    pub nested: Vec<([Vec<&'a str>; 2], Option<Meeting>)>,
    pub late: BTreeSet<&'a str>,
    /// Pieces that lie flat on others, such as a patch pocket. Their edges are no way into the work.
    pub patches: BTreeSet<&'a str>,
    /// Pieces that lie on each other as one, by a stack or by fusing.
    pub layered: Vec<Vec<&'a str>>,
    /// The same, with all that was sewn to each of them when they were laid on each other.
    pub quilted: Vec<Vec<Vec<&'a str>>>,
    /// Two pieces with their right sides outside, since the seam between them was turned.
    pub turned: BTreeSet<[&'a str; 2]>,
    pub zipped: BTreeSet<&'a str>,
    /// The halves of closures that are set.
    pub fastened: BTreeSet<(&'a str, usize)>,
    /// The smocking that is done.
    pub smocked: Vec<&'a Smocking>,
    /// Pieces of work that was stuffed.
    pub stuffed: BTreeSet<&'a str>,
    /// Edges with a cord through their hem.
    pub threaded: BTreeSet<(&'a str, &'a str)>,
    /// That every seam brings together what belongs together.
    pub joins_fit: bool,
}

impl<'a> Work<'a> {
    pub fn new(design: &'a Design) -> Self {
        Self {
            design,
            sewn: BTreeSet::new(),
            closed: BTreeSet::new(),
            finished: BTreeSet::new(),
            group: design
                .pieces
                .keys()
                .zip(0..)
                .map(|(p, i)| (p.as_str(), i))
                .collect(),
            ties: Vec::new(),
            inside_out: BTreeSet::new(),
            right_out: BTreeSet::new(),
            turned_back: BTreeSet::new(),
            told: BTreeSet::new(),
            by_hand: BTreeSet::new(),
            filled: BTreeSet::new(),
            nested: Vec::new(),
            late: BTreeSet::new(),
            patches: BTreeSet::new(),
            layered: Vec::new(),
            quilted: Vec::new(),
            turned: BTreeSet::new(),
            zipped: BTreeSet::new(),
            fastened: BTreeSet::new(),
            smocked: Vec::new(),
            stuffed: BTreeSet::new(),
            threaded: BTreeSet::new(),
            joins_fit: true,
        }
    }

    pub fn design(&self) -> &'a Design {
        self.design
    }

    /// Whether the right sides are inside the part of the work that a piece is in. `None` for a part
    /// without a seam that was sewn with right sides together.
    pub fn has_right_side_in(&self, piece: &str) -> Option<bool> {
        let part = self.joined_to(piece);
        let holds = |seam: &&str| self.pieces_of(seam).iter().any(|p| part.contains(p));
        if self.inside_out.iter().any(holds) {
            Some(true)
        } else {
            self.right_out.iter().any(holds).then_some(false)
        }
    }

    /// The seams whose right sides come out when the work is turned, unless they were out before.
    pub fn turned_through(&self, through: &'a Target) -> Vec<&'a str> {
        let Ok(way) = self.way_in(through, "turned") else {
            return Vec::new();
        };
        let inside = self.inside_through(&way).into_iter();
        inside.filter(|s| !self.turned_back.contains(s)).collect()
    }

    /// The seams of the work whose right sides are inside, and come out when it is turned.
    pub(super) fn inside_through(&self, way: &WayIn<'a>) -> Vec<&'a str> {
        let (_, seams) = self.whole_form(way.piece);
        let mut inside: Vec<&str> = seams.intersection(&self.inside_out).copied().collect();
        if way.is_through_fold {
            // The work comes out through the middle of a brim, and the brim itself stays as it is.
            let bands = self.sewn.iter().filter_map(|name| self.tube_of(name));
            let bands: Vec<BTreeSet<&str>> = bands.map(|(band, _)| band).collect();
            let is_shut = |seam: &&str| bands.iter().any(|b| self.pieces_of(seam).is_subset(b));
            inside.retain(|seam| !is_shut(seam));
        }
        inside
    }

    /// The piece that a strap of fabric is made of.
    pub(super) fn strip_of(&self, trim: &'a str) -> Option<&'a str> {
        self.design.is_strap(trim).then_some(trim)
    }

    pub fn pieces_of(&self, seam: &str) -> BTreeSet<&'a str> {
        let layers = &self.design.seams[seam].layers;
        let caught = self.design.seams[seam]
            .caught
            .iter()
            .map(|c| c.trim.as_str());
        let caught = caught.filter(|trim| self.design.is_strap(trim));
        let runs = layers.iter().flat_map(|l| &l.runs);
        runs.map(|r| r.piece.as_str()).chain(caught).collect()
    }

    /// Joins pieces without a seam.
    pub(super) fn tie(&mut self, pieces: impl IntoIterator<Item = &'a str>) {
        let pieces: BTreeSet<&str> = pieces.into_iter().collect();
        self.join(pieces.iter().copied());
        self.ties.push(pieces);
    }

    pub(super) fn join(&mut self, pieces: impl IntoIterator<Item = &'a str>) {
        let groups: BTreeSet<usize> = pieces
            .into_iter()
            .filter_map(|p| self.group.get(p).copied())
            .collect();
        let Some(&joined) = groups.first() else {
            return;
        };
        for group in self.group.values_mut().filter(|g| groups.contains(g)) {
            *group = joined;
        }
    }

    pub fn joined_to(&self, piece: &str) -> Vec<&'a str> {
        let group = self.group[piece];
        self.group
            .iter()
            .filter(|(_, g)| **g == group)
            .map(|(p, _)| *p)
            .collect()
    }

    /// The pieces that lie flat beside this one, joined to it by seams.
    pub fn beside(&self, piece: &'a str) -> Vec<&'a str> {
        let mut form = BTreeSet::from([piece]);
        let seams = self
            .sewn
            .iter()
            .map(|name| holding(self.design, &self.design.seams[*name]));
        let mut links: Vec<BTreeSet<&str>> = seams.collect();
        while let Some(at) = links.iter().position(|l| !l.is_disjoint(&form)) {
            form.extend(links.swap_remove(at));
        }
        form.into_iter().collect()
    }

    /// The seam that closed the work around a piece last, when no gap and no edge is open any more.
    pub fn shuts_in(&self, piece: &'a str) -> Option<&'a str> {
        let (work, seams) = self.whole_form(piece);
        let is_around = |s: &&&str| self.pieces_of(s).len() > 1;
        if !seams.iter().any(|s| is_around(&s)) || !self.is_shut(&work, &seams) {
            return None;
        }
        let steps = self.design.steps.iter().rev();
        let sewn = steps.filter_map(|s| match &s.operation {
            Operation::Sew { seam } => seams.get(seam.as_str()).copied(),
            _ => None,
        });
        sewn.into_iter().next()
    }

    /// The pieces that make one form with this one, which is turned and stuffed as one.
    pub fn form_of(&self, piece: &'a str) -> BTreeSet<&'a str> {
        let seams = self
            .sewn
            .iter()
            .map(|name| holding(self.design, &self.design.seams[*name]));
        let mut links: Vec<BTreeSet<&str>> = self.ties.iter().cloned().chain(seams).collect();
        let mut form = BTreeSet::from([piece]);
        while let Some(at) = links.iter().position(|l| !l.is_disjoint(&form)) {
            form.extend(links.swap_remove(at));
        }
        form
    }

    /// The sewn seams that make a form.
    pub(super) fn seams_of(&self, form: &BTreeSet<&str>) -> BTreeSet<&'a str> {
        let is_own = |s: &&&str| {
            holding(self.design, &self.design.seams[**s])
                .iter()
                .any(|p| form.contains(p))
        };
        self.sewn.iter().filter(is_own).copied().collect()
    }

    /// The form of a piece with all that is turned and stuffed with it, and its seams. A layer that
    /// only lies in the seams of others, such as batting, is a part of their form.
    pub(super) fn whole_form(&self, piece: &'a str) -> (Vec<&'a str>, BTreeSet<&'a str>) {
        let form = self.form_of(piece);
        let seams = self.seams_of(&form);
        let joined = self.joined_to(piece);
        if seams.is_empty() {
            let is_in_work = |s: &&&str| self.pieces_of(s).iter().any(|p| joined.contains(p));
            let seams = self.sewn.iter().filter(is_in_work).copied().collect();
            return (joined, seams);
        }
        let is_part = |p: &&str| form.contains(p) || self.seams_of(&self.form_of(p)).is_empty();
        (joined.into_iter().filter(is_part).collect(), seams)
    }

    /// A piece that holds a zip, once both sides of the zip are sewn.
    fn behind_zip(&self, zipper: &str) -> Option<&'a str> {
        let seams: Vec<&String> = holding_zip(self.design, zipper).collect();
        let is_sewn = seams.iter().all(|s| self.sewn.contains(s.as_str()));
        let [first, _, ..] = seams[..] else {
            return None;
        };
        if !is_sewn {
            return None;
        }
        Some(&self.design.seams[first].layers[0].runs[0].piece)
    }

    /// Whether anything is open around the form of a piece. A zip opens the inside of a pouch, and not what lies
    /// between its shell and a lining that is closed.
    fn is_way_in(&self, piece: &'a str) -> bool {
        let (_, seams) = self.whole_form(piece);
        let form = Form::new(self.design, piece, seams, |s| !self.closed.contains(s));
        !form.openings.is_empty()
    }

    /// True when no gap, no zip, and no edge of a form is open.
    pub(super) fn is_shut(&self, work: &[&'a str], seams: &BTreeSet<&str>) -> bool {
        let mut zips = self
            .design
            .zippers
            .keys()
            .filter_map(|z| self.behind_zip(z));
        if zips.any(|piece| work.contains(&piece) && self.is_way_in(piece)) {
            return false;
        }
        let is_gap = |name: &&&str| {
            self.design.seams[**name].opening.is_some() && !self.closed.contains(*name)
        };
        !seams.iter().any(|name| is_gap(&name))
            && self.open_edges(work).is_empty()
            && self.folded_bands(work).is_empty()
    }

    /// Pieces that are double with both edges in one seam at the end of the work, such as a rib cuff
    /// that is folded, or the two rings of a brim. The work stays open through them.
    pub fn folded_bands(&self, work: &[&'a str]) -> BTreeSet<&'a str> {
        let bands = self.sewn.iter().flat_map(|name| self.band_of(name));
        bands.filter(|band| work.contains(band)).collect()
    }

    /// The pieces of the band that a seam holds by both edges. None in most seams.
    pub(super) fn band_of(&self, seam: &str) -> BTreeSet<&'a str> {
        let layers = &self.design.seams[seam].layers;
        // Both edges of the band, and the work.
        if layers.len() < 3 {
            return BTreeSet::new();
        }
        let is_band = |band: &BTreeSet<&str>| {
            let is_own = |l: &Layer| l.runs.iter().all(|r| band.contains(r.piece.as_str()));
            let own: Vec<bool> = layers.iter().map(is_own).collect();
            let is_beside = own.windows(2).any(|pair| pair == [true, true]);
            // Between two other layers it is a flap.
            let is_outside = own.first() != own.last();
            let is_apart = layers
                .iter()
                .zip(&own)
                .all(|(l, own)| *own || !l.runs.iter().any(|r| band.contains(r.piece.as_str())));
            is_beside && is_outside && is_apart && own.iter().filter(|o| **o).count() == 2
        };
        let single = self
            .pieces_of(seam)
            .into_iter()
            .map(|p| BTreeSet::from([p]));
        let double = [layers.first(), layers.last()].into_iter().flatten();
        let double = double.filter_map(|layer| self.ring_around(seam, layer));
        single.chain(double).find(is_band).unwrap_or_default()
    }

    /// A band of two rings, such as a brim, that a seam holds by both edges, with the seams between the rings. It is a tube of
    /// its own around the way into the work, and the seam shuts it.
    pub(super) fn tube_of(&self, seam: &str) -> Option<(BTreeSet<&'a str>, Vec<&'a str>)> {
        let band = self.band_of(seam);
        let rings = self.design.seams[seam].layers.iter();
        let rings = rings.map(|layer| -> BTreeSet<&str> {
            layer.runs.iter().map(|run| run.piece.as_str()).collect()
        });
        let rings: Vec<BTreeSet<&str>> = rings.filter(|ring| ring.is_subset(&band)).collect();
        let is_between = |seam: &&&str| {
            let pieces = self.pieces_of(seam);
            pieces.is_subset(&band) && !rings.iter().any(|ring| pieces.is_subset(ring))
        };
        let between: Vec<&str> = self.sewn.iter().filter(is_between).copied().collect();
        (!between.is_empty()).then_some((band, between))
    }

    /// The pieces of a layer, when they are sewn to a ring, with all that hangs on them but for `seam`.
    pub(super) fn ring_around(&self, seam: &str, layer: &'a Layer) -> Option<BTreeSet<&'a str>> {
        let ring: BTreeSet<&str> = layer.runs.iter().map(|r| r.piece.as_str()).collect();
        let others = || self.sewn.iter().filter(|n| **n != seam);
        let seams = others().map(|n| self.pieces_of(n));
        if seams.filter(|pieces| pieces.is_subset(&ring)).count() < ring.len() {
            return None;
        }
        let mut all = ring;
        loop {
            let count = all.len();
            for name in others() {
                let pieces = self.pieces_of(name);
                if !pieces.is_disjoint(&all) {
                    all.extend(pieces);
                }
            }
            if all.len() == count {
                return Some(all);
            }
        }
    }

    /// Edges that are not sewn all along. The ends of a strap are no way into the work.
    pub fn open_edges(&self, work: &[&str]) -> Vec<EdgeName> {
        let flaps = self.flaps(work);
        let is_body = |p: &&&str| {
            !self.design.is_strap(p) && !flaps.contains(**p) && !self.patches.contains(**p)
        };
        let bodies = work.iter().filter(is_body);
        let edges = |piece: &&str| {
            let piece = (*piece).to_owned();
            // Between the legs of a dart there is fabric.
            let outline = self.design.panel_of(&piece).map(|panel| {
                let is_leg = |e: &&String| panel.darts.values().any(|d| d.legs.contains(e));
                panel
                    .outline
                    .iter()
                    .filter(|e| !is_leg(e))
                    .cloned()
                    .collect::<Vec<_>>()
            });
            let name = move |edge| EdgeName {
                piece: piece.clone(),
                edge,
            };
            outline
                .unwrap_or_default()
                .into_iter()
                .map(name)
                .collect::<Vec<_>>()
        };
        let is_open = |e: &EdgeName| {
            open_length(self.design, &e.piece, &e.edge, &self.sewn) > 0.5
                && !self.by_hand.contains(&(e.piece.as_str(), e.edge.as_str()))
        };
        bodies.flat_map(edges).filter(is_open).collect()
    }

    /// Pieces that hang on the work without closing it, such as a flap in the seam between a front
    /// and a back. Their seams hold two other layers together without them.
    pub(super) fn flaps(&self, work: &[&'a str]) -> BTreeSet<&'a str> {
        let mut flaps: BTreeSet<&str> = BTreeSet::new();
        for piece in work.iter().copied() {
            let is_in = |name: &&&str| self.pieces_of(name).contains(piece);
            let mut seams = self
                .sewn
                .iter()
                .filter(is_in)
                .map(|n| &self.design.seams[*n])
                .peekable();
            let has_others = |seam: &Seam| {
                let layers = seam.layers.iter();
                let holds = |r: &EdgeRun| r.piece != piece && !flaps.contains(r.piece.as_str());
                layers.filter(|l| l.runs.iter().any(holds)).count() >= 2
            };
            let is_flap =
                seams.peek().is_some() && seams.all(|s| !s.kind.is_within_piece() && has_others(s));
            if is_flap {
                flaps.insert(piece);
            }
        }
        flaps
    }

    /// The seams among some that make a pocket or a tube of the work with its right sides inside. A
    /// seam between two pieces that can be opened flat is none.
    pub(super) fn pockets(&self, work: &[&str], among: &BTreeSet<&'a str>) -> Vec<&'a str> {
        let inside = self.inside_out.intersection(among).copied().collect();
        self.forms(work, &inside)
    }

    /// The seams that make a pocket or a tube of the work, turned or not, with either sides together.
    pub fn closed_forms(&self, work: &[&str]) -> Vec<&'a str> {
        let is_facing = |name: &&&str| {
            let seam = &self.design.seams[**name];
            !seam.kind.is_within_piece() && facing(self.design, seam).is_some()
        };
        let sewn = self.sewn.iter().filter(is_facing).copied().collect();
        self.forms(work, &sewn)
    }

    pub(super) fn forms(&self, work: &[&str], among: &BTreeSet<&'a str>) -> Vec<&'a str> {
        /// A seam that turns by more than this goes around the work.
        const AROUND_DEG: f64 = 135.0;
        /// Less is enough where both pieces turn the same way, as at the tip of a triangle.
        const TIP_DEG: f64 = 100.0;
        let mut turns: BTreeMap<[&str; 2], (f64, BTreeSet<&'a str>)> = BTreeMap::new();
        // A folded band turns away from the work by itself.
        for name in among.iter().filter(|n| self.band_of(n).is_empty()).copied() {
            let seam = &self.design.seams[name];
            let Some([below, above]) = facing(self.design, seam) else {
                continue;
            };
            let paths = paths(self.design, seam);
            let is_in_work = |leg: &&Leg| work.contains(&leg.run.piece.as_str());
            for leg in paths[below].legs.iter().filter(is_in_work) {
                let middle = f64::midpoint(leg.begin, leg.end);
                if let Some(other) = paths[above].leg_at(middle) {
                    let mut pair = [leg.run.piece.as_str(), other.run.piece.as_str()];
                    pair.sort_unstable();
                    let (_, seams) = turns.entry(pair).or_default();
                    seams.insert(name);
                }
            }
        }
        let all: Vec<Stretch> = among
            .iter()
            .flat_map(|n| stretches(self.design, n, &self.design.seams[*n]))
            .collect();
        let sides = sides(self.design, &all);
        for (pair, (around, seams)) in &mut turns {
            let shared: Vec<_> = sides.iter().filter(|s| s.pieces == *pair).collect();
            let has_tip = shared.iter().enumerate().any(|(i, a)| {
                shared[i + 1..].iter().any(|b| {
                    let [one, other] = [0, 1].map(|k| turn(a.directions[k], b.directions[k]));
                    one.abs() > TIP_DEG && (one - other).abs() < 45.0
                })
            });
            *around = if pair[0] == pair[1] || has_tip {
                360.0
            } else {
                self.turn_along(pair[0], pair[1], seams)
            };
        }
        let around = turns.into_values().filter(|(turn, _)| *turn > AROUND_DEG);
        let seams: BTreeSet<&str> = around.flat_map(|(_, seams)| seams).collect();
        seams.into_iter().collect()
    }

    /// How far the directions of a piece's edges differ where it is sewn to another, in degrees.
    pub(super) fn turn_along(&self, piece: &str, other: &str, seams: &BTreeSet<&str>) -> f64 {
        let Some(panel) = self.design.panel_of(piece) else {
            return 0.0;
        };
        let is_shared = |edge: &String| {
            seams.iter().any(|name| {
                let layers = &self.design.seams[*name].layers;
                let runs = || layers.iter().flat_map(|l| &l.runs);
                runs().any(|r| r.piece == piece && r.edge == *edge)
                    && runs().any(|r| r.piece == other)
            })
        };
        let shared = panel.outline.iter().filter(|e| is_shared(e));
        let shapes = shared.filter_map(|e| EdgeShape::new(panel, panel.edges.get(e)?));
        let directions: Vec<_> = shapes.flat_map(|s| s.end_directions).collect();
        let pairs = directions
            .iter()
            .flat_map(|a| directions.iter().map(move |b| (a, b)));
        let between = pairs.map(|(a, b)| a.cross(*b).atan2(a.dot(*b)).abs().to_degrees());
        between.fold(0.0, f64::max)
    }

    /// The pieces that seams alone hold together with one.
    pub fn sewn_to(&self, piece: &'a str) -> Vec<&'a str> {
        let mut found = BTreeSet::from([piece]);
        loop {
            let count = found.len();
            for name in &self.sewn {
                let pieces = self.pieces_of(name);
                if !pieces.is_disjoint(&found) {
                    found.extend(pieces);
                }
            }
            if found.len() == count {
                return found.into_iter().collect();
            }
        }
    }

    /// The forms in the work of a piece that were stuffed, apart from its own.
    pub fn stuffed_limbs(&self, piece: &'a str) -> Vec<Vec<&'a str>> {
        let mut left: BTreeSet<&str> = self.joined_to(piece).into_iter().collect();
        left.retain(|p| self.stuffed.contains(p));
        for own in self.form_of(piece) {
            left.remove(own);
        }
        let mut out = Vec::new();
        while let Some(limb) = left.first().copied() {
            let form = self.form_of(limb);
            left.retain(|p| !form.contains(p));
            out.push(form.into_iter().collect());
        }
        out
    }

    /// The stuffed pieces that a seam catches between its outer layers.
    pub fn stuffed_in(&self, name: &str) -> Vec<&'a str> {
        let seam = &self.design.seams[name];
        let holding = holding(self.design, seam);
        let pieces = seam.layers.iter().flat_map(|l| &l.runs);
        let pieces: BTreeSet<&str> = pieces.map(|r| r.piece.as_str()).collect();
        let is_it = |p: &&str| self.stuffed.contains(p) && !holding.contains(p);
        pieces.into_iter().filter(is_it).collect()
    }

    fn through_zip(&self, zipper: &str, done: &str) -> Result<WayIn<'a>, Diagnostic> {
        let place = format!("zip \"{zipper}\"");
        let refused = |why: &str, help: &str| {
            let message = format!("the work is {done} through {place}, {why}");
            Diagnostic::error(Code::NoWayToTurn, message).with_help(help)
        };
        let piece = self.behind_zip(zipper).ok_or_else(|| {
            refused(
                "before both of its sides are sewn",
                "sew the two seams that hold it first",
            )
        })?;
        if !self.is_way_in(piece) {
            return Err(refused(
                "but its lining is closed behind the zip",
                "leave a gap in the lining, and go through that: opening = (30 * pct, 70 * pct)",
            ));
        }
        let seams = holding_zip(self.design, zipper);
        let long = seams.map(|name| seam_length(self.design, &self.design.seams[name]));
        Ok(WayIn {
            piece,
            gap_mm: long.fold(f64::INFINITY, f64::min),
            place,
            is_through_fold: false,
        })
    }

    /// `done` says what happens through it, such as "turned".
    pub fn way_in(&self, through: &'a Target, done: &str) -> Result<WayIn<'a>, Diagnostic> {
        let refuse = |message: String, help: &str| {
            Err(Diagnostic::error(Code::NoWayToTurn, message).with_help(help))
        };
        Ok(match through {
            Target::Seam { seam } => {
                let definition = &self.design.seams[seam];
                let Some((start, end)) = definition.opening else {
                    return refuse(
                        format!("the work is {done} through seam \"{seam}\", which has no opening"),
                        "give the seam an opening, such as opening = (30 * pct, 70 * pct)",
                    );
                };
                if !self.sewn.contains(seam.as_str()) {
                    return refuse(
                        format!(
                            "the work is {done} through seam \"{seam}\" before that seam is sewn"
                        ),
                        "sew the seam first, or use the open edge",
                    );
                }
                if self.closed.contains(seam.as_str()) {
                    return refuse(
                        format!(
                            "the work is {done} through seam \"{seam}\" after its opening is closed"
                        ),
                        "do it before close()",
                    );
                }
                let layer = &definition.layers[0];
                let gap = (end - start) * paths(self.design, definition)[0].length_mm;
                WayIn {
                    piece: layer.runs[0].piece.as_str(),
                    gap_mm: gap,
                    place: format!("seam \"{seam}\""),
                    is_through_fold: false,
                }
            }
            Target::Edges { edges } => {
                let open = |e: &EdgeName| open_length(self.design, &e.piece, &e.edge, &self.sewn);
                let named: f64 = edges.iter().map(open).sum();
                // Laid flat, an opening is half as wide as it is around.
                let around: f64 = self.open_around(edges).iter().map(open).sum();
                let gap = if named < 0.5 {
                    named
                } else {
                    named.max(around / 2.0)
                };
                let name = edge_names(self.design, edges).join(" + ");
                let whole =
                    |e: &EdgeName| open_length(self.design, &e.piece, &e.edge, &BTreeSet::new());
                let bands = self.folded_bands(&self.joined_to(&edges[0].piece));
                let is_through_fold =
                    gap < 0.5 && edges.iter().all(|e| bands.contains(e.piece.as_str()));
                let gap = if is_through_fold {
                    // Through the fold of a band, which is as wide as its edge when it lies flat.
                    let layer = self.sewn.iter().flat_map(|n| &self.design.seams[*n].layers);
                    let is_own = |r: &EdgeRun, e: &EdgeName| r.piece == e.piece && r.edge == e.edge;
                    let mut layer = layer.filter(|l| l.runs.iter().any(|r| is_own(r, &edges[0])));
                    let runs = layer.next().map_or_default(|l| &l.runs[..]);
                    let around = runs
                        .iter()
                        .map(|r| open_length(self.design, &r.piece, &r.edge, &BTreeSet::new()));
                    around.sum::<f64>().max(edges.iter().map(whole).sum()) / 2.0
                } else {
                    gap
                };
                if gap < 0.5 {
                    let message =
                        format!("the work is {done} through {name}, which is already sewn shut");
                    let help = match self.gap_on(edges) {
                        Some(seam) => format!(
                            "name the seam, whose opening is still there: through = \"{seam}\""
                        ),
                        None => "do it before that seam, or leave an opening in it".to_owned(),
                    };
                    return refuse(message, &help);
                }
                WayIn {
                    piece: edges[0].piece.as_str(),
                    gap_mm: gap,
                    place: name,
                    is_through_fold,
                }
            }
            Target::Zip { zipper } => return self.through_zip(zipper, done),
            Target::Piece { piece } => {
                return refuse(
                    format!("the work is {done} through piece \"{piece}\""),
                    "name a seam with an opening, or an edge that is still open",
                );
            }
        })
    }

    /// A sewn seam with an opening that is not closed yet, on one of these edges.
    pub(super) fn gap_on(&self, edges: &[EdgeName]) -> Option<&'a str> {
        let has_it = |seam: &&&str| {
            let runs = self.design.seams[**seam]
                .layers
                .iter()
                .flat_map(|l| &l.runs);
            let mut runs = runs.filter(|r| {
                let is_it = |e: &&EdgeName| e.piece == r.piece && e.edge == r.edge;
                edges.iter().any(|e| is_it(&e))
            });
            self.design.seams[**seam].opening.is_some()
                && !self.closed.contains(*seam)
                && runs.next().is_some()
        };
        self.sewn.iter().find(has_it).copied()
    }

    /// The open edges that run on from some others, over the seams that are sewn.
    pub(super) fn open_around(&self, edges: &[EdgeName]) -> Vec<EdgeName> {
        let sewn = self.sewn.iter().map(|n| (*n, &self.design.seams[*n]));
        let joined = joined_by(self.design, sewn);
        let corners = |e: &EdgeName| -> Option<[String; 2]> {
            let edge = self.design.panel_of(&e.piece)?.edges.get(&e.edge)?;
            Some([&edge.from, &edge.to].map(|corner| format!("{}.{corner}", e.piece)))
        };
        let meets = |a: &EdgeName, b: &EdgeName| {
            let (Some(a), Some(b)) = (corners(a), corners(b)) else {
                return false;
            };
            a.iter()
                .any(|p| b.iter().any(|q| p == q || joined.has_both(p, q)))
        };
        let work = self.joined_to(&edges[0].piece);
        let mut left = self.open_edges(&work);
        let mut out: Vec<EdgeName> = edges.to_vec();
        left.retain(|e| !out.contains(e));
        while let Some(at) = left.iter().position(|e| out.iter().any(|o| meets(e, o))) {
            out.push(left.swap_remove(at));
        }
        out
    }
}
