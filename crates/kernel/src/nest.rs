//! Tubes that go into each other, such as a lining into its shell or a sleeve into a body, and which of
//! their sides meet there.

use std::collections::{BTreeMap, VecDeque};

use seamwright_model::{Code, Design, Diagnostic, Face, Layer, Operation, Seam, SeamKind};

use crate::fit::misses_in_tube;
use crate::order::Work;
use crate::outline::{sewing_line, signed_area};
use crate::path::{SAME_PLACE_MM, paths};
use crate::stack::fabric_layers;

/// The share of a part's area below which another one is the smaller of the two.
const MUCH_SMALLER: f64 = 0.7;

/// Which sides of two layers lie against each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meeting {
    RightSides,
    WrongSides,
    /// The right side of one against the wrong side of the other.
    Unlike,
}

impl Meeting {
    /// Of two layers in a seam, from the lower one up.
    fn of_faces(lower: Face, upper: Face) -> Self {
        match (lower, upper) {
            (Face::Up, Face::Down) => Self::RightSides,
            (Face::Down, Face::Up) => Self::WrongSides,
            _ => Self::Unlike,
        }
    }

    #[must_use]
    pub fn told(self) -> &'static str {
        match self {
            Self::RightSides => "right sides together",
            Self::WrongSides => "wrong sides together",
            Self::Unlike => "the right side of one against the wrong side of the other",
        }
    }
}

/// One part of the work goes into another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nesting<'a> {
    /// The pieces that go in, the one that the design names first.
    pub inner: Vec<&'a str>,
    pub outer: Vec<&'a str>,
    /// `None` for parts without a seam whose right sides are in or out.
    pub meeting: Option<Meeting>,
    /// Whether the two are one part already, such as a bag that is joined to its lining at the rim.
    pub is_joined: bool,
    /// Whether the inner part has to be turned right side out before.
    pub needs_turn: bool,
}

/// What an `insert()` puts into what.
#[must_use]
pub fn insertion(design: &Design, step: usize) -> Option<Nesting<'_>> {
    let Operation::Insert { piece, into } = &design.steps.get(step)?.operation else {
        return None;
    };
    let work = before(design, step);
    let is_joined = work.joined_to(piece).contains(&into.as_str());
    let [inner, outer] = two_parts(&work, piece, into);
    Some(Nesting {
        inner,
        outer,
        meeting: meeting(&work, piece, into),
        is_joined,
        needs_turn: false,
    })
}

/// What has to go into what before a seam joins two tubes with right sides together.
#[must_use]
pub fn nesting(design: &Design, step: usize) -> Option<Nesting<'_>> {
    let Operation::Sew { seam } = &design.steps.get(step)?.operation else {
        return None;
    };
    let seam = &design.seams[seam];
    if matches!(seam.kind, SeamKind::Lapped) || seam.kind.is_within_piece() {
        return None;
    }
    let work = before(design, step);
    let [low, high] = two_tubes(&work, seam)?.map(|i| seam.layers[i].runs[0].piece.as_str());
    let is_in = |([inner, outer], _): &([Vec<&str>; 2], _)| {
        [inner, outer]
            .iter()
            .all(|part| part.contains(&low) || part.contains(&high))
    };
    if work.nested.iter().any(is_in) {
        return None;
    }
    let is_inside_out = [low, high].map(|p| work.has_right_side_in(p));
    let (first, second, needs_turn) = match is_inside_out {
        [Some(true), Some(false)] => (high, low, false),
        [Some(false), Some(true)] => (low, high, false),
        [Some(true), Some(true)] => {
            // A sleeve goes into the body, whichever of them the seam lists first.
            let [a, b] = [low, high].map(|p| area_mm2(&work, p));
            let is_smaller = b < MUCH_SMALLER * a;
            let (first, second) = if is_smaller { (high, low) } else { (low, high) };
            (first, second, true)
        }
        _ => return None,
    };
    let [inner, outer] = two_parts(&work, first, second);
    Some(Nesting {
        inner,
        outer,
        meeting: Some(Meeting::RightSides),
        is_joined: false,
        needs_turn,
    })
}

