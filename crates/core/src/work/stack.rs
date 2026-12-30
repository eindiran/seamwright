//! Layers that are laid on each other, such as batting on a cover: which side of each is up, where the
//! loose ones lie, and whether they belong there.
//!
//! Pieces that a later seam holds lie as that seam says. What no seam holds, such as batting that is
//! cut to the finished size, is loose, and goes against the wrong side of the piece beside it.

use std::collections::BTreeSet;

use kurbo::{Point, Rect, Vec2};

use crate::geometry::flat::lay_flat;
use crate::geometry::outline::{area_of, reach_outside, sewing_line};
use crate::work::Work;
use crate::{
    Code, Construction, Design, Diagnostic, Face, Finish, Layer, Operation, Seam, SeamKind,
};

/// A layer of a stack.
#[derive(Debug, Clone, PartialEq)]
pub struct StackLayer<'a> {
    pub piece: &'a str,
    /// `None` for a loose layer, which has no right side that matters.
    pub side: Option<Face>,
    /// For a loose layer: the piece that it lies on, and where the point (0, 0) of its panel lies on
    /// the panel of that piece, both as they are drawn.
    pub on: Option<(&'a str, Vec2)>,
}

/// Whether a piece is batting that seams hold: it is the same from both sides, and all of its edges are
/// in seams that join two other layers or more. Felt that stands out of a seam is not, such as spikes.
#[must_use]
pub fn is_batting(design: &Design, piece: &str) -> bool {
    if !is_filling(design, piece) {
        return false;
    }
    let layers = design.seams.values().flat_map(|s| padding_of(design, s));
    let own = layers.flat_map(|l| &l.runs).filter(|r| r.piece == piece);
    let held: BTreeSet<&str> = own.map(|r| r.edge.as_str()).collect();
    let panel = design.panel_of(piece);
    panel.is_some_and(|p| p.outline.iter().all(|edge| held.contains(edge.as_str())))
}

/// The layers of a seam that only pad the others. Felt pads two layers of cloth, and is the cloth
/// where batting pads it.
fn padding_of<'a>(design: &Design, seam: &'a Seam) -> Vec<&'a Layer> {
    let pads = |without_felt: bool| -> Option<Vec<&Layer>> {
        let is_pad = |l: &&Layer| {
            l.runs.iter().all(|r| {
                let material = design.pieces.get(&r.piece).map(|p| &p.material);
                let is_felt = material.is_some_and(|m| m.to_lowercase().contains("felt"));
                is_filling(design, &r.piece) && !(without_felt && is_felt)
            })
        };
        let pads: Vec<&Layer> = seam.layers.iter().filter(is_pad).collect();
        (pads.len() + 2 <= seam.layers.len()).then_some(pads)
    };
    pads(false).or_else(|| pads(true)).unwrap_or_default()
}

/// The layers of a seam that have a right side, with their places in it. All of them when batting
/// leaves less than two.
#[must_use]
pub fn fabric_layers<'a>(design: &Design, seam: &'a Seam) -> Vec<(usize, &'a Layer)> {
    let all = || seam.layers.iter().enumerate();
    let is_fabric = |(_, l): &(usize, &Layer)| !l.runs.iter().all(|r| is_batting(design, &r.piece));
    let fabrics: Vec<_> = all().filter(is_fabric).collect();
    if fabrics.len() < 2 {
        all().collect()
    } else {
        fabrics
    }
}

/// A seam whose layers all lie the same way up. Where it opens, a wrong side comes beside a right one.
pub(crate) fn all_one_way(design: &Design, name: &str, seam: &Seam) -> Option<Diagnostic> {
    let is_flat = matches!(
        seam.kind,
        SeamKind::Plain | SeamKind::French | SeamKind::FlatFelled
    );
    if !is_flat || seam.zip.is_some() {
        return None;
    }
    let fabrics = fabric_layers(design, seam);
    let (_, first) = fabrics.first()?;
    if !fabrics.iter().all(|(_, l)| l.face == first.face) {
        return None;
    }
    let pieces: Vec<String> = fabrics
        .iter()
        .map(|(_, l)| format!("\"{}\"", l.runs[0].piece))
        .collect();
    let side = if first.face == Face::Up { "up" } else { "down" };
    let message = format!(
        "all layers of seam \"{name}\" lie with their right side {side}: {}. When it is opened, one of them shows its wrong side",
        pieces.join(" and ")
    );
    Some(Diagnostic::warning(Code::Stacking, message).with_help(
        "leave face = out for right sides together. For one layer on top of the other, kind = \"lapped\"",
    ))
}

