//! A whole product, and the checks that need only its names.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    Attached, Bow, Code, Diagnostic, EdgeName, EdgeRun, Filling, HeldZip, Made, Material,
    Operation, Panel, Piece, Purchase, Quantity, Seam, SizeTable, Solution, SourceSpan, Sourced,
    Step, Target, Trim, Unknown, Zipper,
};

/// The version of the JSON form of [`Design`]. It changes when a reader has to change.
pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Equals,
    AtLeast,
    AtMost,
}

/// A condition on the finished product. `actual` and `target` have the same unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Requirement {
    pub name: String,
    pub actual: Quantity,
    pub relation: Relation,
    pub target: Quantity,
    /// How far `actual` may miss, in the same unit.
    pub within: f64,
}

impl Requirement {
    /// How far `actual` is from meeting the condition, with its sign. Zero when it is met with
    /// room to spare.
    #[must_use]
    pub fn miss(&self) -> f64 {
        let excess = self.actual.value - self.target.value;
        match self.relation {
            Relation::Equals => excess,
            Relation::AtLeast => excess.min(0.0),
            Relation::AtMost => excess.max(0.0),
        }
    }

    #[must_use]
    pub fn is_met(&self) -> bool {
        self.miss().abs() <= self.within
    }
}

/// The kinds of item that record where in the design file they were made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Material,
    Panel,
    Piece,
    Seam,
    Trim,
    Zipper,
    Requirement,
    Preference,
    Unknown,
    /// Named by its index in [`Design::steps`].
    Step,
    /// The size table, which has no name.
    Sizes,
}

impl Kind {
    fn key(self, name: &str) -> String {
        let kind = match self {
            Self::Material => "material",
            Self::Panel => "panel",
            Self::Piece => "piece",
            Self::Seam => "seam",
            Self::Trim => "trim",
            Self::Zipper => "zipper",
            Self::Requirement => "requirement",
            Self::Preference => "preference",
            Self::Unknown => "unknown",
            Self::Step => "step",
            Self::Sizes => "sizes",
        };
        format!("{kind}/{name}")
    }
}

fn one() -> usize {
    1
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
fn is_one(count: &usize) -> bool {
    *count == 1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub schema: u32,
    pub name: String,
    /// The youngest child that a toy is for, in years. `None` for a design that is no toy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub for_age_years: Option<f64>,
    /// A child sleeps beside it, such as a cover in its bed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_for_bed: bool,
    /// How many of the finished product are made. The steps are for one of them.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub make: usize,
    /// The edges that are on top of the finished work, for its pictures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_top: Vec<EdgeName>,
    /// `None` for a design in one size.
    pub sizes: Option<SizeTable>,
    pub inputs: BTreeMap<String, Sourced<Quantity>>,
    pub materials: BTreeMap<String, Material>,
    pub panels: BTreeMap<String, Panel>,
    pub pieces: BTreeMap<String, Piece>,
    pub seams: BTreeMap<String, Seam>,
    pub trims: BTreeMap<String, Trim>,
    pub bows: BTreeMap<String, Bow>,
    pub zippers: BTreeMap<String, Zipper>,
    pub fillings: BTreeMap<String, Filling>,
    pub purchases: Vec<Purchase>,
    pub steps: Vec<Step>,
    pub requirements: Vec<Requirement>,
    /// Met as closely as the requirements allow.
    pub preferences: Vec<Requirement>,
    pub unknowns: Vec<Unknown>,
    /// `None` for a design without unknowns.
    pub solution: Option<Solution>,
    /// Where each item was made. Use [`Design::source`] to read it.
    pub sources: BTreeMap<String, SourceSpan>,
}

impl Default for Design {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            name: String::new(),
            for_age_years: None,
            is_for_bed: false,
            make: 1,
            on_top: Vec::new(),
            sizes: None,
            inputs: BTreeMap::new(),
            materials: BTreeMap::new(),
            panels: BTreeMap::new(),
            pieces: BTreeMap::new(),
            seams: BTreeMap::new(),
            trims: BTreeMap::new(),
            bows: BTreeMap::new(),
            zippers: BTreeMap::new(),
            fillings: BTreeMap::new(),
            purchases: Vec::new(),
            steps: Vec::new(),
            requirements: Vec::new(),
            preferences: Vec::new(),
            unknowns: Vec::new(),
            solution: None,
            sources: BTreeMap::new(),
        }
    }
}

