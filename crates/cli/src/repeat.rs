//! Steps that do again what the steps before them did, with other pieces of the same shapes: the
//! second leg of a toy. They are told once.

use std::collections::BTreeMap;
use std::ops::Range;

use seamwright_kernel::seam_letters;
use seamwright_model::{Design, Seam, SeamKind};
use serde_json::Value;

use crate::describe::{instructions, told};
use crate::range::SizeRange;

/// The text of a repeat has to be this much shorter than what it stands for.
const GAIN: f64 = 0.6;

/// Steps that repeat others. Steps count from 0.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Repeat {
    pub steps: Range<usize>,
    /// The first of the steps that are repeated.
    pub of: usize,
    pub text: String,
}

impl Repeat {
    pub fn numbers(&self) -> String {
        numbers(self.steps.start, self.steps.len())
    }
}

/// "4", "4 and 5", or "4 to 6", counted from 1.
fn numbers(first: usize, count: usize) -> String {
    let (first, last) = (first + 1, first + count);
    match count {
        1 => first.to_string(),
        2 => format!("{first} and {last}"),
        _ => format!("{first} to {last}"),
    }
}

/// The repeats that all sizes have in common.
pub(crate) fn repeats(range: &SizeRange) -> Vec<Repeat> {
    let mut all = range.sizes.iter().map(|sized| repeats_in(&sized.design));
    let first = all.next().unwrap_or_default();
    if all.all(|other| other == first) {
        first
    } else {
        Vec::new()
    }
}

fn repeats_in(design: &Design) -> Vec<Repeat> {
    if !design.structure_errors().is_empty() {
        return Vec::new();
    }
    let texts = instructions(design);
    let letters = seam_letters(design);
    let mut out: Vec<Repeat> = Vec::new();
    let mut at = 1;
    while at < texts.len() {
        let longest = at.min(texts.len() - at);
        let found = (1..=longest).rev().find_map(|count| {
            let before = at - count;
            // What a repeat repeats is where the text is.
            let known = out.iter().find(|r| r.steps == (before..at));
            let of = known.map_or(before, |r| r.of);
            let is_told = out
                .iter()
                .all(|r| r.steps.end <= of || r.steps.start >= of + count);
            let names = is_told.then(|| Names::of(design, of..of + count, at..at + count))??;
            let is_same = (0..count)
                .all(|i| names.is_same_text(design, &letters, &texts[of + i], &texts[at + i]));
            let text = names.text(design, &letters, of, count);
            let whole: usize = texts[at..at + count].iter().map(String::len).sum();
            #[expect(
                clippy::cast_precision_loss,
                reason = "a text has some hundred letters"
            )]
            let is_shorter = (text.len() as f64) < GAIN * whole as f64;
            (is_same && is_shorter).then_some(Repeat {
                steps: at..at + count,
                of,
                text,
            })
        });
        at = found.as_ref().map_or(at + 1, |r| r.steps.end);
        out.extend(found);
    }
    out
}

/// Which name of the steps before each name stands for, as pairs of a new and an earlier name.
#[derive(Default)]
struct Names<'a> {
    pieces: Vec<(&'a str, &'a str)>,
    seams: Vec<(&'a str, &'a str)>,
    trims: Vec<(&'a str, &'a str)>,
}

fn pair<'a>(pairs: &mut Vec<(&'a str, &'a str)>, new: &'a str, old: &'a str) -> Option<bool> {
    let known = pairs.iter().find(|(n, o)| *n == new || *o == old);
    match known {
        Some(known) if *known == (new, old) => Some(false),
        Some(_) => None,
        None => {
            pairs.push((new, old));
            Some(true)
        }
    }
}

impl<'a> Names<'a> {
    /// `None` when the steps do not do the same.
    fn of(design: &'a Design, old: Range<usize>, new: Range<usize>) -> Option<Self> {
        let mut names = Self::default();
        for (old, new) in old.zip(new) {
            let (old, new) = (&design.steps[old], &design.steps[new]);
            let values = [old, new].map(|step| serde_json::to_value(step).ok());
            let [Some(old), Some(new)] = values else {
                return None;
            };
            names.compare(design, "", &old, &new)?;
        }
        let is_new = |pairs: &[(&str, &str)]| pairs.iter().any(|(new, old)| new != old);
        let has_new = is_new(&names.pieces) || is_new(&names.seams) || is_new(&names.trims);
        // "The front for the back, and the back for the front" says nothing to a reader.
        let changed = names.pieces.iter().filter(|(new, old)| new != old);
        let is_swapped = |(new, _): &(&str, &str)| names.pieces.iter().any(|(_, old)| old == new);
        let is_clear = !changed.clone().any(is_swapped);
        (has_new && is_clear).then_some(names)
    }