/// A fabric that ends up behind a layer of the same fabric, with another one outside, such as fleece that was
/// meant to pad a mat.
pub(crate) fn hidden(design: &Design, name: &str, seam: &Seam) -> Option<Diagnostic> {
    /// A share of the area. A layer that is meant to cover another one can be cut a little smaller.
    const COVERS: f64 = 0.9;
    if seam.is_edge_bound() || seam.kind.is_within_piece() || seam.zip.is_some() {
        return None;
    }
    let fabrics: Vec<&Layer> = fabric_layers(design, seam)
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    // From the bottom up, all right sides point to one place, where the outside is.
    let turn = fabrics.iter().position(|l| l.face == Face::Down)?;
    if turn == 0 || fabrics[turn..].iter().any(|l| l.face == Face::Up) {
        return None;
    }
    let piece = |layer: &Layer| layer.runs[0].piece.clone();
    let material = |layer: &Layer| design.pieces.get(&layer.runs[0].piece).map(|p| &p.material);
    let (one, other) = (fabrics[turn - 1], fabrics[turn]);
    let behind = |seen: &Layer| {
        let mut others = fabrics
            .iter()
            .filter(|l| ![one, other].iter().any(|s| std::ptr::eq(*s, **l)));
        others.find(|l| material(l) == material(seen)).copied()
    };
    let (hidden, seen, odd) = match (behind(one), behind(other)) {
        _ if material(one) == material(other) => return None,
        (Some(hidden), None) => (hidden, one, other),
        (None, Some(hidden)) => (hidden, other, one),
        _ => return None,
    };
    let [hidden, seen, odd] = [hidden, seen, odd].map(piece);
    // What stands out of the seam is meant to be seen, such as spikes.
    let runs = design
        .seams
        .values()
        .flat_map(|s| &s.layers)
        .flat_map(|l| &l.runs);
    let held: BTreeSet<&str> = runs
        .filter(|r| r.piece == odd)
        .map(|r| r.edge.as_str())
        .collect();
    if !design
        .panel_of(&odd)?
        .outline
        .iter()
        .all(|edge| held.contains(edge.as_str()))
    {
        return None;
    }
    // A pocket does not cover all of what it lies on, which is seen beside it.
    let area = |piece: &str| area_of(design, piece);
    if area(&seen) < COVERS * area(&hidden) {
        return None;
    }
    let message = format!(
        "once seam \"{name}\" is turned, \"{seen}\" and \"{odd}\" are outside, and \"{hidden}\", which is the same fabric as \"{seen}\", is hidden between them"
    );
    Some(Diagnostic::warning(Code::Stacking, message).with_help(format!(
        "the two layers that are seen follow each other in the list, right sides together: {seen}, {hidden}, and \"{odd}\" as the last one"
    )))
}

/// Batting that a seam holds between two right sides, which ends up outside.
pub(crate) fn check_seam(design: &Design, name: &str, seam: &Seam) -> Option<Diagnostic> {
    let fabrics = fabric_layers(design, seam);
    let pair = fabrics
        .windows(2)
        .find(|w| w[0].1.face == Face::Up && w[1].1.face == Face::Down && w[0].0 + 1 < w[1].0)?;
    if seam.is_edge_bound() || seam.kind.is_within_piece() {
        return None;
    }
    let piece = |layer: &Layer| layer.runs[0].piece.clone();
    let between = piece(&seam.layers[pair[0].0 + 1]);
    let (below, above) = (piece(pair[0].1), piece(pair[1].1));
    let message = format!(
        "\"{between}\" lies between the right sides of \"{below}\" and \"{above}\" in seam \"{name}\", so it is outside once the work is turned"
    );
    Some(
        Diagnostic::warning(Code::Stacking, message).with_help(format!(
            "batting goes against a wrong side: list it before {below}, or after {above}"
        )),
    )
}

