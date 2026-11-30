//! Hover, click, drag and fling, through the camera marked [`TopologyCamera`].
//!
//! The pointer's ray meets the plane of the bodies; the nearest node under it is hit, else the
//! nearest hub. No picking backend is needed.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_rapier3d::prelude::*;

use super::{
    Picked, TopologyCamera, TopologyHovered, TopologyHub, TopologyNode, TopologyPicked, View,
};
use crate::config::TopologyConfig;

/// How far, in pixels, the pointer must move with the button down before a press becomes a drag.
const DRAG_START: f32 = 4.0;
/// The fastest a flung body may leave the hand, in units per second.
const FLING_LIMIT: f32 = 40.0;

fn hit_node(at: Vec2, nodes: &Query<(&TopologyNode, &Transform, &Collider)>) -> Option<Picked> {
    let mut best: Option<(f32, String)> = None;
    for (n, t, c) in nodes {
        let r = c.as_ball().map_or(0.3, |b| b.radius()) * 1.35;
        let d = Vec2::new(t.translation.x, t.translation.z).distance(at);
        if d <= r && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, n.id.clone()));
        }
    }
    best.map(|(_, id)| Picked::Node(id))
}

fn hit_hub(
    at: Vec2,
    hubs: &Query<(&TopologyHub, &Transform), Without<TopologyNode>>,
) -> Option<Picked> {
    let mut best: Option<(f32, String)> = None;
    for (h, t) in hubs {
        let d = Vec2::new(t.translation.x, t.translation.z).distance(at);
        if d <= 0.6 && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, h.id.clone()));
        }
    }
    best.map(|(_, id)| Picked::Edge(id))
}

#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "a Bevy system names every resource and query it reads"
)]
pub(crate) fn pointer(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<TopologyCamera>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    time: Res<Time>,
    config: Res<TopologyConfig>,
    mut state: ResMut<super::PointerState>,
    mut view: ResMut<View>,
    mut reads: ParamSet<(
        Query<(&TopologyNode, &Transform, &Collider)>,
        Query<(&TopologyHub, &Transform), Without<TopologyNode>>,
        Query<(&mut RigidBody, &mut Transform, &mut Velocity)>,
    )>,
    mut hovered: MessageWriter<TopologyHovered>,
    mut picked: MessageWriter<TopologyPicked>,
    mut grabbed: MessageWriter<super::TopologyGrabbed>,
    mut flung: MessageWriter<super::TopologyFlung>,
) {
    let (Ok(window), Ok((camera, camera_at)), Some(buttons)) =
        (windows.single(), cameras.single(), buttons)
    else {
        return;
    };
    let screen = window.cursor_position();
    let on_plane = screen.and_then(|s| {
        let ray = camera.viewport_to_world(camera_at, s).ok()?;
        let up = Vec3::Y;
        let along = ray.intersect_plane(
            Vec3::new(0.0, config.plane_height, 0.0),
            InfinitePlane3d::new(up),
        )?;
        let p = ray.get_point(along);
        Some(Vec2::new(p.x, p.z))
    });
    let now = time.elapsed_secs();

    // Hover, only while not dragging.
    if state.dragging.is_none() {
        let under =
            on_plane.and_then(|p| hit_node(p, &reads.p0()).or_else(|| hit_hub(p, &reads.p1())));
        if under != state.hovered {
            state.hovered.clone_from(&under);
            view.moved = true;
            hovered.write(TopologyHovered(under));
        }
    }

    if buttons.just_pressed(MouseButton::Left) {
        if let (Some(target), Some(s)) = (state.hovered.clone(), screen) {
            state.pressed = Some((target, s));
        }
    }

    // A press that travels becomes a drag: the body is taken by the hand.
    if state.dragging.is_none() {
        if let (Some((target, start)), Some(s)) = (state.pressed.clone(), screen) {
            if buttons.pressed(MouseButton::Left) && s.distance(start) > DRAG_START {
                let entity = match &target {
                    Picked::Node(id) => view.nodes.get(id).copied(),
                    Picked::Edge(id) => view.hubs.get(id).copied(),
                };
                if let Some(e) = entity {
                    let mut bodies = reads.p2();
                    if let Ok((mut rb, _, _)) = bodies.get_mut(e) {
                        *rb = RigidBody::KinematicPositionBased;
                        grabbed.write(super::TopologyGrabbed(target.clone()));
                        state.dragging = Some((target, e));
                        state.last = on_plane.map(|p| (p, now));
                        state.velocity = Vec2::ZERO;
                        view.wake();
                    }
                }
            }
        }
    }

    // While dragging, the body follows the pointer on the plane.
    if let (Some((_, e)), Some(p)) = (state.dragging.clone(), on_plane) {
        if let Some((last, then)) = state.last {
            let dt = now - then;
            if dt > 1e-4 {
                let v = (p - last) / dt;
                state.velocity = state.velocity * 0.5 + v * 0.5;
            }
        }
        state.last = Some((p, now));
        let next = Vec3::new(p.x, config.plane_height, p.y);
        if let Ok((_, mut t, _)) = reads.p2().get_mut(e) {
            t.translation = next;
        }
        view.wake();
    }

    if buttons.just_released(MouseButton::Left) {
        if let Some((target, e)) = state.dragging.take() {
            // Let go: the body is flung with the hand's speed. A held node stays where it fell.
            let held = match &target {
                Picked::Node(id) => view
                    .frame
                    .nodes
                    .iter()
                    .any(|n| &n.id == id && n.pin.is_some()),
                Picked::Edge(_) => false,
            };
            let v = state.velocity.clamp_length_max(FLING_LIMIT);
            let fling = Vec3::new(v.x, 0.0, v.y);
            flung.write(super::TopologyFlung {
                picked: target.clone(),
                speed: if held { 0.0 } else { v.length() },
            });
            if let Ok((mut rb, _, mut vel)) = reads.p2().get_mut(e) {
                *rb = if held {
                    RigidBody::Fixed
                } else {
                    RigidBody::Dynamic
                };
                vel.linear = if held { Vec3::ZERO } else { fling };
            }
            view.wake();
        } else if let Some((target, _)) = state.pressed.clone() {
            picked.write(TopologyPicked(target));
        }
        state.pressed = None;
        state.last = None;
    }
}
