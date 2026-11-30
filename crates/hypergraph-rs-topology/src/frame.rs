//! What the caller hands over each time the hypergraph changes.

use std::collections::BTreeSet;

use hypergraph_rs::geometry::{GeometryError, Point};
use hypergraph_rs::Hypergraph;

use crate::TopologyError;

/// One node: a body in the view.
///
/// Every number is the caller's to bind to a quantity of its own: `size` to how much there is
/// of the node, `glow` to how hot or tense it is.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeFrame {
    /// The node's id, unique in the frame.
    pub id: String,
    /// The index of its colour in the palette.
    pub swatch: u16,
    /// Its size, above zero. Its area and its mass follow this.
    pub size: f32,
    /// How brightly it glows, in `[0, 1]`.
    pub glow: f32,
    /// A place it is held at, in plan coordinates. A held node does not move by itself, but the
    /// person can still drag it.
    pub pin: Option<Point>,
}

impl NodeFrame {
    /// A node of size 1, no glow, not held.
    #[must_use]
    pub fn new(id: impl Into<String>, swatch: u16) -> Self {
        Self {
            id: id.into(),
            swatch,
            size: 1.0,
            glow: 0.0,
            pin: None,
        }
    }
}

/// One hyperedge: a hub that holds its members on springs, and a membrane round them.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeFrame {
    /// The hyperedge's id, unique among hyperedges of the frame. It may equal a node's id.
    pub id: String,
    /// The index of its colour in the palette.
    pub swatch: u16,
    /// How busy it is, at least zero. Pulses run from its members to its hub this many times a
    /// second (times the config's `pulse_speed`). Zero sends no pulse.
    pub activity: f32,
    /// Its members and the number on each membership, at least zero. A member at zero is
    /// outside: no spring, and the membrane leaves it out.
    pub members: Vec<(String, f64)>,
}

/// Everything the view shows at one moment.
///
/// Nodes and hyperedges are matched to the previous frame by id: a node in both keeps its
/// body and its place, and only its numbers change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TopologyFrame {
    /// The nodes, in a fixed order. New bodies are made in this order.
    pub nodes: Vec<NodeFrame>,
    /// The hyperedges, in a fixed order.
    pub edges: Vec<EdgeFrame>,
}

fn bad(item: &str, what: &'static str, value: f64, rule: &'static str) -> TopologyError {
    TopologyError::BadNumber {
        item: item.to_owned(),
        what,
        value,
        rule,
    }
}

impl TopologyFrame {
    /// Checks the frame against a palette of `swatches` colours.
    ///
    /// # Errors
    ///
    /// The first fault found, naming its item: a duplicate id, a member that is not a node, a
    /// swatch past the palette, or a number out of its range.
    pub fn validate(&self, swatches: usize) -> Result<(), TopologyError> {
        let mut nodes = BTreeSet::new();
        for n in &self.nodes {
            if !nodes.insert(n.id.as_str()) {
                return Err(TopologyError::DuplicateId(n.id.clone()));
            }
            if usize::from(n.swatch) >= swatches {
                return Err(TopologyError::UnknownSwatch {
                    item: n.id.clone(),
                    index: n.swatch,
                    len: swatches,
                });
            }
            if !(n.size.is_finite() && n.size > 0.0) {
                return Err(bad(&n.id, "size", f64::from(n.size), "above zero"));
            }
            if !(0.0..=1.0).contains(&n.glow) {
                return Err(bad(&n.id, "glow", f64::from(n.glow), "in [0, 1]"));
            }
            if let Some((x, y)) = n.pin {
                if !(x.is_finite() && y.is_finite()) {
                    return Err(GeometryError::NonFinitePosition { item: n.id.clone() }.into());
                }
            }
        }
        let mut edges = BTreeSet::new();
        for e in &self.edges {
            if !edges.insert(e.id.as_str()) {
                return Err(TopologyError::DuplicateId(e.id.clone()));
            }
            if usize::from(e.swatch) >= swatches {
                return Err(TopologyError::UnknownSwatch {
                    item: e.id.clone(),
                    index: e.swatch,
                    len: swatches,
                });
            }
            if !(e.activity.is_finite() && e.activity >= 0.0) {
                return Err(bad(
                    &e.id,
                    "activity",
                    f64::from(e.activity),
                    "at least zero",
                ));
            }
            let mut members = BTreeSet::new();
            for (m, w) in &e.members {
                if !nodes.contains(m.as_str()) {
                    return Err(TopologyError::UnknownMember {
                        edge: e.id.clone(),
                        member: m.clone(),
                    });
                }
                if !members.insert(m.as_str()) {
                    return Err(TopologyError::DuplicateId(format!("{} in {}", m, e.id)));
                }
                if !(w.is_finite() && *w >= 0.0) {
                    return Err(bad(&e.id, "a membership weight", *w, "at least zero"));
                }
            }
        }
        Ok(())
    }

    /// Reads a frame from a hypergraph: every node in `node_ids` order, and the hyperedges
    /// `edges` names, each with its swatch and activity.
    ///
    /// `node` gives each node's look from its id; `weight` reads the number on a membership.
    ///
    /// # Errors
    ///
    /// [`GeometryError::UnknownEdge`] for an edge that is not in the hypergraph.
    pub fn from_hypergraph<N, E, M>(
        h: &Hypergraph<N, E, M>,
        edges: &[(&str, u16, f32)],
        node: impl Fn(&str) -> NodeFrame,
        weight: impl Fn(&M) -> f64,
    ) -> Result<Self, TopologyError> {
        let nodes = h.node_ids().iter().map(|id| node(id)).collect();
        let mut out = Vec::with_capacity(edges.len());
        for &(id, swatch, activity) in edges {
            let members = h
                .members_with_data(id)
                .ok_or_else(|| GeometryError::UnknownEdge(id.to_owned()))?
                .into_iter()
                .map(|(m, data)| (m, weight(data)))
                .collect();
            out.push(EdgeFrame {
                id: id.to_owned(),
                swatch,
                activity,
                members,
            });
        }
        Ok(Self { nodes, edges: out })
    }
}