/// The two layers of a seam that joins two tubes with right sides together, by their places in it.
fn two_tubes(work: &Work, seam: &Seam) -> Option<[usize; 2]> {
    let layers = fabric_layers(work.design(), seam);
    let pair = layers
        .windows(2)
        .find(|pair| Meeting::of_faces(pair[0].1.face, pair[1].1.face) == Meeting::RightSides)?;
    let [low, high] = [&pair[0], &pair[1]].map(|(_, l)| l.runs[0].piece.as_str());
    // What only lies on each other can still be apart at the mouth.
    let parts = [low, high].map(|p| work.sewn_to(p));
    // A flap is held by both of its layers, and lies between the others.
    let is_once = |part: &Vec<&str>| {
        let held = layers.iter().filter(|(_, l)| {
            let mut runs = l.runs.iter();
            runs.any(|r| part.contains(&r.piece.as_str()))
        });
        held.count() == 1
    };
    let is_tube = |part: &Vec<&str>| !work.closed_forms(part).is_empty();
    let are_apart = !parts[0].contains(&high) && parts.iter().all(|p| is_once(p) && is_tube(p));
    are_apart.then_some([pair[0].0, pair[1].0])
}

/// Reports a lining whose outline does not lie in that of its shell, because it was cut the other way
/// around, where a seam is about to join the two.
pub(crate) fn check_outlines(work: &Work, name: &str, seam: &Seam) -> Option<Diagnostic> {
    if matches!(seam.kind, SeamKind::Lapped) || seam.kind.is_within_piece() {
        return None;
    }
    turned_around(work.design(), name, seam, two_tubes(work, seam)?)
}

/// The same for a lining that is pushed into its shell, for the seams that join the two already.
pub(crate) fn check_pushed(work: &Work, piece: &str, into: &str) -> Vec<Diagnostic> {
    if !work.joined_to(piece).contains(&into) {
        return Vec::new();
    }
    let [inner, outer] = two_parts(work, piece, into);
    let seams = work.sewn.iter().filter_map(|name| {
        let seam = &work.design().seams[*name];
        let place = |part: &[&str]| {
            let is_in = |l: &Layer| l.runs.iter().all(|r| part.contains(&r.piece.as_str()));
            let layers = fabric_layers(work.design(), seam);
            layers.iter().find(|(_, l)| is_in(l)).map(|(i, _)| *i)
        };
        let at = [place(&outer)?, place(&inner)?];
        turned_around(work.design(), name, seam, at)
    });
    seams.collect()
}

fn turned_around(design: &Design, name: &str, seam: &Seam, at: [usize; 2]) -> Option<Diagnostic> {
    /// A lining is often a little smaller than its shell.
    const LOOSE_MM: f64 = 15.0;
    let [miss, turned] = misses_in_tube(design, seam, at)?;
    let [first, second] = at.map(|i| seam.layers[i].runs[0].piece.as_str());
    let mirrored = design.pieces.get(second)?.mirrored;
    (miss > LOOSE_MM && turned < miss / 2.0).then(|| {
        let message = format!(
            "\"{second}\" does not lie in \"{first}\" once one is put into the other: from seam \"{name}\" on, their outlines are up to {miss:.0} mm apart, and turned around {turned:.0} mm"
        );
        Diagnostic::warning(Code::CornersApart, message).with_help(format!(
            "cut \"{second}\" the other way around, and what it is sewn to as well: piece(\"{second}\", ..., mirrored = {})",
            if mirrored { "False" } else { "True" }
        ))
    })
}

/// The area of all pieces that are sewn to one.
fn area_mm2(work: &Work, piece: &str) -> f64 {
    let panels = work.joined_to(piece).into_iter();
    let panels = panels.filter_map(|p| work.design().panel_of(p));
    panels.map(|p| signed_area(&sewing_line(p)).abs()).sum()
}

fn before(design: &Design, step: usize) -> Work<'_> {
    let mut work = Work::new(design);
    for done in &design.steps[..step] {
        work.apply(&done.operation);
    }
    work
}

/// Which sides meet when the part of one piece is put into that of another one.
pub(crate) fn meeting(work: &Work, piece: &str, into: &str) -> Option<Meeting> {
    if work.joined_to(piece).contains(&into) {
        // One half of a tube goes into the other half.
        return Some(if work.has_right_side_in(piece)? {
            Meeting::RightSides
        } else {
            Meeting::WrongSides
        });
    }
    Some(match [piece, into].map(|p| work.has_right_side_in(p)) {
        [Some(true), Some(false)] => Meeting::WrongSides,
        [Some(false), Some(true)] => Meeting::RightSides,
        [Some(_), Some(_)] => Meeting::Unlike,
        _ => return None,
    })
}