/// How the pieces of a `stack()` step lie, from the bottom. Empty for other steps.
#[must_use]
pub fn stack_layers(design: &Design, step: usize) -> Vec<StackLayer<'_>> {
    let sewn = design.steps[..step.min(design.steps.len())].iter();
    let sewn = sewn.filter_map(|s| match &s.operation {
        Operation::Sew { seam } => Some(seam.as_str()),
        _ => None,
    });
    match design.steps.get(step).map(|s| &s.operation) {
        Some(Operation::Stack { pieces }) => {
            let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
            let mut before = design.steps[..step].iter();
            let is_turned = before.any(|s| matches!(s.operation, Operation::Turn { .. }));
            layers(design, &pieces, &sewn.collect(), is_turned)
        }
        _ => Vec::new(),
    }
}

/// `is_turned` tells that the work was turned after its seams.
fn layers<'a>(
    design: &Design,
    pieces: &[&'a str],
    sewn: &BTreeSet<&str>,
    is_turned: bool,
) -> Vec<StackLayer<'a>> {
    let is_loose = loose(design, pieces);
    let held: Vec<usize> = (0..pieces.len()).filter(|i| !is_loose[*i]).collect();
    let sides = sides(design, pieces, &held, sewn, is_turned);
    let nearest = |i: usize| {
        let below = held.iter().rev().find(|h| **h < i);
        below.or_else(|| held.first()).copied()
    };
    let layer = |i: usize| StackLayer {
        piece: pieces[i],
        side: held.iter().position(|h| *h == i).map(|at| sides[at]),
        on: (is_loose[i]).then(|| nearest(i)).flatten().map(|h| {
            // Batting lies against the wrong side, which is above it where the next piece is right
            // side up.
            let above = held.iter().find(|h| **h > i).copied();
            let is_up = |h: usize| held.iter().position(|o| *o == h).map(|at| sides[at]);
            let host = above.filter(|h| is_up(*h) == Some(Face::Up)).unwrap_or(h);
            (pieces[host], place(design, pieces[i], pieces[host]))
        }),
    };
    let mut layers: Vec<StackLayer> = (0..pieces.len()).map(layer).collect();
    lay_beside(design, &mut layers);
    layers
}

/// Loose layers that are together as wide or as high as the piece below them lie beside each other, in
/// the order in which they are listed: from the left, or from the bottom.
fn lay_beside(design: &Design, layers: &mut [StackLayer]) {
    const SLACK_MM: f64 = 12.0;
    let hosts: BTreeSet<&str> = layers.iter().filter_map(|l| Some(l.on?.0)).collect();
    let is_near = |a: f64, b: f64| (a - b).abs() < SLACK_MM;
    for host in hosts {
        let Some(below) = bounds(design, host) else {
            continue;
        };
        let mut on: Vec<&mut StackLayer> = layers
            .iter_mut()
            .filter(|l| l.on.is_some_and(|(h, _)| h == host))
            .collect();
        let sizes: Vec<Rect> = on.iter().filter_map(|l| bounds(design, l.piece)).collect();
        if on.len() < 2 || sizes.len() < on.len() {
            continue;
        }
        let (wide, high) = (Rect::width, Rect::height);
        let fills = |along: fn(&Rect) -> f64, across: fn(&Rect) -> f64| {
            is_near(sizes.iter().map(along).sum(), along(&below))
                && sizes.iter().all(|s| is_near(across(s), across(&below)))
        };
        let is_across = fills(wide, high);
        if !is_across && !fills(high, wide) {
            continue;
        }
        let mut corner = below.origin();
        for (layer, size) in on.iter_mut().zip(&sizes) {
            layer.on = Some((host, corner - size.origin()));
            if is_across {
                corner.x += size.width();
            } else {
                corner.y += size.height();
            }
        }
    }
}

