//! The sewing machine that steps are rated for: a typical one for the home. Lengths are in millimeters.

/// The way around the free arm, which a tube is pulled over.
pub(crate) const ARM_AROUND: f64 = 330.0;
/// From the needle to the pillar: how far from its opening a tube can be sewn.
pub(crate) const REACH: f64 = 170.0;
/// How high the opening between the needle and the pillar is. Work to the right of the needle goes through it.
pub(crate) const HEIGHT: f64 = 120.0;
/// The length of the presser foot. The layers under it have to lie flat.
pub(crate) const FOOT: f64 = 30.0;
/// Layers up to this thickness feed by themselves.
pub(crate) const THICKNESS: f64 = 4.0;
/// Thicker ones do not fit under the lifted foot.
pub(crate) const LIFT: f64 = 8.0;
