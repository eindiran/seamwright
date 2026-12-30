//! Tubes that go into each other, such as a lining into its shell or a sleeve into a body, and which of
//! their sides meet there.

use std::collections::{BTreeMap, VecDeque};

use kurbo::Point;

use crate::check::fit::misses_in_tube;
use crate::geometry::joined::stretches;
use crate::geometry::outline::area_of;
use crate::geometry::path::{SAME_PLACE_MM, paths};
use crate::work::Work;
use crate::work::stack::{fabric_layers, is_batting};
use crate::{Code, Design, Diagnostic, Face, Layer, Operation, Seam, SeamKind, Target};

/// Which sides of two layers lie against each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Meeting {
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

/// Whether a seam holds a piece flat against another one, such as a pocket at its edges. Right sides that are together
/// come apart when the seam is opened.
pub(crate) fn is_held_flat(work: &Work, piece: &str) -> bool {
    let design = work.design();
    let seams = work.sewn.iter().map(|name| &design.seams[*name]);
    let mut seams = seams.filter(|s| matches!(s.kind, SeamKind::Plain | SeamKind::Bound));
    let has = |layer: &Layer| layer.runs.iter().any(|run| run.piece == piece);
    seams.any(|seam| {
        let layers = fabric_layers(design, seam);
        layers.windows(2).any(|pair| {
            let [low, high] = [pair[0].1, pair[1].1];
            has(low) != has(high) && Meeting::of_faces(low.face, high.face) != Meeting::RightSides
        })
    })
}

/// Whether a piece and one other of its shape are all there is, sewn to each other all around, turned, and not to be stuffed.
/// They lie on each other as a placemat does, and stitching goes through both.
pub(crate) fn lies_double(work: &Work, piece: &str) -> bool {
    const ALIKE: f64 = 0.03;
    let design = work.design();
    let Some((piece, _)) = design.pieces.get_key_value(piece) else {
        return false;
    };
    let is_body =
        |p: &&str| !design.is_strap(p) && !is_batting(design, p) && !work.patches.contains(p);
    let body: Vec<&str> = work.joined_to(piece).into_iter().filter(is_body).collect();
    let [one, other] = body[..] else {
        return false;
    };
    let area = |piece: &str| area_of(design, piece);
    let is_filled = design.steps.iter().any(|step| match &step.operation {
        Operation::Stuff {
            through: Target::Seam { seam },
            ..
        } => work.pieces_of(seam).contains(one),
        Operation::Stuff {
            through: Target::Edges { edges },
            ..
        } => edges.iter().any(|e| e.piece == one || e.piece == other),
        _ => false,
    });
    let is_held = |piece: &str| {
        let panel = design.panel_of(piece);
        panel.is_some_and(|p| {
            p.outline.iter().all(|edge| {
                work.right_out.iter().any(|seam| {
                    let mut runs = design.seams[*seam].layers.iter().flat_map(|l| &l.runs);
                    runs.any(|run| run.piece == piece && run.edge == *edge)
                })
            })
        })
    };
    !is_filled
        && (area(one) - area(other)).abs() < ALIKE * area(one)
        && is_held(one)
        && is_held(other)
}