/// Which pieces of a stack nothing else holds. When that is so for all of them, only batting and the
/// like is loose. A piece with a hem is no filling, such as a pocket.
fn loose(design: &Design, pieces: &[&str]) -> Vec<bool> {
    let is_held = |piece: &str| {
        let runs = design.seams.values().flat_map(|s| &s.layers);
        let mut runs = runs.flat_map(|l| &l.runs);
        let is_stitched =
            |o: &Operation| matches!(o, Operation::SewOn { piece: p, .. } if p == piece);
        let is_worked = |f: &Finish| !matches!(f, Finish::Raw { .. });
        runs.any(|r| r.piece == piece)
            || design.steps.iter().any(|s| is_stitched(&s.operation))
            || design.pieces[piece].finishes.values().any(is_worked)
    };
    let out: Vec<bool> = pieces.iter().map(|p| !is_held(p)).collect();
    if out.contains(&false) {
        return out;
    }
    pieces.iter().map(|p| is_filling(design, p)).collect()
}

pub(super) fn is_filling(design: &Design, piece: &str) -> bool {
    let material = design.material_of(piece);
    material.is_some_and(|m| m.construction == Construction::Nonwoven)
}

/// The sides of the pieces that are not loose, in the order of `held`.
fn sides(
    design: &Design,
    pieces: &[&str],
    held: &[usize],
    sewn: &BTreeSet<&str>,
    is_turned: bool,
) -> Vec<Face> {
    let other = |face: Face| match face {
        Face::Up => Face::Down,
        Face::Down => Face::Up,
    };
    // The seam that holds most of them. In one that is sewn already, the pieces lie side by side.
    let later = design.seams.iter();
    let later =
        later.filter(|(name, s)| !sewn.contains(name.as_str()) && !s.kind.is_within_piece());
    let found = later.map(|(_, seam)| {
        let level = |i: &usize| {
            let holds = |l: &crate::Layer| l.runs.iter().any(|r| r.piece == pieces[*i]);
            seam.layers.iter().position(holds)
        };
        let at: Vec<Option<usize>> = held.iter().map(level).collect();
        (seam, at)
    });
    let shared = |at: &[Option<usize>]| at.iter().flatten().collect::<BTreeSet<_>>().len();
    let best = found.max_by_key(|(_, at)| shared(at));
    if let Some((seam, at)) = best.filter(|(_, at)| shared(at) > 1) {
        let known: Vec<usize> = at.iter().flatten().copied().collect();
        let is_reversed = known.first() > known.last();
        let side = |layer: &Option<usize>| match layer.map(|i| seam.layers[i].face) {
            Some(face) if is_reversed => other(face),
            Some(face) => face,
            None => Face::Up,
        };
        return at.iter().map(side).collect();
    }
    // Two layers that were sewn right sides together and turned have their right sides outside.
    if let [below, above] = held[..] {
        let is_facing = |seam: &&Seam| {
            let layers = fabric_layers(design, seam);
            layers.windows(2).any(|pair| {
                let has = |k: usize, piece: &str| pair[k].1.runs.iter().any(|r| r.piece == piece);
                let (one, other) = (pieces[below], pieces[above]);
                [pair[0].1.face, pair[1].1.face] == [Face::Up, Face::Down]
                    && ((has(0, one) && has(1, other)) || (has(0, other) && has(1, one)))
            })
        };
        let mut seams = sewn.iter().filter_map(|name| design.seams.get(*name));
        if is_turned && seams.any(|seam| is_facing(&seam)) {
            return vec![Face::Down, Face::Up];
        }
    }
    // The wrong side goes toward the batting.
    let is_loose = |i: usize| i < pieces.len() && !held.contains(&i);
    let is_backing = |i: usize| i == 0 && is_loose(i + 1);
    let side = |i: &usize| if is_backing(*i) { Face::Down } else { Face::Up };
    held.iter().map(side).collect()
}

pub(crate) fn bounds(design: &Design, piece: &str) -> Option<Rect> {
    let line = sewing_line(design.panel_of(piece)?);
    let points = line.iter().map(|p| Rect::from_points(*p, *p));
    points.reduce(|a, b| a.union(b))
}

