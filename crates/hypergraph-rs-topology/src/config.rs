//! The numbers that shape the layout, the motion and the look.

use bevy::ecs::resource::Resource;
use hypergraph_rs::geometry::{
    StressParams, DEFAULT_MAX_SWEEPS, DEFAULT_MAX_VERTICES, DEFAULT_TOLERANCE,
};
use hypergraph_rs_bevy::Motion;

use crate::TopologyError;

/// Every number of the view.
///
/// The first group shapes the layout, which is a measurement: where each body comes to rest.
/// The rest shape only how bodies get there and how they look. [`TopologyConfig::default`]
/// gives a view that reads well at a few hundred to a few thousand nodes with the camera some
/// 40 units away.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct TopologyConfig {
    // --- the layout ---
    /// The length of a membership worth its measure's reference, in scene units. Under a lens
    /// whose reference is `r`, a membership of value `w` is a link of length `unit * r / w` in
    /// the incidence graph the layout measures, so a heavier membership holds its member
    /// closer to its hyperedge. Finite and above zero.
    pub unit: f64,
    /// The space between parts of the hypergraph that no chain of memberships joins, in scene
    /// units. The distance between two such parts means nothing. Finite and not negative.
    pub gap: f64,
    /// The layout stops when a sweep lowers its stress by no more than this fraction of it.
    /// Above zero and below one.
    pub tolerance: f64,
    /// The most sweeps the layout runs. At least 1. The report says whether it converged first.
    pub max_sweeps: u32,
    /// The most vertices (nodes and hyperedges) one joined part may have: a part of `k`
    /// vertices holds `8 k^2` bytes while it is laid out. At least 1.
    pub max_vertices: usize,
    /// Lay out on Bevy's async compute pool, so the view keeps moving while a large layout is
    /// measured, or within the update that receives the frame. The answer is the same.
    pub solve_in_background: bool,
    // --- bodies: motion only ---
    /// The radius of a node of size 1, in scene units. A node's radius is this times the square
    /// root of its size, so its area follows its size.
    pub node_radius: f32,
    /// A node's mass per unit of size.
    pub node_density: f32,
    /// The mass of a hyperedge's hub.
    pub hub_mass: f32,
    /// How hard each body is drawn to its place in the layout: its acceleration per unit of
    /// distance, per second squared, whatever its mass.
    pub pull: f32,
    /// How quickly a body's speed decays, per second.
    pub damping: f32,
    /// The stiffness of a membership spring per unit of weight. Each spring rests at the length
    /// the layout gives its membership, so on the layout it pulls on nothing; it only carries a
    /// drag or a change from body to body on the way there.
    pub stiffness: f32,
    /// The damping of a membership spring.
    pub spring_damping: f32,
    /// Rapier's solver iterations per step. At least 1. Applied to the default Rapier context.
    pub solver_iterations: usize,
    // --- rest ---
    /// A body has arrived when it is within this distance of its place and no faster than
    /// `rest_speed`.
    pub arrive_distance: f32,
    /// See `arrive_distance`, in units per second.
    pub rest_speed: f32,
    /// The view rests after every body has stayed arrived for this many physics steps. At
    /// least 1.
    pub rest_steps: u32,
    /// The motion is cut short this many physics steps after the view woke, unless the person
    /// is dragging. At least 1. Either way, at rest every body stands exactly on its place.
    pub max_awake_steps: u32,
    // --- look ---
    /// The height of the plane the bodies move on.
    pub plane_height: f32,
    /// How far a hyperedge's membrane reaches beyond its members.
    pub membrane_reach: f64,
    /// The share of a hyperedge's weight its membrane must hold, in `(0, 1]`.
    pub membrane_share: f64,
    /// While bodies move, each membrane is redrawn every this many frames (at least 1): a share
    /// of them each frame, in turn, so the cost is spread evenly.
    pub membrane_every: u32,
    /// The width of the line of a membership worth its measure's reference. Widths are in
    /// proportion to values under the lens.
    pub spoke_width: f32,
    /// How fast pulses travel along membership lines, in trips per second at an activity of 1.
    pub pulse_speed: f32,
    /// How much brighter than its swatch a node of glow 1 shines.
    pub glow_gain: f32,
    /// What the pointer does to the rest of the picture: everything it does not touch is drawn
    /// at this brightness, in `[0, 1]`. 1 dims nothing.
    pub dim_others: f32,
    /// Full motion, or reduced: with reduced motion the picture is shown only at rest, and
    /// nothing pulses.
    pub motion: Motion,
}

