//! A layer that is longer or shorter than the first one of its seam. A little more length is eased in, and
//! much more is gathered, unless the first layer stretches that far. A shorter layer is stretched while it is sewn.

use crate::geometry::measured::listed;
use crate::geometry::path::{Path, paths, run_names};
use crate::sewability::hem::stretch_along;
use crate::sewability::{Ease, Found};
use crate::{Construction, Design, Layer, Operation, Seam};

/// As a share of the length. More than this shows as small folds.
const EASED: f64 = 0.1;
/// How far a woven fabric gives when nothing more is known about it.
const WOVEN: f64 = 0.03;

/// What to do with the differences, for the step that sews the seam. `name` names the edges of a layer.
pub(crate) fn told(design: &Design, seam: &Seam, name: impl Fn(&Layer) -> String) -> Vec<String> {
    /// A band of rib is cut to two thirds of what it is sewn to, or longer. With more than that, gathers are meant.
    const BAND: f64 = 0.5;
    let layers = &seam.layers;
    if layers.iter().all(|l| (l.ease_ratio - 1.0).abs() < 1e-6) {
        return Vec::new();
    }
    let first = paths(design, seam).into_iter().next();
    let gives = first.and_then(|path| stretch(design, &path)).unwrap_or(0.0);
    let mut smocked = design
        .steps
        .iter()
        .filter_map(|step| match &step.operation {
            Operation::Smock { piece, .. } => Some(piece),
            _ => None,
        });
    let is_smocked =
        |layer: &Layer, piece: &String| layer.runs.iter().any(|run| run.piece == *piece);
    if let Some(layer) = layers.iter().find(|l| l.ease_ratio > 1.0 + 1e-6)
        && smocked.any(|piece| is_smocked(layer, piece))
    {
        return vec![format!(
            "{} is as long as it needs to be once it is smocked",
            name(layer)
        )];
    }
    let mut alike: Vec<(f64, Vec<String>)> = Vec::new();
    for layer in layers {
        let more = layer.ease_ratio - 1.0;
        if more.abs() < 1e-6 {
            continue;
        }
        match alike.iter_mut().find(|(m, _)| (m - more).abs() < 1e-6) {
            Some((_, names)) => names.push(name(layer)),
            None => alike.push((more, vec![name(layer)])),
        }
    }
    let told = alike.into_iter().map(|(more, names)| {
        let percent = 100.0 * more.abs();
        let percent = if percent < 1.0 {
            format!("{percent:.1}")
        } else {
            format!("{percent:.0}")
        };
        let (is, it) = if names.len() == 1 {
            ("is", "it")
        } else {
            ("are", "them")
        };
        let (longer, how) = match more {
            more if more < 0.0 => ("shorter", format!("stretch {it} to fit while you sew")),
            more if more <= EASED => ("longer", format!("ease {it} in")),
            more if more <= gives.min(BAND) => (
                "longer",
                format!("stretch {} to fit while you sew", name(&layers[0])),
            ),
            _ => ("longer", format!("gather {it} to fit first")),
        };
        format!("{} {is} {percent} percent {longer}: {how}", listed(names))
    });
    told.collect()
}

/// What the author of a layer can have meant with `ratio` times the length of the first one. `None` when its
/// fabric cannot do that.
pub(crate) fn meant(
    design: &Design,
    seam: &Seam,
    layer: usize,
    ratio: f64,
) -> Option<&'static str> {
    let paths = paths(design, seam);
    let layer_so_long = Layer {
        ease_ratio: ratio,
        ..seam.layers.get(layer)?.clone()
    };
    if one(design, &layer_so_long, paths.get(layer)?).is_some() {
        return None;
    }
    Some(match ratio - 1.0 {
        more if more < 0.0 => "stretched",
        more if more <= EASED => "eased in",
        _ => "gathered",
    })
}

/// Layers whose fabric cannot do what [`told`] says.
pub(crate) fn rate(design: &Design, seam: &Seam, paths: &[Path]) -> Vec<Found> {
    let layers = seam.layers.iter().zip(paths);
    layers
        .filter_map(|(layer, path)| one(design, layer, path))
        .collect()
}

fn one(design: &Design, layer: &Layer, path: &Path) -> Option<Found> {
    /// Leather hardly bunches up, and its folds stay visible.
    const LEATHER: f64 = 0.05;
    /// Three times the length is a full gather. Four times is one for sheer fabrics.
    const FULL: f64 = 3.0;
    const SHEER: f64 = 4.0;
    let ratio = layer.ease_ratio;
    let edges = || run_names(design, &layer.runs).join(" + ");
    let percent = |share: f64| format!("{:.0} percent", 100.0 * share);
    if ratio < 1.0 - 1e-6 {
        let wanted = 1.0 / ratio - 1.0;
        let stretch = stretch(design, path)?;
        return (wanted > stretch).then(|| {
            let reason = format!(
                "{} has to stretch by {} to fit, and gives {}",
                edges(),
                percent(wanted),
                percent(stretch)
            );
            let instead = "make it longer, or of a fabric that stretches further. To gather the other layer instead, list the shorter one first, and give the longer one the ease";
            (Ease::Impossible, reason, Some(instead.to_owned()))
        });
    }
    let is_leather = path.legs.iter().any(|leg| {
        let material = design.material_of(&leg.run.piece);
        material.is_some_and(|m| m.construction == Construction::Leather)
    });
    if is_leather && ratio - 1.0 > LEATHER {
        let reason = format!(
            "{} is {} longer, and leather is neither eased in nor gathered",
            edges(),
            percent(ratio - 1.0)
        );
        let instead = "make both edges alike, or take up the difference with darts or pleats";
        return Some((Ease::Impossible, reason, Some(instead.to_owned())));
    }
    let ease = match ratio {
        r if r > SHEER => Ease::Impossible,
        r if r > FULL => Ease::Difficult,
        _ => return None,
    };
    let reason = format!(
        "{} is gathered from {ratio:.1} times the length. More than {FULL:.0} times is for sheer fabrics",
        edges()
    );
    let instead = "make it shorter. A small ease needs its unit: 5 * pct";
    Some((ease, reason, Some(instead.to_owned())))
}

/// How far a layer stretches along its seam, where that is least. `None` for a knit of which nothing is known.
fn stretch(design: &Design, path: &Path) -> Option<f64> {
    const PLACES: u32 = 8;
    let mut least = f64::INFINITY;
    for i in 0..=PLACES {
        let at = f64::from(i) / f64::from(PLACES);
        let leg = path.leg_at(at)?;
        let material = design.material_of(&leg.run.piece)?;
        let gives = match (material.stretch, material.construction) {
            (Some(_), _) => stretch_along(design, &leg.run.piece, leg.shape.at(leg.on_edge(at)).1),
            (None, Construction::Knit) => return None,
            (None, _) => WOVEN,
        };
        least = least.min(gives);
    }
    Some(least)
}