impl Design {
    #[must_use]
    pub fn source(&self, kind: Kind, name: &str) -> Option<SourceSpan> {
        self.sources.get(&kind.key(name)).cloned()
    }

    pub fn set_source(&mut self, kind: Kind, name: &str, source: Option<SourceSpan>) {
        if let Some(source) = source {
            self.sources.insert(kind.key(name), source);
        }
    }

    /// True for a piece that is the strip of a strap.
    #[must_use]
    pub fn is_strap(&self, piece: &str) -> bool {
        let trim = self.trims.get(piece);
        trim.is_some_and(|t| matches!(t.made, Made::Fabric { .. }))
    }

    /// The panel that a piece is cut from, when both are defined.
    #[must_use]
    pub fn panel_of(&self, piece: &str) -> Option<&Panel> {
        self.panels.get(&self.pieces.get(piece)?.panel)
    }

    /// Reports names that resolve to nothing, outlines that do not close, and seams whose
    /// runs do not lie on their edges. Every later stage relies on a design with no such
    /// errors.
    #[must_use]
    pub fn structure_errors(&self) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        for (name, panel) in &self.panels {
            let at = self.source(Kind::Panel, name);
            if !self.materials.contains_key(&panel.material) {
                let user = format!("panel \"{name}\"");
                found.push(
                    unknown(&user, "material", &panel.material, self.materials.keys())
                        .at(at.clone()),
                );
            }
            found.extend(
                outline_errors(name, panel)
                    .into_iter()
                    .map(|d| d.at(at.clone())),
            );
        }
        for (name, piece) in &self.pieces {
            let at = self.source(Kind::Piece, name);
            let user = format!("piece \"{name}\"");
            match self.panels.get(&piece.panel) {
                None => {
                    found.push(unknown(&user, "panel", &piece.panel, self.panels.keys()).at(at));
                }
                Some(panel) => {
                    for edge in piece.finishes.keys() {
                        if !panel.edges.contains_key(edge) {
                            found.push(
                                unknown(&user, "edge", edge, panel.edges.keys()).at(at.clone()),
                            );
                        }
                    }
                }
            }
        }
        for (name, seam) in &self.seams {
            let at = self.source(Kind::Seam, name);
            let errors = self.seam_errors(name, seam);
            found.extend(errors.into_iter().map(|d| d.at(at.clone())));
        }
        for (i, step) in self.steps.iter().enumerate() {
            let at = self.source(Kind::Step, &i.to_string());
            let errors = self.step_errors(step);
            found.extend(errors.into_iter().map(|d| d.at(at.clone())));
        }
        found
    }

    fn seam_errors(&self, name: &str, seam: &Seam) -> Vec<Diagnostic> {
        let user = format!("seam \"{name}\"");
        let mut found = Vec::new();
        if seam.layers.len() < 2 || seam.layers.iter().any(|l| l.runs.is_empty()) {
            found.push(Diagnostic::error(
                Code::IncompleteSeam,
                format!("{user} needs at least two layers, each with at least one edge"),
            ));
        }
        for run in seam.layers.iter().flat_map(|l| &l.runs) {
            found.extend(self.edge_error(&user, &run.piece, &run.edge));
            found.extend(run_error(&user, run));
        }
        for caught in &seam.caught {
            found.extend(self.trim_error(&user, &caught.trim));
            if !(0.0..=1.0).contains(&caught.at) {
                found.push(Diagnostic::error(
                    Code::TrimPlace,
                    format!("{user} catches \"{}\" past one of its ends", caught.trim),
                ));
            }
        }
        if let Some(HeldZip { zipper, .. }) = &seam.zip {
            found.extend(self.zipper_error(&user, zipper));
        }
        if let Some((start, end)) = seam.opening
            && !(0.0 <= start && start < end && end <= 1.0)
        {
            found.push(bad_fractions(format!(
                "{user} has an opening from {start} to {end}"
            )));
        }
        found
    }

    fn step_errors(&self, step: &Step) -> Option<Diagnostic> {
        let target = |target: &Target| match target {
            Target::Seam { seam } => self.seam_error(seam),
            Target::Edges { edges } => self.edge_errors(edges),
            Target::Piece { piece } => self.piece_error(piece),
        };
        match &step.operation {
            Operation::Sew { seam } | Operation::Close { seam } | Operation::Zip { seam, .. } => {
                self.seam_error(seam)
            }
            Operation::Turn { through: on }
            | Operation::Press { target: on }
            | Operation::Topstitch { target: on } => target(on),
            Operation::Finish { edges } => self.edge_errors(edges),
            Operation::Fuse { piece, onto } => {
                self.piece_error(piece).or_else(|| self.piece_error(onto))
            }
            Operation::SewOn {
                piece, onto, edges, ..
            } => self
                .piece_error(piece)
                .or_else(|| self.piece_error(onto))
                .or_else(|| self.edge_errors(edges)),
            Operation::Stack { pieces, .. } => pieces.iter().find_map(|p| self.piece_error(p)),
            Operation::Insert { piece, into } => {
                self.piece_error(piece).or_else(|| self.piece_error(into))
            }
            Operation::Make { trim } => self.trim_error("a step", trim),
            Operation::MakeBow { bow } => self.bow_error(bow),
            Operation::Attach { what, piece, mark } => {
                let what = match what {
                    Attached::Trim { trim, .. } => self.trim_error("a step", trim),
                    Attached::Bow { bow } => self.bow_error(bow),
                    Attached::Form { piece, edges } => {
                        self.piece_error(piece).or_else(|| self.edge_errors(edges))
                    }
                };
                let has_mark = |panel: &Panel| panel.marks.contains_key(mark);
                let mark = || {
                    let panel = self.panel_of(piece).filter(|p| !has_mark(p));
                    panel.map(|p| unknown_of("a step", "mark", piece, mark, p.marks.keys()))
                };
                what.or_else(|| self.piece_error(piece)).or_else(mark)
            }
            Operation::OpenZip { zipper } => self.zipper_error("a step", zipper),
            Operation::Thread { trim, through } => self
                .trim_error("a step", trim)
                .or_else(|| self.edge_errors(through)),
            Operation::Stuff {
                through, filling, ..
            } => {
                let is_known = self.fillings.contains_key(filling);
                let filling = (!is_known)
                    .then(|| unknown("a step", "filling", filling, self.fillings.keys()));
                filling.or_else(|| target(through))
            }
            Operation::InsertPad { through, .. } => target(through),
            Operation::Embroider { piece, .. } => self.piece_error(piece),
            Operation::StitchLine { piece, marks } => {
                let known = self.panel_of(piece).map(|p| &p.marks);
                let mut missing = marks
                    .iter()
                    .filter(|m| known.is_some_and(|k| !k.contains_key(*m)));
                let mark = missing.next().zip(known);
                let mark = mark.map(|(m, k)| unknown_of("a step", "mark", piece, m, k.keys()));
                self.piece_error(piece).or(mark)
            }
            Operation::Manual => None,
        }
    }

    fn edge_errors(&self, edges: &[EdgeName]) -> Option<Diagnostic> {
        edges
            .iter()
            .find_map(|e| self.edge_error("a step", &e.piece, &e.edge))
    }

    fn seam_error(&self, seam: &str) -> Option<Diagnostic> {
        let error = (!self.seams.contains_key(seam))
            .then(|| unknown("a step", "seam", seam, self.seams.keys()))?;
        let is_edge = seam
            .split_once('.')
            .is_some_and(|(piece, _)| self.pieces.contains_key(piece));
        Some(if is_edge {
            error.with_help("a text names a seam. For an edge of a piece, leave out the quotes")
        } else {
            error
        })
    }

    fn trim_error(&self, user: &str, trim: &str) -> Option<Diagnostic> {
        (!self.trims.contains_key(trim))
            .then(|| unknown(user, "strap or cord", trim, self.trims.keys()))
    }

    fn zipper_error(&self, user: &str, zipper: &str) -> Option<Diagnostic> {
        (!self.zippers.contains_key(zipper))
            .then(|| unknown(user, "zipper", zipper, self.zippers.keys()))
    }

    fn bow_error(&self, bow: &str) -> Option<Diagnostic> {
        (!self.bows.contains_key(bow)).then(|| unknown("a step", "bow", bow, self.bows.keys()))
    }

    fn piece_error(&self, piece: &str) -> Option<Diagnostic> {
        (!self.pieces.contains_key(piece))
            .then(|| unknown("a step", "piece", piece, self.pieces.keys()))
    }

    fn edge_error(&self, user: &str, piece: &str, edge: &str) -> Option<Diagnostic> {
        if !self.pieces.contains_key(piece) {
            return Some(unknown(user, "piece", piece, self.pieces.keys()));
        }
        // A piece of an unknown panel is reported once, with the piece.
        let panel = self.panel_of(piece)?;
        (!panel.edges.contains_key(edge))
            .then(|| unknown_of(user, "edge", piece, edge, panel.edges.keys()))
    }
}

