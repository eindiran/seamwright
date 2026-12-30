//! Steps that come before what they rely on, so that they miss a layer or are in the way of a later one.

use std::collections::BTreeSet;

use kurbo::Point;

use crate::geometry::joined::stretches;
use crate::geometry::outline::{EdgeShape, distance_to, outward, sewing_line, signed_area};
use crate::geometry::path::{edge_names, paths};
use crate::geometry::trim::{holding as holding_zip, room_ahead};
use crate::work::Work;
use crate::work::order::{facing, out_of_order};
use crate::work::stack::{fabric_layers, is_filling};
use crate::{
    Code, Design, Diagnostic, EdgeName, Face, Finish, Lying, Operation, Seam, SeamKind, Stitching,
};

impl Work<'_> {
    /// What a step misses because it comes before some others. The step is done in this record.
    pub(super) fn comes_too_early(&self, index: usize) -> Vec<Diagnostic> {
        let step = &self.design.steps[index];
        match &step.operation {
            Operation::Stitch { piece, along } if step.note.is_none() => {
                let is_rows = along.iter().any(|a| matches!(a, Stitching::Rows { .. }));
                let found = self.stitched_alone(index, piece, is_rows);
                let found = found.or_else(|| self.padding_missing(piece).filter(|_| is_rows));
                found
                    .or_else(|| self.through_shell(piece))
                    .into_iter()
                    .collect()
            }
            Operation::Set { closure, half } => {
                let halves = (0..2).filter(|i| half.is_none_or(|half| half == *i));
                halves
                    .filter_map(|half| self.covered_later(index, closure, half))
                    .collect()
            }
            Operation::Finish { edges } => self.bound_apart(index, edges).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// Stitching that is to hold a pocket down, or a quilt together, comes when that lies in its place.
    fn stitched_alone(&self, index: usize, piece: &str, is_rows: bool) -> Option<Diagnostic> {
        let own = self.joined_to(piece);
        let later = self.design.steps[index + 1..].iter();
        let mut later = later.zip(index + 2..).filter_map(|(step, number)| {
            let what = match &step.operation {
                Operation::SewOn {
                    piece: patch, onto, ..
                } if patch == piece => {
                    format!("sews it onto \"{onto}\"")
                }
                Operation::Stack { pieces }
                    if is_rows && pieces.iter().any(|p| own.contains(&p.as_str())) =>
                {
                    "lays it on other layers".to_owned()
                }
                _ => return None,
            };
            Some((number, what))
        });
        let (number, what) = later.next()?;
        let message = format!(
            "\"{piece}\" is stitched before step {number} {what}, so the stitching goes through \"{piece}\" alone"
        );
        Some(Diagnostic::warning(Code::StepOrder, message).with_help(
            "stitch() after that step. If it is meant for this layer alone, say so in the note",
        ))
    }

    /// Batting that a later seam holds with the quilted piece, and that is not under it yet.
    fn padding_missing(&self, piece: &str) -> Option<Diagnostic> {
        let own = self.joined_to(piece);
        let is_under = |pad: &str| {
            let mut stacks = self.layered.iter();
            stacks.any(|stack| stack.contains(&pad) && stack.iter().any(|p| own.contains(p)))
        };
        let later = self
            .design
            .seams
            .iter()
            .filter(|(name, _)| !self.sewn.contains(name.as_str()));
        let pads = later.filter_map(|(name, seam)| {
            let has = |is: &dyn Fn(&str) -> bool| {
                let mut runs = seam.layers.iter().flat_map(|l| &l.runs);
                runs.find(|run| is(&run.piece))
                    .map(|run| run.piece.as_str())
            };
            has(&|p| own.contains(&p))?;
            let pad = has(&|p| is_filling(self.design, p) && !is_under(p) && !own.contains(&p))?;
            Some((name, pad))
        });
        let (seam, pad) = pads.into_iter().next()?;
        let message = format!(
            "\"{pad}\" does not lie under \"{piece}\" yet, so the quilting goes through without it"
        );
        Some(Diagnostic::warning(Code::StepOrder, message).with_help(format!(
            "seam \"{seam}\" holds both, so lay it in between: stack([..., {pad}, ...]). If it is meant like this, say so in the note"
        )))
    }

    /// A pocket on a lining that lies in its shell already.
    fn through_shell(&self, piece: &str) -> Option<Diagnostic> {
        let mut nested = self.nested.iter().filter(|_| self.patches.contains(piece));
        let ([_, outer], _) = nested.find(|([inner, _], _)| inner.contains(&piece))?;
        let shell = outer.first()?;
        let message = format!(
            "\"{piece}\" lies in \"{shell}\" by now, so the stitching goes through that as well"
        );
        Some(Diagnostic::warning(Code::StepOrder, message).with_help(
            "stitch() before the work is closed, right after sew_on(). If it is meant to go through both, say so in the note",
        ))
    }

    /// Half of a closure that a hem or a second layer covers later.
    fn covered_later(&self, index: usize, name: &str, half: usize) -> Option<Diagnostic> {
        let closure = &self.design.closures[name];
        let what = closure.names()[half];
        let is_hole = what.contains("hole");
        // On top of a lap, the half that is not worked through the fabric is on its wrong side.
        let is_lapped = closure
            .meet
            .as_ref()
            .is_some_and(|m| matches!(m.lying, Lying::Lapped { .. }));
        let is_behind = half == 0 && is_lapped;
        if !is_hole && !is_behind {
            return None;
        }
        let (piece, at) = (&closure.halves[half].piece, closure.halves[half].at);
        let later = || {
            self.design.steps[index + 1..]
                .iter()
                .map(|step| &step.operation)
        };
        let mut hems = later().filter_map(|operation| match operation {
            Operation::Finish { edges } => Some(edges.iter().filter(|e| e.piece == *piece)),
            _ => None,
        });
        let hem = hems.find_map(|mut edges| edges.find(|e| hem_reaches(self.design, e, at)));
        let mut inside = self.inside_out.iter().filter(|_| is_hole);
        let covered =
            inside.find_map(|seam| layer_behind(self.design, &self.design.seams[*seam], piece, at));
        let by = if let Some(behind) = covered {
            format!("\"{behind}\" lies behind it only once the work is turned")
        } else if let Some(edge) = hem {
            let edge = edge_names(self.design, std::slice::from_ref(edge)).join("");
            format!("the hem of {edge} is folded over it later")
        } else {
            let mut seams = later().filter_map(|operation| match operation {
                Operation::Sew { seam } => Some(seam),
                _ => None,
            });
            let (seam, behind) = seams.find_map(|seam| {
                let behind = layer_behind(self.design, &self.design.seams[seam], piece, at);
                Some((seam, behind.filter(|_| is_hole)?))
            })?;
            format!(
                "seam \"{seam}\" puts \"{behind}\" behind it later, so it goes through one layer"
            )
        };
        let part = ["one", "other"][half];
        let message = format!("{what} of \"{name}\" is set on \"{piece}\" too early: {by}");
        Some(
            Diagnostic::warning(Code::StepOrder, message).with_help(format!(
                "set it when its place is finished. attach({name}.{part}) sets this half alone"
            )),
        )
    }

    /// One binding over two pieces whose joint is sewn later.
    fn bound_apart(&self, index: usize, edges: &[EdgeName]) -> Option<Diagnostic> {
        let is_bound = |edge: &&EdgeName| {
            let piece = self.design.pieces.get(&edge.piece);
            piece.is_some_and(|p| matches!(p.finishes.get(&edge.edge), Some(Finish::Bound)))
        };
        let bound: Vec<&EdgeName> = edges.iter().filter(is_bound).collect();
        let ends = |edge: &EdgeName| {
            let drawn = self.design.panel_of(&edge.piece)?.edges.get(&edge.edge)?;
            Some([&drawn.from, &drawn.to].map(|point| format!("{}.{point}", edge.piece)))
        };
        let ends: BTreeSet<String> = bound.iter().filter_map(|e| ends(e)).flatten().collect();
        let later = self.design.steps[index + 1..].iter();
        let mut later = later.filter_map(|step| match &step.operation {
            Operation::Sew { seam } => Some(seam),
            _ => None,
        });
        let joint = later.find(|seam| {
            let stretches = stretches(self.design, seam, &self.design.seams[*seam]);
            let mut places = stretches.iter().flat_map(|s| &s.ends);
            places.any(|end| {
                end.iter()
                    .filter(|p| ends.contains(&p.name(self.design)))
                    .count()
                    > 1
            })
        })?;
        let message = format!(
            "the binding of {} ends at seam \"{joint}\", which is sewn later",
            edge_names(self.design, edges).join(" + ")
        );
        Some(Diagnostic::note(Code::StepOrder, message).with_help(
            "after that seam, one binding goes over both pieces, and covers the end of the seam",
        ))
    }

    /// A seam that goes over the end of a zip needs the zip to be there.
    pub(super) fn zip_is_loose(&self, name: &str, seam: &Seam) -> Option<Diagnostic> {
        let paths = paths(self.design, seam);
        let zips = paths.iter().flat_map(|path| &path.zips);
        let mut loose = zips.filter_map(|zip| {
            let held = holding_zip(self.design, &zip.zipper);
            let left: Vec<&String> = held.filter(|s| !self.sewn.contains(s.as_str())).collect();
            (!left.is_empty()).then_some((&zip.zipper, left))
        });
        let (zipper, left) = loose.next()?;
        let left: Vec<String> = left.iter().map(|seam| format!("\"{seam}\"")).collect();
        let left = left.join(" and ");
        let message =
            format!("seam \"{name}\" goes over an end of \"{zipper}\", which is not sewn in yet");
        Some(out_of_order(message).with_help(format!("sew {left} before \"{name}\"")))
    }

    /// Two pieces that a sewn seam holds in another way than with their right sides together, where this one is to join them
    /// like that. A facing is sewn on and turned before its lower end is caught.
    pub(super) fn lies_wrong_already(&self, name: &str, seam: &Seam) -> Option<Diagnostic> {
        if seam.kind != SeamKind::Plain {
            return None;
        }
        let [up, down] = facing(self.design, seam)?;
        if [seam.layers[up].face, seam.layers[down].face] != [Face::Up, Face::Down] {
            return None;
        }
        let pieces = |seam: &Seam, layer: usize| -> BTreeSet<String> {
            seam.layers[layer]
                .runs
                .iter()
                .map(|run| run.piece.clone())
                .collect()
        };
        let own = [up, down].map(|i| pieces(seam, i));
        let shared = |a: &BTreeSet<String>, b: &BTreeSet<String>| a.intersection(b).next().cloned();
        let (held, [a, b]) =
            self.sewn
                .iter()
                .filter(|other| **other != name)
                .find_map(|other| {
                    let there = &self.design.seams[*other];
                    if there.kind != SeamKind::Plain {
                        return None;
                    }
                    let layers = fabric_layers(self.design, there);
                    let pairs = layers
                        .windows(2)
                        .filter(|pair| [pair[0].1.face, pair[1].1.face] != [Face::Up, Face::Down]);
                    let mut pairs =
                        pairs.map(|pair| [pair[0].0, pair[1].0].map(|i| pieces(there, i)));
                    pairs
                        .find_map(|[low, high]| {
                            let both = |one: &BTreeSet<String>, two: &BTreeSet<String>| {
                                {
                                    // A cuff is folded onto itself.
                                    let both = [shared(&own[0], one)?, shared(&own[1], two)?];
                                    Some(both).filter(|[a, b]| a != b)
                                }
                            };
                            both(&low, &high).or_else(|| both(&high, &low))
                        })
                        .map(|both| (*other, both))
                })?;
        let message = format!(
            "seam \"{held}\" holds \"{a}\" and \"{b}\" already, and not with their right sides together, as seam \"{name}\" needs them"
        );
        Some(out_of_order(message).with_help(format!(
            "sew \"{name}\" first, turn() the work, and then sew \"{held}\""
        )))
    }

    /// Two pieces that were sewn to a closed form right sides together and not turned yet, in a seam that needs their wrong
    /// sides together, as the two layers of a brim are sewn to a hat.
    pub(super) fn is_not_turned(&self, name: &str, seam: &Seam) -> Option<Diagnostic> {
        let layers = fabric_layers(self.design, seam);
        let mut pairs = layers.windows(2).filter(|pair| {
            seam.kind == SeamKind::Plain
                && [pair[0].1.face, pair[1].1.face] == [Face::Down, Face::Up]
        });
        let has = |layer: usize, seam: &Seam, piece: &str| {
            seam.layers[layer].runs.iter().any(|run| run.piece == piece)
        };
        let ([a, b], held) = pairs.find_map(|pair| {
            let of = |i: usize| pair[i].1.runs.iter().map(|run| run.piece.as_str());
            of(0).find_map(|a| {
                of(1).find_map(|b| {
                    let mut inside = self.inside_out.iter().filter(|other| **other != name);
                    let held = inside.find(|other| {
                        let other = &self.design.seams[**other];
                        facing(self.design, other).is_some_and(|[up, down]| {
                            (has(up, other, a) && has(down, other, b))
                                || (has(up, other, b) && has(down, other, a))
                        })
                    })?;
                    Some(([a, b], *held))
                })
            })
        })?;
        // Two pieces that are held at one side only, such as the two sides of a zip, are just folded open.
        if !self.pockets(&self.joined_to(a), &self.sewn).contains(&held) {
            return None;
        }
        let message = format!(
            "\"{a}\" and \"{b}\" lie with their right sides together since seam \"{held}\", but seam \"{name}\" needs their wrong sides together"
        );
        Some(
            Diagnostic::error(Code::NoWayToTurn, message)
                .with_help(format!("turn() the two right side out before \"{name}\"")),
        )
    }
}

/// Whether a hem that is folded over reaches a place of its piece.
fn hem_reaches(design: &Design, edge: &EdgeName, at: Point) -> bool {
    let finish = design
        .pieces
        .get(&edge.piece)
        .and_then(|p| p.finishes.get(&edge.edge));
    let Some(Finish::Hem { depth_mm, .. }) = finish else {
        return false;
    };
    let shape = design.panel_of(&edge.piece);
    let shape = shape.and_then(|p| EdgeShape::new(p, p.edges.get(&edge.edge)?));
    shape.is_some_and(|shape| distance_to(&shape.points, at) < *depth_mm)
}

/// The piece that lies behind a place of another one, once the seam that joins the two is turned.
fn layer_behind<'a>(design: &Design, seam: &'a Seam, piece: &str, at: Point) -> Option<&'a str> {
    const STEPS: u32 = 40;
    /// A facing is narrow. Another piece can as well be the other side of a bag.
    const NARROW: f64 = 0.6;
    let [up, down] = facing(design, seam)?;
    let paths = paths(design, seam);
    let area = |piece: &str| {
        let panel = design.panel_of(piece);
        panel.map_or(0.0, |p| signed_area(&sewing_line(p)).abs())
    };
    [[up, down], [down, up]]
        .into_iter()
        .find_map(|[own, other]| {
            let shares = (0..=STEPS).map(|k| f64::from(k) / f64::from(STEPS));
            let near = shares.filter_map(|share| {
                let leg = paths[own]
                    .leg_at(share)
                    .filter(|leg| leg.run.piece == piece)?;
                Some((leg.shape.at(leg.on_edge(share)).0.distance(at), share))
            });
            let (away, share) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
            let leg = paths[other].leg_at(share)?;
            let behind = leg.run.piece.as_str();
            let (place, way) = leg.shape.at(leg.on_edge(share));
            let is_facing =
                area(behind) < NARROW * area(piece) || is_backing(design, behind, piece);
            let is_there =
                behind != piece && room_ahead(design, behind, place, -outward(way)) > away;
            (is_facing && is_there).then_some(behind)
        })
}

/// Whether a piece is sewn together with another one all around, as the under side of a flap is. An edge that stays raw is
/// where both are sewn on, and one with a hem is the mouth of a bag.
fn is_backing(design: &Design, behind: &str, piece: &str) -> bool {
    let has = |seam: &Seam, piece: &str, edge: Option<&String>| {
        let mut runs = seam.layers.iter().flat_map(|l| &l.runs);
        runs.any(|run| run.piece == piece && edge.is_none_or(|edge| run.edge == *edge))
    };
    let Some((panel, own)) = design.panel_of(behind).zip(design.pieces.get(behind)) else {
        return false;
    };
    panel.outline.iter().all(|edge| {
        let mut seams = design.seams.values();
        let finish = own.finishes.get(edge);
        matches!(finish, Some(Finish::Raw { .. } | Finish::Serged { .. }))
            || seams.any(|seam| has(seam, behind, Some(edge)) && has(seam, piece, None))
    })
}
