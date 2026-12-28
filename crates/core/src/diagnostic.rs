//! Findings reported to the author of a design, in a form an agent can act on.

use std::fmt;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    /// Worth knowing, and no mistake.
    Note,
}

/// A stable identifier for a kind of finding. Tests and agents match on it, so a released
/// code is never renamed or reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    /// The design file is not valid Starlark.
    Syntax,
    /// The design file stopped with an error, or ran past a limit.
    Evaluation,
    /// A name refers to something the design does not define.
    UnknownName,
    /// A panel's edges do not form one closed loop.
    OpenOutline,
    /// A panel's outline runs clockwise.
    ClockwiseOutline,
    /// A panel's outline crosses itself.
    CrossedOutline,
    /// A seam's edge run lies outside its edge or has no length.
    BadEdgeRun,
    /// A seam has fewer than two layers, or a layer has no runs.
    IncompleteSeam,
    /// A seam's layers do not have the lengths that its ease asks for.
    SeamLength,
    /// An edge runs on from one seam into another, but an edge that is sewn to it does not.
    SeamJump,
    /// Two edges follow each other in a seam, but are not joined where they meet.
    LooseJoint,
    /// Pieces that are sewn to each other cannot lie on each other.
    CornersApart,
    /// The left and right piece of a pair are sewn in differently.
    UnevenPair,
    /// Part of an edge is in no seam and has no finish.
    UnfinishedEdge,
    /// An edge has a finish, but all of it is in seams.
    UnusedFinish,
    /// The design cuts nothing.
    NoPieces,
    /// A seam is sewn right at the cut edge, or so close to it that it does not hold.
    NoAllowance,
    /// The same part of an edge is used twice.
    EdgeUsedTwice,
    /// Seam allowances make the cut line cross itself.
    AllowanceOverlap,
    /// A mark lies outside its panel.
    MarkOutside,
    /// A piece does not fit across the fabric.
    WiderThanFabric,
    /// A check was skipped because a material property is not known.
    UnknownProperty,
    /// A seam or finish is never worked, or a step comes at the wrong time.
    StepOrder,
    /// The work cannot be turned at that point.
    NoWayToTurn,
    /// The design ends as several things that nothing holds together.
    SeparateParts,
    /// A piece or an edge is too small to be meant.
    TooSmall,
    /// A strap or cord does not lie on its seam, or does not fit through its hem.
    TrimPlace,
    /// Work is stuffed at the wrong time, or through nothing.
    Stuffing,
    /// A loose layer, such as batting, does not belong where it is laid.
    Stacking,
    /// The solver found no values that meet every condition.
    Unsolved,
    /// Nothing decides the value of an unknown.
    Undetermined,
    /// The finished product does not meet a requirement.
    UnmetRequirement,
    /// A step cannot be sewn in this way on the machine.
    CannotSew,
    /// A step needs care, hand work, or a trick.
    HardToSew,
}

/// The name that serde gives it, such as `open-outline`.
impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.serialize(f)
    }
}

/// A position in a design file. Lines and columns start at 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceSpan {
    pub file: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    pub code: Code,
    pub severity: Severity,
    pub message: String,
    pub source: Option<SourceSpan>,
    /// What to change, when the check can tell.
    pub help: Option<String>,
}

impl Diagnostic {
    #[must_use]
    pub fn error(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            source: None,
            help: None,
        }
    }

    #[must_use]
    pub fn warning(code: Code, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(code, message)
        }
    }

    #[must_use]
    pub fn note(code: Code, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Note,
            ..Self::error(code, message)
        }
    }

    #[must_use]
    pub fn at(mut self, source: Option<SourceSpan>) -> Self {
        self.source = source;
        self
    }

    #[must_use]
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
}
