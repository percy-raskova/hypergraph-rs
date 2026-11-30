//! Everything drawn from the bodies' places: nodes, hubs, springs, pulses and membranes.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use bevy::tasks::ComputeTaskPool;
use hypergraph_rs::geometry::{weighted_outline, OutlineParams, Point};
use hypergraph_rs_bevy::{outline_paths, plan_to_scene, Motion, Palette};

use super::install::Look;
use super::{
    live, Arriving, Follows, Leaving, Lines, Picked, PointerState, Shockwave, TopologyAssets,
    TopologyHub, TopologyNode, View,
};
use crate::config::TopologyConfig;
use crate::mesh::{scaled, Batch};

/// How long a visual takes to grow in, and to flare out.
const ARRIVE_SECS: f32 = 0.7;
const LEAVE_SECS: f32 = 0.4;
/// How long a shockwave spreads.
const WAVE_SECS: f32 = 1.1;
/// Segments of a drawn membrane ring.
const RING_SEGMENTS: u32 = 32;

/// The nodes and hyperedges lit by the pointer.
pub(crate) type Lit = (BTreeSet<String>, BTreeSet<String>);

/// Overshoots a little and settles: 0 at 0, 1 at 1.
fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.701_58;
    let c3 = c1 + 1.0;
    let u = t - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

