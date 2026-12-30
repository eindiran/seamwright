//! Seams as an author writes them. The model has every seam in the direction of its first layer's
//! outline, and an author may list it from either end.

#![expect(clippy::too_many_arguments, reason = "authors pass long lists by name")]

use std::sync::Arc;

use anyhow::{Context, bail};
use seamwright_core::{
    Caught, Construction, Design, EdgeName, EdgeRun, Face, Finish, HeldZip, Kind, Layer, Seam,
    SeamKind, seam_length,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::list::ListRef;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::none::{NoneOr, NoneType};
use starlark::values::tuple::UnpackTuple;

use crate::args::{
    Pair, allowance, edge_refs, edit, insert, length, mistake, place, texts, whole_edges, wrong,
};
use crate::lay::{Lying, paired};
use crate::number::{Dimension, Number};
use crate::places::{is_spot, share_on};
use crate::rims::{Ring, paired as paired_rims};
use crate::scope::named;
use crate::value::{EdgePart, EdgeRef, Item, ItemValue, Place};

fn kind(name: &str) -> anyhow::Result<SeamKind> {
    Ok(match name {
        "plain" => SeamKind::Plain,
        "french" => SeamKind::French,
        "flat_felled" => SeamKind::FlatFelled,
        "lapped" => SeamKind::Lapped,
        "bound" => SeamKind::Bound,
        other => {
            bail!("kind is \"{other}\", but has to be plain, french, flat_felled, lapped, or bound")
        }
    })
}

/// What a `seam()` call is given.
struct Written<'v> {
    kind: SeamKind,
    layers: Vec<Value<'v>>,
    /// Edges that are not sewn, where the layers are pieces.
    left_out: Option<Vec<String>>,
    allowance_mm: Option<f64>,
    opening: Option<(Value<'v>, Value<'v>)>,
    open_for: Option<String>,
    caught: Vec<(Value<'v>, Value<'v>)>,
}

/// Takes the side of a zip out of the layers of a seam, with the allowance that it is made for.
fn take_zip(layers: &mut Vec<Value<'_>>) -> anyhow::Result<Option<(HeldZip, f64)>> {
    let side = |value: &Value| match ItemValue::of(*value).as_deref() {
        Some(Item::ZipSide {
            zipper,
            side,
            allowance_mm,
        }) => {
            let zipper = zipper.clone();
            Some((
                HeldZip {
                    zipper,
                    side: *side,
                },
                *allowance_mm,
            ))
        }
        _ => None,
    };
    let Some(at) = layers.iter().position(|l| side(l).is_some()) else {
        let mut lists = layers
            .iter()
            .filter_map(|layer| ListRef::from_value(*layer));
        if lists.any(|list| list.iter().any(|one| side(&one).is_some())) {
            bail!(
                "a side of a zip is a layer of its own, and cannot be in a list with other edges: seam(name, fabric, zip.left, lining)"
            );
        }
        return Ok(None);
    };
    let zip = side(&layers.remove(at));
    if layers.iter().any(|l| side(l).is_some()) {
        bail!("a seam holds one side of a zip, and the other side is in a seam of its own");
    }
    if layers.len() < 2 {
        bail!(
            "a zip is held between a fabric and its lining. For work without a lining, sew the two fabrics together with an opening, and use insert_zip()"
        );
    }
    if at != 1 {
        bail!(
            "the zip has to come after the first layer: the fabric, the side of the zip, and the lining"
        );
    }
    Ok(zip)
}

