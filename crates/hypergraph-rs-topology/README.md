# hypergraph-rs-topology

A live topology view of a hypergraph in Bevy. Where things stand is a measurement; how they get there is moved by
[Rapier](https://rapier.rs).

Each frame's layout comes from the core's `geometry::stress_layout`. Nodes and hyperedges are placed so that the
distance between any two of them on the plane is as close as it can be to their distance along memberships, under the
lens in use (see [Lenses](#lenses)). Each layout comes with a `StressReport`, sent as `TopologySolved`. The
report gives the root mean square relative error of the drawn distances, the largest gradient left, the sweeps, and
whether the run converged. A new layout is turned to face the last one by a rigid motion (`rigid_fit`), which changes
no distance.

Rapier only carries each body from where it stands to its place. Every body is pulled toward its place in proportion
to its distance and its mass, so all bodies travel alike. Each membership has a spring that rests at the length the
layout gives it, so a dragged body tugs its neighbours, and once every body is home the springs pull on nothing. The
person can point at a node or a hub to light it and everything joined to it, drag it, and fling it; its place draws it
back. At rest every body is set exactly on its place, so what stands still on screen is the layout itself, to the last
bit of an `f32` (a test pins it).

Drawn over the bodies: a glowing sphere for each node, a ring for each hub that beats with the hyperedge's activity, a
line for each membership with pulses running from member to hub, and a membrane round each hyperedge from the core's
`weighted_outline`. A hyperedge that forms sends out a shockwave; a node that leaves flares and shrinks.

This crate is apart from `hypergraph-rs-bevy` because it carries a physics engine. It takes the field crate's
`Palette`, `Motion` and line functions, so the two views look like one family. It holds nothing of any game: every
number is the caller's to bind to a quantity of its own.

It needs Rust 1.97.1 or newer (Bevy 0.20.1's floor), like the field crate, and has its own gate:

```text
mise run rust:topology
```

## Feeding it

```rust,ignore
app.add_plugins(TopologyPlugin::new(TopologyConfig::default(), palette)?);
// A camera the pointer reaches the view through:
commands.spawn((Camera3d::default(), TopologyCamera, transform));
// What memberships carry; the first is the lens until another is asked for:
let measures = vec![Measure::new("membership", 1.0), Measure::new("hours", 20.0), Measure::new("money", 300.0)];
// Whenever the hypergraph changes, in Update, before TopologySystems::Install:
shows.write(ShowTopology(Box::new(TopologyFrame::from_hypergraph(&h, measures, &edges, node_look, carries)?)));
// Sort the view by another measure:
lenses.write(ShowLens("money".into()));
```

| Number | Becomes | Encoding |
| --- | --- | --- |
| a membership's value `w` under the lens, whose `Measure::reference` is `r` | a link of length `unit * r / w` in the layout; the line's width | width in proportion to `w / r`; zero is outside |
| `NodeFrame::size` | the sphere's area and the body's mass | area in proportion to size |
| `NodeFrame::glow` (0 to 1) | how brightly the node shines | eight equal steps |
| `EdgeFrame::activity` | how often pulses run to the hub and the hub beats | in proportion to activity |

Parts of the hypergraph that no chain of memberships joins are laid out alone and set in rows, `gap` apart; the
distance between two parts means nothing.

Messages in: `ShowTopology` and `ShowLens`. Messages out: `TopologySolved` (the lens and the fit of each layout),
`TopologyHovered`, `TopologyPicked` (a click without a drag),
`TopologyGrabbed`, `TopologyFlung` (with the speed, for a sound), `TopologySettled`, and `TopologyRefused` (a frame it
could not check or lay out; the view stays as it was).

By default the layout is measured on Bevy's async compute pool, so the view keeps moving while a large one is worked
out, and once a frame is in force the layouts under its other measures are measured there too, so a switch of lens is
quick. `solve_in_background: false` measures each layout within the update that needs it. The answer is the same.

## Lenses

A frame names the measures its memberships carry (`TopologyFrame::measures`), and each membership carries a value of
each (`MemberFrame::weights`). The view is laid out by one measure at a time, its lens: plain membership shows the bare
structure, hours show it bound by time, money bound by money. It works like a query grouped by another key: the data
stays, and the structure it shows changes. `ShowLens(name)` switches the lens; the same bodies travel to their places
under the new one, turned to face the old ones, and a membership at zero under it loses its line and spring.

- The lens holds across frames. A frame without a measure of that name is laid out by its first measure.
- A name that is no measure of the newest frame is refused (`TopologyError::UnknownMeasure`). A lens whose layout fails
  (too many vertices in one part, say) is refused too, and the lens goes back to the one in force.
- `Measure::reference` is the caller's statement of scale: a membership worth `reference` is `unit` long. Keep it the
  same from frame to frame so the size of the picture under one lens can be compared over time. Distances under two
  lenses are in different units and cannot be compared; shapes can.
- Length goes as `1 / w`, so a measure whose values span a wide range draws its weakest links very long. That is what
  the data says under this reading; the caller who wants another reading transforms the values before handing them
  over and says so.

The plugin adds `RapierPhysicsPlugin` in `FixedUpdate` if the app has none, and sets the default context's solver
iterations. Bodies have no colliders and ignore gravity.

## Motion and rest

Rapier steps at the fixed rate (64 Hz unless the app changes `Time<Fixed>`), so the motion is the same at every frame
rate. The view rests once every body has stayed within `arrive_distance` of its place and below `rest_speed` for
`rest_steps` steps, or when `max_awake_steps` run out (fifteen seconds by default); either way every body is then set
on its place. At rest Rapier's pipeline is stopped and nothing but the pulses is redrawn. With `Motion::Reduced` the
picture is shown only at rest, nothing pulses and no shockwave runs.

## Determinism

The layout is bit for bit the same on every machine for the same frame (the core's rule: portable arithmetic only, ties
broken by ids). Rapier steps at a fixed rate, so two runs of the same frames give the same bits (a test pins it); with
the `deterministic` feature Rapier uses its cross-platform mode, so the motion repeats across machines too. Nothing
should read the view's places back into a model.

## Run the example

```text
cargo run -p hypergraph-rs-topology --release --example topology
```

A synthetic world of 180 people in 28 clubs, teams, crews and guilds; people in two groups bind those groups together.
Every seven seconds it moves on an era: people come and go, change their second group, run hot or cool, and groups form
and dissolve. `--large` draws 2,000 people in 300 groups. A legend in the corner says what the picture measures, under
which lens, and how well it fits.

Each membership carries plain membership, hours a week and money a week. The four kinds of group differ in how the two
relate: teams pay for the hours they take, crews take long hours and pay little, guilds pay well for few hours, and
clubs take a few hours and dues. A second membership in a crew or a club carries no money, so under the money lens it
is no link. The hours lens and the money lens pull the same world into different shapes.

Keys: `L` next lens, `Space` next era now, `P` pause the eras, `R` reduced motion, `O` orbit on or off; the wheel
zooms. `--lens NAME` starts under that lens, `--still` starts without the orbit, `--era-seconds N` sets the pace,
`--screenshot PATH --at S` saves one picture and exits, `--measure-seconds N` prints frame times and exits.

## What it costs

`cargo run -p hypergraph-rs-topology --release --example bench [-- --large] [-- --lens NAME]` times the layout of era 1
under each lens, then runs the view with no window under one lens and prints the CPU time of an update. On a 4-core
cloud container (2026-11-30), under the membership lens:

| World | Layout, era 1: membership / hours / money | Fit (RMS) | Update while moving (median / p95) | At rest |
| --- | --- | --- | --- | --- |
| 173 nodes, 24 hyperedges, 177 memberships | 8 / 35 / 15 ms | 26% / 23% / 29% | 2.0 ms / 2.4 ms | 1.3 ms |
| 1,928 nodes, 246 hyperedges, 1,883 memberships | 0.41 / 0.92 / 0.58 s | 23% / 21% / 22% | 9.1 ms / 13.4 ms | 2.4 ms |

The large world's money layout stopped at the cap of 2,000 sweeps before converging; its report says so.

The layout is quadratic in the vertices of the largest joined part: a part of `k` vertices holds `8 k^2` bytes and each
sweep costs about `1.5 k^2` square roots. `max_vertices` (4,096 by default) refuses a larger part rather than stall.
Frame times with a graphics card are not measured yet.
