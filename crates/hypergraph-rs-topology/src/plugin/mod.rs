//! The plugin: it takes a [`TopologyFrame`] whenever the hypergraph changes, measures its
//! layout, makes and unmakes bodies and springs, lets Rapier carry each body to its place, and
//! draws the result. At rest every body stands exactly on its place in the layout.
//!
//! The caller writes [`ShowTopology`] in `Update`, `.before(TopologySystems::Install)`, and puts
//! [`TopologyCamera`] on the camera the person looks through so the pointer can reach the view.

mod draw;
mod install;
mod physics;
mod pointer;

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy::tasks::Task;
use bevy_rapier3d::prelude::*;
use hypergraph_rs::geometry::{GeometryError, Point, StressLayout, StressReport};
use hypergraph_rs_bevy::{glyph_mesh, Glyph, Motion, Palette};

use crate::config::TopologyConfig;
use crate::error::TopologyError;
use crate::frame::TopologyFrame;
use crate::mesh::Batch;

/// The sets of systems in `Update`, in this order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TopologySystems {
    /// Materials, the check of a frame, its layout, and its installation.
    Install,
    /// The pointer: hover, pick, drag and fling.
    Pointer,
    /// Everything drawn from the bodies' places.
    Draw,
}

/// Show this frame. If several arrive in one update only the last is taken.
#[derive(Message, Clone, Debug)]
pub struct ShowTopology(pub Box<TopologyFrame>);

/// A frame the plugin could not draw, or could not lay out. The view stays as it was.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct TopologyRefused(pub TopologyError);

/// A frame's layout was measured and the frame installed: how well drawn distances stand for
/// distances along memberships, and how the measurement ended.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct TopologySolved(pub StressReport);

/// What the pointer is on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Picked {
    /// A node, by id.
    Node(String),
    /// A hyperedge (its hub), by id.
    Edge(String),
}

/// The person clicked a node or a hub without dragging it.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct TopologyPicked(pub Picked);

/// The pointer moved onto something, or off everything (`None`).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct TopologyHovered(pub Option<Picked>);

/// The person took hold of a node or a hub and began to drag it.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct TopologyGrabbed(pub Picked);

/// The person let go of what they dragged; it leaves the hand at `speed` units a second, and
/// its place in the layout draws it back.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct TopologyFlung {
    /// What was let go.
    pub picked: Picked,
    /// How fast it left the hand.
    pub speed: f32,
}

/// Every body has come to rest on its place in the layout. Nothing moves until the next frame
/// or touch.
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopologySettled;

/// Put this on the camera the person looks through, so the pointer can pick and drag.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct TopologyCamera;

/// A node's body.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct TopologyNode {
    /// The node's id.
    pub id: String,
    /// When it was made, counted across the view's life.
    pub order: u64,
}

/// A hyperedge's hub body.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct TopologyHub {
    /// The hyperedge's id.
    pub id: String,
    /// When it was made, counted across the view's life.
    pub order: u64,
}

/// A membership spring: a child of the member's body, joined to the hub. It rests at the
/// length the layout gives the membership.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Spoke {
    /// The hyperedge.
    pub edge: String,
    /// The member.
    pub member: String,
}

/// Where a body is going, what it weighs, and how far it reaches.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Body {
    /// Its place in the layout, in the scene.
    pub target: Vec3,
    pub mass: f32,
    pub radius: f32,
}

/// What a visual entity draws: the body it follows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Follows {
    Node(Entity),
    Hub(Entity),
}

/// A visual that has just appeared: it grows in.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Arriving {
    pub since: f32,
}

/// A visual whose body is gone: it flares and shrinks, then is despawned.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Leaving {
    pub since: f32,
}

/// A ring that spreads from a hub when its hyperedge forms.
#[derive(Component, Clone, Debug)]
pub(crate) struct Shockwave {
    pub since: f32,
    pub reach: f32,
    pub color: LinearRgba,
}

/// Which batch a line entity holds.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lines {
    Spokes,
    Pulses,
    Membranes,
}

/// A layout being measured, or measured and not yet installed.
pub(crate) enum Work {
    Running(Task<Result<StressLayout, GeometryError>>),
    Done(Result<StressLayout, GeometryError>),
}

/// The frame waiting for its layout.
pub(crate) struct Pending {
    pub frame: TopologyFrame,
    pub work: Work,
}

