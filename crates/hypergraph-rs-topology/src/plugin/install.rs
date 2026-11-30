//! A frame is checked, its layout measured, and then it is installed: bodies made, sent to
//! their new places, and unmade.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::AsyncComputeTaskPool;
use bevy_rapier3d::prelude::*;
use hypergraph_rs::geometry::{incidence_stress_layout, GeometryError, Point, StressLayout};
use hypergraph_rs_bevy::{plan_to_scene, Motion, Palette};

use super::{
    Arriving, Body, Follows, Layouts, Leaving, Shockwave, ShowLens, ShowTopology, Spoke,
    TopologyAssets, TopologyHub, TopologyNode, TopologyRefused, TopologySolved, View, Work,
    GLOW_LEVELS,
};
use crate::align::{rigid_fit, RigidMotion};
use crate::config::TopologyConfig;
use crate::error::TopologyError;
use crate::frame::{Lensed, LensedEdge};
use crate::seed::{mean, spiral};

/// How a visual looks, kept on it so the drawing systems need not read the frame.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub swatch: u16,
    pub level: u8,
    pub radius: f32,
    pub activity: f32,
}

/// On the first frame bodies start at this fraction of their places, so the layout unfolds
/// from the middle without any body crossing another's path.
const BLOOM: f64 = 0.08;

pub(crate) fn glow_level(glow: f32) -> u8 {
    let top = f32::from(GLOW_LEVELS - 1);
    // `as` saturates; glow is checked to be in [0, 1].
    (glow * top + 0.5) as u8
}

fn plan_of(t: &Transform) -> Point {
    (f64::from(t.translation.x), -f64::from(t.translation.z))
}

fn plan_distance(a: Point, b: Point) -> f64 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    (dx * dx + dy * dy).sqrt()
}

/// Measures the layout of `frame` as one lens sees it: the incidence graph of its nodes and
/// edges, a membership of value `w > 0` (in units of the measure's reference) a link of length
/// `unit / w`.
pub(crate) fn measure(
    frame: &Lensed,
    config: &TopologyConfig,
) -> Result<StressLayout, GeometryError> {
    let nodes: Vec<&str> = frame.nodes.iter().map(|n| n.id.as_str()).collect();
    let edges: Vec<(&str, Vec<(&str, f64)>)> = frame
        .edges
        .iter()
        .map(|e| {
            (
                e.id.as_str(),
                e.members
                    .iter()
                    .filter(|(_, w)| *w > 0.0)
                    .map(|(m, w)| (m.as_str(), config.length(*w)))
                    .collect(),
            )
        })
        .collect();
    incidence_stress_layout(&nodes, &edges, &config.stress_params())
}

impl Layouts {
    /// Starts measuring the layout under measure `i`, unless it is started already: on the
    /// async compute pool, or here and now.
    fn start(&mut self, i: usize, config: &TopologyConfig) {
        let Some(slot) = self.work.get_mut(i) else {
            return;
        };
        if slot.is_some() {
            return;
        }
        let lensed = self.frame.through(i);
        *slot = Some(if config.solve_in_background {
            let c = config.clone();
            Work::Running(AsyncComputeTaskPool::get().spawn(async move { measure(&lensed, &c) }))
        } else {
            Work::Done(measure(&lensed, config))
        });
    }

    /// Takes every measurement that has finished.
    fn poll(&mut self) {
        for slot in self.work.iter_mut().flatten() {
            if let Work::Running(task) = slot {
                if let Some(result) = check_ready(task) {
                    *slot = Work::Done(result);
                }
            }
        }
    }
}

