//! What the caller hands over each time the hypergraph changes.

use std::collections::BTreeSet;

use hypergraph_rs::geometry::GeometryError;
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
}

impl NodeFrame {
    /// A node of size 1, no glow.
    #[must_use]
    pub fn new(id: impl Into<String>, swatch: u16) -> Self {
        Self {
            id: id.into(),
            swatch,
            size: 1.0,
            glow: 0.0,
        }
    }
}

/// A quantity a membership can carry, and so a lens the view can be laid out by.
///
/// The view is laid out by one measure at a time: under that lens a membership of value `w`
/// is a link of length `unit * reference / w` (see [`TopologyConfig`](crate::TopologyConfig)),
/// so a membership worth `reference` is `unit` long and one worth more holds its member
/// closer. The reference is the caller's statement of scale: it should stay the same from
/// frame to frame, so that the size of the picture under one lens can be compared over time.
/// Distances under two lenses are in different units and are not comparable; their shapes
/// are.
#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    /// The measure's name, unique in the frame. It names the lens in [`ShowLens`](crate::ShowLens)
    /// and [`TopologySolved`](crate::TopologySolved).
    pub name: String,
    /// The value drawn at length `unit`. Finite and above zero.
    pub reference: f64,
}

impl Measure {
    /// A measure named `name` whose value `reference` is drawn at length `unit`.
    #[must_use]
    pub fn new(name: impl Into<String>, reference: f64) -> Self {
        Self {
            name: name.into(),
            reference,
        }
    }
}

/// One membership: a node in a hyperedge, and what the membership carries.
#[derive(Clone, Debug, PartialEq)]
pub struct MemberFrame {
    /// The member, a node of the frame.
    pub node: String,
    /// One value for each of the frame's measures, in their order, each at least zero. Under
    /// a lens whose value here is zero the member is outside: no link in the layout, no line,
    /// and the membrane leaves it out.
    pub weights: Vec<f64>,
}

impl MemberFrame {
    /// `node`, carrying `weights`, one for each of the frame's measures.
    #[must_use]
    pub fn new(node: impl Into<String>, weights: Vec<f64>) -> Self {
        Self {
            node: node.into(),
            weights,
        }
    }
}

/// One hyperedge: a hub joined to its members, and a membrane round them.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeFrame {
    /// The hyperedge's id, unique among hyperedges of the frame. It may equal a node's id.
    pub id: String,
    /// The index of its colour in the palette.
    pub swatch: u16,
    /// How busy it is, at least zero. Pulses run from its members to its hub this many times a
    /// second (times the config's `pulse_speed`). Zero sends no pulse.
    pub activity: f32,
    /// Its members, each with what its membership carries.
    pub members: Vec<MemberFrame>,
}

/// Everything the view shows at one moment.
///
/// Nodes and hyperedges are matched to the previous frame by id: a node in both keeps its
/// body and travels from where it stands to its new place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TopologyFrame {
    /// What memberships carry, at least one: the lenses the view can be laid out by. The
    /// first is the lens until the caller asks for another.
    pub measures: Vec<Measure>,
    /// The nodes, in a fixed order. New bodies are made in this order.
    pub nodes: Vec<NodeFrame>,
    /// The hyperedges, in a fixed order.
    pub edges: Vec<EdgeFrame>,
}

/// A hyperedge as one lens sees it: each membership's value in units of the measure's
/// reference.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LensedEdge {
    pub id: String,
    pub swatch: u16,
    pub activity: f32,
    pub members: Vec<(String, f64)>,
}

/// A frame as one lens sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lensed {
    pub nodes: Vec<NodeFrame>,
    pub edges: Vec<LensedEdge>,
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
        if self.measures.is_empty() {
            return Err(TopologyError::NoMeasure);
        }
        let mut names = BTreeSet::new();
        for m in &self.measures {
            if !names.insert(m.name.as_str()) {
                return Err(TopologyError::DuplicateId(format!("measure {}", m.name)));
            }
            if !(m.reference.is_finite() && m.reference > 0.0) {
                return Err(bad(&m.name, "reference", m.reference, "above zero"));
            }
        }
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
            for m in &e.members {
                if !nodes.contains(m.node.as_str()) {
                    return Err(TopologyError::UnknownMember {
                        edge: e.id.clone(),
                        member: m.node.clone(),
                    });
                }
                if !members.insert(m.node.as_str()) {
                    return Err(TopologyError::DuplicateId(format!(
                        "{} in {}",
                        m.node, e.id
                    )));
                }
                if m.weights.len() != self.measures.len() {
                    return Err(TopologyError::WeightCount {
                        edge: e.id.clone(),
                        member: m.node.clone(),
                        given: m.weights.len(),
                        measures: self.measures.len(),
                    });
                }
                for w in &m.weights {
                    if !(w.is_finite() && *w >= 0.0) {
                        return Err(bad(&e.id, "a membership weight", *w, "at least zero"));
                    }
                }
            }
        }
        Ok(())
    }

    /// The index of the measure named `name`.
    #[must_use]
    pub fn measure_index(&self, name: &str) -> Option<usize> {
        self.measures.iter().position(|m| m.name == name)
    }

    /// The frame as the lens of measure `lens` sees it: each membership's value divided by the
    /// measure's reference. `lens` must be a measure of a checked frame.
    pub(crate) fn through(&self, lens: usize) -> Lensed {
        let reference = self.measures[lens].reference;
        Lensed {
            nodes: self.nodes.clone(),
            edges: self
                .edges
                .iter()
                .map(|e| LensedEdge {
                    id: e.id.clone(),
                    swatch: e.swatch,
                    activity: e.activity,
                    members: e
                        .members
                        .iter()
                        .map(|m| (m.node.clone(), m.weights[lens] / reference))
                        .collect(),
                })
                .collect(),
        }
    }

    /// Reads a frame from a hypergraph: every node in `node_ids` order, and the hyperedges
    /// `edges` names, each with its swatch and activity.
    ///
    /// `node` gives each node's look from its id; `weights` reads what a membership carries,
    /// one value for each of `measures`.
    ///
    /// # Errors
    ///
    /// [`GeometryError::UnknownEdge`] for an edge that is not in the hypergraph.
    pub fn from_hypergraph<N, E, M>(
        h: &Hypergraph<N, E, M>,
        measures: Vec<Measure>,
        edges: &[(&str, u16, f32)],
        node: impl Fn(&str) -> NodeFrame,
        weights: impl Fn(&M) -> Vec<f64>,
    ) -> Result<Self, TopologyError> {
        let nodes = h.node_ids().iter().map(|id| node(id)).collect();
        let mut out = Vec::with_capacity(edges.len());
        for &(id, swatch, activity) in edges {
            let members = h
                .members_with_data(id)
                .ok_or_else(|| GeometryError::UnknownEdge(id.to_owned()))?
                .into_iter()
                .map(|(m, data)| MemberFrame::new(m, weights(data)))
                .collect();
            out.push(EdgeFrame {
                id: id.to_owned(),
                swatch,
                activity,
                members,
            });
        }
        Ok(Self {
            measures,
            nodes,
            edges: out,
        })
    }
}