impl Written<'_> {
    /// The seam, and what is wrong with its opening at the lengths that the design has now.
    fn into_seam(mut self, design: &Design) -> anyhow::Result<(Seam, Option<String>)> {
        let kind = self.kind;
        let zip = take_zip(&mut self.layers)?;
        if zip.is_some() && (kind != SeamKind::Plain || self.opening.is_some()) {
            bail!("the seam at a zip is a plain one without an opening");
        }
        let default = self.allowance_mm.or(zip.as_ref().map(|z| z.1));
        let layers = self.layers.into_iter().enumerate();
        let mut layers: Vec<WrittenLayer> = layers
            .map(|(i, value)| WrittenLayer::new(value, i, kind, default))
            .collect::<anyhow::Result<_>>()?;
        if layers.first().is_some_and(|l| l.ease.abs() > 1e-9) {
            bail!("the other layers are measured by the first one, so give the ease to them");
        }
        if let Some((_, wanted)) = zip {
            fits_zip(&layers, wanted)?;
        }
        let left_out = self.left_out.take();
        arrange(&mut layers, design, kind, left_out)?;
        if self.open_for.is_some() && self.opening.is_none() {
            bail!("open_for says why an opening stays open, but the seam has no opening");
        }
        let joined = |backward| -> usize {
            let layers = layers.iter().enumerate();
            layers
                .map(|(i, layer)| layer.joined(design, i, kind, backward))
                .sum()
        };
        let is_backward = joined(true) > joined(false);
        // Places count from the first point of the first edge. That is the end where a list
        // starts, but a single edge can be passed from its last point.
        let is_from_last_point = layers.first().is_some_and(|layer| {
            let single = <&[EdgeRef; 1]>::try_from(&layer.edges[..]).ok();
            let piece = single.and_then(|[edge]| edge.piece.as_ref());
            piece.is_some_and(|p| kind.reverses(0, layer.face, p.mirrored) != is_backward)
        });
        // The places of the opening and of straps count along the finished seam.
        let is_turned = is_from_last_point != is_backward;
        if is_backward {
            for layer in &mut layers {
                layer.edges.reverse();
            }
        }
        let layers = layers.into_iter().enumerate();
        let mut seam = Seam {
            kind,
            layers: layers.map(|(i, layer)| layer.into_layer(i, kind)).collect(),
            opening: None,
            open_for: self.open_for,
            caught: Vec::new(),
            zip: zip.map(|z| z.0),
        };
        let along = Along {
            length_mm: seam_length(design, &seam),
            is_turned,
        };
        let mut caught = Vec::new();
        for (end, at) in self.caught {
            caught.push(caught_end(end, || along.share(design, &seam, at))?);
        }
        seam.caught = caught;
        let mut wrong = None;
        if let Some((from, to)) = self.opening {
            let ((mut start, mut end), found) = along.opening(design, &seam, from, to)?;
            if found.is_some() {
                // Somewhere in the seam, so that a design with a trial value can be solved.
                start = start.clamp(0.0, 0.98);
                end = end.clamp(start + 0.01, 0.99);
            }
            seam.opening = Some((start.max(0.0), end.min(1.0)));
            wrong = found;
        }
        Ok((seam, wrong))
    }
}

/// A zip fixes the allowance of the seam that holds it.
fn fits_zip(layers: &[WrittenLayer], wanted: f64) -> anyhow::Result<()> {
    let mut others = layers.iter().map(|l| l.allowance_mm);
    if let Some(other) = others.find(|mm| (mm - wanted).abs() > 0.05) {
        bail!(
            "the zip is sewn on with an allowance of {wanted:.1} mm, but a layer has {other:.1} mm. Give zipper() the allowance, and leave it out here"
        );
    }
    Ok(())
}

