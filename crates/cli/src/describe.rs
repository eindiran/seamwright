//! The design in words: what to cut, and how to sew it.

use std::collections::BTreeMap;

use seamwright_kernel::{
    LAP_MM, LayerLength, Meeting, Nesting, Pressed, bare_sides, bends, bound_length_mm,
    edge_around, edge_names, fabric_layers, insertion, is_folded_late, is_tunnel_closed,
    layer_lengths, left_bare, nesting, pressed, run_names, seam_ends, seam_letters, stack_layers,
    stitched_down, stops, strap_on_line, tunnel_length_mm, worked_on, zips_crossed,
};
use seamwright_model::{
    Attached, BoughtKind, Bow, Caught, Construction, Curve, Design, EdgeName, EdgeRun, Face,
    Finish, HeldZip, Layer, Made, Operation, Quantity, Seam, SeamKind, Step, StripFold, Target,
    Trim,
};

use crate::lists::{about, stuffing};

pub(crate) fn length(value: f64) -> String {
    Quantity::mm(value).to_string()
}

/// Sewing a dart shut. The cut line is shaped for the side that it is pressed to.
fn sew_dart(design: &Design, name: &str, letter: &str, seam: &Seam) -> String {
    let run = &seam.layers[0].runs[0];
    let length = layer_lengths(design, seam)
        .first()
        .map_or(0.0, |l| l.first_mm);
    let panel = design.panel_of(&run.piece);
    let dart = panel.and_then(|p| Some((p, p.darts.values().find(|d| d.legs[0] == run.edge)?)));
    let toward = match dart.and_then(|(panel, dart)| pressed(panel, dart)) {
        Some(Pressed::Down) => "down",
        Some(Pressed::Left) => "to the left, as the pattern shows it",
        Some(Pressed::Right) => "to the right, as the pattern shows it",
        Some(Pressed::Center) | None => "toward the center",
    };
    let is_hemmed = dart.is_some_and(|(panel, _)| {
        let at = panel
            .outline
            .iter()
            .position(|e| *e == run.edge)
            .unwrap_or(0);
        let before = &panel.outline[(at + panel.outline.len() - 1) % panel.outline.len()];
        matches!(
            design.pieces[&run.piece].finishes.get(before),
            Some(Finish::Hem { .. })
        )
    });
    let through = if is_hemmed {
        ". Sew on from the edge through the hem allowance, along the lines there"
    } else {
        ""
    };
    format!(
        "Sew dart {letter} ({name}): fold {} right sides together so that the two lines of the dart meet, and stitch {} from the edge to the tip{through}. Press the dart {toward}",
        run.piece,
        rounded(length)
    )
}

fn fold_pleat(design: &Design, name: &str, letter: &str, seam: &Seam, is_late: bool) -> String {
    let run = &seam.layers[0].runs[0];
    let depth = layer_lengths(design, seam)
        .first()
        .map_or(0.0, |l| l.first_mm);
    let panel = design.panel_of(&run.piece);
    let pleat = panel.and_then(|p| {
        p.darts
            .values()
            .find(|d| d.legs[0] == run.edge)?
            .pleat
            .as_ref()
    });
    let ends = if pleat.is_some_and(|p| p.partner.is_some()) {
        "at both ends"
    } else {
        "along the edge"
    };
    let (layers, hold) = if is_late {
        (
            " and the layers sewn to it as one",
            format!("stitch it down {ends}, close to the edge"),
        )
    } else {
        ("", format!("baste it {ends} inside the allowance"))
    };
    format!(
        "Fold pleat {letter} ({name}): fold {}{layers} along the fold line, lay the fold onto the dotted line that the arrow points to, and {hold}. It takes up {}",
        run.piece,
        length(2.0 * depth)
    )
}

/// The heading of the steps, which are for one product.
pub(crate) fn sew_heading(make: usize) -> String {
    match make {
        1 => "Sew".to_owned(),
        2 => "Sew both, each like this".to_owned(),
        n => format!("Sew all {n}, each like this"),
    }
}

/// What a seam is called to a person: its title, or its name.
pub(crate) fn told<'a>(design: &'a Design, seam: &'a str) -> &'a str {
    let title = design.seams.get(seam).and_then(|s| s.title.as_deref());
    title.unwrap_or(seam)
}

fn seam_label(design: &Design, letters: &BTreeMap<String, String>, seam: &str) -> String {
    format!("seam {} ({})", letters[seam], told(design, seam))
}

/// "a, b, and c".
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    }
}

/// An edge by its name in the file: "front.top" is the top edge of front.
fn edge_told(name: &str) -> String {
    match name.split_once('.') {
        Some((piece, edge)) if !edge.contains(' ') => format!("the {edge} edge of {piece}"),
        Some((piece, edge)) => {
            let (edge, part) = edge.split_once(' ').unwrap_or((edge, ""));
            format!("the {edge} edge of {piece} {part}")
        }
        None => name.to_owned(),
    }
}

/// Before the names of pieces, when all of their edges are meant.
const WHOLE: &str = "all edges of ";