/// Takes the last frame shown and the last lens asked for, checks them, and starts measuring
/// what the view needs: a newer frame under the lens, else the frame in force under the lens
/// and, in the background, under every other measure so a later switch is quick.
pub(crate) fn request_layout(
    mut shows: MessageReader<ShowTopology>,
    mut lenses: MessageReader<ShowLens>,
    mut refused: MessageWriter<TopologyRefused>,
    mut view: ResMut<View>,
    config: Res<TopologyConfig>,
    palette: Res<Palette>,
) {
    if let Some(frame) = shows.read().last().map(|s| (*s.0).clone()) {
        match frame.validate(palette.swatches.len()) {
            Err(e) => {
                refused.write(TopologyRefused(e));
            }
            Ok(()) => {
                view.generation += 1;
                // A frame still being measured is dropped, and its tasks with it.
                view.incoming = Some(Layouts::new(view.generation, frame));
            }
        }
    }
    for ShowLens(name) in lenses.read() {
        let newest = view.incoming.as_ref().or(view.current.as_ref());
        if newest.is_some_and(|l| l.frame.measure_index(name).is_none()) {
            refused.write(TopologyRefused(TopologyError::UnknownMeasure(name.clone())));
        } else {
            view.lens = Some(name.clone());
        }
    }
    let view = &mut *view;
    let wanted = view.lens.as_deref();
    if let Some(l) = view.incoming.as_mut() {
        let i = l.lens(wanted);
        l.start(i, &config);
    } else if let Some(l) = view.current.as_mut() {
        let i = l.lens(wanted);
        l.start(i, &config);
        if config.solve_in_background {
            for j in 0..l.work.len() {
                l.start(j, &config);
            }
        }
    }
}

/// The rigid motion that turns `layout` to face the places in force, over the nodes and
/// hyperedges both share.
fn facing(layout: &StressLayout, view: &View) -> RigidMotion {
    let mut from = Vec::new();
    let mut to = Vec::new();
    for (id, p) in layout.nodes.iter() {
        if let Some(q) = view.placed_nodes.get(id) {
            from.push(p);
            to.push(*q);
        }
    }
    for (id, p) in layout.edges.iter() {
        if let Some(q) = view.placed_edges.get(id) {
            from.push(p);
            to.push(*q);
        }
    }
    rigid_fit(&from, &to)
}

/// What became of a layout the view was waiting for.
enum Outcome {
    /// Still being measured.
    Waiting,
    /// Installed.
    Installed,
    /// Refused: the view stays as it was.
    Refused,
}

/// Installs a newer frame once its layout under the lens is measured, or else the frame in
/// force under a lens it does not show yet.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system names every resource and query it reads"
)]
pub(crate) fn install_layout(
    mut refused: MessageWriter<TopologyRefused>,
    mut solved: MessageWriter<TopologySolved>,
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
    let view = &mut *view;
    for l in [view.incoming.as_mut(), view.current.as_mut()]
        .into_iter()
        .flatten()
    {
        l.poll();
    }
    let wanted = view.lens.clone();
    let (layouts, newer) = if let Some(l) = view.incoming.take() {
        (l, true)
    } else if let Some(l) = view.current.take() {
        (l, false)
    } else {
        return;
    };
    let i = layouts.lens(wanted.as_deref());
    let outcome = if !newer && view.shown == Some((layouts.generation, i)) {
        Outcome::Installed
    } else {
        match layouts.done(i) {
            None => Outcome::Waiting,
            Some(Err(e)) => {
                refused.write(TopologyRefused(e.clone().into()));
                Outcome::Refused
            }
            Some(Ok(layout)) => {
                let lensed = layouts.frame.through(i);
                let mut it = Installer {
                    commands: &mut commands,
                    view: &mut *view,
                    config: &config,
                    palette: &palette,
                    assets: &assets,
                    now: time.elapsed_secs(),
                    materials: &mut materials,
                };
                install(lensed, layout, &mut it, &bodies, &mut joints, &mut visuals);
                view.shown = Some((layouts.generation, i));
                solved.write(TopologySolved {
                    lens: layouts.frame.measures[i].name.clone(),
                    report: layout.report.clone(),
                });
                Outcome::Installed
            }
        }
    };
    match outcome {
        // A newer frame waits for its layout; refused, it is dropped and the view stays.
        Outcome::Waiting if newer => view.incoming = Some(layouts),
        Outcome::Refused if newer => {}
        // The frame in force could not be laid out under the lens asked for: the lens goes
        // back to the one in force.
        Outcome::Refused => {
            if let Some((_, shown)) = view.shown {
                view.lens = Some(layouts.frame.measures[shown].name.clone());
            }
            view.current = Some(layouts);
        }
        Outcome::Waiting | Outcome::Installed => view.current = Some(layouts),
    }
}

