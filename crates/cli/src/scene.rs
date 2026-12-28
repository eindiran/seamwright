//! A design as Blender needs it: the pieces as rings of points, what each seam brings together, and
//! the steps with their text and their rating.

use std::collections::{BTreeMap, BTreeSet};

use seamwright_kernel::{
    Ring, StackLayer, insertion, is_batting, obstacles, rings, seam_letters, stack_layers,
    stitched_down,
};
use seamwright_model::{
    Construction, Dart, Design, Ease, EdgeName, Face, Finish, Machine, Operation, Panel, Point,
    Seam, Trim,
};
use serde::Serialize;

use crate::describe::instructions;

#[derive(Debug, Serialize)]
pub struct Scene<'a> {
    name: &'a str,
    /// The distance between points inside the pieces.
    step_mm: f64,
    pieces: Vec<ScenePiece<'a>>,
    /// The fabrics whose color is given.
    colors: BTreeMap<&'a str, [u8; 3]>,
    seams: BTreeMap<String, SceneSeam<'a>>,
    trims: &'a BTreeMap<String, Trim>,
    bows: &'a BTreeMap<String, seamwright_model::Bow>,
    steps: Vec<SceneStep<'a>>,
    on_top: &'a [EdgeName],
}

#[derive(Debug, Serialize)]
struct ScenePiece<'a> {
    piece: String,
    points: Vec<Point>,
    /// For the line from each point to the next one: its edge, and the fabric outside it.
    edges: Vec<String>,
    allowance_mm: Vec<f64>,
    fabric: &'a str,
    /// Batting and the like, which nobody sees once the work is closed.
    is_filling: bool,
    /// Batting that seams hold. It lies on the fabric beside it, and does not make the form.
    is_batting: bool,
    /// A strip that a strap is made from.
    is_strap: bool,
    finishes: &'a BTreeMap<String, Finish>,
    /// Lines that the piece is folded along: those of its pleats.
    creases: Vec<[Point; 2]>,
    /// Seen from the right side, like the ring.
    marks: BTreeMap<&'a str, Vec<Point>>,
}

#[derive(Debug, Serialize)]
struct SceneSeam<'a> {
    /// For each place along the seam, a piece and a point of it for each layer.
    places: Vec<Vec<(usize, usize)>>,
    /// Where each place is, as a fraction of the seam.
    at: Vec<f64>,
    letter: Option<String>,
    #[serde(flatten)]
    seam: &'a Seam,
}

#[derive(Debug, Serialize)]
struct SceneStep<'a> {
    text: String,
    ease: Ease,
    reason: Option<String>,
    operation: &'a Operation,
    /// For a patch: its ring where it lies on the other piece. For embroidery: its place.
    lies: Option<Vec<Point>>,
    /// For pieces that are laid on each other: how each lies, from the bottom.
    layers: Vec<SceneLayer<'a>>,
    /// The pieces that go into others.
    inner: Vec<&'a str>,
    /// A hem that is not stitched yet.
    is_pressed: bool,
}

#[derive(Debug, Serialize)]
struct SceneLayer<'a> {
    piece: &'a str,
    side: Option<Face>,
    /// For a loose layer: the piece that it moves with, and its ring where it lies on that.
    on: Option<(&'a str, Vec<Point>)>,
}

/// Whether a piece disappears inside the work, such as batting or interfacing. Felt can be a patch, or
/// stand out of a seam.
fn is_filling(design: &Design, piece: &str) -> bool {
    let Some(panel) = design.panel_of(piece) else {
        return false;
    };
    if design.materials[&panel.material].construction != Construction::Nonwoven {
        return false;
    }
    let is_laid_in = design.steps.iter().any(|step| match &step.operation {
        Operation::Stack { pieces, .. } => pieces.iter().any(|p| p == piece),
        Operation::Fuse { piece: fused, .. } => fused == piece,
        _ => false,
    });
    let between = design.seams.values().flat_map(|seam| {
        let count = seam.layers.len();
        seam.layers.iter().take(count.saturating_sub(1)).skip(1)
    });
    let held: BTreeSet<&str> = between
        .flat_map(|layer| &layer.runs)
        .filter(|run| run.piece == piece)
        .map(|run| run.edge.as_str())
        .collect();
    is_laid_in
        || is_batting(design, piece)
        || panel
            .outline
            .iter()
            .all(|edge| held.contains(edge.as_str()))
}