/// Edges in words, those of one piece together, and those of one name.
fn edges_told(design: &Design, edges: &[EdgeName]) -> String {
    let names = edge_names(design, edges);
    let split = |name: &String| {
        name.split_once('.')
            .map(|(p, e)| (p.to_owned(), e.to_owned()))
    };
    let Some(pairs) = names.iter().map(split).collect::<Option<Vec<_>>>() else {
        return names.join(" + ");
    };
    let mut pieces: Vec<(String, Vec<String>)> = Vec::new();
    for (piece, edge) in pairs {
        match pieces.iter_mut().find(|(p, _)| *p == piece) {
            Some((_, own)) => own.push(edge),
            None => pieces.push((piece, vec![edge])),
        }
    }
    let is_whole = |piece: &str| {
        let panel = design.panel_of(piece);
        let is_in = |edge: &String| edges.iter().any(|e| e.piece == piece && e.edge == *edge);
        panel.is_some_and(|p| p.outline.len() > 2 && p.outline.iter().all(is_in))
    };
    let owners: Vec<String> = pieces.iter().map(|(p, _)| p.clone()).collect();
    if owners.iter().all(|p| is_whole(p)) {
        return format!("{WHOLE}{}", listed(&owners));
    }
    let told = |own: &[String], of: &str, is_one: bool| {
        let word = if is_one { "edge" } else { "edges" };
        format!("the {} {word} of {of}", listed(own))
    };
    if pieces.len() > 1 && pieces.iter().all(|(_, own)| *own == pieces[0].1) {
        return told(&pieces[0].1, &listed(&owners), false);
    }
    let each = pieces
        .iter()
        .map(|(piece, own)| told(own, piece, own.len() == 1));
    listed(&each.collect::<Vec<_>>())
}

/// The pieces of a layer, in the order of the seam. Its title says where on them it runs.
fn layer_pieces(layer: &Layer) -> String {
    let mut names: Vec<&str> = Vec::new();
    for run in &layer.runs {
        if !names.contains(&run.piece.as_str()) {
            names.push(&run.piece);
        }
    }
    names.join(" + ")
}

/// The edges of a layer. A long list along one piece is told by its ends.
fn layer_name(design: &Design, layer: &Layer) -> String {
    /// More names than this are not read one by one.
    const MOST: usize = 4;
    let names = run_names(design, &layer.runs);
    let piece = &layer.runs[0].piece;
    let is_one_piece = layer.runs.iter().all(|r| r.piece == *piece);
    let short = |name: &String| {
        name.strip_prefix(&format!("{piece}."))
            .unwrap_or(name)
            .to_owned()
    };
    match &names[..] {
        [first, .., last] if is_one_piece && names.len() > MOST => {
            format!(
                "{piece} from {} around to {}, {} edges",
                short(first),
                short(last),
                names.len()
            )
        }
        _ => {
            let edges: Vec<EdgeName> = layer
                .runs
                .iter()
                .map(|r| EdgeName {
                    piece: r.piece.clone(),
                    edge: r.edge.clone(),
                })
                .collect();
            let is_split = names.iter().any(|n| n.contains(" ("));
            if is_split {
                let names: Vec<String> = names.iter().map(|n| edge_told(n)).collect();
                listed(&names)
            } else {
                let told = edges_told(design, &edges);
                told.strip_prefix(WHOLE).unwrap_or(&told).to_owned()
            }
        }
    }
}

/// How a piece lies in a stack of several. Batting and interfacing look the same from both sides.
fn side_told(design: &Design, piece: &str, face: Face) -> &'static str {
    let panel = design.panel_of(piece);
    let material = panel.and_then(|p| design.materials.get(&p.material));
    match face {
        _ if material.is_some_and(|m| m.construction == Construction::Nonwoven) => "",
        Face::Up => " (right side up)",
        Face::Down => " (right side down)",
    }
}

/// How the layers lie on each other.
/// The names of the edges, where one piece is joined to another one along edges of the same names.
fn same_edges(one: &Layer, two: &Layer) -> Option<String> {
    /// More names than this are not read one by one.
    const MOST: usize = 4;
    let names = |layer: &Layer| -> Option<Vec<String>> {
        let first = &layer.runs.first()?.piece;
        let is_plain = |r: &EdgeRun| r.piece == *first && r.start <= 0.0 && r.end >= 1.0;
        let is_plain = layer.runs.iter().all(is_plain);
        is_plain.then(|| layer.runs.iter().map(|r| r.edge.clone()).collect())
    };
    let (own, other) = (names(one)?, names(two)?);
    (own == other && own.len() > 1).then(|| match &own[..] {
        [first, .., last] if own.len() > MOST => {
            format!("{} edges, from {first} around to {last}", own.len())
        }
        _ => listed(&own),
    })
}