/// A name that nothing has, with the known one that it was probably meant to be.
fn unknown<'a>(
    user: &str,
    kind: &str,
    name: &str,
    known: impl IntoIterator<Item = &'a String>,
) -> Diagnostic {
    let error = Diagnostic::error(
        Code::UnknownName,
        format!("{user} uses {kind} \"{name}\", which is not defined"),
    );
    match nearest(name, known) {
        Some(near) => error.with_help(format!("did you mean \"{near}\"?")),
        None => error,
    }
}

/// The same for a name that belongs to a piece.
fn unknown_of<'a>(
    user: &str,
    kind: &str,
    piece: &str,
    name: &str,
    known: impl IntoIterator<Item = &'a String>,
) -> Diagnostic {
    let known: Vec<String> = known.into_iter().map(|n| format!("{piece}.{n}")).collect();
    unknown(user, kind, &format!("{piece}.{name}"), &known)
}

/// The known name that differs least from a misspelled one, by at most a third of its letters.
#[must_use]
pub fn nearest<'a>(name: &str, known: impl IntoIterator<Item = &'a String>) -> Option<&'a str> {
    let letters = |text: &str| text.rsplit('.').next().map_or(0, |own| own.chars().count());
    let most = (letters(name) / 3).max(1);
    let distance = |known: &&String| strsim::damerau_levenshtein(name, known);
    let near = known.into_iter().min_by_key(distance)?;
    (distance(&near) <= most && letters(name) > 1).then_some(near.as_str())
}