/// Decides how each layer lies, and which edges of whole pieces are sewn.
fn arrange(
    layers: &mut [WrittenLayer],
    design: &Design,
    kind: SeamKind,
    left_out: Option<Vec<String>>,
) -> anyhow::Result<()> {
    let is_whole = layers.iter().any(|l| l.whole.is_some());
    if !is_whole && left_out.is_some() {
        bail!("but leaves out edges of pieces, and the layers here are lists of edges");
    }
    // A binding goes around the outside of the finished work, with the backing below.
    if kind == SeamKind::Bound && layers.iter().all(|l| l.allowance_mm <= 0.0) {
        for (i, layer) in layers.iter_mut().enumerate() {
            if !layer.is_face_given {
                layer.face = if i == 0 { Face::Down } else { Face::Up };
            }
        }
    }
    let has_loose_batting = matches!(
        kind,
        SeamKind::Plain | SeamKind::French | SeamKind::FlatFelled
    );
    if is_whole {
        if has_loose_batting {
            face_around_batting(layers, design, kind);
        }
        pair_edges(layers, design, kind, &left_out.unwrap_or_default())?;
    }
    if has_loose_batting {
        face_around_batting(layers, design, kind);
    }
    Ok(())
}

/// Finds the edges of layers that are written as pieces. Their faces are known, but for that of batting.
fn pair_edges(
    layers: &mut [WrittenLayer],
    design: &Design,
    kind: SeamKind,
    left_out: &[String],
) -> anyhow::Result<()> {
    let is_rim = |l: &WrittenLayer| {
        let whole = l.whole.as_ref();
        whole.is_some_and(|w| matches!(&*w.0, Item::Rim(_)))
    };
    if layers.iter().any(is_rim) {
        return pair_rims(layers, design, kind, left_out);
    }
    let is_padding = if kind == SeamKind::Bound {
        vec![false; layers.len()]
    } else {
        padding_among(layers, design)
    };
    let mut lying = Vec::new();
    for (i, layer) in layers.iter().enumerate() {
        let Some(piece) = &layer.whole else {
            bail!("some layers are pieces, and others lists of edges. {ONE_WAY}");
        };
        let Item::Piece { piece: known, .. } = &*piece.0 else {
            bail!("{piece} is no piece");
        };
        let is_free = !layer.is_face_given && is_padding[i];
        lying.push(Lying {
            piece: piece.clone(),
            is_turned: (!is_free).then(|| kind.reverses(i, layer.face, known.mirrored)),
        });
    }
    for (layer, edges) in layers.iter_mut().zip(paired(design, &lying, left_out)?) {
        layer.edges = edges;
    }
    Ok(())
}

const ONE_WAY: &str = "Give all of them in one of the two ways";

/// Finds the order of the edges of layers that are rims, or pieces that are sewn on all around.
fn pair_rims(
    layers: &mut [WrittenLayer],
    design: &Design,
    kind: SeamKind,
    left_out: &[String],
) -> anyhow::Result<()> {
    if !left_out.is_empty() {
        bail!("but leaves out edges of pieces, and a rim goes all around");
    }
    let ring = |layer: &WrittenLayer| match (&layer.whole, &layer.edges[..]) {
        (Some(whole), _) => Ring::new(whole, layer.face),
        // Such as a band whose ends meet.
        (None, [edge]) => Ring::of_edge(design, edge, layer.face),
        (None, _) => {
            bail!("some layers are rims, and others lists of edges. {ONE_WAY}")
        }
    };
    let rings: Vec<Ring> = layers.iter().map(ring).collect::<anyhow::Result<_>>()?;
    for (layer, edges) in layers.iter_mut().zip(paired_rims(design, kind, &rings)?) {
        layer.edges = edges;
    }
    Ok(())
}

/// Which layers only pad the others, of which there are at least two then.
fn padding_among(layers: &[WrittenLayer], design: &Design) -> Vec<bool> {
    let padding = |felt_pads: bool| -> Option<Vec<bool>> {
        let is_pad = |l: &WrittenLayer| l.is_padding(design) && (felt_pads || !l.is_felt(design));
        let is_padding: Vec<bool> = layers.iter().map(is_pad).collect();
        (is_padding.iter().filter(|is| !**is).count() >= 2).then_some(is_padding)
    };
    // Felt pads two layers of cloth, and is the cloth where batting pads it.
    let found = padding(true).or_else(|| padding(false));
    found.unwrap_or_else(|| vec![false; layers.len()])
}

