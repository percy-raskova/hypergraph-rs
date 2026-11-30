//! Draws a synthetic world behind `TopologyPlugin`: 180 people in 28 clubs and teams, with
//! people in two groups binding those groups together. Every few seconds the world moves on an
//! era: people come and go, change their second group, run hot or cool; groups form (with a
//! shockwave) and dissolve. With `--large` it is 2,000 people in 300 groups. The numbers are
//! made up; the layout of them is measured, and the legend in the corner says how well it fits.
//!
//! Each membership carries three measures: plain membership, hours a week and money a week
//! (see `world.rs`). The picture is laid out by one at a time, its lens; `L` moves to the next,
//! and the same people travel to where that measure puts them.
//!
//! Point at a person or a group's ring to light it and what it touches; drag it to pull the
//! structure apart, and let go to fling it. Its place draws it back.
//!
//! Keys: `L` the next lens, `Space` the next era now, `P` pauses the eras, `R` switches
//! reduced motion, `O` turns the slow orbit on or off. The wheel zooms.
//!
//! `--still` starts without the orbit; `--lens NAME` starts under that lens.
//!
//! With `--measure-seconds N` frame times are printed in windows and the program exits after N
//! seconds. With `--screenshot PATH` it saves one picture `--at` seconds in (4 by default) and
//! exits.

mod world;

use std::time::Duration;

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::MouseWheel;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::{PresentMode, PrimaryWindow};
use hypergraph_rs_bevy::{FrameWindows, Motion, Palette};
use hypergraph_rs_topology::{
    Batch, ShowLens, ShowTopology, TopologyCamera, TopologyConfig, TopologyNode, TopologyPlugin,
    TopologySolved, TopologySystems,
};
use world::Size;

const BACKGROUND: Color = Color::srgb(0.012, 0.012, 0.024);

struct Options {
    large: bool,
    width: u32,
    height: u32,
    measure_seconds: Option<f64>,
    screenshot: Option<String>,
    at: f64,
    era_seconds: f64,
    orbit: bool,
    lens: usize,
}

fn options() -> Options {
    let mut o = Options {
        large: false,
        width: 1366,
        height: 768,
        measure_seconds: None,
        screenshot: None,
        at: 4.0,
        era_seconds: 7.0,
        orbit: true,
        lens: 0,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{a} needs a value"));
        match a.as_str() {
            "--large" => o.large = true,
            "--size" => {
                let v = value();
                let (w, h) = v.split_once('x').expect("--size WxH");
                o.width = w.parse().expect("a width");
                o.height = h.parse().expect("a height");
            }
            "--measure-seconds" => o.measure_seconds = Some(value().parse().expect("seconds")),
            "--screenshot" => o.screenshot = Some(value()),
            "--at" => o.at = value().parse().expect("seconds"),
            "--still" => o.orbit = false,
            "--era-seconds" => o.era_seconds = value().parse().expect("seconds"),
            "--lens" => {
                let name = value();
                o.lens = world::measures()
                    .iter()
                    .position(|m| m.name == name)
                    .unwrap_or_else(|| panic!("no lens {name}"));
            }
            other => panic!("unknown option {other}"),
        }
    }
    o
}

#[derive(Resource)]
struct Run {
    size: Size,
    era: u64,
    paused: bool,
    orbit: bool,
    next_era: f64,
    era_seconds: f64,
    distance: f32,
    zoom: f32,
    angle: f32,
    measure_until: Option<Duration>,
    windows: FrameWindows,
    screenshot: Option<(String, f64)>,
    shot: bool,
    unit: f64,
    gap: f64,
    /// The lens asked for, by its index in `world::measures()`.
    lens: usize,
}

/// The reference of each of `world::measures()`, in words, for the legend.
fn reference_text(lens: &str) -> &'static str {
    match lens {
        "hours" => "20 hours a week",
        "money" => "300 a week",
        _ => "a membership",
    }
}

/// The text in the corner: what the picture measures and how well.
#[derive(Component)]
struct Legend;

fn palette() -> Palette {
    Palette {
        ramp: [Color::BLACK, Color::BLACK, Color::WHITE],
        no_reading: Color::BLACK,
        swatches: vec![
            Color::srgb(0.95, 0.16, 0.24), // crimson
            Color::srgb(1.0, 0.68, 0.14),  // amber
            Color::srgb(0.12, 0.85, 0.78), // teal
            Color::srgb(0.62, 0.36, 1.0),  // violet
            Color::srgb(0.45, 0.78, 1.0),  // ice
            Color::srgb(0.98, 0.4, 0.72),  // rose
        ],
    }
}