fn lay(design: &Design, seam: &Seam) -> String {
    let layer = |layer: &Layer| match seam.title {
        Some(_) => layer_pieces(layer),
        None => layer_name(design, layer),
    };
    let layers: Vec<String> = seam.layers.iter().map(layer).collect();
    if let ([one, two], None) = (&seam.layers[..], &seam.title)
        && let Some(edges) = same_edges(one, two)
        && seam.zip.is_none()
        && seam.kind != SeamKind::Lapped
    {
        let sides = match (one.face, two.face) {
            _ if seam.kind == SeamKind::French => "",
            (Face::Up, Face::Down) => ", right sides together",
            (Face::Down, Face::Up) => ", wrong sides together",
            _ => ", with the same side up",
        };
        return format!(
            "{} to {} along {edges}{sides}",
            layer_pieces(one),
            layer_pieces(two)
        );
    }
    let faces: Vec<Face> = seam.layers.iter().map(|l| l.face).collect();
    if let Some(HeldZip { zipper, side }) = &seam.zip {
        let side_up = |face: Face| match face {
            Face::Up => "right side up",
            Face::Down => "right side down",
        };
        let named = layers.iter().zip(&faces);
        let mut stack: Vec<String> = named
            .map(|(name, face)| format!("{name} ({})", side_up(*face)))
            .collect();
        let zip = format!("{zipper}.{} (right side down)", side.name());
        stack.insert(1, zip);
        return format!("stack from the bottom {}", stack.join(", then "));
    }
    match faces[..] {
        _ if seam.kind == SeamKind::Lapped => {
            let overlap = seam.layers.iter().take(2).map(|l| l.allowance_mm).sum();
            let is_up = faces.iter().all(|f| *f == Face::Up);
            let side = if is_up { ", right sides up" } else { "" };
            format!(
                "lay {}{side}, overlapping by {}",
                layers.join(" under "),
                length(overlap)
            )
        }
        // A French seam changes sides on the way, and says so itself.
        [Face::Up, Face::Down] if seam.kind == SeamKind::French => layers.join(" to "),
        [Face::Up, Face::Down] => format!("{}, right sides together", layers.join(" to ")),
        [Face::Up, Face::Up] => format!("{}, both right sides up", layers.join(" to ")),
        [Face::Down, Face::Up] => format!("{}, wrong sides together", layers.join(" to ")),
        _ => {
            let side = |layer: &Layer| side_told(design, &layer.runs[0].piece, layer.face);
            let stack = layers
                .iter()
                .zip(&seam.layers)
                .map(|(name, l)| format!("{name}{}", side(l)));
            format!(
                "stack from the bottom {}",
                stack.collect::<Vec<_>>().join(", then ")
            )
        }
    }
}

/// Which layers are seen after turning, where more than one lies on the same side.
fn sides_after_turning(design: &Design, seam: &Seam) -> Option<String> {
    let layers = fabric_layers(design, seam);
    let between = layers
        .windows(2)
        .position(|w| [w[0].1.face, w[1].1.face] == [Face::Up, Face::Down])?;
    let name = |i: usize| layers[i].1.runs[0].piece.as_str();
    let mut parts = Vec::new();
    // A band that is folded double lies on itself.
    if between > 0 && name(between) != name(between - 1) {
        parts.push(format!(
            "{} lies on the outside of {}",
            name(between),
            name(between - 1)
        ));
    }
    if between + 2 < layers.len() && name(between + 1) != name(between + 2) {
        parts.push(format!(
            "{} lies on the outside of {}",
            name(between + 1),
            name(between + 2)
        ));
    }
    (!parts.is_empty()).then(|| format!("Once turned, {}", parts.join(", and ")))
}

/// What to do with the zip that a seam holds, and with those that it crosses.
fn at_zips(design: &Design, name: &str, seam: &Seam) -> Vec<String> {
    let held = seam.zip.iter().map(|HeldZip { zipper, .. }| {
        format!(
            "Let {zipper} stick out at both ends, with its slider beyond the fabric, and use a zip foot"
        )
    });
    let crossed = zips_crossed(design, name).into_iter().map(|(zipper, at)| {
        let place = match at {
            [true, true] => "both ends",
            [true, false] => "its start",
            _ => "its end",
        };
        format!(
            "At {place} it crosses {zipper}: fold the zip in half there with its teeth toward the lining, sew over it slowly, and cut off what sticks out"
        )
    });
    held.chain(crossed).collect()
}