/// What the film says to each step. The picture shows which edges a seam joins, so a long text names
/// only the pieces.
fn captions(design: &Design) -> Vec<String> {
    /// Three lines of the caption.
    const LONG: usize = 240;
    let mut brief = design.clone();
    for (name, seam) in &mut brief.seams {
        seam.title.get_or_insert_with(|| name.clone());
    }
    let texts = instructions(design).into_iter().zip(instructions(&brief));
    let choose = |(full, brief): (String, String)| {
        if full.chars().count() > LONG {
            brief
        } else {
            full
        }
    };
    texts.map(choose).collect()
}

/// The design must have no errors.
#[must_use]
pub fn scene<'a>(design: &'a Design, machine: &Machine) -> Scene<'a> {
    let step_mm = step(design);
    let (rings, mut points) = rings(design, step_mm);
    let found = obstacles(design, machine);
    let letters = seam_letters(design);
    let steps = design.steps.iter().zip(captions(design)).enumerate();
    let steps = steps.map(|(i, (step, text))| {
        let here = found.iter().filter(|o| o.step == i);
        let worst = here.max_by_key(|o| o.ease);
        SceneStep {
            text,
            ease: worst.map_or(Ease::Natural, |o| o.ease),
            reason: worst.map(|o| o.reason.clone()),
            operation: &step.operation,
            lies: match &step.operation {
                Operation::Embroider { piece, at, .. } => {
                    Some(vec![flipped(*at, design.pieces[piece].mirrored)])
                }
                operation => lies(design, &rings, operation),
            },
            layers: layers(design, &rings, i),
            is_pressed: stitched_down(design, i).is_some(),
            inner: insertion(design, i).map_or(Vec::new(), |parts| parts.inner),
        }
    });
    let steps = steps.collect();
    let seams = design.seams.iter().filter_map(|(name, seam)| {
        let points = points.remove(name)?;
        let seam = SceneSeam {
            places: points.places,
            at: points.at,
            letter: letters.get(name).cloned(),
            seam,
        };
        Some((name.clone(), seam))
    });
    let seams = seams.collect();
    let pieces = rings.into_iter().map(|ring| {
        let piece = &design.pieces[&ring.piece];
        let panel = &design.panels[&piece.panel];
        let seen = |p: &Point| flipped(*p, piece.mirrored);
        let marks = panel.marks.iter();
        let marks = marks.map(|(name, at)| (name.as_str(), at.iter().map(seen).collect()));
        ScenePiece {
            fabric: &panel.material,
            is_filling: is_filling(design, &ring.piece),
            is_batting: is_batting(design, &ring.piece),
            is_strap: design.is_strap(&ring.piece),
            marks: marks.collect(),
            creases: creases(panel, seen),
            finishes: &piece.finishes,
            piece: ring.piece,
            points: ring.points,
            edges: ring.edges,
            allowance_mm: ring.allowance_mm,
        }
    });
    let colors = design.materials.iter();
    let colors = colors.filter_map(|(name, m)| Some((name.as_str(), m.color?)));
    Scene {
        name: &design.name,
        step_mm,
        pieces: pieces.collect(),
        seams,
        trims: &design.trims,
        bows: &design.bows,
        steps,
        colors: colors.collect(),
        on_top: &design.on_top,
    }
}

/// The fold and both edges of each pleat that runs across a panel.
fn creases(panel: &Panel, seen: impl Fn(&Point) -> Point) -> Vec<[Point; 2]> {
    let ends = |dart: &Dart| {
        let [first, last] = [0, 1].map(|i| &panel.edges[&dart.legs[i]]);
        [&first.from, &dart.tip, &last.to].map(|name| panel.points[name])
    };
    let across = panel.darts.values().filter_map(|dart| {
        let partner = panel.darts.get(dart.pleat.as_ref()?.partner.as_ref()?)?;
        let (here, there) = (ends(dart), ends(partner));
        // The other end runs the other way around the outline.
        (dart.tip < partner.tip).then_some([0, 1, 2].map(|i| [here[i], there[2 - i]]))
    });
    let lines = across.flatten();
    lines.map(|line| line.map(|p| seen(&p))).collect()
}

