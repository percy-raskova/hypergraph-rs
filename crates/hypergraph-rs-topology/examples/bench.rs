//! Measures what the view costs the CPU, with no window and no graphics card.
//!
//! `cargo run -p hypergraph-rs-topology --release --example bench -- [--large] [--updates N]`
//!
//! First it times the layout of era 1 alone under each lens, as the plugin measures it, and prints its fit. Then it
//! shows era 1 under the lens `--lens NAME` names (the first by default),
//! and a new era every 448 updates (7 s; `--era-updates N`), each layout measured within the update that shows
//! its frame (so the bench does not outrun a background task), and prints the median and 95th percentile of an
//! update's wall time (physics and the rebuilt line meshes, one update per 64 Hz step) over the moving updates
//! and over the resting ones. The updates that measure a layout are reported apart, as `install_max_ms`.

#[path = "topology/world.rs"]
mod world;

use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use hypergraph_rs::geometry::incidence_stress_layout;
use hypergraph_rs_bevy::Palette;
use hypergraph_rs_topology::{
    ShowLens, ShowTopology, TopologyConfig, TopologyPlugin, TopologySettled, TopologySolved,
};
use world::Size;

#[derive(Resource, Default)]
struct Resting(bool, Option<usize>);

/// Moving from the frame shown until it rests; a layout that arrives wakes the view again.
fn watch(
    mut settled: MessageReader<TopologySettled>,
    mut shows: MessageReader<ShowTopology>,
    mut solved: MessageReader<TopologySolved>,
    mut r: ResMut<Resting>,
) {
    if shows.read().count() > 0 {
        r.0 = false;
    }
    if solved.read().count() > 0 {
        r.0 = false;
        r.1.get_or_insert(0);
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
    let mut config = TopologyConfig {
        solve_in_background: false,
        ..TopologyConfig::default()
    };
    let mut era_updates = 448usize;
    let mut lens: Option<String> = None;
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
            "--tolerance" => {
                config.tolerance = args.next().and_then(|v| v.parse().ok()).expect("a number");
            }
            "--updates" => updates = args.next().and_then(|v| v.parse().ok()).expect("a count"),
            "--lens" => lens = Some(args.next().expect("a lens")),
            other => panic!("unknown option {other}"),
        }
    }
    let size = if large { Size::Large } else { Size::Small };
    let f = world::frame(size, 1);
    for (i, measure) in f.measures.iter().enumerate() {
        let nodes: Vec<&str> = f.nodes.iter().map(|n| n.id.as_str()).collect();
        let edges: Vec<(&str, Vec<(&str, f64)>)> = f
            .edges
            .iter()
            .map(|e| {
                let ms = e
                    .members
                    .iter()
                    .filter(|m| m.weights[i] > 0.0)
                    .map(|m| {
                        (
                            m.node.as_str(),
                            config.length(m.weights[i] / measure.reference),
                        )
                    })
                    .collect();
                (e.id.as_str(), ms)
            })
            .collect();
        let start = Instant::now();
        let layout =
            incidence_stress_layout(&nodes, &edges, &config.stress_params()).expect("a layout");
        let r = &layout.report;
        println!(
            "layout lens={} vertices={} ms={:.1} rms_error={:.4} max_gradient={:.2e} sweeps={} converged={} components={}",
            measure.name,
            nodes.len() + edges.len(),
            start.elapsed().as_secs_f64() * 1000.0,
            r.rms_error,
            r.max_gradient,
            r.sweeps,
            r.converged,
            r.components
        );
    }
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
    if let Some(name) = lens {
        app.world_mut().write_message(ShowLens(name));
    }
    let mut installs: Vec<Duration> = Vec::new();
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
        if i % era_updates == 0 {
            installs.push(took);
            continue;
        }
        if app.world().resource::<Resting>().0 {
            if app.world().resource::<Resting>().1.is_some() {
                first_rest.get_or_insert(i);
            }
            resting.push(took);
        } else {
            moving.push(took);
        }
    }
    let f = world::frame(size, 1);
    let memberships: usize = f.edges.iter().map(|e| e.members.len()).sum();
    println!(
        "bench nodes={} edges={} memberships={} updates={} install_max_ms={:.1} moving_median_ms={:.3} moving_p95_ms={:.3} resting_median_ms={:.3} resting_updates={} first_rest_after_s={}",
        f.nodes.len(),
        f.edges.len(),
        memberships,
        updates,
        pct(&mut installs, 1.0),
        pct(&mut moving.clone(), 0.5),
        pct(&mut moving, 0.95),
        pct(&mut resting.clone(), 0.5),
        resting.len(),
        first_rest.map_or("never".to_owned(), |i| format!("{:.1}", i as f64 / 64.0))
    );
}
