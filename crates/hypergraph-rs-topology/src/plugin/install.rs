//! The check and installation of a frame: bodies and springs made, retuned and unmade.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use hypergraph_rs::geometry::Point;
use hypergraph_rs_bevy::{plan_to_scene, Motion, Palette};

use super::{
    Arriving, Follows, Leaving, Shockwave, ShowTopology, Spoke, TopologyAssets, TopologyHub,
    TopologyNode, TopologyRefused, View, GLOW_LEVELS,
};
use crate::config::TopologyConfig;
use crate::frame::{EdgeFrame, NodeFrame, TopologyFrame};
use crate::seed::{mean, spiral};

/// How a visual looks, kept on it so the drawing systems need not read the frame.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub swatch: u16,
    pub level: u8,
    pub radius: f32,
    pub activity: f32,
}

pub(crate) fn glow_level(glow: f32) -> u8 {
    let top = f32::from(GLOW_LEVELS - 1);
    // `as` saturates; glow is checked to be in [0, 1].
    (glow * top + 0.5) as u8
}

fn plan_of(t: &Transform) -> Point {
    (f64::from(t.translation.x), -f64::from(t.translation.z))
}

fn groups(config: &TopologyConfig) -> CollisionGroups {
    if config.collisions {
        CollisionGroups::default()
    } else {
        CollisionGroups::new(Group::GROUP_1, Group::NONE)
    }
}

fn node_body(
    config: &TopologyConfig,
    n: &NodeFrame,
) -> (RigidBody, Collider, ColliderMassProperties) {
    let body = if n.pin.is_some() {
        RigidBody::Fixed
    } else {
        RigidBody::Dynamic
    };
    (
        body,
        Collider::ball(config.radius(n.size)),
        ColliderMassProperties::Mass(config.node_density * n.size),
    )
}

fn spring(rest: f32, stiffness: f32, config: &TopologyConfig) -> ImpulseJoint {
    ImpulseJoint::new(
        Entity::PLACEHOLDER,
        SpringJointBuilder::new(rest, stiffness, config.spring_damping),
    )
}