/// A number in `[0, 1)` from two ids, so each spring's pulses start at their own phase.
fn phase(a: &str, b: &str) -> f32 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in a.bytes().chain([0xff]).chain(b.bytes()) {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// The nodes and hyperedges the pointer lights: what it is on, and everything joined to that.
/// `None` lights everything.
pub(crate) fn lit(view: &View, pointer: &PointerState) -> Option<Lit> {
    let on = pointer
        .dragging
        .as_ref()
        .map(|(p, _)| p.clone())
        .or_else(|| pointer.hovered.clone())?;
    let mut nodes = BTreeSet::new();
    let mut edges = BTreeSet::new();
    match &on {
        Picked::Node(id) => {
            nodes.insert(id.clone());
            for e in &view.frame.edges {
                if e.members.iter().any(|(m, w)| m == id && *w > 0.0) {
                    edges.insert(e.id.clone());
                    for (m, w) in &e.members {
                        if *w > 0.0 {
                            nodes.insert(m.clone());
                        }
                    }
                }
            }
        }
        Picked::Edge(id) => {
            edges.insert(id.clone());
            if let Some(e) = view.frame.edges.iter().find(|e| &e.id == id) {
                for (m, w) in &e.members {
                    if *w > 0.0 {
                        nodes.insert(m.clone());
                    }
                }
            }
        }
    }
    Some((nodes, edges))
}

/// Moves each visual to its body, grows new ones in, beats the hubs, and dims what the pointer
/// does not light.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "a Bevy system names every resource and query it reads"
)]
pub(crate) fn follow(
    mut commands: Commands,
    view: Res<View>,
    pointer: Res<PointerState>,
    config: Res<TopologyConfig>,
    assets: Res<TopologyAssets>,
    time: Res<Time>,
    bodies: Query<(&Transform, Option<&TopologyNode>, Option<&TopologyHub>), Without<Follows>>,
    mut visuals: Query<
        (
            Entity,
            &Follows,
            &Look,
            Option<&Arriving>,
            &mut Transform,
            &mut MeshMaterial3d<StandardMaterial>,
            &mut Visibility,
        ),
        Without<Leaving>,
    >,
) {
    let now = time.elapsed_secs();
    let moving = live(&config, &view, &pointer);
    let full = config.motion == Motion::Full;
    let lit = lit(&view, &pointer);
    let on = pointer
        .dragging
        .as_ref()
        .map(|(p, _)| p.clone())
        .or_else(|| pointer.hovered.clone());
    for (entity, follows, look, arriving, mut t, mut material, mut visibility) in &mut visuals {
        let body = match follows {
            Follows::Node(e) | Follows::Hub(e) => *e,
        };
        let Ok((body_t, node, hub)) = bodies.get(body) else {
            continue;
        };
        let shown = if moving {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != shown && (moving || arriving.is_some()) {
            *visibility = shown;
        }
        if moving {
            let lift = if hub.is_some() { 0.02 } else { 0.0 };
            t.translation = body_t.translation + Vec3::Y * lift;
        }
        let grow = match arriving {
            Some(a) if full => {
                let k = (now - a.since) / ARRIVE_SECS;
                if k >= 1.0 {
                    commands.entity(entity).remove::<Arriving>();
                }
                ease_out_back(k)
            }
            Some(_) => {
                if moving {
                    commands.entity(entity).remove::<Arriving>();
                }
                1.0
            }
            None => 1.0,
        };
        let (id_lit, dimmed, picked) = match (node, hub) {
            (Some(n), _) => {
                let dimmed = lit.as_ref().is_some_and(|(ns, _)| !ns.contains(&n.id));
                (
                    n.id.as_str(),
                    dimmed,
                    on == Some(Picked::Node(n.id.clone())),
                )
            }
            (_, Some(h)) => {
                let dimmed = lit.as_ref().is_some_and(|(_, es)| !es.contains(&h.id));
                (
                    h.id.as_str(),
                    dimmed,
                    on == Some(Picked::Edge(h.id.clone())),
                )
            }
            _ => continue,
        };
        let _ = id_lit;
        let boost = if picked { 1.35 } else { 1.0 };
        let scale = match follows {
            Follows::Node(_) => look.radius * grow * boost,
            Follows::Hub(_) => {
                let beat = if full && look.activity > 0.0 {
                    let x = (now * look.activity * config.pulse_speed).fract();
                    // A quick swell and a slow fall: a heartbeat, once per pulse.
                    let swell = (1.0 - x) * (1.0 - x) * (1.0 - x);
                    1.0 + 0.35 * swell
                } else {
                    1.0
                };
                look.radius * grow * boost * beat
            }
        };
        let next = Vec3::splat(scale.max(1e-4));
        if t.scale != next {
            t.scale = next;
        }
        let want = match follows {
            Follows::Node(_) => assets.nodes.get(&(look.swatch, look.level, dimmed)),
            Follows::Hub(_) => assets.hubs.get(&(look.swatch, dimmed)),
        };
        if let Some(want) = want {
            if material.0 != *want {
                material.0 = want.clone();
            }
        }
    }
}

/// Rebuilds the batches of springs, pulses and membranes.
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "a Bevy system names every resource and query it reads"
)]
pub(crate) fn draw_lines(
    mut view: ResMut<View>,
    pointer: Res<PointerState>,
    config: Res<TopologyConfig>,
    palette: Res<Palette>,
    assets: Res<TopologyAssets>,
    time: Res<Time>,
    visuals: Query<&Transform, (With<Follows>, Without<Leaving>)>,
    mut lines: Query<(&Lines, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut scratch: Local<Batch>,
    mut membranes_lit: Local<Option<Option<Lit>>>,
) {
    let moving = live(&config, &view, &pointer);
    let full = config.motion == Motion::Full;
    for (kind, mut visibility) in &mut lines {
        let shown = match kind {
            Lines::Pulses => full,
            _ => moving,
        };
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    if !moving {
        return;
    }
    let place = |id: Option<&Entity>| id.and_then(|e| visuals.get(*e).ok()).map(|t| t.translation);
    let lit = lit(&view, &pointer);
    let h = config.plane_height + 0.005;

    // Pulses run every frame: a dot for each spring of a busy hyperedge, member to hub.
    if full {
        scratch.clear();
        let now = time.elapsed_secs();
        for e in &view.frame.edges {
            if e.activity <= 0.0 {
                continue;
            }
            let Some(hub) = place(view.hub_visuals.get(&e.id)) else {
                continue;
            };
            let dim = if lit.as_ref().is_some_and(|(_, es)| !es.contains(&e.id)) {
                config.dim_others
            } else {
                1.0
            };
            let color = palette.swatches[usize::from(e.swatch)].to_linear();
            for (m, w) in &e.members {
                if *w <= 0.0 {
                    continue;
                }
                let Some(at) = place(view.node_visuals.get(m)) else {
                    continue;
                };
                let x = (now * e.activity * config.pulse_speed + phase(&e.id, m)).fract();
                // Bright as it leaves the member, brightest just before it reaches the hub.
                let k = (1.2 + 4.0 * x * x) * dim;
                let p = at.lerp(hub, x);
                scratch.diamond(
                    Vec3::new(p.x, h + 0.01, p.z),
                    hub - at,
                    config.node_radius * 0.42,
                    scaled(color, k),
                );
            }
        }
        if let Some(mut mesh) = meshes.get_mut(&assets.pulses) {
            scratch.write_to(&mut mesh);
        }
    }

    if !view.moved {
        return;
    }

    // Springs: faint at the member, bright at the hub, wider for a heavier membership.
    scratch.clear();
    for e in &view.frame.edges {
        let Some(hub) = place(view.hub_visuals.get(&e.id)) else {
            continue;
        };
        let dim = if lit.as_ref().is_some_and(|(_, es)| !es.contains(&e.id)) {
            config.dim_others * 0.6
        } else {
            1.0
        };
        let color = palette.swatches[usize::from(e.swatch)].to_linear();
        let top = e.members.iter().map(|(_, w)| *w).fold(0.0_f64, f64::max);
        for (m, w) in &e.members {
            if *w <= 0.0 {
                continue;
            }
            let Some(at) = place(view.node_visuals.get(m)) else {
                continue;
            };
            let share = (*w / top) as f32;
            scratch.stroke(
                Vec3::new(at.x, h, at.z),
                Vec3::new(hub.x, h, hub.z),
                config.spoke_width * (0.6 + 0.9 * share),
                scaled(color, 0.15 * dim),
                scaled(color, 0.9 * dim),
            );
        }
    }
    if let Some(mut mesh) = meshes.get_mut(&assets.spokes) {
        scratch.write_to(&mut mesh);
    }

    // Membranes: costly, so each is redrawn every few frames while moving, a share of them
    // each frame in turn; all of them once more at rest.
    let every = config.membrane_every;
    let turn = view.membrane_turn;
    view.membrane_turn = turn.wrapping_add(1);
    let reach = config.membrane_reach;
    let params = OutlineParams::new(reach, reach / 2.0, config.membrane_share);
    let mut cache: BTreeMap<&str, Point> = BTreeMap::new();
    for (id, e) in &view.node_visuals {
        if let Ok(t) = visuals.get(*e) {
            cache.insert(
                id.as_str(),
                (f64::from(t.translation.x), -f64::from(t.translation.z)),
            );
        }
    }
    // Each membrane is a pure function of its members' places: they are drawn in parallel and
    // gathered in the frame's order.
    let due: Vec<(String, Vec<(Point, f64)>)> = view
        .frame
        .edges
        .iter()
        .enumerate()
        .filter(|(i, e)| {
            view.resting
                || !view.membranes.contains_key(&e.id)
                || (*i as u32) % every == turn % every
        })
        .map(|(_, e)| {
            let members = e
                .members
                .iter()
                .filter(|(_, w)| *w > 0.0)
                .filter_map(|(m, w)| cache.get(m.as_str()).map(|p| (*p, *w)))
                .collect();
            (e.id.clone(), members)
        })
        .collect();
    let draw = |members: &[(Point, f64)]| -> Vec<Vec<Vec3>> {
        let paths = match weighted_outline(members, &params) {
            Ok(Some(drawn)) => outline_paths(&drawn.outline, RING_SEGMENTS).unwrap_or_default(),
            _ => Vec::new(),
        };
        paths
            .iter()
            .map(|path| path.iter().map(|p| plan_to_scene(*p, h - 0.002)).collect())
            .collect()
    };
    let redrawn: Vec<(String, Vec<Vec<Vec3>>)> = match ComputeTaskPool::try_get() {
        Some(pool) if due.len() > 8 => {
            let chunk = due.len().div_ceil(pool.thread_num().max(1));
            pool.scope(|s| {
                for part in due.chunks(chunk) {
                    let draw = &draw;
                    s.spawn(async move {
                        part.iter()
                            .map(|(id, m)| (id.clone(), draw(m)))
                            .collect::<Vec<_>>()
                    });
                }
            })
            .into_iter()
            .flatten()
            .collect()
        }
        _ => due.iter().map(|(id, m)| (id.clone(), draw(m))).collect(),
    };
    drop(cache);
    let live: BTreeSet<&str> = view.frame.edges.iter().map(|e| e.id.as_str()).collect();
    let stale: Vec<String> = view
        .membranes
        .keys()
        .filter(|k| !live.contains(k.as_str()))
        .cloned()
        .collect();
    let mut changed = !redrawn.is_empty() || membranes_lit.as_ref() != Some(&lit);
    for k in stale {
        view.membranes.remove(&k);
        changed = true;
    }
    for (id, scene) in redrawn {
        view.membranes.insert(id, scene);
    }
    if !changed {
        if view.resting {
            view.moved = false;
        }
        return;
    }
    *membranes_lit = Some(lit.clone());
    scratch.clear();
    for e in &view.frame.edges {
        let Some(paths) = view.membranes.get(&e.id) else {
            continue;
        };
        let dim = if lit.as_ref().is_some_and(|(_, es)| !es.contains(&e.id)) {
            config.dim_others * 0.5
        } else {
            1.0
        };
        let color = palette.swatches[usize::from(e.swatch)].to_linear();
        for scene in paths {
            // A wide faint halo under a thin bright line: it reads as light, not ink.
            scratch.ring(scene, config.spoke_width * 9.0, scaled(color, 0.07 * dim));
            scratch.ring(scene, config.spoke_width * 1.6, scaled(color, 0.85 * dim));
        }
    }
    if let Some(mut mesh) = meshes.get_mut(&assets.membranes) {
        scratch.write_to(&mut mesh);
    }

    if view.resting {
        view.moved = false;
    }
}

/// Spreads each shockwave ring and fades it, then removes it.
pub(crate) fn shockwaves(
    mut commands: Commands,
    time: Res<Time>,
    mut waves: Query<(
        Entity,
        &Shockwave,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let now = time.elapsed_secs();
    for (entity, wave, mut t, material) in &mut waves {
        let k = (now - wave.since) / WAVE_SECS;
        if k >= 1.0 {
            materials.remove(&material.0);
            commands.entity(entity).despawn();
            continue;
        }
        let spread = 1.0 - (1.0 - k) * (1.0 - k);
        t.scale = Vec3::splat((wave.reach * spread).max(1e-3));
        if let Some(mut m) = materials.get_mut(&material.0) {
            let fade = (1.0 - k) * (1.0 - k) * 3.0;
            m.emissive = LinearRgba::rgb(
                wave.color.red * fade,
                wave.color.green * fade,
                wave.color.blue * fade,
            );
        }
    }
}

/// Flares each leaving visual and shrinks it away.
pub(crate) fn leave(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<TopologyConfig>,
    mut gone: Query<(Entity, &Leaving, &Look, &mut Transform)>,
) {
    let now = time.elapsed_secs();
    for (entity, leaving, look, mut t) in &mut gone {
        let k = (now - leaving.since) / LEAVE_SECS;
        if k >= 1.0 || config.motion == Motion::Reduced {
            commands.entity(entity).despawn();
            continue;
        }
        let flare = 1.0 + 0.8 * k;
        let fall = (1.0 - k) * (1.0 - k);
        t.scale = Vec3::splat((look.radius * flare * fall).max(1e-4));
    }
}
