//! The numbers that shape the simulation and the look.

use bevy::ecs::resource::Resource;
use hypergraph_rs_bevy::Motion;

use crate::TopologyError;

/// Every number of the view. [`TopologyConfig::default`] gives a view that reads well at a few
/// hundred to a few thousand nodes with the camera some 40 units away; scale lengths together.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct TopologyConfig {
    // --- bodies ---
    /// The radius of a node of size 1, in scene units. A node's radius is this times the square
    /// root of its size, so its area follows its size.
    pub node_radius: f32,
    /// A node's mass per unit of size.
    pub node_density: f32,
    /// The mass of a hyperedge's hub.
    pub hub_mass: f32,
    /// How quickly a body's speed decays, per second, just after the view wakes.
    pub damping: f32,
    /// The view cools after it wakes: over this many physics steps the damping rises to
    /// `damping * cooled_damping`, so a change plays out with energy and then settles in a
    /// few seconds. A drag or a new frame warms it again. At least 1.
    pub cool_steps: u32,
    /// See `cool_steps`. At least 1.
    pub cooled_damping: f32,
    // --- springs ---
    /// The stiffness of a membership spring whose weight is the largest in its hyperedge.
    /// Lighter memberships are softer in proportion.
    pub stiffness: f32,
    /// The damping of a membership spring.
    pub spring_damping: f32,
    /// The shortest rest length of a membership spring. A hyperedge of many members gets
    /// longer springs, so its members fit round its hub (see `rest_length`).
    pub spoke_length: f32,
    // --- repulsion ---
    /// How hard two nodes of size 1 push apart at distance 1.
    pub node_repulsion: f32,
    /// How hard two hubs push apart at distance 1, so hyperedges keep their own ground.
    pub hub_repulsion: f32,
    /// The distance beyond which no node pushes another. Repulsion fades smoothly to zero there.
    pub cutoff: f32,
    /// The distance beyond which no hub pushes another. Longer than `cutoff`, so hyperedges
    /// spread out over the plane while nodes only keep their own room.
    pub hub_cutoff: f32,
    /// The most neighbours one body examines in a step. Bounds the cost in a dense clump.
    pub max_neighbours: usize,
    /// A pull of every body toward the origin, per unit of distance, so the graph stays in view.
    pub centering: f32,
    /// Whether nodes collide. With collisions, bodies never overlap and bounce off each other
    /// when flung; without, repulsion alone keeps them apart and a step costs far less, which
    /// matters past a thousand or so nodes.
    pub collisions: bool,
    /// Rapier's solver iterations per step. A layout needs little accuracy; fewer is cheaper.
    /// At least 1. Applied to the default Rapier context.
    pub solver_iterations: usize,
    // --- rest ---
    /// The view rests when no body has moved faster than this, in units per second, for
    /// `rest_steps` steps.
    pub rest_speed: f32,
    /// See `rest_speed`.
    pub rest_steps: u32,
    /// The view rests at the latest this many physics steps after it woke, however slowly
    /// bodies still creep, unless the person is dragging. Large layouts unfold for a long time
    /// at speeds nobody sees; this bounds the time the simulation costs anything. At least 1.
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
    /// The width of a membership line.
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
            node_radius: 0.32,
            node_density: 1.0,
            hub_mass: 0.6,
            damping: 1.1,
            cool_steps: 256,
            cooled_damping: 10.0,
            stiffness: 9.0,
            spring_damping: 0.6,
            spoke_length: 1.2,
            node_repulsion: 1.6,
            hub_repulsion: 60.0,
            cutoff: 3.5,
            hub_cutoff: 16.0,
            max_neighbours: 48,
            centering: 0.0,
            collisions: true,
            solver_iterations: 2,
            rest_speed: 0.1,
            rest_steps: 32,
            max_awake_steps: 640,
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