fn sew(design: &Design, name: &str, letter: &str, seam: &Seam) -> String {
    if seam.kind == SeamKind::Dart {
        return sew_dart(design, name, letter, seam);
    }
    let mut widths: Vec<String> = seam.layers.iter().map(|l| length(l.allowance_mm)).collect();
    widths.dedup();
    let width = widths.join(" and ");
    let total = layer_lengths(design, seam)
        .first()
        .map_or(0.0, |l| l.first_mm);
    let is_edge_bound = seam.is_edge_bound();
    let what = lay(design, seam);
    let how = match seam.kind {
        SeamKind::French => format!(
            "as a French seam. Sew with wrong sides together, trim, turn, and sew again with right sides together. The two rows take up {width} in all"
        ),
        SeamKind::FlatFelled => format!(
            "{width} allowance. Trim one allowance, fold the other around it, and stitch it down"
        ),
        SeamKind::Lapped => "and stitch where the sewing lines meet".to_owned(),
        SeamKind::Bound if is_edge_bound => format!(
            "with their cut edges even. Bind all layers together in one go: {} of binding, and about 5 cm more to join its ends",
            rounded(total)
        ),
        SeamKind::Bound => format!("{width} allowance. Bind the edges of the allowance together"),
        _ => format!("{width} allowance"),
    };
    let mut sentences = vec![format!(
        "Sew seam {letter} ({}): {what}, {how}",
        told(design, name)
    )];
    for LayerLength {
        layer,
        actual_mm,
        first_mm,
        ..
    } in layer_lengths(design, seam)
    {
        let verb = match seam.layers[layer].ease_ratio - 1.0 {
            // About as much as can be eased in without folds that show.
            e if e > 0.1 => "Gather",
            e if e > 0.0 => "Ease",
            e if e < 0.0 => "Stretch",
            _ => continue,
        };
        sentences.push(format!(
            "{verb} {} of {} to {}",
            rounded(actual_mm),
            layer_name(design, &seam.layers[layer]),
            rounded(first_mm)
        ));
    }
    sentences.extend(at_zips(design, name, seam));
    sentences.extend(caught(design, seam, total));
    if let Some((start, end)) = seam.opening {
        sentences.push(gap(design, seam, total, start, end));
        if let Some(why) = &seam.open_for {
            let before = match seam.kind {
                SeamKind::French | SeamKind::FlatFelled => {
                    "clip into the allowance at both ends of the gap, "
                }
                _ => "",
            };
            sentences.push(format!(
                "It stays open for {why}: {before}press the allowance back there, and stitch around the gap"
            ));
        }
    }
    sentences.extend(sides_after_turning(design, seam));
    sentences.extend(at_dots(design, name, seam));
    let bends = bends(design, seam);
    if !is_edge_bound {
        if !bends.around_corners.is_empty() {
            sentences.push(format!(
                "Clip into the allowance of {} at the corners, and turn the work there with the needle down",
                bends.around_corners.join(" and ")
            ));
        }
        if !bends.joined_at_corners.is_empty() {
            let joints = bends.joined_at_corners.iter();
            let joints: Vec<String> = joints.map(|[a, b]| format!("{a} and {b}")).collect();
            sentences.push(format!(
                "At the corners, open the seam between {} up to the line of this one, so that its allowance spreads",
                joints.join(", and between ")
            ));
        }
        if bends.is_curved {
            sentences.push("Clip the allowance along the curves".to_owned());
        }
    }
    sentences.join(". ")
}

/// Where the seam must not run on into the allowance.
fn at_dots(design: &Design, name: &str, seam: &Seam) -> Option<String> {
    let ends = stops(design).get(name).copied()?;
    let place = |is_last| origin(design, seam, is_last);
    Some(match ends {
        [true, true] => {
            "Start and stop at the dots, on the sewing line, and secure both ends there".to_owned()
        }
        [true, false] => format!(
            "Start at the dot at {}, on the sewing line, and secure the seam there",
            place(false)
        ),
        _ => format!(
            "Stop at the dot at {}, on the sewing line, and secure the seam there",
            place(true)
        ),
    })
}

/// An end of a seam in words.
fn origin(design: &Design, seam: &Seam, is_last: bool) -> String {
    match seam_ends(design, seam) {
        Some(ends) => {
            let end = &ends[usize::from(is_last)];
            if end.is_at_corner {
                format!("the {} end of {}", end.side, edge_told(&end.edge))
            } else {
                format!(
                    "the notch on {} where the seam starts",
                    edge_told(&end.edge)
                )
            }
        }
        None => "the start of the seam".to_owned(),
    }
}

/// Where a seam stays open.
fn gap(design: &Design, seam: &Seam, total: f64, start: f64, end: f64) -> String {
    let (from, to, end) = nearer_end(design, seam, total, start, end);
    let origin = &end.told;
    // Patterns in several sizes have no sewing line to measure from, and behind a hem the cut edge is
    // far away.
    let beyond = end.beyond_mm;
    let is_told = beyond > 0.5 && (design.sizes.is_some() || beyond > FAR_MM);
    let along = if end.is_whole_seam && seam.layers[0].runs.len() > 1 {
        ", measured along the seam"
    } else {
        ""
    };
    if from < 0.5 {
        let cut = if is_told {
            format!(", which is {} from the cut edge", rounded(to + beyond))
        } else {
            String::new()
        };
        return format!(
            "Leave it open for the first {} from {origin}{along}{cut}",
            rounded(to)
        );
    }
    let cut = if is_told {
        format!(
            ", which is {} and {} from the cut edge",
            rounded(from + beyond),
            rounded(to + beyond)
        )
    } else {
        String::new()
    };
    format!(
        "Leave it open between the notches at {} and {} from {origin}{along}{cut}",
        rounded(from),
        rounded(to)
    )
}

/// An end from which something is measured.
struct From {
    told: String,
    /// What is cut beyond it.
    beyond_mm: f64,
    /// It is an end of the seam, and what is measured can go on over a corner.
    is_whole_seam: bool,
}

/// What is cut beyond the sewing line, when it is more than an ordinary allowance.
const FAR_MM: f64 = 18.0;