/// Batting has no right side. So the first fabric lies right side up and the next ones down, wherever
/// batting is in the list, and batting lies as its edges are listed.
fn face_around_batting(layers: &mut [WrittenLayer], design: &Design, kind: SeamKind) {
    let is_padding = padding_among(layers, design);
    let fabrics: Vec<usize> = (0..layers.len()).filter(|i| !is_padding[*i]).collect();
    if fabrics.len() == layers.len() {
        return;
    }
    let mut is_first = true;
    for (layer, _) in layers.iter_mut().zip(&is_padding).filter(|(_, is)| !**is) {
        if !layer.is_face_given {
            layer.face = if is_first { Face::Up } else { Face::Down };
        }
        is_first = false;
    }
    let [below, above] = [fabrics[0], fabrics[fabrics.len() - 1]].map(|i| layers[i].face);
    let joined = |backward| -> usize {
        let own = layers.iter().enumerate().zip(&is_padding);
        let own = own.filter(|(_, is)| !**is);
        own.map(|((i, layer), _)| layer.joined(design, i, kind, backward))
            .sum()
    };
    let is_backward = joined(true) > joined(false);
    for (i, layer) in layers
        .iter_mut()
        .enumerate()
        .filter(|(i, _)| is_padding[*i])
    {
        if layer.is_face_given {
            continue;
        }
        let mut as_listed = |face| {
            layer.face = face;
            layer.joined(design, i, kind, is_backward)
        };
        // Without an order of edges to go by, it lies like the fabric that it pads.
        let usual = if i < fabrics[0] { below } else { above };
        let (up, down) = (as_listed(Face::Up), as_listed(Face::Down));
        layer.face = match up.cmp(&down) {
            std::cmp::Ordering::Greater => Face::Up,
            std::cmp::Ordering::Less => Face::Down,
            std::cmp::Ordering::Equal => usual,
        };
    }
}

/// How places are told along a seam.
struct Along {
    length_mm: f64,
    /// Whether its author counts from its other end.
    is_turned: bool,
}

impl Along {
    fn share(&self, design: &Design, seam: &Seam, at: Value<'_>) -> anyhow::Result<f64> {
        if is_spot(at) {
            return share_on(design, seam, at);
        }
        let share = match place(at, "the place on the seam")? {
            Place::Fraction(share) => share,
            Place::Millimeters(mm) => mm / self.length_mm.max(1e-9),
        };
        Ok(if self.is_turned { 1.0 - share } else { share })
    }

    /// Where an opening starts and ends, and what is wrong with it: a place and its width, two places, or two shares.
    fn opening(
        &self,
        design: &Design,
        seam: &Seam,
        from: Value<'_>,
        to: Value<'_>,
    ) -> anyhow::Result<((f64, f64), Option<String>)> {
        let is_width = Number::read(to).is_ok_and(|n| n.dimension == Dimension::LENGTH);
        if is_spot(from) && is_spot(to) {
            let [a, b] = [share_on(design, seam, from)?, share_on(design, seam, to)?];
            let (start, end) = (a.min(b), a.max(b));
            return Ok(((start, end), not_within(start, end)));
        }
        if is_spot(from) && is_width {
            let middle = share_on(design, seam, from)?;
            let width_mm = length(to, "the width of the opening")?;
            let half = width_mm / self.length_mm.max(1e-9) / 2.0;
            let (start, end) = (middle - half, middle + half);
            return Ok(((start, end), not_within(start, end)));
        }
        if is_spot(from) || is_spot(to) {
            bail!("an opening is a place and its width, or two places, or two shares of the seam");
        }
        if is_width {
            bail!(
                "an opening in lengths needs a place on an edge: opening = (front.bottom.middle, 10 * cm)"
            );
        }
        let what = "an end of the opening";
        let from = Number::expect(from, Dimension::NONE, what)?;
        let to = Number::expect(to, Dimension::NONE, what)?;
        let wrong = not_within(from, to);
        let turned = if self.is_turned {
            (1.0 - to, 1.0 - from)
        } else {
            (from, to)
        };
        Ok((turned, wrong))
    }
}

