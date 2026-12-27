//! What a sewing machine can reach and hold, for rating how a step sews.

use serde::{Deserialize, Serialize};

/// The limits of a machine, in millimeters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    pub name: String,
    /// The way around the free arm, which a tube is pulled over. 0 for a flat bed without one.
    pub arm_around: f64,
    /// From the needle to the pillar: how far from its opening a tube can be sewn.
    pub reach: f64,
    /// How high the opening between the needle and the pillar is. Work to the right of the needle goes
    /// through it.
    pub height: f64,
    /// The length of the presser foot. The layers under it have to lie flat.
    pub foot_length: f64,
    /// Layers up to this thickness feed by themselves.
    pub thickness: f64,
    /// Thicker ones do not fit under the lifted foot.
    pub lift: f64,
}

impl Default for Machine {
    /// A typical machine for the home.
    fn default() -> Self {
        Self {
            name: "home".into(),
            arm_around: 330.0,
            reach: 170.0,
            height: 120.0,
            foot_length: 30.0,
            thickness: 4.0,
            lift: 8.0,
        }
    }
}

/// How well a step can be sewn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    /// The work lies flat, or as it wants to.
    Natural,
    /// It can be done with care, by hand, or with a trick.
    Difficult,
    /// It cannot be done in this way on this machine.
    Impossible,
}

/// Why a step is not natural to sew.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Obstacle {
    /// The place of the step in [`crate::Design::steps`].
    pub step: usize,
    pub ease: Ease,
    pub reason: String,
    /// Another way to do it, when there is a better one.
    pub instead: Option<String>,
}