/// The view's state: bodies by id, the frame in force, and whether it rests.
#[derive(Resource, Default)]
pub(crate) struct View {
    pub nodes: BTreeMap<String, Entity>,
    pub hubs: BTreeMap<String, Entity>,
    pub spokes: BTreeMap<(String, String), Entity>,
    pub node_visuals: BTreeMap<String, Entity>,
    pub hub_visuals: BTreeMap<String, Entity>,
    pub frame: TopologyFrame,
    pub accepted: bool,
    pub next_order: u64,
    pub resting: bool,
    pub calm_steps: u32,
    /// Physics steps since the view last woke.
    pub awake_steps: u32,
    /// Set when anything drawn from the bodies' places needs redrawing.
    pub moved: bool,
    /// Counts frames, to choose which membranes are redrawn in turn.
    pub membrane_turn: u32,
    /// Each hyperedge's membrane as last drawn, in scene points.
    pub membranes: BTreeMap<String, Vec<Vec<Vec3>>>,
    /// The next frame, while its layout is measured. A newer frame replaces it.
    pub pending: Option<Pending>,
    /// The places of the layout in force, as turned to face the last one, in plan coordinates.
    pub placed_nodes: BTreeMap<String, Point>,
    pub placed_edges: BTreeMap<String, Point>,
    /// The fit of the layout in force.
    pub report: Option<StressReport>,
}

impl View {
    /// Wakes the simulation.
    pub fn wake(&mut self) {
        self.resting = false;
        self.calm_steps = 0;
        self.awake_steps = 0;
        self.moved = true;
    }
}

/// What the pointer is doing.
#[derive(Resource, Default)]
pub(crate) struct PointerState {
    pub hovered: Option<Picked>,
    pub pressed: Option<(Picked, Vec2)>,
    pub dragging: Option<(Picked, Entity)>,
    pub last: Option<(Vec2, f32)>,
    pub velocity: Vec2,
}

/// The meshes and materials every visual shares.
#[derive(Resource)]
pub(crate) struct TopologyAssets {
    pub sphere: Handle<Mesh>,
    pub ring: Handle<Mesh>,
    /// By `(swatch, glow level, dimmed)`.
    pub nodes: BTreeMap<(u16, u8, bool), Handle<StandardMaterial>>,
    /// By `(swatch, dimmed)`.
    pub hubs: BTreeMap<(u16, bool), Handle<StandardMaterial>>,
    pub spokes: Handle<Mesh>,
    pub pulses: Handle<Mesh>,
    pub membranes: Handle<Mesh>,
}

/// A node's body or a hub's.
pub(crate) type IsBody = Or<(With<TopologyNode>, With<TopologyHub>)>;

/// Glow is drawn in this many steps, so nodes share materials.
pub(crate) const GLOW_LEVELS: u8 = 8;

/// Draws a hypergraph as live bodies. See the module's text for how to feed it.
pub struct TopologyPlugin {
    config: TopologyConfig,
    palette: Palette,
}

impl TopologyPlugin {
    /// Checks the config.
    ///
    /// # Errors
    ///
    /// The first fault of [`TopologyConfig::validate`], or [`TopologyError::BadParameter`]
    /// (`swatches`) for a palette with no swatches.
    pub fn new(config: TopologyConfig, palette: Palette) -> Result<Self, TopologyError> {
        config.validate()?;
        if palette.swatches.is_empty() {
            return Err(TopologyError::BadParameter {
                name: "swatches",
                value: 0.0,
            });
        }
        Ok(Self { config, palette })
    }
}

