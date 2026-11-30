# hypergraph-rs-topology

A live topology view of a hypergraph in Bevy, simulated by [Rapier](https://rapier.rs). Each node is a body; each
hyperedge is a hub that holds its members on springs, one spring a membership, as stiff as the number on it. Nodes
push apart, hubs push apart, and the whole settles into a picture in which hyperedges that share members sit together.
The person can point at a node or a hub to light it and everything joined to it, drag it to pull the structure apart,
and fling it; the springs pull it back.

Drawn over the bodies: a glowing sphere for each node, a ring for each hub that beats with the hyperedge's activity, a
line for each membership with pulses running from member to hub, and a membrane round each hyperedge from the core's
`weighted_outline`. A hyperedge that forms sends out a shockwave; a node that leaves flares and shrinks.

This crate is apart from `hypergraph-rs-bevy` on purpose. The field there is a measurement and nothing in it is
simulated; here everything is. It takes the field crate's `Palette`, `Motion` and line functions, so the two views
look like one family. It holds nothing of any game: every number that becomes a force or a light is the caller's.

It needs Rust 1.97.1 or newer (Bevy 0.20.1's floor), like the field crate, and has its own gate:

```text
mise run rust:topology
```

## Feeding it

```rust,ignore
app.add_plugins(TopologyPlugin::new(TopologyConfig::default(), palette)?);
// A camera the pointer reaches the view through:
commands.spawn((Camera3d::default(), TopologyCamera, transform));
// Whenever the hypergraph changes, in Update, before TopologySystems::Install:
shows.write(ShowTopology(Box::new(TopologyFrame::from_hypergraph(&h, &edges, node_look, weight)?)));
```

| Number | Becomes |
| --- | --- |
| `NodeFrame::size` | the node's area, its mass and how much room it clears |
| `NodeFrame::glow` (0 to 1) | how brightly it shines |
| `NodeFrame::pin` | a place it is held at |
| `EdgeFrame::activity` | how often pulses run to the hub and the hub beats |
| a membership's weight | the spring's stiffness, the line's width, the membrane's pull; zero is outside |

Messages out: `TopologyHovered`, `TopologyPicked` (a click without a drag), `TopologyGrabbed`, `TopologyFlung` (with
the speed, for a sound), `TopologySettled`, `TopologyRefused` (a frame it could not draw; the view stays as it was).

The plugin adds `RapierPhysicsPlugin` in `FixedUpdate` if the app has none, and sets the default context's solver
iterations. Bodies ignore gravity.

## Motion and rest

Rapier steps at the fixed rate (64 Hz unless the app changes `Time<Fixed>`), so the motion is the same at every frame
rate. After a frame or a drag the view is lively, then cools: damping rises over four seconds. It rests when nothing
moves faster than `rest_speed`, and at the latest ten seconds after it woke; at rest Rapier's pipeline is stopped and
nothing but the pulses is redrawn. With `Motion::Reduced` the picture is shown only at rest, nothing pulses and no
shockwave runs.

## Determinism

Forces are applied in the order bodies were made, and the repulsion visits pairs in index order, so two runs of the
same frames give the same bits (a test pins it). With the `deterministic` feature Rapier uses its cross-platform mode
as well, so that holds across machines. Unlike the core's geometry, a far-away change does move other bodies a little:
this is a simulation. Nothing should read its places back into a model.

## Run the example

```text
cargo run -p hypergraph-rs-topology --release --example topology
```

An invented world of 180 people in 28 clubs, teams, crews and guilds; people in two groups bind those groups together.
Every seven seconds it moves on an era: people come and go, change their second group, run hot or cool, and groups form
and dissolve. `--large` draws 2,000 people in 300 groups.

Keys: `Space` next era now, `P` pause the eras, `R` reduced motion, `O` orbit on or off; the wheel zooms. `--still`
starts without the orbit, `--era-seconds N` sets the pace, `--screenshot PATH --at S` saves one picture and exits,
`--measure-seconds N` prints frame times and exits.

## What it costs

`cargo run -p hypergraph-rs-topology --release --example bench [-- --large]` runs the view with no window and prints
the CPU time of an update. On a 4-core cloud container (2026-11-30):

| World | While moving (median / p95) | At rest |
| --- | --- | --- |
| 173 nodes, 24 hyperedges, 177 memberships | 2.4 ms / 3.1 ms | 1.5 ms |
| 1,928 nodes, 246 hyperedges, 1,883 memberships | 15.4 ms / 23.2 ms | 2.5 ms |

Most of the moving cost at the large size is Rapier's step and the membranes (drawn in parallel, a third of them each
frame). `collisions: false` saves about a fifth there, with repulsion alone keeping nodes apart. Frame times with a
graphics card are not measured yet.