/// Where a loose layer lies: as both panels are drawn when that is inside the other one, else in its
/// middle.
fn place(design: &Design, piece: &str, onto: &str) -> Vec2 {
    let (Some(own), Some(below)) = (bounds(design, piece), bounds(design, onto)) else {
        return Vec2::ZERO;
    };
    if below.inflate(1.0, 1.0).contains_rect(own) {
        Vec2::ZERO
    } else {
        below.center() - own.center()
    }
}

/// What is wrong with a stack at this point of the work.
/// `has_note` tells that the step says where a small layer lies.
pub(crate) fn check(
    work: &Work,
    design: &Design,
    pieces: &[String],
    has_note: bool,
) -> Vec<Diagnostic> {
    let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
    let is_turned = !work.right_out.is_empty();
    let layers = layers(design, &pieces, &work.sewn, is_turned);
    let mut found = Vec::new();
    for (i, layer) in layers.iter().enumerate() {
        let Some((host, _)) = layer.on else { continue };
        if let Some(seam) = work.shuts_in(host) {
            let message = format!(
                "\"{}\" is laid on \"{host}\", but \"{seam}\" has closed the work around it, so that nothing gets inside any more",
                layer.piece
            );
            let help = format!(
                "stack it before sew(\"{seam}\"), or before close(\"{seam}\") to push it in through the opening"
            );
            found.push(Diagnostic::error(Code::StepOrder, message).with_help(help));
            continue;
        }
        let side = |l: &&StackLayer| l.side;
        let below = layers[..i].iter().rev().find(|l| l.side.is_some());
        let above = layers[i + 1..].iter().find(|l| l.side.is_some());
        let on_right = below.filter(|l| side(l) == Some(Face::Up));
        let under_right = above.filter(|l| side(l) == Some(Face::Down));
        if let Some(seen) = on_right.or(under_right) {
            let message = format!(
                "\"{}\" lies on the right side of \"{}\", so it is outside when the work is done",
                layer.piece, seen.piece
            );
            let help = format!(
                "it goes against a wrong side. The first name lies lowest: stack([{}, {}])",
                layer.piece, seen.piece
            );
            found.push(Diagnostic::warning(Code::Stacking, message).with_help(help));
        }
    }
    let hosts: BTreeSet<&str> = layers.iter().filter_map(|l| Some(l.on?.0)).collect();
    let loose = hosts
        .into_iter()
        .filter_map(|host| covers(work, design, &layers, host, has_note));
    found.extend(loose);
    found
}

/// Batting is cut a little smaller or larger without a thought.
const LOOSE_MM: f64 = 20.0;

/// Loose layers whose outline is not that of the piece they lie on.
fn covers(
    work: &Work,
    design: &Design,
    layers: &[StackLayer],
    host: &str,
    has_note: bool,
) -> Option<Diagnostic> {
    // Under pieces that are joined already, one layer lies below all of them.
    if work.beside(host).len() > 1 {
        let on = layers
            .iter()
            .filter(|l| l.on.is_some_and(|(h, _)| h == host));
        let pieces: Vec<&str> = on.map(|l| l.piece).collect();
        return match pieces[..] {
            [piece] => sticks_out(work, design, piece, host),
            _ => None,
        };
    }
    let below = design.panel_of(host)?;
    let line = |piece: &str| Some(sewing_line(design.panel_of(piece)?));
    let on = || {
        let on = layers.iter().filter_map(|l| Some((l.piece, l.on?)));
        on.filter(|(_, (h, _))| *h == host)
            .map(|(piece, (_, at))| (piece, at))
    };
    let over = on().filter_map(|(piece, at)| {
        let moved: Vec<Point> = line(piece)?.iter().map(|p| *p + at).collect();
        Some((piece, reach_outside(below, &moved)))
    });
    let (first, over) = over.max_by(|a, b| a.1.total_cmp(&b.1))?;
    let bare = |p: &Point| {
        let from = |(piece, at): (&str, Vec2)| {
            let panel = design.panel_of(piece);
            panel.map_or(f64::INFINITY, |panel| reach_outside(panel, &[*p - at]))
        };
        on().map(from).fold(f64::INFINITY, f64::min)
    };
    let bare = line(host)?.iter().map(bare).fold(0.0, f64::max);
    let what = if over > allowance(design, host) + LOOSE_MM {
        format!("reaches up to {over:.0} mm over the edge of \"{host}\"")
    } else if bare > LOOSE_MM {
        format!("leaves up to {bare:.0} mm at the edge of \"{host}\" bare")
    } else {
        return None;
    };
    let message = format!("\"{first}\" {what}");
    let found = if has_note && over <= allowance(design, host) + LOOSE_MM {
        Diagnostic::note(Code::Stacking, message)
    } else {
        Diagnostic::warning(Code::Stacking, message)
    };
    Some(found.with_help("cut it by the same outline. For a patch, such as interfacing under a snap, say in the note of the step where it lies"))
}