fn main() {
    let o = options();
    let size = if o.large { Size::Large } else { Size::Small };
    let config = TopologyConfig::default();
    let (unit, gap) = (config.unit, config.gap);
    let plugin = TopologyPlugin::new(config, palette()).expect("the example's config is valid");
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "hypergraph-rs topology".into(),
                resolution: (o.width, o.height).into(),
                present_mode: PresentMode::AutoNoVsync,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(plugin)
        .insert_resource(ClearColor(BACKGROUND))
        .insert_resource(GlobalAmbientLight {
            brightness: 280.0,
            ..default()
        })
        .insert_resource(Run {
            size,
            era: 0,
            paused: false,
            orbit: o.orbit,
            next_era: 0.0,
            era_seconds: o.era_seconds,
            distance: match size {
                Size::Small => 46.0,
                Size::Large => 150.0,
            },
            zoom: 1.0,
            angle: 0.0,
            measure_until: o.measure_seconds.map(Duration::from_secs_f64),
            windows: FrameWindows::new(300, Duration::from_secs(2)),
            screenshot: o.screenshot.map(|p| (p, o.at)),
            shot: false,
            unit,
            gap,
            lens: o.lens,
        })
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (eras, keys, camera).before(TopologySystems::Install),
        )
        .add_systems(Update, legend.after(TopologySystems::Install))
        .add_systems(Last, (sample, screenshot))
        .run();
}

fn setup(
    mut commands: Commands,
    run: Res<Run>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Camera3d::default(),
        Camera::default(),
        bevy::camera::Hdr,
        Tonemapping::AcesFitted,
        Bloom::NATURAL,
        Msaa::Sample4,
        TopologyCamera,
        Transform::default(),
    ));
    commands.spawn((
        Legend,
        Text::new(""),
        TextFont::from_font_size(13.0),
        TextColor(Color::srgb(0.62, 0.66, 0.78)),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(12.0),
            top: Val::Px(12.0),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.02, 0.78)),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 4_000.0,
            ..default()
        },
        Transform::from_xyz(-0.6, 1.0, 0.4).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // A faint polar grid under the plane, for depth.
    let mut grid = Batch::new();
    let reach = run.distance * 0.9;
    let rings = 12;
    for k in 1..=rings {
        let r = reach * k as f32 / rings as f32;
        let path: Vec<Vec3> = (0..96)
            .map(|i| {
                let a = i as f32 / 96.0 * std::f32::consts::TAU;
                Vec3::new(r * a.cos(), -0.6, r * a.sin())
            })
            .collect();
        grid.ring(&path, 0.03, [0.05, 0.06, 0.11, 1.0]);
    }
    for i in 0..24 {
        let a = i as f32 / 24.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        grid.stroke(
            d * (reach / rings as f32) + Vec3::Y * -0.6,
            d * reach + Vec3::Y * -0.6,
            0.03,
            [0.04, 0.05, 0.09, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        );
    }
    commands.spawn((
        Mesh3d(meshes.add(grid.to_mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Add,
            ..default()
        })),
    ));
}

fn eras(
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut shows: MessageWriter<ShowTopology>,
    mut lenses: MessageWriter<ShowLens>,
) {
    let now = time.elapsed_secs_f64();
    if run.era == 0 && run.lens != 0 {
        lenses.write(ShowLens(world::measures()[run.lens].name.clone()));
    }
    if run.era == 0 || (!run.paused && now >= run.next_era) {
        next(&mut run, &mut shows, now);
    }
}

fn next(run: &mut Run, shows: &mut MessageWriter<ShowTopology>, now: f64) {
    run.era += 1;
    run.next_era = now + run.era_seconds;
    shows.write(ShowTopology(Box::new(world::frame(run.size, run.era))));
}

fn keys(
    input: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut config: ResMut<TopologyConfig>,
    mut shows: MessageWriter<ShowTopology>,
    mut lenses: MessageWriter<ShowLens>,
) {
    if input.just_pressed(KeyCode::KeyL) {
        let measures = world::measures();
        run.lens = (run.lens + 1) % measures.len();
        lenses.write(ShowLens(measures[run.lens].name.clone()));
    }
    if input.just_pressed(KeyCode::Space) {
        next(&mut run, &mut shows, time.elapsed_secs_f64());
    }
    if input.just_pressed(KeyCode::KeyP) {
        run.paused = !run.paused;
    }
    if input.just_pressed(KeyCode::KeyO) {
        run.orbit = !run.orbit;
    }
    if input.just_pressed(KeyCode::KeyR) {
        config.motion = match config.motion {
            Motion::Full => Motion::Reduced,
            Motion::Reduced => Motion::Full,
        };
    }
}