fn positive(name: &'static str, v: f32) -> Result<(), TopologyError> {
    if v.is_finite() && v > 0.0 {
        Ok(())
    } else {
        Err(TopologyError::BadParameter {
            name,
            value: f64::from(v),
        })
    }
}

fn at_least_zero(name: &'static str, v: f32) -> Result<(), TopologyError> {
    if v.is_finite() && v >= 0.0 {
        Ok(())
    } else {
        Err(TopologyError::BadParameter {
            name,
            value: f64::from(v),
        })
    }
}

impl TopologyConfig {
    /// Checks every number.
    ///
    /// # Errors
    ///
    /// [`TopologyError::BadParameter`] naming the first number out of its range.
    pub fn validate(&self) -> Result<(), TopologyError> {
        positive("node_radius", self.node_radius)?;
        positive("node_density", self.node_density)?;
        positive("hub_mass", self.hub_mass)?;
        at_least_zero("damping", self.damping)?;
        if !(self.cooled_damping.is_finite() && self.cooled_damping >= 1.0) {
            return Err(TopologyError::BadParameter {
                name: "cooled_damping",
                value: f64::from(self.cooled_damping),
            });
        }
        positive("stiffness", self.stiffness)?;
        at_least_zero("spring_damping", self.spring_damping)?;
        positive("spoke_length", self.spoke_length)?;
        at_least_zero("node_repulsion", self.node_repulsion)?;
        at_least_zero("hub_repulsion", self.hub_repulsion)?;
        positive("cutoff", self.cutoff)?;
        positive("hub_cutoff", self.hub_cutoff)?;
        at_least_zero("centering", self.centering)?;
        positive("rest_speed", self.rest_speed)?;
        if !self.plane_height.is_finite() {
            return Err(TopologyError::BadParameter {
                name: "plane_height",
                value: f64::from(self.plane_height),
            });
        }
        if !(self.membrane_reach.is_finite() && self.membrane_reach > 0.0) {
            return Err(TopologyError::BadParameter {
                name: "membrane_reach",
                value: self.membrane_reach,
            });
        }
        if !(self.membrane_share > 0.0 && self.membrane_share <= 1.0) {
            return Err(TopologyError::BadParameter {
                name: "membrane_share",
                value: self.membrane_share,
            });
        }
        positive("spoke_width", self.spoke_width)?;
        at_least_zero("pulse_speed", self.pulse_speed)?;
        at_least_zero("glow_gain", self.glow_gain)?;
        if !(0.0..=1.0).contains(&self.dim_others) {
            return Err(TopologyError::BadParameter {
                name: "dim_others",
                value: f64::from(self.dim_others),
            });
        }
        let counts = [
            ("max_neighbours", self.max_neighbours as f64),
            ("solver_iterations", self.solver_iterations as f64),
            ("rest_steps", f64::from(self.rest_steps)),
            ("cool_steps", f64::from(self.cool_steps)),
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

    /// The damping `steps` physics steps after the view woke: it rises with the square of the
    /// time, from `damping` to `damping * cooled_damping` at `cool_steps`, and stays there.
    #[must_use]
    pub fn damping_after(&self, steps: u32) -> f32 {
        let t = (steps as f32 / self.cool_steps as f32).min(1.0);
        self.damping * (1.0 + (self.cooled_damping - 1.0) * t * t)
    }

    /// The radius of a node of `size`.
    #[must_use]
    pub fn radius(&self, size: f32) -> f32 {
        self.node_radius * size.sqrt()
    }

    /// The rest length of a membership spring in a hyperedge of `members` members whose
    /// nodes have the mean radius `mean_radius`: the members fill a disc round the hub, so the
    /// springs grow with the square root of the count. A ring would leave a hole for other
    /// hyperedges to fall into.
    #[must_use]
    pub fn rest_length(&self, members: usize, mean_radius: f32) -> f32 {
        let need = (members as f32).sqrt() * mean_radius * 1.3;
        self.spoke_length.max(need)
    }
}