    /// Compares two parts of steps or seams, and notes which names stand for each other. `key` is what
    /// the part is called.
    fn compare(&mut self, design: &'a Design, key: &str, old: &Value, new: &Value) -> Option<()> {
        let is_same = match (old, new) {
            (Value::Object(old), Value::Object(new)) => {
                if old.len() != new.len() {
                    return None;
                }
                // The title of the right leg is another one than that of the left leg.
                for (key, old) in old.iter().filter(|(key, _)| *key != "title") {
                    self.compare(design, key, old, new.get(key)?)?;
                }
                true
            }
            (Value::Array(old), Value::Array(new)) => {
                if old.len() != new.len() {
                    return None;
                }
                // The name of a list says what is in it: `pieces`.
                let key = key.trim_end_matches('s');
                for (old, new) in old.iter().zip(new) {
                    self.compare(design, key, old, new)?;
                }
                true
            }
            (Value::Number(old), Value::Number(new)) => {
                (old.as_f64()? - new.as_f64()?).abs() < 1e-6
            }
            (Value::String(old), Value::String(new)) => match key {
                "piece" | "onto" | "into" => return self.piece(design, old, new),
                "seam" => return self.seam(design, old, new),
                "trim" => return self.trim(design, old, new),
                _ => old == new,
            },
            _ => old == new,
        };
        is_same.then_some(())
    }

    fn piece(&mut self, design: &'a Design, old: &str, new: &str) -> Option<()> {
        let (old, mine) = design.pieces.get_key_value(old)?;
        let (new, other) = design.pieces.get_key_value(new)?;
        let is_alike = mine.panel == other.panel && mine.finishes == other.finishes;
        pair(&mut self.pieces, new, old).filter(|_| is_alike || old == new)?;
        Some(())
    }

    fn seam(&mut self, design: &'a Design, old: &str, new: &str) -> Option<()> {
        let (old, mine) = design.seams.get_key_value(old)?;
        let (new, other) = design.seams.get_key_value(new)?;
        if !pair(&mut self.seams, new, old)? {
            return Some(());
        }
        // On mirrored pieces the same edges follow each other the other way around.
        let known = (self.pieces.clone(), self.trims.clone());
        for other in [other.clone(), backward(other)] {
            let values = [mine, &other].map(|seam| serde_json::to_value(seam).ok());
            let [Some(mine), Some(other)] = values else {
                return None;
            };
            if self.compare(design, "", &mine, &other).is_some() {
                return Some(());
            }
            (self.pieces, self.trims) = known.clone();
        }
        None
    }

    fn trim(&mut self, design: &'a Design, old: &str, new: &str) -> Option<()> {
        let (old, mine) = design.trims.get_key_value(old)?;
        let (new, other) = design.trims.get_key_value(new)?;
        // The strip that a strap is made of has its name.
        let [fabric, other_fabric] = [old, new].map(|n| design.panel_of(n).map(|p| &p.material));
        let is_alike = mine == other && fabric == other_fabric;
        pair(&mut self.trims, new, old).filter(|_| is_alike)?;
        Some(())
    }

