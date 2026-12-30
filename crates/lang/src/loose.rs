//! Batting, felt, and interfacing that no seam holds stay as they are cut, and an author need not say so.

use seamwright_core::{Construction, Design, Finish};

/// Gives raw edges to every piece without sides that has no seam and no finish at all. A piece that has some of
/// them is left to the check for forgotten edges.
pub(crate) fn leave_raw(design: &mut Design) {
    let is_loose = |name: &String| {
        let piece = &design.pieces[name];
        let material = design.material_of(name);
        let mut runs = design
            .seams
            .values()
            .flat_map(|s| &s.layers)
            .flat_map(|l| &l.runs);
        piece.finishes.is_empty()
            && material.is_some_and(|m| m.construction == Construction::Nonwoven)
            && !runs.any(|r| r.piece == *name)
    };
    let loose: Vec<String> = design
        .pieces
        .keys()
        .filter(|n| is_loose(n))
        .cloned()
        .collect();
    for name in loose {
        let outline = design.panel_of(&name).map(|p| p.outline.clone());
        let raw = Finish::Raw { allowance_mm: 0.0 };
        let edges = outline.unwrap_or_default().into_iter().map(|e| (e, raw));
        if let Some(piece) = design.pieces.get_mut(&name) {
            piece.finishes = edges.collect();
        }
    }
}