/// What is wrong with an opening that does not lie within its seam.
fn not_within(from: f64, to: f64) -> Option<String> {
    if from < -1e-9 || to > 1.0 + 1e-9 || from >= to {
        return Some(format!(
            "the opening goes from {:.0} to {:.0} percent of the seam, but has to lie within it. Is it longer than the seam?",
            from * 100.0,
            to * 100.0
        ));
    }
    (from <= 1e-9 && to >= 1.0 - 1e-9).then(|| {
        "the opening is the whole seam, which leaves nothing to sew. Give the edges a finish instead"
            .to_owned()
    })
}

/// The parts of an edge in the order in which a layer of a seam passes them.
fn runs(edge: EdgeRef, is_reversed: impl Fn(bool) -> bool) -> Vec<EdgeRun> {
    let Some(piece) = edge.piece else {
        return Vec::new();
    };
    let run = |part: EdgePart| EdgeRun {
        piece: piece.name.clone(),
        edge: part.edge,
        start: part.start,
        end: part.end,
    };
    let mut runs: Vec<EdgeRun> = edge.parts.into_iter().map(run).collect();
    if is_reversed(piece.mirrored) {
        runs.reverse();
    }
    runs
}

/// The edges of a layer, or a piece or a rim with all of its edges.
fn edges_or_piece(value: Value<'_>) -> anyhow::Result<(Vec<EdgeRef>, Option<ItemValue>)> {
    let is_whole = |i: &Arc<Item>| matches!(&**i, Item::Piece { .. } | Item::Rim(_));
    let Some(piece) = ItemValue::of(value).filter(is_whole).map(ItemValue) else {
        return Ok((edge_refs(value)?, None));
    };
    if matches!(&*piece.0, Item::Rim(_)) {
        return Ok((edge_refs(value)?, Some(piece)));
    }
    let edges = piece.around(&[], false)?;
    let edges = edges.iter().filter_map(ItemValue::as_edge);
    Ok((edges.collect(), Some(piece)))
}

/// A layer as an author wrote it, with its edges in the order given.
struct WrittenLayer {
    edges: Vec<EdgeRef>,
    /// The piece or the rim, for a layer that is one with all its edges.
    whole: Option<ItemValue>,
    face: Face,
    is_face_given: bool,
    ease: f64,
    allowance_mm: f64,
}

impl WrittenLayer {
    fn new(
        value: Value<'_>,
        index: usize,
        kind: SeamKind,
        default_allowance: Option<f64>,
    ) -> anyhow::Result<Self> {
        let item = ItemValue::of(value);
        let (edges, whole, face, ease, own_allowance) = if let Some(Item::Layer {
            edges,
            whole,
            face,
            ease,
            allowance_mm,
        }) = item.as_deref()
        {
            (edges.clone(), whole.clone(), *face, *ease, *allowance_mm)
        } else {
            let (edges, whole) = edges_or_piece(value)?;
            (edges, whole, None, 0.0, None)
        };
        let allowance_mm = own_allowance
            .or(default_allowance)
            .context("give the seam an allowance, such as allowance = 10 * mm")?;
        Ok(Self {
            edges,
            whole,
            is_face_given: face.is_some(),
            // Right sides together, unless the author says otherwise. A lapped seam is sewn from
            // the right side, with every layer facing up.
            face: face.unwrap_or(match (index, kind) {
                (0, _) | (_, SeamKind::Lapped) => Face::Up,
                _ => Face::Down,
            }),
            ease,
            allowance_mm,
        })
    }