/// The two layers of a seam that joins two tubes with right sides together, by their places in it.
pub(crate) fn two_tubes(work: &Work, seam: &Seam) -> Option<[usize; 2]> {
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
pub(crate) fn check_pushed(
    work: &Work,
    piece: &str,
    into: &str,
    is_noted: bool,
) -> Vec<Diagnostic> {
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
    let found: Vec<Diagnostic> = seams.collect();
    if found.is_empty() && !is_noted {
        return of_other_depth(work, piece, into).into_iter().collect();
    }
    found
}

/// Reports a lining that is much deeper or less deep than its shell, from the seams that join the two.
fn of_other_depth(work: &Work, lining: &str, shell: &str) -> Option<Diagnostic> {
    /// A lining is often a little smaller than its shell.
    const LOOSE_MM: f64 = 20.0;
    const LOOSE: f64 = 0.1;
    if !work.joins_fit {
        return None;
    }
    // Each piece belongs to the one that it is fewer seams away from.
    let [near, far] = [lining, shell].map(|piece| seams_away(work, piece));
    let away = |from: &BTreeMap<&str, usize>, p: &str| from.get(p).copied().unwrap_or(usize::MAX);
    let all: Vec<&str> = near.keys().copied().collect();
    let (inner, outer): (Vec<&str>, Vec<&str>) = all
        .into_iter()
        .partition(|p| away(&near, p) < away(&far, p));
    let own = depth(work, &inner, &outer);
    let other = depth(work, &outer, &inner);
    let (own, other) = (own?, other?);
    let more = own - other;
    if more.abs() < LOOSE_MM.max(LOOSE * other) {
        return None;
    }
    let what = if more < 0.0 {
        "it does not reach down, and pulls the shell together"
    } else {
        "it bunches up inside"
    };
    let message = format!(
        "the lining with \"{lining}\" is {own:.0} mm deep from the seam that joins it to \"{shell}\", and the shell {other:.0} mm: {what}"
    );
    Some(Diagnostic::warning(Code::CornersApart, message).with_help(
        "make both of one depth, or the lining up to a centimeter less. If it is meant like this, say so in the note",
    ))
}

/// The pieces that a piece is joined to, each with how many times the way there goes from one piece over a seam to the one
/// that lies on it.
fn seams_away<'a>(work: &Work<'a>, piece: &str) -> BTreeMap<&'a str, usize> {
    let design = work.design();
    let stretches = work
        .sewn
        .iter()
        .flat_map(|name| stretches(design, name, &design.seams[*name]));
    let met: Vec<Vec<&str>> = stretches
        .map(|s| s.middle.iter().map(|p| p.piece).collect())
        .collect();
    let start = design
        .pieces
        .get_key_value(piece)
        .map(|(name, _)| name.as_str());
    let mut next: Vec<&str> = start.into_iter().collect();
    let mut found: BTreeMap<&str, usize> = BTreeMap::new();
    let mut count = 0;
    while !next.is_empty() {
        for piece in &next {
            found.entry(piece).or_insert(count);
        }
        let near = met
            .iter()
            .filter(|pieces| next.iter().any(|p| pieces.contains(p)));
        let near = near.flatten().filter(|p| !found.contains_key(*p));
        next = near.copied().collect();
        count += 1;
    }
    found
}

/// How far a part of the work goes over its fabric, from the seams that join it to another part. It goes by places on its
/// seams.
fn depth(work: &Work, part: &[&str], other: &[&str]) -> Option<f64> {
    /// How close the places on a seam are, and how many it has at most.
    const STEP_MM: f64 = 40.0;
    const MOST: f64 = 32.0;
    let design = work.design();
    let first = design.pieces.get_key_value(*part.first()?)?.0;
    let flaps = work.flaps(&work.joined_to(first));
    let mut places: Vec<(&str, Point)> = Vec::new();
    // Places that a seam brings together have one number.
    let mut met: Vec<usize> = Vec::new();
    let mut away: Vec<f64> = Vec::new();
    for name in &work.sewn {
        let seam = &design.seams[*name];
        let has = |among: &[&str]| {
            let mut runs = seam.layers.iter().flat_map(|l| &l.runs);
            runs.any(|run| among.contains(&run.piece.as_str()))
        };
        let is_joining = has(part) && has(other);
        let paths = paths(design, seam);
        let long = paths.first().map_or(0.0, |path| path.length_mm);
        let parts = (long / STEP_MM).ceil().clamp(1.0, MOST);
        let shares = std::iter::successors(Some(0.0), |k| Some(k + 1.0));
        for share in shares.take_while(|k| *k <= parts).map(|k| k / parts) {
            let number = places.len();
            for leg in paths.iter().filter_map(|path| path.leg_at(share)) {
                let piece = leg.run.piece.as_str();
                if part.contains(&piece) && !flaps.contains(piece) {
                    places.push((piece, leg.shape.at(leg.on_edge(share)).0));
                    away.push(if is_joining { 0.0 } else { f64::INFINITY });
                    met.push(number);
                }
            }
        }
    }
    if !away.contains(&0.0) {
        return None;
    }
    // The shortest ways over the pieces, which are straight on each one.
    let mut is_done = vec![false; places.len()];
    loop {
        let open = (0..places.len()).filter(|i| !is_done[*i] && away[*i].is_finite());
        let Some(here) = open.min_by(|a, b| away[*a].total_cmp(&away[*b])) else {
            break;
        };
        is_done[here] = true;
        for there in 0..places.len() {
            let way = if met[here] == met[there] {
                0.0
            } else if places[here].0 == places[there].0 {
                places[here].1.distance(places[there].1)
            } else {
                continue;
            };
            away[there] = away[there].min(away[here] + way);
        }
    }
    away.into_iter()
        .filter(|mm| mm.is_finite())
        .reduce(f64::max)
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
pub(super) fn two_parts<'a>(work: &Work<'a>, piece: &'a str, into: &'a str) -> [Vec<&'a str>; 2] {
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