/// The pieces that belong to each of two, in work that is parted where the least length of seams holds
/// it together. Between a bag and its lining, that is the rim.
fn two_parts<'a>(work: &Work<'a>, piece: &'a str, into: &'a str) -> [Vec<&'a str>; 2] {
    let parts = [piece, into].map(|p| work.joined_to(p));
    // The one that the design names comes first, and patches and straps go along without a word.
    let own = |first: &'a str, all: Vec<&'a str>| -> Vec<&'a str> {
        let is_other =
            |p: &&str| *p != first && !work.design().is_strap(p) && !work.patches.contains(p);
        [first]
            .into_iter()
            .chain(all.into_iter().filter(is_other))
            .collect()
    };
    if !parts[0].contains(&into) {
        let [inner, outer] = parts;
        return [own(piece, inner), own(into, outer)];
    }
    let [all, _] = parts;
    let mut room = seam_lengths(work);
    // Once no way is left from one piece to the other, what can still be reached is the first part.
    let mut reached = ways_from(&room, piece);
    while reached.contains_key(into) {
        let mut way = vec![into];
        while let Some(before) = way.last().and_then(|p| reached[p]) {
            way.push(before);
        }
        let steps = || way.windows(2).map(|w| (w[1], w[0]));
        let least = steps().map(|s| room[&s]).fold(f64::INFINITY, f64::min);
        for (from, to) in steps() {
            *room.entry((from, to)).or_default() -= least;
            *room.entry((to, from)).or_default() += least;
        }
        reached = ways_from(&room, piece);
    }
    let (inner, outer) = all.into_iter().partition(|p| reached.contains_key(p));
    [own(piece, inner), own(into, outer)]
}

/// The pieces that can be reached from one, each with the piece before it.
fn ways_from<'a>(
    room: &BTreeMap<(&'a str, &'a str), f64>,
    start: &'a str,
) -> BTreeMap<&'a str, Option<&'a str>> {
    let mut reached = BTreeMap::from([(start, None)]);
    let mut next = VecDeque::from([start]);
    while let Some(here) = next.pop_front() {
        for ((from, to), left) in room {
            if *from == here && *left > SAME_PLACE_MM && !reached.contains_key(to) {
                reached.insert(to, Some(here));
                next.push_back(to);
            }
        }
    }
    reached
}

/// How long the seams between each two pieces are that lie on each other in them.
fn seam_lengths<'a>(work: &Work<'a>) -> BTreeMap<(&'a str, &'a str), f64> {
    let mut lengths: BTreeMap<(&str, &str), f64> = BTreeMap::new();
    for name in &work.sewn {
        let paths = paths(work.design(), &work.design().seams[*name]);
        for (i, path) in paths.iter().enumerate() {
            for (a, b) in path.legs.iter().flat_map(|a| {
                let others = paths[i + 1..].iter().flat_map(|p| &p.legs);
                others.map(move |b| (a, b))
            }) {
                let shared = (a.end.min(b.end) - a.begin.max(b.begin)).max(0.0) * path.length_mm;
                let (a, b) = (a.run.piece.as_str(), b.run.piece.as_str());
                if a != b {
                    *lengths.entry((a, b)).or_default() += shared;
                    *lengths.entry((b, a)).or_default() += shared;
                }
            }
        }
    }
    lengths
}

/// Reports a seam that needs other sides on each other than those that meet in the nested work.
pub(crate) fn check_seam(work: &Work, name: &str, seam: &Seam) -> Option<Diagnostic> {
    if matches!(seam.kind, SeamKind::Lapped) || seam.kind.is_within_piece() {
        return None;
    }
    let layers = fabric_layers(work.design(), seam);
    for ([inner, outer], met) in &work.nested {
        let met = (*met)?;
        for pair in layers.windows(2) {
            let [low, high] = [&pair[0], &pair[1]].map(|(_, l)| l.runs[0].piece.as_str());
            let is_between = (inner.contains(&low) && outer.contains(&high))
                || (inner.contains(&high) && outer.contains(&low));
            let wanted = Meeting::of_faces(pair[0].1.face, pair[1].1.face);
            if !is_between || wanted == met {
                continue;
            }
            let message = format!(
                "\"{low}\" and \"{high}\" were put into each other with {}, but seam \"{name}\" needs {}",
                met.told(),
                wanted.told()
            );
            let help = if wanted == Meeting::RightSides {
                "turn() the one right side out, insert() it into the other one, which is still inside out, and turn both through a gap after the seam"
            } else {
                "turn() the outer one right side out, and insert() the inner one while it is inside out"
            };
            return Some(Diagnostic::error(Code::StepOrder, message).with_help(help));
        }
    }
    None
}