impl Plugin for TopologyPlugin {
    fn build(&self, app: &mut App) {
        // Rapier runs in `FixedUpdate`, one step of `Time<Fixed>` (64 Hz unless the caller
        // changed it) per tick, so the motion is the same at every frame rate.
        if !app.is_plugin_added::<RapierPhysicsPlugin<NoUserData>>() {
            app.add_plugins(RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule());
        }
        app.insert_resource(self.config.clone())
            .insert_resource(self.palette.clone())
            .init_resource::<View>()
            .init_resource::<PointerState>()
            .add_message::<ShowTopology>()
            .add_message::<TopologyRefused>()
            .add_message::<TopologySolved>()
            .add_message::<TopologyPicked>()
            .add_message::<TopologyHovered>()
            .add_message::<TopologySettled>()
            .add_message::<TopologyGrabbed>()
            .add_message::<TopologyFlung>()
            .configure_sets(
                Update,
                (
                    TopologySystems::Install,
                    TopologySystems::Pointer,
                    TopologySystems::Draw,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    make_assets,
                    install::request_layout,
                    install::install_layout,
                )
                    .chain()
                    .in_set(TopologySystems::Install),
            )
            .add_systems(Update, pointer::pointer.in_set(TopologySystems::Pointer))
            .add_systems(
                Update,
                (
                    draw::follow,
                    draw::draw_lines,
                    draw::shockwaves,
                    draw::leave,
                )
                    .chain()
                    .in_set(TopologySystems::Draw),
            )
            .add_systems(
                FixedUpdate,
                (physics::tune_solver, physics::pull).before(PhysicsSet::SyncBackend),
            )
            .add_systems(
                FixedUpdate,
                physics::check_rest.after(PhysicsSet::Writeback),
            );
    }
}

fn lines_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        cull_mode: None,
        double_sided: true,
        alpha_mode: AlphaMode::Add,
        ..default()
    }
}

/// The material of a node of `color` at glow `level`, dimmed or not.
pub(crate) fn node_material(
    color: Color,
    level: u8,
    dimmed: bool,
    config: &TopologyConfig,
) -> StandardMaterial {
    let dim = if dimmed { config.dim_others } else { 1.0 };
    let glow = f32::from(level) / f32::from(GLOW_LEVELS - 1);
    let lin = color.to_linear();
    let k = (0.35 + config.glow_gain * glow) * dim;
    StandardMaterial {
        base_color: Color::LinearRgba(LinearRgba::rgb(
            lin.red * dim,
            lin.green * dim,
            lin.blue * dim,
        )),
        emissive: LinearRgba::rgb(lin.red * k, lin.green * k, lin.blue * k),
        perceptual_roughness: 0.35,
        metallic: 0.0,
        reflectance: 0.6,
        ..default()
    }
}

/// The material of a hub ring of `color`, dimmed or not.
pub(crate) fn hub_material(
    color: Color,
    dimmed: bool,
    config: &TopologyConfig,
) -> StandardMaterial {
    let dim = if dimmed { config.dim_others } else { 1.0 };
    let lin = color.to_linear();
    let k = 2.5 * dim;
    StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(lin.red * k, lin.green * k, lin.blue * k),
        unlit: true,
        cull_mode: None,
        double_sided: true,
        alpha_mode: AlphaMode::Add,
        ..default()
    }
}

fn make_assets(
    mut commands: Commands,
    assets: Option<Res<TopologyAssets>>,
    palette: Res<Palette>,
    config: Res<TopologyConfig>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if assets.is_some() {
        return;
    }
    let mut nodes = BTreeMap::new();
    let mut hubs = BTreeMap::new();
    for (i, color) in palette.swatches.iter().enumerate() {
        let swatch = u16::try_from(i).unwrap_or(u16::MAX);
        for dimmed in [false, true] {
            for level in 0..GLOW_LEVELS {
                nodes.insert(
                    (swatch, level, dimmed),
                    materials.add(node_material(*color, level, dimmed, &config)),
                );
            }
            hubs.insert(
                (swatch, dimmed),
                materials.add(hub_material(*color, dimmed, &config)),
            );
        }
    }
    let lines = materials.add(lines_material());
    let empty = Batch::new().to_mesh();
    let spokes = meshes.add(empty.clone());
    let pulses = meshes.add(empty.clone());
    let membranes = meshes.add(empty);
    for (kind, mesh) in [
        (Lines::Membranes, &membranes),
        (Lines::Spokes, &spokes),
        (Lines::Pulses, &pulses),
    ] {
        commands.spawn((
            kind,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(lines.clone()),
            Transform::default(),
            Visibility::default(),
        ));
    }
    commands.insert_resource(TopologyAssets {
        sphere: meshes.add(
            Sphere::new(1.0)
                .mesh()
                .ico(3)
                .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(24, 16)),
        ),
        ring: meshes.add(glyph_mesh(Glyph::Ring, 48)),
        nodes,
        hubs,
        spokes,
        pulses,
        membranes,
    });
}

/// Whether visuals move with their bodies now.
pub(crate) fn live(config: &TopologyConfig, view: &View, pointer: &PointerState) -> bool {
    config.motion == Motion::Full || view.resting || pointer.dragging.is_some()
}
