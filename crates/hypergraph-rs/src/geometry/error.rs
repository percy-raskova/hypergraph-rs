//! The errors of the geometry module.

/// What can go wrong in a geometry function.
///
/// In functions that take slices, `item` is the index written as `#<index>`; in functions that read a hypergraph it
/// is the node or edge id.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum GeometryError {
    /// A weight is negative or not finite.
    #[error("weight {value} of {item} is negative or not finite")]
    BadWeight {
        /// The item the weight belongs to.
        item: String,
        /// The weight.
        value: f64,
    },
    /// A position has a coordinate that is not finite.
    #[error("position of {item} is not finite")]
    NonFinitePosition {
        /// The item the position belongs to.
        item: String,
    },
    /// A parameter is out of its range.
    #[error("parameter {name} = {value} is out of range")]
    BadParameter {
        /// The parameter's name.
        name: &'static str,
        /// The value given.
        value: f64,
    },
    /// A row has the wrong count of numbers.
    #[error("{item} has {found} numbers, expected {expected}")]
    CountMismatch {
        /// The item whose row is wrong.
        item: String,
        /// The count expected.
        expected: usize,
        /// The count found.
        found: usize,
    },
    /// A hyperedge is not in the hypergraph.
    #[error("edge {0} is not in the hypergraph")]
    UnknownEdge(String),
    /// A member has a positive weight but no position.
    #[error("member {node} of edge {edge} has a weight but no position")]
    NoPosition {
        /// The edge.
        edge: String,
        /// The member without a position.
        node: String,
    },
    /// A grid would hold more nodes than the limit allows.
    #[error("a grid of {nodes} nodes exceeds the limit of {limit}")]
    GridTooLarge {
        /// The count of grid nodes asked for.
        nodes: usize,
        /// The limit.
        limit: usize,
    },
    /// An id is given twice where ids must be distinct.
    #[error("id {0} is given twice")]
    DuplicateId(String),
    /// A member of an edge is not among the nodes.
    #[error("member {node} of edge {edge} is not a node")]
    UnknownNode {
        /// The edge.
        edge: String,
        /// The member that is not a node.
        node: String,
    },
    /// A node is listed twice among the members of one edge.
    #[error("member {node} of edge {edge} is listed twice")]
    DuplicateMember {
        /// The edge.
        edge: String,
        /// The member listed twice.
        node: String,
    },
    /// The length of a membership is not finite and above zero.
    #[error("membership of {node} in edge {edge} has length {value}, which is not finite and above zero")]
    BadLength {
        /// The edge.
        edge: String,
        /// The member.
        node: String,
        /// The length.
        value: f64,
    },
    /// A connected part of the incidence graph has more vertices than the limit allows.
    #[error("a connected part of {vertices} vertices exceeds the limit of {limit}")]
    TooManyVertices {
        /// The count of vertices (nodes and edges) in the part.
        vertices: usize,
        /// The limit.
        limit: usize,
    },
}