impl Default for TopologyConfig {
    fn default() -> Self {
        Self {
            unit: 3.0,
            gap: 4.0,
            tolerance: DEFAULT_TOLERANCE,
            max_sweeps: DEFAULT_MAX_SWEEPS,
            max_vertices: DEFAULT_MAX_VERTICES,
            solve_in_background: true,
            node_radius: 0.32,
            node_density: 1.0,
            hub_mass: 0.6,
            pull: 14.0,
            damping: 5.5,
            stiffness: 3.0,
            spring_damping: 0.4,
            solver_iterations: 2,
            arrive_distance: 0.01,
            rest_speed: 0.05,
            rest_steps: 16,
            max_awake_steps: 960,
            plane_height: 0.0,
            membrane_reach: 1.4,
            membrane_share: 0.9,
            membrane_every: 3,
            spoke_width: 0.045,
            pulse_speed: 0.8,
            glow_gain: 4.0,
            dim_others: 0.28,
            motion: Motion::Full,
        }
    }
}

fn positive(name: &'static str, v: f64) -> Result<(), TopologyError> {
    if v.is_finite() && v > 0.0 {
        Ok(())
    } else {
        Err(TopologyError::BadParameter { name, value: v })
    }
}

fn at_least_zero(name: &'static str, v: f64) -> Result<(), TopologyError> {
    if v.is_finite() && v >= 0.0 {
        Ok(())
    } else {
        Err(TopologyError::BadParameter { name, value: v })
    }
}

impl TopologyConfig {
    /// Checks every number.
    ///
    /// # Errors
    ///
    /// [`TopologyError::BadParameter`] naming the first number out of its range.
    pub fn validate(&self) -> Result<(), TopologyError> {
        positive("unit", self.unit)?;
        at_least_zero("gap", self.gap)?;
        if !(self.tolerance > 0.0 && self.tolerance < 1.0) {
            return Err(TopologyError::BadParameter {
                name: "tolerance",
                value: self.tolerance,
            });
        }
        positive("node_radius", f64::from(self.node_radius))?;
        positive("node_density", f64::from(self.node_density))?;
        positive("hub_mass", f64::from(self.hub_mass))?;
        positive("pull", f64::from(self.pull))?;
        at_least_zero("damping", f64::from(self.damping))?;
        at_least_zero("stiffness", f64::from(self.stiffness))?;
        at_least_zero("spring_damping", f64::from(self.spring_damping))?;
        positive("arrive_distance", f64::from(self.arrive_distance))?;
        positive("rest_speed", f64::from(self.rest_speed))?;
        if !self.plane_height.is_finite() {
            return Err(TopologyError::BadParameter {
                name: "plane_height",
                value: f64::from(self.plane_height),
            });
        }
        positive("membrane_reach", self.membrane_reach)?;
        if !(self.membrane_share > 0.0 && self.membrane_share <= 1.0) {
            return Err(TopologyError::BadParameter {
                name: "membrane_share",
                value: self.membrane_share,
            });
        }
        positive("spoke_width", f64::from(self.spoke_width))?;
        at_least_zero("pulse_speed", f64::from(self.pulse_speed))?;
        at_least_zero("glow_gain", f64::from(self.glow_gain))?;
        if !(0.0..=1.0).contains(&self.dim_others) {
            return Err(TopologyError::BadParameter {
                name: "dim_others",
                value: f64::from(self.dim_others),
            });
        }
        let counts = [
            ("max_sweeps", f64::from(self.max_sweeps)),
            ("max_vertices", self.max_vertices as f64),
            ("solver_iterations", self.solver_iterations as f64),
            ("rest_steps", f64::from(self.rest_steps)),
            ("max_awake_steps", f64::from(self.max_awake_steps)),
            ("membrane_every", f64::from(self.membrane_every)),
        ];
        for (name, value) in counts {
            if value < 1.0 {
                return Err(TopologyError::BadParameter { name, value });
            }
        }
        Ok(())
    }

    /// The radius of a node of `size`.
    #[must_use]
    pub fn radius(&self, size: f32) -> f32 {
        self.node_radius * size.sqrt()
    }

    /// The length the layout gives a membership of `weight` (above zero, in units of its
    /// measure's reference): `unit / weight`.
    #[must_use]
    pub fn length(&self, weight: f64) -> f64 {
        self.unit / weight
    }

    /// The parameters the layout runs with.
    #[must_use]
    pub fn stress_params(&self) -> StressParams {
        StressParams {
            tolerance: self.tolerance,
            max_sweeps: self.max_sweeps,
            gap: self.gap,
            max_vertices: self.max_vertices,
        }
    }
}