fn flipped(p: Point, mirrored: bool) -> Point {
    Point {
        x_mm: if mirrored { -p.x_mm } else { p.x_mm },
        y_mm: p.y_mm,
    }
}

/// Fine enough for the curves of a small piece, and coarse enough for a quick simulation of a large
/// one.
fn step(design: &Design) -> f64 {
    const POINTS: f64 = 2600.0;
    let area = |piece: &seamwright_model::Piece| {
        let points = design.panels[&piece.panel].points.values();
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in points {
            low = [low[0].min(p.x_mm), low[1].min(p.y_mm)];
            high = [high[0].max(p.x_mm), high[1].max(p.y_mm)];
        }
        (high[0] - low[0]) * (high[1] - low[1])
    };
    let pieces = design
        .pieces
        .iter()
        .filter(|(name, _)| !design.is_strap(name));
    let area: f64 = pieces.map(|(_, piece)| area(piece)).sum();
    (area / POINTS).sqrt().clamp(4.0, 30.0)
}

pub(crate) fn lies(design: &Design, rings: &[Ring], operation: &Operation) -> Option<Vec<Point>> {
    let Operation::SewOn {
        piece, onto, at, ..
    } = operation
    else {
        return None;
    };
    lain(design, rings, piece, onto, *at)
}

fn layers<'a>(design: &'a Design, rings: &[Ring], step: usize) -> Vec<SceneLayer<'a>> {
    let layer = |layer: StackLayer<'a>| SceneLayer {
        piece: layer.piece,
        side: layer.side,
        on: layer.on.and_then(|(host, at)| {
            let at = Point {
                x_mm: at.x,
                y_mm: at.y,
            };
            Some((host, lain(design, rings, layer.piece, host, at)?))
        }),
    };
    stack_layers(design, step).into_iter().map(layer).collect()
}

/// The ring of a piece where it lies on another one, with the point (0, 0) of its panel at a place of
/// the other panel.
fn lain(design: &Design, rings: &[Ring], piece: &str, onto: &str, at: Point) -> Option<Vec<Point>> {
    let ring = rings.iter().find(|r| r.piece == *piece)?;
    let (patch, below) = (design.pieces[piece].mirrored, design.pieces[onto].mirrored);
    let place = |p: &Point| {
        let drawn = flipped(*p, patch);
        let on = Point {
            x_mm: drawn.x_mm + at.x_mm,
            y_mm: drawn.y_mm + at.y_mm,
        };
        flipped(on, below)
    };
    Some(ring.points.iter().map(place).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mat with many layers, whose seam has a long text.
    #[test]
    fn a_long_caption_names_pieces_and_no_edges() {
        let source = r#"
cloth = material("cloth", construction = "woven", usable_width = 140 * cm, origin = given_by("test"))
def mat(name):
    return piece(name, panel(name, fabric = cloth,
        points = {"a": (0 * cm, 0 * cm), "b": (9 * cm, 0 * cm), "c": (9 * cm, 9 * cm), "d": (0 * cm, 9 * cm)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}))
front, middle, back = mat("front"), mat("middle"), mat("back")
def edges(p, names):
    return [p.edge(n) for n in names]
seam("around", edges(back, ["bottom", "left", "top"]), layer(edges(middle, ["bottom", "right", "top"]), face = "up"),
     edges(front, ["bottom", "right", "top"]), kind = "bound", allowance = 0 * mm)
finish([front.left, middle.left, back.right], "raw", allowance = 0 * mm)
steps([stack([back, middle, front]), sew("around")])
"#;
        let design = seamwright_lang::evaluate("test.star", source).expect("a design");
        let full = &instructions(&design)[1];
        assert!(
            full.chars().count() > 240 && full.contains("top edges of front"),
            "{full}"
        );
        let [short, long] = &captions(&design)[..] else {
            panic!("two steps");
        };
        assert_eq!(*short, instructions(&design)[0]);
        assert!(
            long.contains("back (right side down), then middle (right side up)"),
            "{long}"
        );
        assert!(!long.contains("edges of front"), "{long}");
    }
}