/// A part of a seam in millimeters from the nearer end of its edge, and that end in words. A part that
/// goes on over a corner is measured from the nearer end of the seam.
fn nearer_end(design: &Design, seam: &Seam, total: f64, start: f64, end: f64) -> (f64, f64, From) {
    let edge = edge_around(design, seam, start)
        .filter(|([_, stop], ends)| end <= stop + 1e-9 && ends.iter().all(|e| e.is_at_corner));
    let [first, last] = edge.as_ref().map_or([0.0, 1.0], |(range, _)| *range);
    let is_from_end = last - end < start - first;
    let (from, to) = if is_from_end {
        (last - end, last - start)
    } else {
        (start - first, end - first)
    };
    let is_whole_seam = edge.is_none();
    let ends = edge
        .map(|(_, ends)| ends)
        .or_else(|| seam_ends(design, seam));
    let end = ends.as_ref().map(|ends| &ends[usize::from(is_from_end)]);
    let origin = From {
        told: match end {
            Some(end) if !is_whole_seam => {
                format!("the {} end of {}", end.side, edge_told(&end.edge))
            }
            _ => origin(design, seam, is_from_end),
        },
        beyond_mm: end.map_or(0.0, |end| end.beyond_mm),
        is_whole_seam,
    };
    (from * total, to * total, origin)
}

/// The straps that lie between the layers.
fn caught(design: &Design, seam: &Seam, total: f64) -> Vec<String> {
    let mut ends = Vec::new();
    for (i, caught) in seam.caught.iter().enumerate() {
        let is_partner = |other: &Caught| {
            other.trim == caught.trim && (other.at - caught.at).abs() * total < 1.0
        };
        if seam.caught[..i].iter().any(is_partner) {
            continue;
        }
        let what = if seam.caught[i + 1..].iter().any(is_partner) {
            format!("both ends of {}, folded in half as a loop,", caught.trim)
        } else {
            format!("the {} of {}", caught.end.edge(), caught.trim)
        };
        let (at, _, origin) = nearer_end(design, seam, total, caught.at, caught.at);
        ends.push((what, rounded(at), origin.told));
    }
    let layers = fabric_layers(design, seam);
    let name = |(_, layer): &(usize, &Layer)| layer_pieces(layer);
    let (place, lies) = if seam.is_edge_bound() {
        // Under the binding, on the side that is up.
        (layers.last().map(|l| format!("on {}", name(l))), "inward")
    } else {
        let pair = layers
            .windows(2)
            .find(|w| [w[0].1.face, w[1].1.face] == [Face::Up, Face::Down]);
        let pair = pair.or_else(|| layers.windows(2).next());
        (
            pair.map(|w| format!("between {} and {}", name(&w[0]), name(&w[1]))),
            "inward",
        )
    };
    let place = place.unwrap_or_else(|| "between the layers".to_owned());
    let mut out = match &ends[..] {
        [] => return Vec::new(),
        [(what, at, origin)] => vec![format!(
            "Catch {what} {place}, with its middle {at} from {origin} and the rest of it lying {lies}"
        )],
        _ => {
            let each = ends.iter().map(|(what, at, origin)| {
                format!("{} at {at} from {origin}", what.trim_end_matches(','))
            });
            vec![format!(
                "Catch these {place}, each with its middle at its place and the rest of it lying {lies}: {}",
                each.collect::<Vec<_>>().join("; ")
            )]
        }
    };
    if seam.is_edge_bound() {
        let (it, them) = if ends.len() > 1 {
            ("each", "it")
        } else {
            ("it", "it")
        };
        out.push(format!(
            "Once bound, fold {it} outward and stitch {them} to the binding"
        ));
    }
    out
}

/// A length to measure with a tape, in whole millimeters.
pub(crate) fn rounded(value: f64) -> String {
    format!("{value:.0} mm")
}

fn target(design: &Design, letters: &BTreeMap<String, String>, on: &Target) -> String {
    match on {
        Target::Seam { seam } => seam_label(design, letters, seam),
        Target::Edges { edges } => edges_told(design, edges),
        Target::Piece { piece } => piece.clone(),
    }
}

/// Room to turn a strap through.
const GAP_MM: f64 = 80.0;

/// How a strap is made of its strip.
fn make(trim: &Trim, name: &str) -> String {
    let Made::Fabric {
        fold,
        closed,
        allowance_mm,
    } = &trim.made
    else {
        return format!("Take {name}");
    };
    let width = length(trim.width_mm);
    if *fold == StripFold::InFour {
        let ends = match closed {
            [true, true] => "fold 10 mm in at both ends, ",
            [true, false] => "fold 10 mm in at the start, ",
            [false, true] => "fold 10 mm in at the end, ",
            [false, false] => "",
        };
        return format!(
            "Make {name}: {ends}press both long edges to the middle with wrong sides together, fold the strip in half along the middle, and stitch along both long sides. It is {width} wide then"
        );
    }
    let gap = rounded(GAP_MM.min(trim.length_mm / 2.0));
    let gap = format!(
        ". Leave a gap of {gap} in the long side to turn it through, and sew the gap shut afterward"
    );
    let (ends, gap) = match closed {
        [true, true] => (" and both ends", gap.as_str()),
        [false, false] => ("", ""),
        _ => (" and the closed end", ""),
    };
    format!(
        "Make {name}: fold the strip in half along its length with right sides together, and sew the long side{ends} with {} allowance{gap}. Trim the corners, turn it right side out, and press. It is {width} wide then",
        length(*allowance_mm)
    )
}