    /// Whether two instructions say the same of different pieces, in whatever order they name them.
    fn is_same_text(
        &self,
        design: &Design,
        letters: &BTreeMap<String, String>,
        old: &str,
        new: &str,
    ) -> bool {
        let without = |text: &str, seams: &mut dyn Iterator<Item = &str>| {
            let mut text = text.to_owned();
            for seam in seams {
                let label = format!("{} ({})", letters[seam], told(design, seam));
                text = text.replace(&label, "");
            }
            text
        };
        let old = without(old, &mut self.seams.iter().map(|s| s.1));
        let new = without(new, &mut self.seams.iter().map(|s| s.0));
        let known = self.pieces.iter().chain(&self.trims);
        let known: BTreeMap<&str, &str> = known.copied().collect();
        let words = |text: &'_ str, is_new: bool| {
            let is_part = |c: char| c.is_alphanumeric() || c == '_';
            let words = text.split(|c| !is_part(c)).filter(|w| !w.is_empty());
            let old_name =
                |word: &str| (*known.get(word).filter(|_| is_new).unwrap_or(&word)).to_owned();
            let mut words: Vec<String> = words.map(old_name).collect();
            words.sort_unstable();
            words
        };
        words(&old, false) == words(&new, true)
    }

    fn text(
        &self,
        design: &Design,
        letters: &BTreeMap<String, String>,
        first: usize,
        count: usize,
    ) -> String {
        let plural = if count == 1 { "" } else { "s" };
        let steps = format!("step{plural} {}", numbers(first, count));
        let word = self.common_word();
        let kind = |seam: &str| match design.seams[seam].kind {
            SeamKind::Dart => "dart",
            SeamKind::Pleat => "pleat",
            _ => "seam",
        };
        let seams = self.seams.iter().filter(|(new, old)| new != old);
        let mut changed: Vec<String> = seams
            .map(|(new, old)| {
                let name = if word.is_some() {
                    String::new()
                } else {
                    format!(" ({})", told(design, new))
                };
                let kind = kind(new);
                format!(
                    "{kind} {}{name} for {kind} {}",
                    letters[*new], letters[*old]
                )
            })
            .collect();
        if let Some((new, old)) = word {
            changed.insert(0, format!("\"{new}\" for \"{old}\" in every name"));
        } else {
            let others = self.pieces.iter().chain(&self.trims);
            let others = others.filter(|(new, old)| new != old);
            changed.extend(others.map(|(new, old)| format!("{new} for {old}")));
        }
        format!("The same as {steps}, with {}", changed.join(", "))
    }

    /// The word that all new names have in place of an earlier one, such as "right" for "left".
    fn common_word(&self) -> Option<(&'a str, &'a str)> {
        let parts = |name: &'a str| -> Vec<&'a str> { name.split(['_', '.']).collect() };
        let mut found: Option<(&str, &str)> = None;
        let all = || self.pieces.iter().chain(&self.trims).chain(&self.seams);
        for (new, old) in all().filter(|(new, old)| new != old) {
            let (new, old) = (parts(new), parts(old));
            let mut differ = new.iter().zip(&old).filter(|(a, b)| a != b);
            let (Some((a, b)), None) = (differ.next(), differ.next()) else {
                return None;
            };
            if new.len() != old.len() || found.is_some_and(|known| known != (*a, *b)) {
                return None;
            }
            found = Some((a, b));
        }
        // A name that stays must not have the word.
        let (_, word) = found?;
        let stays = |(new, old): &(&'a str, &'a str)| new == old && parts(old).contains(&word);
        (!all().any(stays)).then_some(found?)
    }
}

/// The seam sewn from its other end.
fn backward(seam: &Seam) -> Seam {
    let mut out = seam.clone();
    for layer in &mut out.layers {
        layer.runs.reverse();
    }
    out.opening = seam.opening.map(|(start, end)| (1.0 - end, 1.0 - start));
    for caught in &mut out.caught {
        caught.at = 1.0 - caught.at;
    }
    out.caught.reverse();
    out
}

#[cfg(test)]
mod tests {
    use seamwright_lang::evaluate;

    use super::*;

    /// Legs of two layers. The right one is mirrored, so its edges follow each other the other way.
    const LEGS: &str = r#"
load("@blocks/shapes.star", "rectangle")
f = material("f", construction = "woven", usable_width = 1 * m, origin = assumed_from("a test"))
shape, other = [rectangle(n, f, 6 * cm, 9 * cm) for n in ["leg", "arm"]]
def leg(side, shape, allowance = 7 * mm, mirrored = False):
    outer = piece("leg_%s_outer" % side, shape, mirrored = mirrored)
    inner = piece("leg_%s_inner" % side, shape, mirrored = not mirrored)
    edges = lambda p: [p.left, p.bottom, p.right][::-1 if mirrored else 1]
    seam("leg_" + side, edges(outer), edges(inner), allowance = allowance)
    return [sew("leg_" + side), turn(through = outer.top), manual("Stuff the leg")]
"#;

    fn told(steps: &str) -> Vec<(String, String)> {
        let design = evaluate("t.star", &format!("{LEGS}steps({steps})\n")).expect("it runs");
        let repeats = repeats_in(&design).into_iter();
        repeats.map(|r| (r.numbers(), r.text)).collect()
    }

    #[test]
    fn a_second_leg_is_told_once() {
        let found = told("leg('left', shape) + leg('right', shape, mirrored = True)");
        let text = "The same as steps 1 to 3, with \"right\" for \"left\" in every name, seam B for seam A";
        assert_eq!(found, [("4 to 6".to_owned(), text.to_owned())]);
        let three = told("[s for side in ['one', 'two', 'three'] for s in leg(side, shape)]");
        assert_eq!(three.len(), 2);
        assert!(
            three[1].1.contains("steps 1 to 3") && three[1].1.contains("\"three\" for \"one\""),
            "{three:?}"
        );
    }

    #[test]
    fn what_differs_is_told_in_full() {
        for steps in [
            "leg('left', shape) + leg('right', other)",
            "leg('left', shape) + leg('right', shape, allowance = 8 * mm)",
        ] {
            let found = told(steps);
            assert!(
                found.iter().all(|(_, text)| !text.contains("seam")),
                "{found:?}"
            );
        }
    }
}