    /// Whether this is batting: a material without sides that goes all around, or that is thick.
    fn is_padding(&self, design: &Design) -> bool {
        /// Felt and interfacing are thinner.
        const LOFTY_MM: f64 = 1.5;
        let is_it = |edge: &EdgeRef| {
            let panel = design.panels.get(&edge.panel)?;
            let name = &edge.piece.as_ref()?.name;
            let material = design.material_of(name)?;
            let is_thick = material.thickness_mm.is_none_or(|t| t > LOFTY_MM);
            let is_piece = |whole: &ItemValue| matches!(&*whole.0, Item::Piece { .. });
            let is_whole = self.whole.as_ref().is_some_and(is_piece)
                || self.edges.iter().map(|e| e.parts.len()).sum::<usize>() == panel.outline.len();
            let has_no_sides = material.construction == Construction::Nonwoven;
            Some(
                has_no_sides
                    && (is_whole || (is_thick && !design.pieces[name].material.contains("felt"))),
            )
        };
        self.edges.iter().all(|e| is_it(e).unwrap_or(false))
    }

    fn is_felt(&self, design: &Design) -> bool {
        let material =
            |edge: &EdgeRef| Some(&design.pieces.get(&edge.piece.as_ref()?.name)?.material);
        let mut materials = self.edges.iter().filter_map(material);
        materials.any(|name| name.to_lowercase().contains("felt"))
    }

    /// How many neighbors in the list share a corner where the seam goes from one to the next.
    /// `backward` is for a seam that is listed from its other end.
    fn joined(&self, design: &Design, index: usize, kind: SeamKind, backward: bool) -> usize {
        let ends = |edge: &EdgeRef| -> Option<[String; 2]> {
            let piece = edge.piece.as_ref()?;
            let edges = &design.panels.get(&edge.panel)?.edges;
            let (first, last) = (edge.parts.first()?, edge.parts.last()?);
            let ends = [
                edges.get(&first.edge)?.from.clone(),
                edges.get(&last.edge)?.to.clone(),
            ];
            let is_reversed = kind.reverses(index, self.face, piece.mirrored) != backward;
            let [from, to] = ends;
            Some(if is_reversed { [to, from] } else { [from, to] })
        };
        let is_joined = |pair: &&[EdgeRef]| {
            let piece = |edge: &EdgeRef| edge.piece.as_ref().map(|p| p.name.clone());
            let corners = (ends(&pair[0]), ends(&pair[1]));
            piece(&pair[0]) == piece(&pair[1])
                && matches!(corners, (Some([_, end]), Some([start, _])) if end == start)
        };
        self.edges.windows(2).filter(is_joined).count()
    }

    fn into_layer(self, index: usize, kind: SeamKind) -> Layer {
        let is_reversed = |mirrored| kind.reverses(index, self.face, mirrored);
        Layer {
            runs: self
                .edges
                .into_iter()
                .flat_map(|e| runs(e, is_reversed))
                .collect(),
            face: self.face,
            ease_ratio: 1.0 + self.ease,
            allowance_mm: self.allowance_mm,
        }
    }
}

/// The end of a strap, with its middle at a share of a seam.
fn caught_end(
    value: Value<'_>,
    at: impl FnOnce() -> anyhow::Result<f64>,
) -> anyhow::Result<Caught> {
    let item = ItemValue::of(value);
    let Some(Item::TrimEnd { trim, end }) = item.as_deref() else {
        return Err(wrong(
            value,
            "an end of a strap or cord, such as handle.start",
        ));
    };
    Ok(Caught {
        trim: trim.clone(),
        end: *end,
        at: at()?,
    })
}

fn add_finishes(
    eval: &Evaluator<'_, '_, '_>,
    edges: Value<'_>,
    finish: Finish,
) -> anyhow::Result<NoneType> {
    for EdgeName { piece, edge } in whole_edges(edges)? {
        edit(eval, |design, _| {
            let finishes = design.pieces.get_mut(&piece).map(|p| &mut p.finishes);
            let finishes = finishes.with_context(|| format!("there is no piece \"{piece}\""))?;
            if finishes.insert(edge.clone(), finish).is_some() {
                bail!(
                    "{piece}.{edge} already has a finish. An edge has one, wherever no seam covers it: split the edge at a point for two"
                );
            }
            Ok(())
        })?;
    }
    Ok(NoneType)
}

