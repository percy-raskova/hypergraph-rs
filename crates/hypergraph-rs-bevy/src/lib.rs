//! Bevy integration for hypergraph-rs.
//!
//! This crate draws any hypergraph in Bevy: a ground of regions that bends or
//! rises and sinks in blocks, hatched outlines of hyperedges (sets),
//! particles, and marks that move along paths in beats. It reads the core
//! crate's `geometry` module for outlines and positions. Everything it draws
//! is described in terms of hypergraphs, regions, particles, sets, streams and
//! amounts; the caller supplies every colour and every style.
//!
//! # What it holds
//!
//! The palette ([`Palette`]), the styles ([`FieldStyles`]), the config
//! ([`FieldConfig`]) and the error type ([`FieldError`]); the pure line
//! functions (paths, hatching, dashes and ribbons) and the glyph meshes; the
//! ground in its two forms ([`Ground`], [`GroundForm`]); the choice of which
//! flows are drawn ([`select_flows`], [`FlowReport`]); the clock and curves
//! that move marks through a beat ([`BeatClock`]); the frame a caller hands
//! over once per period ([`FieldFrame`]), with sets read from a hypergraph
//! ([`set_frames`]); the plugin that plays each period in beats
//! ([`FieldPlugin`]); and a sampler of frame intervals for measuring
//! ([`FrameWindows`]).
//!
//! # How a caller hands it a period
//!
//! Once: spawn one or more [`Ground`] entities with the region shapes
//! (triangulated by the caller; the crate has no triangulator). Each period:
//! build a [`FieldFrame`] (regions' heights and tones in scene units the
//! caller fixed for the session, particles' positions in scene coordinates,
//! sets from [`set_frames`], flows with integer amounts in each stream's
//! smallest unit) and write [`ShowPeriod`]`(Box::new(frame))`. The plugin
//! plays it in the beats of [`FieldConfig`], then rests. [`ReplayPeriod`]
//! plays the same change again. A frame the plugin refuses is told by
//! [`FrameRefused`], and the picture stays as it was.
//!
//! # The beats
//!
//! The period's clock starts on the update that accepts a frame. During beats
//! before `ease_beat` the previous frame's heights, tones and positions show.
//! During `ease_beat` they ease, by [`smoothstep`], to the new frame's (with
//! [`Motion::Reduced`], they jump at the end of `ease_beat`). New particles and
//! sets appear at the start of `ease_beat`; particles and sets that left go at
//! its end; set meshes are swapped at its end. A stream's marks move only
//! during its own `beat`. After the last beat the clock rests, the marks are
//! taken away, and the frame is still. The first frame has nothing to ease
//! from, so it stands from its first beat.
//!
//! # The rules it keeps
//!
//! - Positions are measurements: the crate draws particles, sets and flows
//!   where the caller puts them and never moves them to look better.
//! - Nothing moves while resting: once the last beat ends, no system writes.
//! - Two streams never meet: each stream moves in its own beat.
//! - Hatching marks sets, never the ground.
//! - The palette is the caller's: the crate names no colour of its own.
//! - Nothing is dropped in silence: flows not drawn are counted in
//!   [`FlowReport`], and a refused frame is told by [`FrameRefused`].
//!
//! # The systems' order
//!
//! Both sets are in `Update`, configured
//! `(FieldSystems::Install, FieldSystems::Animate).chain()`. `Install` reads
//! [`ShowPeriod`] and [`ReplayPeriod`], refuses or accepts, spawns and
//! despawns, starts the clock, writes [`FlowReport`] and sends [`SetChanged`].
//! `Animate` moves the ground, the particles, the sets and the marks. The
//! caller's systems that write these messages run
//! `.before(FieldSystems::Install)`; anything that reads the picture runs
//! `.after(FieldSystems::Animate)`.
//!
//! # Example
//!
//! A headless app (no window, no graphics card) with a ground of two regions,
//! one period with two particles and one flow, played to rest:
//!
//! ```
//! use std::num::NonZeroU64;
//! use std::sync::Arc;
//! use std::time::Duration;
//!
//! use bevy::prelude::*;
//! use bevy::time::TimeUpdateStrategy;
//! use hypergraph_rs::geometry::Point;
//! use hypergraph_rs_bevy::{
//!     FieldConfig, FieldFrame, FieldPlugin, FieldStyles, Flow, FlowReport, Glyph, Ground,
//!     GroundForm, Palette, ParticleFrame, ParticleStyle, RegionReading, RegionShape, ShowPeriod,
//!     StreamStyle,
//! };
//!
//! let palette = Palette {
//!     ramp: [
//!         Color::srgb(0.0, 0.0, 1.0),
//!         Color::srgb(0.5, 0.5, 0.5),
//!         Color::srgb(1.0, 0.0, 0.0),
//!     ],
//!     no_reading: Color::srgb(0.3, 0.3, 0.3),
//!     swatches: vec![Color::srgb(1.0, 1.0, 0.0)],
//! };
//! let styles = FieldStyles {
//!     particles: vec![ParticleStyle { glyph: Glyph::Disc, size: 0.1, swatch: 0 }],
//!     streams: vec![StreamStyle {
//!         beat: 1,
//!         unit: NonZeroU64::new(1).unwrap(),
//!         full: Glyph::Disc,
//!         hollow: Glyph::Ring,
//!         size: 0.1,
//!         swatch: 0,
//!         share_drawn: 1.0,
//!         max_marks: 100,
//!     }],
//!     ..FieldStyles::default()
//! };
//! let config = FieldConfig::three_beats(Duration::from_millis(100));
//!
//! let mut app = App::new();
//! app.add_plugins(MinimalPlugins)
//!     .add_plugins(AssetPlugin::default())
//!     .init_asset::<Mesh>()
//!     .init_asset::<Image>()
//!     .init_asset::<StandardMaterial>()
//!     .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(10)))
//!     .add_plugins(FieldPlugin::new(config, styles, palette).unwrap());
//! app.finish();
//! app.cleanup();
//!
//! let square = |id: &str, dx: f64| {
//!     let p = |x: f64, y: f64| -> Point { (x + dx, y) };
//!     RegionShape {
//!         id: id.to_string(),
//!         triangles: vec![
//!             [p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0)],
//!             [p(0.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
//!         ],
//!         rings: vec![vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)]],
//!     }
//! };
//! app.world_mut().spawn(Ground {
//!     shapes: Arc::from(vec![square("a", 0.0), square("b", 1.0)]),
//!     form: GroundForm::Surface,
//! });
//! app.update();
//!
//! let frame = FieldFrame {
//!     period: 1,
//!     regions: vec![
//!         RegionReading { region: "a".into(), height: Some(0.1), tone: Some(-0.5) },
//!         RegionReading { region: "b".into(), height: Some(0.2), tone: Some(0.5) },
//!     ],
//!     particles: vec![
//!         ParticleFrame { id: "p".into(), at: Vec3::new(0.5, 0.1, -0.5), style: 0 },
//!         ParticleFrame { id: "q".into(), at: Vec3::new(1.5, 0.2, -0.5), style: 0 },
//!     ],
//!     flows: vec![Flow {
//!         stream: 0,
//!         from: Vec3::new(0.5, 0.1, -0.5),
//!         to: Vec3::new(1.5, 0.2, -0.5),
//!         amount: 7,
//!         hollow: false,
//!     }],
//!     ..FieldFrame::default()
//! };
//! app.world_mut().write_message(ShowPeriod(Box::new(frame)));
//!
//! // Three beats of 100 ms, then rest.
//! while app.world().resource::<Time>().elapsed() < Duration::from_millis(400) {
//!     app.update();
//! }
//!
//! let report = app.world().resource::<FlowReport>();
//! assert_eq!(report.period, Some(1));
//! for stream in &report.streams {
//!     assert_eq!(stream.drawn + stream.not_drawn, stream.total);
//! }
//! assert_eq!(report.streams.iter().map(|s| s.total).sum::<u128>(), 7);
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod config;
mod error;
mod flows;
mod frame;
mod frame_windows;
mod glyph;
mod ground;
mod lines;
mod motion;
mod palette;
mod plugin;
mod style;

pub use config::{FieldConfig, Motion};
pub use error::FieldError;
pub use flows::{select_flows, DrawnFlow, Flow, FlowReport, StreamReport};
pub use frame::{
    diff_sets, set_frames, FieldFrame, ParticleFrame, RegionReading, SetChange, SetFrame,
};
pub use frame_windows::{FrameWindows, WindowStats};
pub use glyph::glyph_mesh;
pub use ground::{Ground, GroundForm, GroundTopology, RegionShape};
pub use lines::{dashed, hatch_segments, outline_paths, plan_to_scene, ribbon_mesh};
pub use motion::{eased, mark_position, mark_start, smoothstep, BeatClock, Phase};
pub use palette::Palette;
pub use plugin::{
    mark_batch_mesh, FieldPlugin, FieldSystems, FrameRefused, GroundPart, MarkBatch, MarkOf,
    ParticleId, PathLines, ReplayPeriod, SetChanged, SetId, ShowPeriod,
};
pub use style::{
    FieldStyles, Glyph, Hatch, HatchDirection, LineStyle, ParticleStyle, SetStyle, StreamStyle,
};