/// The resources an installation touches.
struct Installer<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    view: &'a mut View,
    config: &'a TopologyConfig,
    palette: &'a Palette,
    assets: &'a TopologyAssets,
    now: f32,
    materials: &'a mut Assets<StandardMaterial>,
}

#[allow(
    clippy::too_many_lines,
    reason = "the diff of one frame against the last is one pass"
)]
fn install(
    frame: Lensed,
    layout: &StressLayout,
    it: &mut Installer<'_, '_, '_>,
    bodies: &Query<&Transform, super::IsBody>,
    joints: &mut Query<&mut ImpulseJoint, With<Spoke>>,
    visuals: &mut Query<&mut Look>,
) {
    let config = it.config;
    let first = !it.view.accepted;
    let hidden = config.motion == Motion::Reduced;
    let now = it.now;

    // The places, turned to face the places in force.
    let motion = facing(layout, it.view);
    let node_place: BTreeMap<String, Point> = layout
        .nodes
        .iter()
        .map(|(id, p)| (id.to_owned(), motion.apply(p)))
        .collect();
    let edge_place: BTreeMap<String, Point> = layout
        .edges
        .iter()
        .map(|(id, p)| (id.to_owned(), motion.apply(p)))
        .collect();
    let scene = |p: Point| plan_to_scene(p, config.plane_height);

    let new_nodes: BTreeSet<&str> = frame.nodes.iter().map(|n| n.id.as_str()).collect();
    let new_edges: BTreeSet<&str> = frame.edges.iter().map(|e| e.id.as_str()).collect();
    // The springs the frame asks for: (edge, member) -> (rest length, stiffness).
    let mut wanted: BTreeMap<(String, String), (f32, f32)> = BTreeMap::new();
    for e in &frame.edges {
        let Some(h) = edge_place.get(&e.id) else {
            continue;
        };
        for (m, w) in &e.members {
            if *w <= 0.0 {
                continue;
            }
            if let Some(p) = node_place.get(m) {
                let rest = plan_distance(*p, *h) as f32;
                wanted.insert(
                    (e.id.clone(), m.clone()),
                    (rest, config.stiffness * *w as f32),
                );
            }
        }
    }

    // Unmake what is gone: springs first, then hubs and nodes. A visual flares and shrinks.
    let gone_springs: Vec<(String, String)> = it
        .view
        .spokes
        .keys()
        .filter(|k| !wanted.contains_key(*k))
        .cloned()
        .collect();
    for key in gone_springs {
        if let Some(e) = it.view.spokes.remove(&key) {
            it.commands.entity(e).despawn();
        }
    }
    let gone_edges: Vec<String> = it
        .view
        .hubs
        .keys()
        .filter(|k| !new_edges.contains(k.as_str()))
        .cloned()
        .collect();
    for id in gone_edges {
        if let Some(e) = it.view.hubs.remove(&id) {
            it.commands.entity(e).despawn();
        }
        if let Some(v) = it.view.hub_visuals.remove(&id) {
            it.commands.entity(v).insert(Leaving { since: now });
        }
    }
    let gone_nodes: Vec<String> = it
        .view
        .nodes
        .keys()
        .filter(|k| !new_nodes.contains(k.as_str()))
        .cloned()
        .collect();
    for id in gone_nodes {
        if let Some(e) = it.view.nodes.remove(&id) {
            it.commands.entity(e).despawn();
        }
        if let Some(v) = it.view.node_visuals.remove(&id) {
            it.commands.entity(v).insert(Leaving { since: now });
        }
    }

    // Where surviving bodies stand now.
    let mut node_at: BTreeMap<String, Point> = BTreeMap::new();
    for (id, e) in &it.view.nodes {
        if let Ok(t) = bodies.get(*e) {
            node_at.insert(id.clone(), plan_of(t));
        }
    }
    let mut hub_at: BTreeMap<String, Point> = BTreeMap::new();
    for (id, e) in &it.view.hubs {
        if let Ok(t) = bodies.get(*e) {
            hub_at.insert(id.clone(), plan_of(t));
        }
    }

    // Hubs: send those that stay to their new places; make the new ones where their members
    // stand, else at their places (on the first frame, near the middle).
    for e in &frame.edges {
        let place = edge_place.get(&e.id).copied().unwrap_or((0.0, 0.0));
        let target = scene(place);
        if let Some(hub) = it.view.hubs.get(&e.id).copied() {
            it.commands.entity(hub).insert(Body {
                target,
                mass: config.hub_mass,
                radius: config.node_radius * 0.9,
            });
            if let Some(v) = it.view.hub_visuals.get(&e.id) {
                if let Ok(mut look) = visuals.get_mut(*v) {
                    look.swatch = e.swatch;
                    look.activity = e.activity;
                }
            }
            continue;
        }
        let standing: Vec<(Point, f64)> = e
            .members
            .iter()
            .filter(|(_, w)| *w > 0.0)
            .filter_map(|(m, w)| node_at.get(m).map(|p| (*p, *w)))
            .collect();
        let start = if first {
            (place.0 * BLOOM, place.1 * BLOOM)
        } else {
            mean(&standing).unwrap_or(place)
        };
        hub_at.insert(e.id.clone(), start);
        let order = it.view.next_order;
        it.view.next_order += 1;
        spawn_hub(it, e, start, target, order);
        if !first && config.motion == Motion::Full {
            // The wave reaches past the farthest member's place.
            let reach = e
                .members
                .iter()
                .filter(|(_, w)| *w > 0.0)
                .filter_map(|(m, _)| node_place.get(m))
                .map(|p| plan_distance(*p, place))
                .fold(0.0_f64, f64::max) as f32;
            let color = it.palette.swatches[usize::from(e.swatch)].to_linear();
            let material =
                it.materials
                    .add(super::hub_material(Color::LinearRgba(color), false, config));
            it.commands.spawn((
                Shockwave {
                    since: now,
                    reach: (reach + config.node_radius * 3.0) * 1.25,
                    color,
                },
                Mesh3d(it.assets.ring.clone()),
                MeshMaterial3d(material),
                Transform::from_translation(scene(start)).with_scale(Vec3::splat(0.01)),
            ));
        }
    }

    // Nodes: send those that stay to their new places; make the new ones beside their hubs,
    // else at their places (on the first frame, near the middle).
    let mut hubs_of: BTreeMap<&str, Vec<(Point, f64)>> = BTreeMap::new();
    for e in &frame.edges {
        if let Some(h) = hub_at.get(&e.id) {
            for (m, w) in &e.members {
                if *w > 0.0 {
                    hubs_of.entry(m.as_str()).or_default().push((*h, *w));
                }
            }
        }
    }
    for n in &frame.nodes {
        let place = node_place.get(&n.id).copied().unwrap_or((0.0, 0.0));
        let body = Body {
            target: scene(place),
            mass: config.node_density * n.size,
            radius: config.radius(n.size),
        };
        let look = Look {
            swatch: n.swatch,
            level: glow_level(n.glow),
            radius: body.radius,
            activity: 0.0,
        };
        if let Some(entity) = it.view.nodes.get(&n.id).copied() {
            it.commands
                .entity(entity)
                .insert((body, AdditionalMassProperties::Mass(body.mass)));
            if let Some(v) = it.view.node_visuals.get(&n.id) {
                if let Ok(mut l) = visuals.get_mut(*v) {
                    *l = look;
                }
            }
            continue;
        }
        let order = it.view.next_order;
        it.view.next_order += 1;
        let start = if first {
            (place.0 * BLOOM, place.1 * BLOOM)
        } else {
            match hubs_of.get(n.id.as_str()).and_then(|h| mean(h)) {
                Some(c) => spiral(c, order as usize, f64::from(body.radius) * 1.5),
                None => place,
            }
        };
        let translation = scene(start);
        let entity = it
            .commands
            .spawn((
                TopologyNode {
                    id: n.id.clone(),
                    order,
                },
                body,
                moving_body(config, body.mass),
                Transform::from_translation(translation),
            ))
            .id();
        it.view.nodes.insert(n.id.clone(), entity);
        let material = it
            .assets
            .nodes
            .get(&(n.swatch, look.level, false))
            .cloned()
            .unwrap_or_default();
        let visual = it
            .commands
            .spawn((
                Follows::Node(entity),
                look,
                Arriving { since: now },
                Mesh3d(it.assets.sphere.clone()),
                MeshMaterial3d(material),
                Transform::from_translation(translation).with_scale(Vec3::splat(0.001)),
                if hidden {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                },
            ))
            .id();
        it.view.node_visuals.insert(n.id.clone(), visual);
    }

    // Springs: retune those that stay, make the new ones.
    for ((edge, member), (rest, k)) in &wanted {
        let (Some(hub), Some(node)) = (
            it.view.hubs.get(edge).copied(),
            it.view.nodes.get(member).copied(),
        ) else {
            continue;
        };
        let joint = ImpulseJoint::new(
            hub,
            SpringJointBuilder::new(*rest, *k, config.spring_damping),
        );
        if let Some(e) = it.view.spokes.get(&(edge.clone(), member.clone())) {
            if let Ok(mut j) = joints.get_mut(*e) {
                if *j != joint {
                    *j = joint;
                }
            }
            continue;
        }
        let e = it
            .commands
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
        it.view.spokes.insert((edge.clone(), member.clone()), e);
    }

    it.view.frame = frame;
    it.view.placed_nodes = node_place;
    it.view.placed_edges = edge_place;
    it.view.report = Some(layout.report.clone());
    it.view.accepted = true;
    it.view.wake();
}