fn camera(
    time: Res<Time>,
    mut wheel: MessageReader<MouseWheel>,
    mut run: ResMut<Run>,
    mut cameras: Query<&mut Transform, With<TopologyCamera>>,
    nodes: Query<&Transform, (With<TopologyNode>, Without<TopologyCamera>)>,
) {
    for w in wheel.read() {
        run.zoom = (run.zoom * (1.0 - w.y * 0.08)).clamp(0.2, 4.0);
    }
    // Keep the whole graph in view: ease toward a distance that fits nine tenths of the nodes.
    let mut radii: Vec<f32> = nodes
        .iter()
        .map(|t| Vec2::new(t.translation.x, t.translation.z).length())
        .collect();
    if !radii.is_empty() {
        radii.sort_by(f32::total_cmp);
        let reach = radii[radii.len() * 9 / 10];
        let fit = (reach * 2.6 + 6.0) * run.zoom;
        let k = (time.delta_secs() * 1.5).min(1.0);
        run.distance += (fit - run.distance) * k;
    }
    if run.orbit {
        run.angle += time.delta_secs() * 0.04;
    }
    // 58 degrees above the plane.
    let (rise, run_out) = (0.848_f32, 0.530_f32);
    let back = Vec3::new(run.angle.sin() * run_out, rise, run.angle.cos() * run_out);
    for mut t in &mut cameras {
        *t = Transform::from_translation(back * run.distance).looking_at(Vec3::ZERO, Vec3::Y);
    }
}

fn legend(
    run: Res<Run>,
    mut solved: MessageReader<TopologySolved>,
    mut texts: Query<&mut Text, With<Legend>>,
) {
    let Some(TopologySolved { lens, report: r }) = solved.read().last() else {
        return;
    };
    let ended = if r.converged {
        format!("converged in {} sweeps", r.sweeps)
    } else {
        format!("stopped at the cap of {} sweeps", r.sweeps)
    };
    let names: Vec<String> = world::measures().into_iter().map(|m| m.name).collect();
    let line = format!(
        "SYNTHETIC DATA  era {}  lens: {} (L: {})\n\
         Distance on the plane stands for distance along memberships, by {}: {} is {} units long; worth more, shorter; nothing, no link.\n\
         Fit: drawn distances are off by {:.1}% RMS; {}. Separate parts are set {} apart, their distance means nothing.\n\
         Sphere area in proportion to size. Line width in proportion to {}. Pulses as often as activity. Glow in 8 steps.",
        run.era,
        lens,
        names.join(" / "),
        lens,
        reference_text(lens),
        run.unit,
        r.rms_error * 100.0,
        ended,
        run.gap,
        lens,
    );
    for mut t in &mut texts {
        t.0.clone_from(&line);
    }
}

fn sample(
    real: Res<Time<Real>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut run: ResMut<Run>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(until) = run.measure_until else {
        return;
    };
    if let Some(stats) = run.windows.push(real.delta()) {
        println!(
            "frame_window index={} median_ms={:.3} p95_ms={:.3}",
            stats.index,
            stats.median.as_secs_f64() * 1000.0,
            stats.p95.as_secs_f64() * 1000.0
        );
    }
    if real.elapsed() < until {
        return;
    }
    let (w, h) = window
        .single()
        .map_or((0, 0), |w| (w.physical_width(), w.physical_height()));
    println!(
        "topology size={w}x{h} people={} groups={} slowest_p95_ms={:.3}",
        run.size.people(),
        run.size.groups(),
        run.windows
            .slowest_p95()
            .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
    );
    run.measure_until = None;
    exit.write(AppExit::Success);
}

fn screenshot(
    mut commands: Commands,
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some((path, at)) = run.screenshot.clone() else {
        return;
    };
    let now = time.elapsed_secs_f64();
    if !run.shot && now >= at {
        run.shot = true;
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    } else if run.shot && now >= at + 6.0 {
        exit.write(AppExit::Success);
    }
}