/// The springs a frame asks for: `(edge, member) -> (rest length, stiffness)`.
fn springs(
    frame: &TopologyFrame,
    config: &TopologyConfig,
) -> BTreeMap<(String, String), (f32, f32)> {
    let sizes: BTreeMap<&str, f32> = frame
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.size))
        .collect();
    let mut out = BTreeMap::new();
    for e in &frame.edges {
        let live: Vec<&(String, f64)> = e.members.iter().filter(|(_, w)| *w > 0.0).collect();
        if live.is_empty() {
            continue;
        }
        let top = live.iter().map(|(_, w)| *w).fold(0.0_f64, f64::max);
        let mean_radius = live
            .iter()
            .map(|(m, _)| config.radius(sizes.get(m.as_str()).copied().unwrap_or(1.0)))
            .sum::<f32>()
            / live.len() as f32;
        let rest = config.rest_length(live.len(), mean_radius);
        for (m, w) in live {
            let k = config.stiffness * (*w / top) as f32;
            out.insert((e.id.clone(), m.clone()), (rest, k));
        }
    }
    out
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "a Bevy system names every resource and query it reads; the diff is one pass"
)]
pub(crate) fn install_frame(
    mut shows: MessageReader<ShowTopology>,
    mut refused: MessageWriter<TopologyRefused>,
    mut commands: Commands,
    mut view: ResMut<View>,
    config: Res<TopologyConfig>,
    palette: Res<Palette>,
    assets: Res<TopologyAssets>,
    time: Res<Time>,
    bodies: Query<&Transform, super::IsBody>,
    mut joints: Query<&mut ImpulseJoint, With<Spoke>>,
    mut visuals: Query<&mut Look>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(frame) = shows.read().last().map(|s| (*s.0).clone()) else {
        return;
    };
    if let Err(e) = frame.validate(palette.swatches.len()) {
        refused.write(TopologyRefused(e));
        return;
    }
    let now = time.elapsed_secs();
    let first = !view.accepted;
    let hidden = config.motion == Motion::Reduced;
    let new_nodes: BTreeSet<&str> = frame.nodes.iter().map(|n| n.id.as_str()).collect();
    let new_edges: BTreeSet<&str> = frame.edges.iter().map(|e| e.id.as_str()).collect();
    let wanted = springs(&frame, &config);

    // Unmake what is gone: springs first, then hubs and nodes. A visual flares and shrinks.
    let gone_springs: Vec<(String, String)> = view
        .spokes
        .keys()
        .filter(|k| !wanted.contains_key(*k))
        .cloned()
        .collect();
    for key in gone_springs {
        if let Some(e) = view.spokes.remove(&key) {
            commands.entity(e).despawn();
        }
    }
    let gone_edges: Vec<String> = view
        .hubs
        .keys()
        .filter(|k| !new_edges.contains(k.as_str()))
        .cloned()
        .collect();
    for id in gone_edges {
        if let Some(e) = view.hubs.remove(&id) {
            commands.entity(e).despawn();
        }
        if let Some(v) = view.hub_visuals.remove(&id) {
            commands.entity(v).insert(Leaving { since: now });
        }
    }
    let gone_nodes: Vec<String> = view
        .nodes
        .keys()
        .filter(|k| !new_nodes.contains(k.as_str()))
        .cloned()
        .collect();
    for id in gone_nodes {
        if let Some(e) = view.nodes.remove(&id) {
            commands.entity(e).despawn();
        }
        if let Some(v) = view.node_visuals.remove(&id) {
            commands.entity(v).insert(Leaving { since: now });
        }
    }

    // Where surviving bodies stand now.
    let mut at: BTreeMap<String, Point> = BTreeMap::new();
    for (id, e) in &view.nodes {
        if let Ok(t) = bodies.get(*e) {
            at.insert(id.clone(), plan_of(t));
        }
    }
    let mut hub_at: BTreeMap<String, Point> = BTreeMap::new();
    for (id, e) in &view.hubs {
        if let Ok(t) = bodies.get(*e) {
            hub_at.insert(id.clone(), plan_of(t));
        }
    }

    // New hubs: at the weighted mean of members already placed, else on a wide spiral.
    let hub_step = f64::from(config.cutoff) * 0.9;
    for e in &frame.edges {
        if view.hubs.contains_key(&e.id) {
            continue;
        }
        let placed: Vec<(Point, f64)> = e
            .members
            .iter()
            .filter_map(|(m, w)| at.get(m).map(|p| (*p, w.max(1e-6))))
            .collect();
        let order = view.next_order;
        view.next_order += 1;
        let p = mean(&placed).unwrap_or_else(|| spiral((0.0, 0.0), order as usize, hub_step));
        hub_at.insert(e.id.clone(), p);
        spawn_hub(
            &mut commands,
            &mut view,
            &config,
            &assets,
            e,
            p,
            order,
            now,
            hidden,
        );
        if !first && config.motion == Motion::Full {
            let color = palette.swatches[usize::from(e.swatch)].to_linear();
            let reach = config.rest_length(e.members.len().max(1), config.node_radius) * 2.2;
            commands.spawn((
                Shockwave {
                    since: now,
                    reach,
                    color,
                },
                Mesh3d(assets.ring.clone()),
                MeshMaterial3d(materials.add(super::hub_material(
                    Color::LinearRgba(color),
                    false,
                    &config,
                ))),
                Transform::from_translation(plan_to_scene(p, config.plane_height))
                    .with_scale(Vec3::splat(0.01)),
            ));
        }
    }

    // New nodes: at the mean of their hubs, a little apart; else on a spiral round the origin.
    let mut memberships: BTreeMap<&str, Vec<(Point, f64)>> = BTreeMap::new();
    for e in &frame.edges {
        if let Some(h) = hub_at.get(&e.id) {
            for (m, w) in &e.members {
                if *w > 0.0 {
                    memberships.entry(m.as_str()).or_default().push((*h, *w));
                }
            }
        }
    }
    for n in &frame.nodes {
        if let Some(body) = view.nodes.get(&n.id).copied() {
            // Retune a node that stays.
            let (rb, collider, mass) = node_body(&config, n);
            let mut cmd = commands.entity(body);
            cmd.insert((rb, collider, mass, groups(&config)));
            if let Some(pin) = n.pin {
                cmd.insert(Transform::from_translation(plan_to_scene(
                    pin,
                    config.plane_height,
                )));
            }
            if let Some(v) = view.node_visuals.get(&n.id) {
                if let Ok(mut look) = visuals.get_mut(*v) {
                    *look = Look {
                        swatch: n.swatch,
                        level: glow_level(n.glow),
                        radius: config.radius(n.size),
                        activity: 0.0,
                    };
                }
            }
            continue;
        }
        let order = view.next_order;
        view.next_order += 1;
        let p = match (n.pin, memberships.get(n.id.as_str()).and_then(|m| mean(m))) {
            (Some(pin), _) => pin,
            (None, Some(c)) => spiral(c, order as usize, f64::from(config.radius(n.size)) * 1.5),
            (None, None) => spiral((0.0, 0.0), order as usize, f64::from(config.spoke_length)),
        };
        at.insert(n.id.clone(), p);
        let (rb, collider, mass) = node_body(&config, n);
        let translation = plan_to_scene(p, config.plane_height);
        let body = commands
            .spawn((
                TopologyNode {
                    id: n.id.clone(),
                    order,
                },
                rb,
                collider,
                mass,
                LockedAxes::TRANSLATION_LOCKED_Y | LockedAxes::ROTATION_LOCKED,
                Damping {
                    linear_damping: config.damping,
                    angular_damping: 1.0,
                },
                GravityScale(0.0),
                ExternalForce::default(),
                Velocity::zero(),
                Sleeping::disabled(),
                Restitution::coefficient(0.45),
                groups(&config),
                Friction::coefficient(0.0),
                Transform::from_translation(translation),
            ))
            .id();
        view.nodes.insert(n.id.clone(), body);
        let look = Look {
            swatch: n.swatch,
            level: glow_level(n.glow),
            radius: config.radius(n.size),
            activity: 0.0,
        };
        let material = assets
            .nodes
            .get(&(n.swatch, look.level, false))
            .cloned()
            .unwrap_or_default();
        let visual = commands
            .spawn((
                Follows::Node(body),
                look,
                Arriving { since: now },
                Mesh3d(assets.sphere.clone()),
                MeshMaterial3d(material),
                Transform::from_translation(translation).with_scale(Vec3::splat(0.001)),
                if hidden {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                },
            ))
            .id();
        view.node_visuals.insert(n.id.clone(), visual);
    }

    // Retune hubs that stay.
    for e in &frame.edges {
        if let Some(v) = view.hub_visuals.get(&e.id) {
            if let Ok(mut look) = visuals.get_mut(*v) {
                look.swatch = e.swatch;
                look.activity = e.activity;
            }
        }
    }

    // Springs: retune those that stay, make the new ones.
    for ((edge, member), (rest, k)) in &wanted {
        let (Some(hub), Some(node)) = (
            view.hubs.get(edge).copied(),
            view.nodes.get(member).copied(),
        ) else {
            continue;
        };
        let mut joint = spring(*rest, *k, &config);
        joint.parent = hub;
        if let Some(e) = view.spokes.get(&(edge.clone(), member.clone())) {
            if let Ok(mut j) = joints.get_mut(*e) {
                if *j != joint {
                    *j = joint;
                }
            }
            continue;
        }
        let e = commands
            .spawn((
                Spoke {
                    edge: edge.clone(),
                    member: member.clone(),
                },
                joint,
                ChildOf(node),
                Transform::default(),
            ))
            .id();
        view.spokes.insert((edge.clone(), member.clone()), e);
    }

    view.frame = frame;
    view.accepted = true;
    view.wake();
}