fn ease(value: Value<'_>) -> anyhow::Result<f64> {
    let ease = Number::expect(value, Dimension::NONE, "ease")?;
    if ease <= -0.9 {
        bail!("ease is {ease}, but has to be a share of the length, such as 5 * pct");
    }
    Ok(ease)
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// One layer of a seam, when it needs more than its edges.
    fn layer<'v>(
        edges: Value<'v>,
        #[starlark(require = named)] face: Option<&str>,
        #[starlark(require = named)] ease: Option<Value<'v>>,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
    ) -> anyhow::Result<ItemValue> {
        let (edges, whole) = edges_or_piece(edges)?;
        Ok(ItemValue::new(Item::Layer {
            edges,
            whole,
            face: match face {
                None => None,
                Some("up") => Some(Face::Up),
                Some("down") => Some(Face::Down),
                Some(other) => bail!("face is \"{other}\", but has to be up or down"),
            },
            ease: ease.map_or(Ok(0.0), self::ease)?,
            allowance_mm: allowance.map(self::allowance).transpose()?,
        }))
    }

    fn seam<'v>(
        name: &str,
        #[starlark(args)] layers: UnpackTuple<Value<'v>>,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
        #[starlark(require = named)] but: Option<Value<'v>>,
        #[starlark(require = named, default = "plain")] kind: &str,
        #[starlark(require = named, default = NoneOr::None)] opening: NoneOr<Pair<'v>>,
        #[starlark(require = named, default = NoneOr::None)] open_for: NoneOr<String>,
        #[starlark(require = named, default = UnpackListOrTuple::default())]
        caught: UnpackListOrTuple<Pair<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let name = &named(eval, name);
        let written = Written {
            kind: self::kind(kind)?,
            layers: layers.items,
            left_out: but
                .filter(|v| !v.is_none())
                .map(|v| texts(v, "the name of an edge"))
                .transpose()?,
            allowance_mm: allowance.map(self::allowance).transpose()?,
            opening: opening.into_option(),
            open_for: open_for.into_option(),
            caught: caught.items,
        };
        let made = edit(eval, |design, _| written.into_seam(design));
        let (seam, wrong) = made.with_context(|| format!("in seam \"{name}\""))?;
        edit(eval, |design, at| {
            if let Some(wrong) = wrong {
                mistake(design, at.clone(), format!("in seam \"{name}\": {wrong}"))?;
            }
            let first = design.source(Kind::Seam, name);
            insert(&mut design.seams, "seam", name, seam, first)?;
            design.set_source(Kind::Seam, name, at);
            Ok(ItemValue::new(Item::Seam(name.to_owned())))
        })
    }

    fn hem<'v>(
        edges: Value<'v>,
        #[starlark(require = named)] depth: Value<'v>,
        #[starlark(require = named, default = 2)] folds: u32,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let depth_mm = length(depth, "the depth of a hem")?;
        if depth_mm <= 0.0 || folds == 0 {
            bail!("a hem needs a depth of more than 0, and at least one fold");
        }
        add_finishes(eval, edges, Finish::Hem { depth_mm, folds })
    }

    fn finish<'v>(
        edges: Value<'v>,
        kind: &str,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let allowance_mm = allowance.map_or(Ok(0.0), self::allowance)?;
        let finish = match kind {
            "raw" => Finish::Raw { allowance_mm },
            "serged" => Finish::Serged { allowance_mm },
            "bound" => Finish::Bound,
            other => bail!(
                "the finish is \"{other}\", but has to be raw, serged, or bound. For a fold, use hem()"
            ),
        };
        add_finishes(eval, edges, finish)
    }
}
