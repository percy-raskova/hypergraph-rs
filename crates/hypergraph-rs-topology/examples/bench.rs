//! Measures what the view costs the CPU, with no window and no graphics card: physics,
//! repulsion and the rebuilt line meshes, one update per 64 Hz step.
//!
//! `cargo run -p hypergraph-rs-topology --release --example bench -- [--large] [--updates N]`
//!
//! It shows era 1, then a new era every 448 updates (7 s; `--era-updates N`), and prints the median and 95th
//! percentile of an update's wall time over the moving updates and over the resting ones.

#[path = "topology/world.rs"]
mod world;

use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use hypergraph_rs_bevy::Palette;
use hypergraph_rs_topology::{ShowTopology, TopologyConfig, TopologyPlugin, TopologySettled};
use world::Size;

#[derive(Resource, Default)]
struct Resting(bool);

fn watch(
    mut settled: MessageReader<TopologySettled>,
    mut shows: MessageReader<ShowTopology>,
    mut r: ResMut<Resting>,
) {
    if shows.read().count() > 0 {
        r.0 = false;
    }
    if settled.read().count() > 0 {
        r.0 = true;
    }
}

fn pct(v: &mut [Duration], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort();
    let i = ((v.len() - 1) as f64 * p).round() as usize;
    v[i].as_secs_f64() * 1000.0
}

fn main() {
    let mut large = false;
    let mut updates = 2_000usize;
    let mut config = TopologyConfig::default();
    let mut era_updates = 448usize;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--large" => large = true,
            "--membrane-every" => {
                config.membrane_every = args.next().and_then(|v| v.parse().ok()).expect("a count");
            }
            "--era-updates" => {
                era_updates = args.next().and_then(|v| v.parse().ok()).expect("a count");
            }
            "--no-collisions" => config.collisions = false,
            "--no-repulsion" => {
                config.node_repulsion = 0.0;
                config.hub_repulsion = 0.0;
            }
            "--updates" => updates = args.next().and_then(|v| v.parse().ok()).expect("a count"),
            other => panic!("unknown option {other}"),
        }
    }
    let size = if large { Size::Large } else { Size::Small };
    let palette = Palette {
        ramp: [Color::BLACK; 3],
        no_reading: Color::BLACK,
        swatches: vec![Color::WHITE; world::SWATCHES],
    };
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(TransformPlugin)
        .add_plugins(AssetPlugin::default())
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(
            15_625,
        )))
        .init_resource::<Resting>()
        .add_plugins(TopologyPlugin::new(config, palette).expect("valid"))
        .add_systems(Last, watch);
    app.finish();
    app.cleanup();
    app.update();
    let (mut moving, mut resting) = (Vec::new(), Vec::new());
    let mut first_rest = None;
    let mut era = 0;
    for i in 0..updates {
        if i % era_updates == 0 {
            era += 1;
            app.world_mut()
                .write_message(ShowTopology(Box::new(world::frame(size, era))));
        }
        let start = Instant::now();
        app.update();
        let took = start.elapsed();
        if app.world().resource::<Resting>().0 {
            first_rest.get_or_insert(i);
            resting.push(took);
        } else {
            moving.push(took);
        }
    }
    let f = world::frame(size, 1);
    let memberships: usize = f.edges.iter().map(|e| e.members.len()).sum();
    println!(
        "bench nodes={} edges={} memberships={} updates={} moving_median_ms={:.3} moving_p95_ms={:.3} resting_median_ms={:.3} resting_updates={} first_rest_after_s={}",
        f.nodes.len(),
        f.edges.len(),
        memberships,
        updates,
        pct(&mut moving.clone(), 0.5),
        pct(&mut moving, 0.95),
        pct(&mut resting.clone(), 0.5),
        resting.len(),
        first_rest.map_or("never".to_owned(), |i| format!("{:.1}", i as f64 / 64.0))
    );
}