fn bad_fractions(message: String) -> Diagnostic {
    Diagnostic::error(Code::BadEdgeRun, message)
        .with_help("give fractions with 0 <= start < end <= 1")
}

fn run_error(user: &str, run: &EdgeRun) -> Option<Diagnostic> {
    let EdgeRun {
        piece,
        edge,
        start,
        end,
    } = run;
    // Written so that NaN fails too.
    let lies_on_edge = 0.0 <= *start && start < end && *end <= 1.0;
    (!lies_on_edge)
        .then(|| bad_fractions(format!("{user} uses {piece}.{edge} from {start} to {end}")))
}

fn outline_errors(name: &str, panel: &Panel) -> Vec<Diagnostic> {
    let user = format!("panel \"{name}\"");
    let mut found = Vec::new();
    let mut edges = Vec::new();
    for edge in &panel.outline {
        match panel.edges.get(edge) {
            Some(e) => edges.push(e),
            None => found.push(unknown(&user, "edge", edge, panel.edges.keys())),
        }
    }
    if !found.is_empty() {
        return found;
    }
    for edge in &edges {
        for point in [&edge.from, &edge.to] {
            if !panel.points.contains_key(point) {
                found.push(unknown(&user, "point", point, panel.points.keys()));
            }
        }
    }
    // An edge to an unknown point also breaks the loop. Only the cause is reported.
    if !found.is_empty() {
        return found;
    }
    if edges.len() < 2 {
        found.push(Diagnostic::error(
            Code::OpenOutline,
            format!("{user} needs at least two edges"),
        ));
        return found;
    }
    for (i, edge) in edges.iter().enumerate() {
        let next = (i + 1) % edges.len();
        if edge.to != edges[next].from {
            let (here, there) = (&panel.outline[i], &panel.outline[next]);
            found.push(
                Diagnostic::error(
                    Code::OpenOutline,
                    format!(
                        "{user}: edge \"{here}\" ends at \"{}\", but \"{there}\" starts at \"{}\"",
                        edge.to, edges[next].from
                    ),
                )
                .with_help("list the edges in order, each starting where the last one ended"),
            );
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Construction, Curve, Edge, Face, Finish, Layer, Point, SeamKind};

    fn layer(piece: &str, edge: &str, face: Face) -> Layer {
        Layer {
            runs: vec![EdgeRun {
                piece: piece.into(),
                edge: edge.into(),
                start: 0.0,
                end: 1.0,
            }],
            face,
            ease_ratio: 1.0,
            allowance_mm: 10.0,
        }
    }

    /// Two 200 mm squares joined along the base.
    fn two_squares() -> Design {
        let corners = [
            ("a", 0.0, 0.0),
            ("b", 200.0, 0.0),
            ("c", 200.0, 200.0),
            ("d", 0.0, 200.0),
        ];
        let sides = [
            ("base", "a", "b"),
            ("right", "b", "c"),
            ("top", "c", "d"),
            ("left", "d", "a"),
        ];
        let edge = |from: &str, to: &str| Edge {
            from: from.into(),
            to: to.into(),
            curve: Curve::Line,
        };
        let square = Panel {
            material: "canvas".into(),
            points: corners
                .map(|(n, x_mm, y_mm)| (n.into(), Point { x_mm, y_mm }))
                .into(),
            edges: sides
                .map(|(name, from, to)| (name.into(), edge(from, to)))
                .into(),
            outline: sides.map(|(name, ..)| name.into()).into(),
            marks: BTreeMap::new(),
            darts: BTreeMap::new(),
            fold_x_mm: None,
            chains: BTreeMap::new(),
        };
        let canvas = Material {
            construction: Construction::Woven,
            mass_g_per_m2: None,
            thickness_mm: None,
            usable_width_mm: None,
            shrinkage: None,
            stretch: None,
            one_way: false,
            color: None,
        };
        let piece = Piece {
            panel: "square".into(),
            mirrored: false,
            finishes: BTreeMap::new(),
        };
        let base = Seam {
            kind: SeamKind::Plain,
            layers: vec![
                layer("front", "base", Face::Up),
                layer("back", "base", Face::Down),
            ],
            opening: None,
            open_for: None,
            title: None,
            caught: Vec::new(),
            zip: None,
        };
        let sew = Step {
            operation: Operation::Sew {
                seam: "base".into(),
            },
            note: None,
        };
        Design {
            name: "two squares".into(),
            materials: [("canvas".into(), canvas)].into(),
            panels: [("square".into(), square)].into(),
            pieces: [("front".into(), piece.clone()), ("back".into(), piece)].into(),
            seams: [("base".into(), base)].into(),
            steps: vec![sew],
            ..Design::default()
        }
    }

    fn codes(design: &Design) -> Vec<Code> {
        design.structure_errors().iter().map(|d| d.code).collect()
    }

    #[test]
    fn a_complete_design_has_no_structure_errors() {
        assert_eq!(two_squares().structure_errors(), []);
    }

    #[test]
    fn a_seam_to_a_missing_edge_names_the_edge_and_the_seams_position() {
        let mut design = two_squares();
        let at = SourceSpan {
            file: "bag.star".into(),
            line: 7,
            column: 1,
        };
        design.set_source(Kind::Seam, "base", Some(at.clone()));
        design.seams.get_mut("base").unwrap().layers[1].runs[0].edge = "hem".into();
        let found = design.structure_errors();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, Code::UnknownName);
        assert!(
            found[0].message.contains("\"back.hem\""),
            "{}",
            found[0].message
        );
        assert_eq!(found[0].source, Some(at));
    }

    #[test]
    fn an_outline_with_a_missing_side_is_open() {
        let mut design = two_squares();
        design
            .panels
            .get_mut("square")
            .unwrap()
            .outline
            .retain(|e| e != "top");
        assert_eq!(codes(&design), [Code::OpenOutline]);
    }

    #[test]
    fn edge_runs_must_lie_on_the_edge() {
        for (start, end) in [
            (0.5, 0.5),
            (0.8, 0.2),
            (-0.1, 0.5),
            (0.5, 1.1),
            (f64::NAN, 1.0),
        ] {
            let mut design = two_squares();
            let run = &mut design.seams.get_mut("base").unwrap().layers[0].runs[0];
            (run.start, run.end) = (start, end);
            assert_eq!(codes(&design), [Code::BadEdgeRun], "{start} to {end}");
        }
    }

    #[test]
    fn a_seam_needs_two_layers() {
        let mut design = two_squares();
        design.seams.get_mut("base").unwrap().layers.pop();
        assert_eq!(codes(&design), [Code::IncompleteSeam]);
    }

    #[test]
    fn steps_and_finishes_must_name_defined_items() {
        let mut design = two_squares();
        design.steps[0].operation = Operation::Turn {
            through: Target::Edges {
                edges: vec![EdgeName {
                    piece: "front".into(),
                    edge: "mouth".into(),
                }],
            },
        };
        let hem = Finish::Hem {
            depth_mm: 10.0,
            folds: 2,
        };
        design
            .pieces
            .get_mut("back")
            .unwrap()
            .finishes
            .insert("rim".into(), hem);
        assert_eq!(codes(&design), [Code::UnknownName, Code::UnknownName]);
    }

    #[test]
    fn a_misspelled_name_gets_the_nearest_one() {
        let help = |seam: &str| {
            let mut design = two_squares();
            design.steps[0].operation = Operation::Sew { seam: seam.into() };
            design.structure_errors().remove(0).help
        };
        assert_eq!(help("bsae").as_deref(), Some("did you mean \"base\"?"));
        assert_eq!(help("lining"), None);
        // Only the part after the piece is compared, however long the piece's name is.
        let known = ["left_front_facing.top".to_owned()];
        assert_eq!(nearest("left_front_facing.rim", &known), None);
        assert_eq!(
            nearest("left_front_facing.tpo", &known),
            Some(known[0].as_str())
        );
    }

    /// Whether a seam follows its second layer the same way as its first.
    fn runs_alike(kind: SeamKind, second: Face, second_mirrored: bool) -> bool {
        let layers = vec![layer("a", "x", Face::Up), layer("b", "x", second)];
        let seam = Seam {
            kind,
            layers,
            opening: None,
            open_for: None,
            title: None,
            caught: Vec::new(),
            zip: None,
        };
        seam.is_reversed(0, false) == seam.is_reversed(1, second_mirrored)
    }

    #[test]
    fn layers_run_the_way_they_lie() {
        // Right sides together: two copies run against each other, and a left and right pair
        // cut from one pattern is joined top to top.
        assert!(!runs_alike(SeamKind::Plain, Face::Down, false));
        assert!(runs_alike(SeamKind::Plain, Face::Down, true));
        // A pocket edge laid on an edge of the same shape.
        assert!(runs_alike(SeamKind::Plain, Face::Up, false));
        // Lapped, both right sides up, the right edge of one copy meets the left edge of another.
        assert!(!runs_alike(SeamKind::Lapped, Face::Up, false));
        assert!(runs_alike(SeamKind::Lapped, Face::Up, true));
    }

    #[test]
    fn requirements_allow_the_stated_miss_on_the_right_side() {
        let check = |relation, actual| {
            Requirement {
                name: "width".into(),
                actual: Quantity::mm(actual),
                relation,
                target: Quantity::mm(100.0),
                within: 0.5,
            }
            .is_met()
        };
        assert!(check(Relation::Equals, 100.4) && !check(Relation::Equals, 100.6));
        assert!(check(Relation::AtLeast, 300.0) && !check(Relation::AtLeast, 99.0));
        assert!(check(Relation::AtMost, 1.0) && !check(Relation::AtMost, 101.0));
    }

    #[test]
    fn a_design_survives_json() {
        let mut design = two_squares();
        design.steps.push(Step {
            operation: Operation::Press {
                target: Target::Seam {
                    seam: "base".into(),
                },
            },
            note: Some("open the allowance".into()),
        });
        let json = serde_json::to_string(&design).unwrap();
        assert_eq!(serde_json::from_str::<Design>(&json).unwrap(), design);
    }
}