fn make_bow(name: &str, bow: &Bow) -> String {
    let Bow { loops, knot, .. } = bow;
    let tails = bow.tails.as_ref().map_or(String::new(), |tails| {
        format!("Fold {tails} at its middle and lay it behind the loops. ")
    });
    format!(
        "Make {name}: bring the ends of {loops} to its middle, one 20 mm over the other, and stitch through all layers there. Gather the middle by hand to about a third of its height. {tails}Wrap {knot} around the middle, and sew its ends together at the back. The bow is {} wide and {} high then",
        length(bow.width_mm),
        length(bow.height_mm)
    )
}

/// The work that a step turns or stuffs. Its pieces are named when there is other work.
fn work(design: &Design, step: usize) -> String {
    /// More names than this are hard to follow.
    const NAMED: usize = 4;
    let pieces = worked_on(design, step);
    let all = design.pieces.keys().filter(|p| !design.is_strap(p)).count();
    if pieces.is_empty() || pieces.len() == all {
        "the work".to_owned()
    } else if pieces.len() > NAMED {
        format!("the part with {}", pieces[0])
    } else {
        pieces.join(" + ")
    }
}

/// What a step does with straps, bows, cords, and stuffing. `None` for other steps.
fn trim_step(design: &Design, letters: &BTreeMap<String, String>, i: usize) -> Option<String> {
    Some(match &design.steps[i].operation {
        Operation::Make { trim } => make(&design.trims[trim], trim),
        Operation::MakeBow { bow } => make_bow(bow, &design.bows[bow]),
        Operation::Attach { what, piece, mark } => {
            let what = match what {
                Attached::Trim { trim, end: None } => trim.clone(),
                Attached::Trim {
                    trim,
                    end: Some(end),
                } => format!("the {} of {trim}", end.edge()),
                Attached::Bow { bow } => bow.clone(),
                Attached::Form { piece: form, edges } => {
                    let mut names: Vec<&str> = edges.iter().map(|e| e.piece.as_str()).collect();
                    names.dedup();
                    let form = if names.is_empty() {
                        form.clone()
                    } else {
                        names.join(" + ")
                    };
                    let end = if edges.is_empty() {
                        String::new()
                    } else {
                        let names = edge_names(design, edges).join(" + ");
                        format!(" with the allowance of {names} turned under,")
                    };
                    return Some(format!(
                        "Sew {form} onto {piece} at the mark \"{mark}\" by hand,{end} all around with a ladder stitch and strong thread"
                    ));
                }
            };
            if strap_on_line(design, &design.steps[i].operation).is_some() {
                return Some(format!(
                    "Stitch {what} onto {piece} along the mark \"{mark}\", close to its edges, with its middle on the line"
                ));
            }
            let how = if matches!(
                &design.steps[i].operation,
                Operation::Attach {
                    what: Attached::Trim { .. },
                    ..
                }
            ) {
                ", on its right side: a square of stitches through all layers, with a cross in it"
            } else {
                ""
            };
            format!("Stitch {what} onto {piece} at the mark \"{mark}\"{how}")
        }
        Operation::Thread { trim, through } => {
            let name = edges_told(design, through);
            let (tunnel, trim_mm) = (
                tunnel_length_mm(design, through),
                design.trims[trim].length_mm,
            );
            let gathers = if trim_mm < tunnel {
                format!(
                    ", which gathers {} to {}",
                    rounded(tunnel),
                    rounded(trim_mm)
                )
            } else {
                String::new()
            };
            let is_elastic = matches!(
                design.trims[trim].made,
                Made::Bought {
                    kind: BoughtKind::Elastic,
                    ..
                }
            );
            let cut = if is_elastic {
                format!("Cut {trim} {} long. ", rounded(trim_mm + LAP_MM))
            } else {
                String::new()
            };
            format!("{cut}Pull {trim} through the hem of {name}{gathers}")
        }
        Operation::Stuff { through, .. } => {
            let how_much = stuffing(design, i).map_or(String::new(), |(name, grams, liters)| {
                let much = grams.map_or_else(
                    || format!("{} liters", about(liters)),
                    |grams| format!("{} g", about(grams)),
                );
                format!(" with {name}, about {much}")
            });
            format!(
                "Stuff {} through {}{how_much}",
                work(design, i),
                target(design, letters, through)
            )
        }
        Operation::InsertPad { what, through, .. } => format!(
            "Push the {what} into {} through {}",
            work(design, i),
            target(design, letters, through)
        ),
        _ => return None,
    })
}