/// The parts of a body Rapier moves: dynamic, on the plane, with no collider and no gravity.
fn moving_body(
    config: &TopologyConfig,
    mass: f32,
) -> (
    RigidBody,
    AdditionalMassProperties,
    LockedAxes,
    Damping,
    GravityScale,
    ExternalForce,
    Velocity,
    Sleeping,
) {
    (
        RigidBody::Dynamic,
        AdditionalMassProperties::Mass(mass),
        LockedAxes::TRANSLATION_LOCKED_Y | LockedAxes::ROTATION_LOCKED,
        Damping {
            linear_damping: config.damping,
            angular_damping: 1.0,
        },
        GravityScale(0.0),
        ExternalForce::default(),
        Velocity::zero(),
        Sleeping::disabled(),
    )
}

fn spawn_hub(
    it: &mut Installer<'_, '_, '_>,
    e: &LensedEdge,
    start: Point,
    target: Vec3,
    order: u64,
) {
    let config = it.config;
    let translation = plan_to_scene(start, config.plane_height);
    let body = Body {
        target,
        mass: config.hub_mass,
        radius: config.node_radius * 0.9,
    };
    let hub = it
        .commands
        .spawn((
            TopologyHub {
                id: e.id.clone(),
                order,
            },
            body,
            moving_body(config, body.mass),
            Transform::from_translation(translation),
        ))
        .id();
    it.view.hubs.insert(e.id.clone(), hub);
    let visual = it
        .commands
        .spawn((
            Follows::Hub(hub),
            Look {
                swatch: e.swatch,
                level: 0,
                radius: body.radius,
                activity: e.activity,
            },
            Arriving { since: it.now },
            Mesh3d(it.assets.ring.clone()),
            MeshMaterial3d(
                it.assets
                    .hubs
                    .get(&(e.swatch, false))
                    .cloned()
                    .unwrap_or_default(),
            ),
            Transform::from_translation(translation).with_scale(Vec3::splat(0.001)),
            if config.motion == Motion::Reduced {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        ))
        .id();
    it.view.hub_visuals.insert(e.id.clone(), visual);
}
