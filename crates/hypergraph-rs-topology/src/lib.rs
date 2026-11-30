//! A live topology view of a hypergraph, in Bevy, simulated by Rapier.
//!
//! Each node is a body; each hyperedge is a hub that holds its members on springs, one spring a
//! membership, as stiff as the number on it. Nodes and hubs push apart, Rapier keeps bodies from
//! overlapping, and the whole settles into a picture in which hyperedges that share members sit
//! together. The person can pick a node or a hub, drag it, and fling it; the springs pull it back.
//!
//! Over the bodies it draws a glowing sphere for each node, a ring for each hub that beats with
//! the hyperedge's activity, a line for each membership with pulses running from member to hub,
//! and a membrane round each hyperedge from the core's `weighted_outline`. A hyperedge that forms
//! sends out a shockwave; a node that goes flares and shrinks.
//!
//! The crate holds nothing of any game. Every number that becomes a force or a light is the
//! caller's: a node's size, its glow, a hyperedge's activity, the number on each membership.
//!
//! # Determinism
//!
//! Rapier runs in `FixedUpdate`, so the motion does not depend on the frame rate. Forces are
//! applied in the order bodies were made. With the `deterministic` feature Rapier uses its
//! cross-platform mode, and the same frames and touches give the same places on every machine.
//! The view is a projection: nothing should read its places back into a model.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod config;
mod error;
mod forces;
mod frame;
mod mesh;
mod plugin;
mod seed;

pub use config::TopologyConfig;
pub use error::TopologyError;
pub use forces::{repulsion, RepulsionParams};
pub use frame::{EdgeFrame, NodeFrame, TopologyFrame};
pub use mesh::{scaled, Batch};
pub use plugin::{
    Picked, ShowTopology, Spoke, TopologyCamera, TopologyFlung, TopologyGrabbed, TopologyHovered,
    TopologyHub, TopologyNode, TopologyPicked, TopologyPlugin, TopologyRefused, TopologySettled,
    TopologySystems,
};
pub use seed::{mean, spiral};