fn stack(design: &Design, step: usize) -> String {
    let layers = stack_layers(design, step);
    let named = layers.iter().map(|layer| {
        let side = layer.side.map(|side| side_told(design, layer.piece, side));
        format!("{}{}", layer.piece, side.unwrap_or_default())
    });
    let named = named.collect::<Vec<_>>().join(", ");
    let Operation::Stack {
        bare_for: Some(bare_for),
        ..
    } = &design.steps[step].operation
    else {
        return format!(
            "Lay on each other, from the bottom: {named}. Baste or quilt them together"
        );
    };
    let bare = left_bare(design, &layers).into_iter().map(|(host, gaps)| {
        let sides = bare_sides(gaps).into_iter();
        let sides = sides.map(|(side, mm)| format!("{} at the {side}", length(mm)));
        (host, sides.collect::<Vec<_>>().join(", "))
    });
    let bare = bare.filter(|(_, sides)| !sides.is_empty());
    let bare: Vec<String> = bare
        .map(|(host, sides)| format!(" ({sides} of {host} as it is drawn)"))
        .collect();
    format!(
        "Lay on each other, from the bottom: {named}. Leave room for {bare_for}{}. Baste or quilt them together",
        bare.join("")
    )
}

fn step(design: &Design, letters: &BTreeMap<String, String>, i: usize) -> String {
    match &design.steps[i].operation {
        Operation::Sew { seam } if design.seams[seam].kind == SeamKind::Pleat => fold_pleat(
            design,
            seam,
            &letters[seam],
            &design.seams[seam],
            is_folded_late(design, i),
        ),
        Operation::Sew { seam } => {
            let before = nesting(design, i).map_or(String::new(), |parts| nest(&parts) + ". ");
            before + &sew(design, seam, &letters[seam], &design.seams[seam])
        }
        Operation::Close { seam } => {
            format!(
                "Sew the opening of {} shut by hand, or close to the edge",
                seam_label(design, letters, seam)
            )
        }
        Operation::Turn { through } => format!(
            "{}Turn {} right side out through {}",
            sewn_twice(design, i),
            work(design, i),
            target(design, letters, through)
        ),
        Operation::SewOn {
            piece, onto, edges, ..
        } => format!(
            "Lay {piece} on {onto}, right side up, where its lines are on the pattern, and topstitch along {}, close to the edge",
            edges_told(design, edges)
        ),
        Operation::Stack { .. } => stack(design, i),
        Operation::Insert { .. } => {
            insertion(design, i).map_or(String::new(), |parts| nest(&parts))
        }
        Operation::Zip { seam, what } => {
            let definition = &design.seams[seam];
            let total = layer_lengths(design, definition)
                .first()
                .map_or(0.0, |l| l.first_mm);
            let (from, to) = definition.opening.unwrap_or_default();
            format!(
                "Sew the {what} into the opening of {}, which is {} long. Leave it partly open while the work still has to be turned",
                seam_label(design, letters, seam),
                rounded((to - from) * total)
            )
        }
        Operation::OpenZip { zipper } => format!(
            "Open {zipper} halfway, because the work is turned through it. Hold its open end together with a few stitches"
        ),
        Operation::Press {
            target: Target::Seam { seam },
        } if design.seams[seam].zip.is_some() => format!(
            "Press {}: fold the fabric and the lining away from the zip, with their wrong sides together, and keep the iron off the teeth",
            seam_label(design, letters, seam)
        ),
        Operation::Press { target: on } => format!("Press {}", target(design, letters, on)),
        Operation::Topstitch { target: on } => {
            format!("Topstitch {}", target(design, letters, on))
        }
        Operation::Fuse { piece, onto } => format!("Fuse {piece} to the wrong side of {onto}"),
        Operation::StitchLine { piece, marks } => {
            let line = if marks.len() == 1 { "line" } else { "lines" };
            let names: Vec<String> = marks.iter().map(|m| format!("\"{m}\"")).collect();
            format!(
                "Stitch along the {line} {} of {piece}, through all layers",
                listed(&names)
            )
        }
        Operation::Embroider {
            what,
            piece,
            at,
            thread,
        } => {
            let marks = design.panel_of(piece).into_iter().flat_map(|p| &p.marks);
            let mut named = marks.filter(|(_, mark)| mark[..] == [*at]);
            let place = named.next().map_or(what, |(name, _)| name);
            format!("Embroider {what} on {piece} with {thread}, at the mark \"{place}\"")
        }
        Operation::Finish { edges } => finish(design, i, edges),
        _ => String::new(),
    }
}

/// What each letter on the patterns stands for, and the step that sews it, in one text.
pub(crate) fn seam_key(design: &Design) -> Vec<String> {
    let letters = seam_letters(design);
    let steps = design.steps.iter().enumerate();
    let sewn = steps.filter_map(|(i, step)| match &step.operation {
        Operation::Sew { seam } => {
            let letter = letters.get(seam)?;
            Some(format!("{letter} {} (step {})", told(design, seam), i + 1))
        }
        _ => None,
    });
    let sewn: Vec<String> = sewn.collect();
    if sewn.is_empty() {
        Vec::new()
    } else {
        vec![sewn.join("; ")]
    }
}

