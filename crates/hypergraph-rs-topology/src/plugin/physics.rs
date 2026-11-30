//! The pull of each body toward its place, and the rest that stops the simulation.
//!
//! The layout says where each body belongs; Rapier only carries it there. Every body is pulled
//! toward its place in proportion to its distance and its mass, so all bodies travel alike; the
//! membership springs rest at the layout's lengths, so they carry a drag or a change from body
//! to body and pull on nothing once bodies are home. At rest every body is set exactly on its
//! place: what stands still on screen is the layout itself.

use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use super::{Body, PointerState, TopologySettled, View};
use crate::config::TopologyConfig;

/// Pulls every body but the one in the hand toward its place. Writes nothing while the view
/// rests.
pub(crate) fn pull(
    mut view: ResMut<View>,
    config: Res<TopologyConfig>,
    pointer: Res<PointerState>,
    mut bodies: Query<(Entity, &Body, &Transform, &mut ExternalForce)>,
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
    view.awake_steps = view.awake_steps.saturating_add(1);
    let held = pointer.dragging.as_ref().map(|(_, e)| *e);
    for (entity, body, t, mut force) in &mut bodies {
        let next = if Some(entity) == held {
            Vec3::ZERO
        } else {
            let d = body.target - t.translation;
            Vec3::new(d.x, 0.0, d.z) * (body.mass * config.pull)
        };
        if force.force != next {
            force.force = next;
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

/// Counts steps in which every body is home: near its place and slow. After enough of them,
/// or when the motion has run its time, every body is set on its place and the view rests.
pub(crate) fn check_rest(
    mut view: ResMut<View>,
    pointer: Res<PointerState>,
    config: Res<TopologyConfig>,
    mut bodies: Query<(&Body, &mut Transform, &mut Velocity, &mut ExternalForce)>,
    mut settled: MessageWriter<TopologySettled>,
) {
    if view.resting {
        return;
    }
    view.moved = true;
    if pointer.dragging.is_some() {
        view.calm_steps = 0;
        return;
    }
    let near = config.arrive_distance * config.arrive_distance;
    let slow = config.rest_speed * config.rest_speed;
    let home = bodies.iter().all(|(b, t, v, _)| {
        let d = b.target - t.translation;
        d.x * d.x + d.z * d.z <= near && v.linear.length_squared() <= slow
    });
    view.calm_steps = if home { view.calm_steps + 1 } else { 0 };
    let spent = view.awake_steps >= config.max_awake_steps;
    if view.calm_steps < config.rest_steps && !spent {
        return;
    }
    for (b, mut t, mut v, mut f) in &mut bodies {
        if t.translation != b.target {
            t.translation = b.target;
        }
        if *v != Velocity::zero() {
            *v = Velocity::zero();
        }
        if f.force != Vec3::ZERO || f.torque != Vec3::ZERO {
            *f = ExternalForce::default();
        }
    }
    view.resting = true;
    settled.write(TopologySettled);
}
