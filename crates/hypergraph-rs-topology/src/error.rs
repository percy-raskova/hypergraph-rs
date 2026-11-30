//! The one error type of this crate.

use hypergraph_rs::geometry::GeometryError;

/// Why a config or a frame was refused.
///
/// Every variant names the item at fault, so a caller can show the message as it is.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum TopologyError {
    /// A swatch index points past the end of the palette.
    #[error("{item} names swatch {index}, but the palette has {len}")]
    UnknownSwatch {
        /// The node or hyperedge that names it.
        item: String,
        /// The index that was used.
        index: u16,
        /// The number of swatches.
        len: usize,
    },
    /// An id appears twice where each must be unique.
    #[error("{0} appears twice")]
    DuplicateId(String),
    /// A hyperedge names a member that is not a node of the frame.
    #[error("hyperedge {edge} names {member}, which is not a node of the frame")]
    UnknownMember {
        /// The hyperedge.
        edge: String,
        /// The member that is not a node.
        member: String,
    },
    /// A number is `NaN`, infinite, or negative where it must not be.
    #[error("{what} of {item} is {value}; it must be finite and {rule}")]
    BadNumber {
        /// The item that holds the number.
        item: String,
        /// Which number.
        what: &'static str,
        /// The value given.
        value: f64,
        /// What it must be besides finite.
        rule: &'static str,
    },
    /// A frame names no measure, so there is no lens to lay it out by.
    #[error("the frame names no measure; it needs at least one")]
    NoMeasure,
    /// A membership carries more or fewer values than the frame has measures.
    #[error("{member} in {edge} carries {given} values, but the frame has {measures} measures")]
    WeightCount {
        /// The hyperedge.
        edge: String,
        /// The member.
        member: String,
        /// How many values it carries.
        given: usize,
        /// How many measures the frame has.
        measures: usize,
    },
    /// A lens was asked for by a name that is no measure of the frame.
    #[error("{0} is no measure of the frame")]
    UnknownMeasure(String),
    /// A parameter of the config is out of its range.
    #[error("parameter {name} = {value} is out of range")]
    BadParameter {
        /// The parameter's name.
        name: &'static str,
        /// The value given.
        value: f64,
    },
    /// The core's geometry refused its input.
    #[error(transparent)]
    Geometry(#[from] GeometryError),
}
