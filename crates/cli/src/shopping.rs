//! What to buy besides fabric, for one design or for several together.

use std::collections::{BTreeMap, BTreeSet};

use seamwright_kernel::{bought, finished_length_mm, layer_lengths, zip_length_mm};
use seamwright_model::{BoughtKind, Design, EdgeName, Finish, Operation, SeamKind};

use crate::describe::length;
use crate::lists::{about, centimeters, stuffing};

/// Things that are bought by name, in the order in which they were asked for first.
#[derive(Default)]
struct Named<T>(Vec<(String, T)>);

impl<T: Default> Named<T> {
    fn of(&mut self, name: &str) -> &mut T {
        let known = self.0.iter().position(|(n, _)| n == name);
        let at = known.unwrap_or_else(|| {
            self.0.push((name.to_owned(), T::default()));
            self.0.len() - 1
        });
        &mut self.0[at].1
    }
}

/// What some designs need, added up.
#[derive(Default)]
struct Needs {
    /// By what it is with its width: the lengths that are cut from it.
    strips: Named<Vec<f64>>,
    zips: Named<usize>,
    /// Grams, liters, and grams for each liter.
    /// Grams, liters, and grams in a liter. Only liters of what is no fiber.
    fillings: BTreeMap<String, (f64, f64, Option<f64>)>,
    is_guess: bool,
    binding_mm: f64,
    threads: BTreeSet<String>,
    /// How many, and what length.
    things: Named<(Option<usize>, Option<f64>)>,
}

/// The zips that seams hold by their sides.
fn zips(design: &Design) -> impl Iterator<Item = String> {
    design.zippers.iter().map(|(name, zipper)| {
        let least = if zipper.length_mm.is_none() {
            " or longer"
        } else {
            ""
        };
        format!(
            "{}, {} wide with its tape: {}{least}, for \"{name}\"",
            zipper.what,
            length(zipper.width_mm),
            centimeters(zip_length_mm(design, name))
        )
    })
}

/// The length of all edges that a binding goes around.
fn binding_mm(design: &Design) -> f64 {
    let mut binding = 0.0;
    for (name, piece) in &design.pieces {
        let bound = piece.finishes.iter().filter(|(_, f)| **f == Finish::Bound);
        let edges: Vec<EdgeName> = bound
            .map(|(edge, _)| EdgeName {
                piece: name.clone(),
                edge: edge.clone(),
            })
            .collect();
        binding += finished_length_mm(design, &edges);
    }
    let seams = design.seams.values().filter(|s| s.kind == SeamKind::Bound);
    let seams = seams.filter_map(|s| layer_lengths(design, s).first().map(|l| l.first_mm));
    binding + seams.sum::<f64>()
}

impl Needs {
    fn add(&mut self, design: &Design) {
        let make = design.make;
        #[expect(clippy::cast_precision_loss, reason = "it is at most 1000")]
        let times = make as f64;
        for strip in bought(design) {
            let thick = if strip.kind == BoughtKind::Cord {
                "thick"
            } else {
                "wide"
            };
            let what = format!("{}, {} {thick}", strip.what, length(strip.width_mm));
            let lengths = self.strips.of(&what);
            for _ in 0..make {
                lengths.extend(&strip.lengths_mm);
            }
        }
        for step in &design.steps {
            if let Operation::Zip { seam, what } = &step.operation
                && let Some((from, to)) = design.seams[seam].opening
            {
                let total = layer_lengths(design, &design.seams[seam])
                    .first()
                    .map_or(0.0, |l| l.first_mm);
                let long = centimeters((to - from) * total);
                *self
                    .zips
                    .of(&format!("{what}, {long} long, for seam \"{seam}\"")) += make;
            }
            if let Operation::Embroider { thread, .. } = &step.operation {
                self.threads.insert(thread.clone());
            }
            self.is_guess |= matches!(
                step.operation,
                Operation::Stuff {
                    volume_mm3: None,
                    ..
                }
            );
        }
        for zip in zips(design) {
            *self.zips.of(&zip) += make;
        }
        for step in 0..design.steps.len() {
            if let Some((name, grams, liters)) = stuffing(design, step) {
                let sum = self.fillings.entry(name.to_owned()).or_default();
                sum.0 += times * grams.unwrap_or_default();
                sum.1 += times * liters;
                sum.2 = design.fillings[name].grams_per_liter;
            }
        }
        self.binding_mm += times * binding_mm(design);
        for item in &design.purchases {
            let sum = self.things.of(&item.what);
            if let Some(count) = item.count {
                *sum.0.get_or_insert_default() += make * count as usize;
            }
            if let Some(mm) = item.length_mm {
                *sum.1.get_or_insert_default() += times * mm;
            }
        }
    }

    fn lines(self) -> Vec<String> {
        let mut out = Vec::new();
        for (what, lengths) in self.strips.0 {
            // Each piece is cut to whole centimeters, so those are added up.
            let total: f64 = lengths
                .iter()
                .map(|l| (l / 10.0 - 1e-6).ceil() * 10.0)
                .sum();
            let pieces: Vec<String> = lengths.iter().map(|l| centimeters(*l)).collect();
            let cut = if pieces.len() > 1 {
                format!(", cut into {}", pieces.join(" + "))
            } else {
                String::new()
            };
            out.push(format!("{what}: {}{cut}", centimeters(total)));
        }
        for (what, count) in self.zips.0 {
            out.push(if count > 1 {
                format!("{count} x {what}")
            } else {
                what
            });
        }
        for (name, (grams, liters, density)) in self.fillings {
            let guess = if self.is_guess {
                ". A rough guess from the size of the pieces"
            } else {
                ""
            };
            let liters = about(liters);
            out.push(match density {
                Some(density) => format!(
                    "{name}: about {} g for {liters} liters, at {density:.0} g per liter{guess}",
                    about(grams)
                ),
                None => format!(
                    "{name}: about {liters} liters{guess}. Its weight depends on what it is"
                ),
            });
        }
        if self.binding_mm > 0.0 {
            out.push(format!(
                "Binding: {} of edges to bind, and some more for the joins",
                centimeters(self.binding_mm)
            ));
        }
        out.extend(self.threads);
        for (what, (count, long)) in self.things.0 {
            let count = count.map_or(String::new(), |n| format!("{n} x "));
            let long = long.map_or(String::new(), |mm| format!(", {}", centimeters(mm)));
            out.push(format!("{count}{what}{long}"));
        }
        out
    }
}

/// What to buy besides fabric for all that is made of some designs. They must have no structure errors.
#[must_use]
pub fn shopping_list(designs: &[&Design]) -> Vec<String> {
    let mut needs = Needs::default();
    for design in designs {
        needs.add(design);
    }
    needs.lines()
}
