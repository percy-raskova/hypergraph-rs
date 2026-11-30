//! A live topology view of a hypergraph, in Bevy, moved by Rapier, standing on a measured
//! layout.
//!
//! # What the picture measures
//!
//! Where things stand is a measurement, not a simulation. Each frame's layout comes from the
//! core's [`stress_layout`](hypergraph_rs::geometry::stress_layout): nodes and hyperedges are
//! placed so that the distance between any two on the plane is as close as it can be to their
//! distance along memberships, a membership of weight `w` counting `unit / w`. Every layout
//! comes with a [`StressReport`]: the root mean square relative error of the drawn distances,
//! the largest gradient left, and whether the measurement converged. The view sends it as
//! [`TopologySolved`] so the caller can show it. A new layout is turned to face the last one
//! by a rigid motion ([`rigid_fit`]), which changes no distance.
//!
//! # What moves
//!
//! Rapier carries each body from where it stands to its place: a pull in proportion to the
//! distance, and a spring on each membership that rests at the length the layout gives it, so
//! it carries a drag from body to body and pulls on nothing once they are home. The person can
//! pick a node or a hub, drag it and fling it; its place draws it back. At rest every body is
//! set exactly on its place.
//!
//! # What is drawn
//!
//! A sphere for each node, its area in proportion to the node's `size`, glowing with its
//! `glow` (in eight steps); a ring for each hub, beating with the hyperedge's `activity`; a
//! line for each membership, as wide as its weight, with pulses running from member to hub as
//! often as the activity; and a membrane round each hyperedge from the core's
//! `weighted_outline`. A hyperedge that forms sends out a shockwave; a node that goes flares
//! and shrinks.
//!
//! The crate holds nothing of any game. Every number is the caller's to bind to a quantity of
//! its own.
//!
//! # Determinism
//!
//! The layout is bit for bit the same on every machine for the same frame. Rapier runs in
//! `FixedUpdate`, so the motion does not depend on the frame rate; with the `deterministic`
//! feature Rapier uses its cross-platform mode and the motion repeats on every machine too.
//! The view is a projection: nothing should read its places back into a model.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod align;
mod config;
mod error;
mod frame;
mod mesh;
mod plugin;
mod seed;

pub use align::{rigid_fit, RigidMotion};
pub use config::TopologyConfig;
pub use error::TopologyError;
pub use frame::{EdgeFrame, NodeFrame, TopologyFrame};
pub use hypergraph_rs::geometry::StressReport;
pub use mesh::{scaled, Batch};
pub use plugin::{
    Picked, ShowTopology, Spoke, TopologyCamera, TopologyFlung, TopologyGrabbed, TopologyHovered,
    TopologyHub, TopologyNode, TopologyPicked, TopologyPlugin, TopologyRefused, TopologySettled,
    TopologySolved, TopologySystems,
};
pub use seed::{mean, spiral};
