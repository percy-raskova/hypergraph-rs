#![allow(dead_code, reason = "each test file uses only some of the helpers")]

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use hypergraph_rs_bevy::Palette;
use hypergraph_rs_topology::{
    EdgeFrame, NodeFrame, ShowTopology, TopologyConfig, TopologyFrame, TopologyNode,
    TopologyPlugin, TopologyRefused, TopologySettled, TopologySystems,
};

/// One fixed step of 64 Hz, exactly: every update runs one physics step.
pub const STEP: Duration = Duration::from_micros(15_625);

/// What the plugin said, collected after it ran.
#[derive(Resource, Default)]
pub struct Collected {
    pub refused: Vec<TopologyRefused>,
    pub settled: usize,
}

fn collect(
    mut refused: MessageReader<TopologyRefused>,
    mut settled: MessageReader<TopologySettled>,
    mut out: ResMut<Collected>,
) {
    out.refused.extend(refused.read().cloned());
    out.settled += settled.read().count();
}

pub fn palette() -> Palette {
    Palette {
        ramp: [Color::BLACK, Color::srgb(0.5, 0.5, 0.5), Color::WHITE],
        no_reading: Color::BLACK,
        swatches: vec![
            Color::srgb(0.9, 0.2, 0.2),
            Color::srgb(0.9, 0.7, 0.2),
            Color::srgb(0.2, 0.6, 0.9),
        ],
    }
}

/// A headless app with the plugin: no window, no graphics card.
pub fn topology_app(config: TopologyConfig) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(TransformPlugin)
        .add_plugins(AssetPlugin::default())
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(STEP))
        .init_resource::<Collected>()
        .add_plugins(TopologyPlugin::new(config, palette()).expect("a valid plugin"))
        .add_systems(Update, collect.after(TopologySystems::Draw));
    app.finish();
    app.cleanup();
    app
}

pub fn show(app: &mut App, frame: TopologyFrame) {
    app.world_mut().write_message(ShowTopology(Box::new(frame)));
}

pub fn run(app: &mut App, updates: usize) {
    for _ in 0..updates {
        app.update();
    }
}

/// Every node's id and plan position, by id.
pub fn places(app: &mut App) -> Vec<(String, f32, f32)> {
    let mut q = app.world_mut().query::<(&TopologyNode, &Transform)>();
    let mut out: Vec<(String, f32, f32)> = q
        .iter(app.world())
        .map(|(n, t)| (n.id.clone(), t.translation.x, -t.translation.z))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub fn count<C: Component>(app: &mut App) -> usize {
    let mut q = app.world_mut().query_filtered::<(), With<C>>();
    q.iter(app.world()).count()
}

/// Nodes `n0..n{nodes}` and edges, each `(id, swatch, activity, members)` with weight 1.
pub fn frame(nodes: usize, edges: &[(&str, &[usize])]) -> TopologyFrame {
    TopologyFrame {
        nodes: (0..nodes)
            .map(|i| NodeFrame::new(format!("n{i}"), (i % 3) as u16))
            .collect(),
        edges: edges
            .iter()
            .map(|(id, members)| EdgeFrame {
                id: (*id).to_owned(),
                swatch: 1,
                activity: 1.0,
                members: members.iter().map(|m| (format!("n{m}"), 1.0)).collect(),
            })
            .collect(),
    }
}