/// How the edges are finished that a step works in one go.
fn finish(design: &Design, i: usize, edges: &[EdgeName]) -> String {
    let name = edges_told(design, edges);
    let finish = |e: &EdgeName| design.pieces[&e.piece].finishes.get(&e.edge);
    match edges.first().and_then(finish) {
        Some(Finish::Hem { depth_mm, folds }) => {
            let times = match folds {
                1 => "once".to_owned(),
                2 => "twice".to_owned(),
                n => format!("{n} times"),
            };
            let depth = length(*depth_mm);
            match stitched_down(design, i) {
                Some(later) => format!(
                    "Fold {depth} to the wrong side {times} at {name}, and press. Step {} stitches it down",
                    later + 1
                ),
                None => format!(
                    "Hem {name}: fold {depth} to the wrong side {times}, and stitch{}",
                    pulled_through(design, i, edges)
                ),
            }
        }
        Some(Finish::Serged { .. }) => format!("Serge {name}"),
        Some(Finish::Bound) => {
            let total = rounded(bound_length_mm(design, edges));
            let is_curved = edges.iter().any(|e| {
                let panel = design.panel_of(&e.piece);
                let edge = panel.and_then(|p| p.edges.get(&e.edge));
                edge.is_some_and(|e| !matches!(e.curve, Curve::Line))
            });
            let bias = if is_curved {
                ". Around a curve it has to be cut on the bias"
            } else {
                ""
            };
            format!(
                "Bind {name} in one go: {total} of binding, and some more to join or finish its ends. Open it, sew it on right sides together along its first fold, fold it around the edge, and stitch it down on the other side{bias}"
            )
        }
        _ => format!("Leave {name} as cut"),
    }
}

/// How one part of the work goes into another one.
fn nest(parts: &Nesting) -> String {
    /// More names than this are hard to follow.
    const NAMED: usize = 3;
    let name = |pieces: &[&str]| match pieces {
        [first, ..] if pieces.len() > NAMED => format!("the part with {first}"),
        _ => pieces.join(" + "),
    };
    let (inner, outer) = (name(&parts.inner), name(&parts.outer));
    let meeting = parts.meeting.map_or("", Meeting::told);
    let comma = if meeting.is_empty() { "" } else { ", " };
    if parts.needs_turn {
        format!("Turn {inner} right side out and put it into {outer}{comma}{meeting}")
    } else if parts.is_joined {
        format!("Push {inner} into {outer}{comma}{meeting}")
    } else {
        format!("Put {inner} into {outer}{comma}{meeting}")
    }
}

/// The filling of a toy must stay in when a seam is pulled at.
fn sewn_twice(design: &Design, step: usize) -> &'static str {
    let is_for_a_small_child = design.for_age_years.is_some_and(|years| years < 3.0);
    let mut later = design.steps.iter().skip(step);
    let is_stuffed = later.any(|s| matches!(s.operation, Operation::Stuff { .. }));
    if is_for_a_small_child && is_stuffed {
        "Sew its seams a second time with small stitches, so that a child cannot get at the filling. "
    } else {
        ""
    }
}

/// What is left to do with an elastic once it is in its hem.
fn fasten(design: &Design, operation: &Operation) -> String {
    let Operation::Thread { trim, through } = operation else {
        return String::new();
    };
    let made = &design.trims[trim].made;
    if !matches!(
        made,
        Made::Bought {
            kind: BoughtKind::Elastic,
            ..
        }
    ) {
        String::new()
    } else if is_tunnel_closed(design, through) {
        format!(
            " Lay its ends {} over each other, sew them together, and sew the way in shut.",
            length(LAP_MM)
        )
    } else {
        " Stitch both ends down at the ends of the hem.".to_owned()
    }
}

/// What later steps pull through a hem, so that the way in is not sewn shut.
fn pulled_through(design: &Design, step: usize, hem: &[EdgeName]) -> String {
    let later = design.steps.iter().enumerate().skip(step + 1);
    let threads = later.filter_map(|(i, s)| match &s.operation {
        Operation::Thread { trim, through } if through.iter().any(|e| hem.contains(e)) => {
            let note = s.note.as_ref().map(|n| n.trim_end_matches('.'));
            let how = note.map_or(String::new(), |n| format!(", {n}"));
            Some(format!(". Step {} pulls {trim} through it{how}", i + 1))
        }
        _ => None,
    });
    threads.collect()
}

pub(crate) fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// One sentence for each step. The design must have no structure errors.
#[must_use]
pub fn instructions(design: &Design) -> Vec<String> {
    let letters = seam_letters(design);
    let describe = |i| trim_step(design, &letters, i).unwrap_or_else(|| step(design, &letters, i));
    let line = |(i, step): (usize, &Step)| {
        let (text, note) = (describe(i), &step.note);
        let after = fasten(design, &step.operation);
        let note = note.as_ref().map(|n| n.trim_end_matches('.').to_owned());
        match note {
            Some(note) if text.is_empty() => format!("{note}."),
            Some(note) => format!("{text}. {}.{after}", capitalized(&note)),
            None => format!("{text}.{after}"),
        }
    };
    design.steps.iter().enumerate().map(line).collect()
}