/// A loose layer that is larger than all that its host is sewn to, such as the batting of a patchwork. It may be
/// smaller, for a part of the work.
fn sticks_out(work: &Work, design: &Design, piece: &str, host: &str) -> Option<Diagnostic> {
    let parts = lay_flat(design, |seam| work.sewn.contains(seam));
    let part = parts.iter().find(|part| part.0.contains_key(host))?;
    if part.0.len() < work.beside(host).len() {
        return None;
    }
    let line = sewing_line(design.panel_of(piece)?);
    let own = bounds(design, piece)?.center();
    let middles = [part.bounds(design).center(), {
        part.0[host] * bounds(design, host)?.center()
    }];
    // As both panels are drawn, or in the middle of the work or of the host.
    let drawn: Vec<Point> = line.iter().map(|p| part.0[host] * *p).collect();
    let centered = middles.map(|middle| line.iter().map(|p| *p + (middle - own)).collect());
    let over = |line: Vec<Point>| {
        let away = line.iter().map(|p| part.away(design, *p));
        away.fold(0.0, f64::max)
    };
    let places = std::iter::once(drawn).chain(centered);
    let over = places.map(over).fold(f64::INFINITY, f64::min);
    (over > allowance(design, host) + LOOSE_MM).then(|| {
        let message = format!(
            "\"{piece}\" reaches up to {over:.0} mm over the edge of \"{host}\" and all that is sewn to it"
        );
        Diagnostic::warning(Code::Stacking, message)
            .with_help("cut it as large as the pieces are when they are sewn together")
    })
}

/// The widest allowance of a piece in its seams.
fn allowance(design: &Design, piece: &str) -> f64 {
    let seams = design.seams.values().flat_map(|s| &s.layers);
    let here = seams.filter(|l| l.runs.iter().any(|r| r.piece == piece));
    here.map(|l| l.allowance_mm).fold(0.0, f64::max)
}

/// Reports a seam that lists layers in another order than they lie in since they were basted or quilted.
pub(super) fn against_stack(work: &Work, name: &str, seam: &Seam) -> Option<Diagnostic> {
    if seam.kind.is_within_piece() || seam.kind == SeamKind::Lapped {
        return None;
    }
    let stack = work.layered.iter().filter(|stack| stack.len() > 2);
    let (stack, places) = stack.into_iter().find_map(|stack| {
        // A patchwork is in the stack by one of its patches.
        let place = |piece: &&str| {
            let whole = work.sewn_to(piece);
            let mut layers = seam.layers.iter();
            layers.position(|l| l.runs.iter().any(|run| whole.contains(&run.piece.as_str())))
        };
        let places: Option<Vec<usize>> = stack.iter().map(place).collect();
        let places = places?;
        let is_kept = places.is_sorted() || places.is_sorted_by(|a, b| a >= b);
        (!is_kept).then_some((stack, places))
    })?;
    let mut listed: Vec<(usize, &str)> = places.into_iter().zip(stack.iter().copied()).collect();
    listed.sort_unstable();
    let listed: Vec<&str> = listed.into_iter().map(|(_, piece)| piece).collect();
    let message = format!(
        "seam \"{name}\" lists its layers in the order {}, but they lie on each other as {} since the stack",
        listed.join(", "),
        stack.join(", ")
    );
    Some(Diagnostic::warning(Code::Stacking, message).with_help(
        "list the layers of the seam in the order of the stack, or the other way around",
    ))
}
