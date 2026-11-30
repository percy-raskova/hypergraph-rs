//! The forces Rapier does not have, and the rest that stops the simulation.

use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use super::{PointerState, TopologyHub, TopologyNode, TopologySettled, View};
use crate::config::TopologyConfig;
use crate::forces::{repulsion, RepulsionParams};

fn plan(t: &Transform) -> (f32, f32) {
    (t.translation.x, -t.translation.z)
}

fn write(force: &mut ExternalForce, f: (f32, f32)) {
    let next = Vec3::new(f.0, 0.0, -f.1);
    if force.force != next {
        force.force = next;
    }
}

fn cool(d: &mut Damping, to: Option<f32>) {
    if let Some(to) = to {
        if d.linear_damping != to {
            d.linear_damping = to;
        }
    }
}

/// Pushes nodes apart from nodes and hubs from hubs, in the order they were made. Writes
/// nothing while the view rests.
#[allow(
    clippy::type_complexity,
    reason = "a Bevy system names every query it reads"
)]
pub(crate) fn apply_forces(
    mut view: ResMut<View>,
    config: Res<TopologyConfig>,
    nodes: Query<(&TopologyNode, &Transform, &Collider), Without<TopologyHub>>,
    hubs: Query<(&TopologyHub, &Transform), Without<TopologyNode>>,
    mut forces: Query<(&mut ExternalForce, &mut Damping)>,
    mut contexts: Query<&mut RapierConfiguration>,
) {
    let active = !view.resting;
    for mut c in &mut contexts {
        if c.physics_pipeline_active != active {
            c.physics_pipeline_active = active;
        }
    }
    if !active {
        return;
    }
    // Cool: every eighth step, and on the first, set the damping for the time since waking.
    let steps = view.awake_steps;
    view.awake_steps = steps.saturating_add(1);
    let damping = (steps.is_multiple_of(8) && steps <= config.cool_steps.saturating_add(8))
        .then(|| config.damping_after(steps));
    let mut ns: Vec<(u64, Entity, (f32, f32), f32)> = nodes
        .iter()
        .filter_map(|(n, t, c)| {
            let e = view.nodes.get(&n.id)?;
            let r = c.as_ball().map_or(config.node_radius, |b| b.radius());
            // Charge follows the node's area, so a big node clears more room.
            let q = r / config.node_radius;
            Some((n.order, *e, plan(t), q * q))
        })
        .collect();
    ns.sort_by_key(|n| n.0);
    let mut hs: Vec<(u64, Entity, (f32, f32), String)> = hubs
        .iter()
        .filter_map(|(h, t)| Some((h.order, *view.hubs.get(&h.id)?, plan(t), h.id.clone())))
        .collect();
    hs.sort_by_key(|h| h.0);

    let node_params = RepulsionParams {
        strength: config.node_repulsion,
        cutoff: config.cutoff,
        max_neighbours: config.max_neighbours,
        centering: config.centering,
    };
    let points: Vec<(f32, f32)> = ns.iter().map(|n| n.2).collect();
    let charges: Vec<f32> = ns.iter().map(|n| n.3).collect();
    for (n, f) in ns.iter().zip(repulsion(&points, &charges, &node_params)) {
        if let Ok((mut force, mut d)) = forces.get_mut(n.1) {
            write(&mut force, f);
            cool(&mut d, damping);
        }
    }
    let hub_params = RepulsionParams {
        strength: config.hub_repulsion,
        cutoff: config.hub_cutoff,
        ..node_params
    };
    // A hub's charge grows with the square root of its members, so a big hyperedge claims
    // room in proportion to the disc its members fill.
    let sizes: std::collections::BTreeMap<&str, usize> = view
        .frame
        .edges
        .iter()
        .map(|e| {
            (
                e.id.as_str(),
                e.members.iter().filter(|(_, w)| *w > 0.0).count(),
            )
        })
        .collect();
    let points: Vec<(f32, f32)> = hs.iter().map(|h| h.2).collect();
    let charges: Vec<f32> = hs
        .iter()
        .map(|h| {
            let m = sizes.get(h.3.as_str()).copied().unwrap_or(1).max(1);
            (m as f32).sqrt() * 0.5
        })
        .collect();
    for (h, f) in hs.iter().zip(repulsion(&points, &charges, &hub_params)) {
        if let Ok((mut force, mut d)) = forces.get_mut(h.1) {
            write(&mut force, f);
            cool(&mut d, damping);
        }
    }
}

/// Keeps the default context's solver iterations at the config's.
pub(crate) fn tune_solver(
    config: Res<TopologyConfig>,
    mut contexts: Query<&mut RapierContextSimulation, With<DefaultRapierContext>>,
) {
    for mut ctx in &mut contexts {
        if ctx.integration_parameters.num_solver_iterations != config.solver_iterations {
            ctx.integration_parameters.num_solver_iterations = config.solver_iterations;
        }
    }
}

/// Counts steps in which no body moved faster than the rest speed; after enough of them the
/// view rests and says so.
pub(crate) fn check_rest(
    mut view: ResMut<View>,
    pointer: Res<PointerState>,
    config: Res<TopologyConfig>,
    bodies: Query<&Velocity, super::IsBody>,
    mut settled: MessageWriter<TopologySettled>,
) {
    if view.resting {
        return;
    }
    view.moved = true;
    let limit = config.rest_speed * config.rest_speed;
    let fastest = bodies
        .iter()
        .map(|v| v.linear.length_squared())
        .fold(0.0_f32, f32::max);
    if pointer.dragging.is_some() {
        view.calm_steps = 0;
        return;
    }
    let spent = view.awake_steps >= config.max_awake_steps;
    if fastest > limit && !spent {
        view.calm_steps = 0;
        return;
    }
    view.calm_steps += 1;
    if view.calm_steps >= config.rest_steps || spent {
        view.resting = true;
        settled.write(TopologySettled);
    }
}