#[allow(clippy::too_many_arguments, reason = "the pieces of one hub")]
fn spawn_hub(
    commands: &mut Commands,
    view: &mut View,
    config: &TopologyConfig,
    assets: &TopologyAssets,
    e: &EdgeFrame,
    p: Point,
    order: u64,
    now: f32,
    hidden: bool,
) {
    let translation = plan_to_scene(p, config.plane_height);
    let hub = commands
        .spawn((
            TopologyHub {
                id: e.id.clone(),
                order,
            },
            RigidBody::Dynamic,
            AdditionalMassProperties::Mass(config.hub_mass),
            LockedAxes::TRANSLATION_LOCKED_Y | LockedAxes::ROTATION_LOCKED,
            Damping {
                linear_damping: config.damping,
                angular_damping: 1.0,
            },
            GravityScale(0.0),
            ExternalForce::default(),
            Velocity::zero(),
            Sleeping::disabled(),
            Transform::from_translation(translation),
        ))
        .id();
    view.hubs.insert(e.id.clone(), hub);
    let visual = commands
        .spawn((
            Follows::Hub(hub),
            Look {
                swatch: e.swatch,
                level: 0,
                radius: config.node_radius * 0.9,
                activity: e.activity,
            },
            Arriving { since: now },
            Mesh3d(assets.ring.clone()),
            MeshMaterial3d(
                assets
                    .hubs
                    .get(&(e.swatch, false))
                    .cloned()
                    .unwrap_or_default(),
            ),
            Transform::from_translation(translation).with_scale(Vec3::splat(0.001)),
            if hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        ))
        .id();
    view.hub_visuals.insert(e.id.clone(), visual);
}
