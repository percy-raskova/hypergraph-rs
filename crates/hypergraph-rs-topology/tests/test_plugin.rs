mod common;

use common::{
    blocking, count, frame, hub_places, lens, places, run, show, topology_app, until_settled,
    Collected,
};
use hypergraph_rs::geometry::{incidence_stress_layout, GeometryError, StressLayout};
use hypergraph_rs_bevy::Motion;
use hypergraph_rs_topology::{
    Measure, MemberFrame, Spoke, TopologyConfig, TopologyError, TopologyFrame, TopologyHub,
    TopologyNode,
};

/// The layout the view should stand on under measure `lens`, measured here by the core
/// directly: a membership of value `w` is `unit / (w / reference)` long.
fn measured_by(f: &TopologyFrame, config: &TopologyConfig, lens: usize) -> StressLayout {
    let r = f.measures[lens].reference;
    let nodes: Vec<&str> = f.nodes.iter().map(|n| n.id.as_str()).collect();
    let edges: Vec<(&str, Vec<(&str, f64)>)> = f
        .edges
        .iter()
        .map(|e| {
            (
                e.id.as_str(),
                e.members
                    .iter()
                    .filter(|m| m.weights[lens] > 0.0)
                    .map(|m| (m.node.as_str(), config.unit / (m.weights[lens] / r)))
                    .collect(),
            )
        })
        .collect();
    incidence_stress_layout(&nodes, &edges, &config.stress_params()).unwrap()
}

fn measured(f: &TopologyFrame, config: &TopologyConfig) -> StressLayout {
    measured_by(f, config, 0)
}

/// Asserts that every distance between two nodes at rest is the one the core measures.
fn rests_on(app: &mut bevy::prelude::App, want: &StressLayout) {
    let got = places(app);
    let at = |id: &str| {
        let (_, x, y) = got.iter().find(|(n, _, _)| n == id).unwrap();
        (f64::from(*x), f64::from(*y))
    };
    let d = |a: (f64, f64), b: (f64, f64)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    for (i, (p, pp)) in want.nodes.iter().enumerate() {
        for (q, qp) in want.nodes.iter().skip(i + 1) {
            let drawn = d(at(p), at(q));
            let measured = d(pp, qp);
            assert!(
                (drawn - measured).abs() < 1e-4 * (1.0 + measured),
                "{p}-{q}: {drawn} vs {measured}"
            );
        }
    }
}

/// Three groups, with three measures: plain membership, hours (8 a unit) and money (100 a
/// unit). Money binds group `b` tightly and leaves one member of `c` out.
fn three_lenses() -> TopologyFrame {
    let mut f = three_groups();
    f.measures = vec![
        Measure::new("membership", 1.0),
        Measure::new("hours", 8.0),
        Measure::new("money", 100.0),
    ];
    for (k, e) in f.edges.iter_mut().enumerate() {
        for (j, m) in e.members.iter_mut().enumerate() {
            let hours = 4.0 + 6.0 * ((j * 7 + k * 3) % 5) as f64;
            let money = match (e.id.as_str(), j) {
                ("b", _) => 400.0,
                ("c", 0) => 0.0,
                _ => 20.0 + 30.0 * (j % 3) as f64,
            };
            *m = MemberFrame::new(m.node.clone(), vec![1.0, hours, money]);
        }
    }
    f
}

fn three_groups() -> TopologyFrame {
    frame(
        12,
        &[
            ("a", &[0, 1, 2, 3, 4, 5]),
            ("b", &[5, 6, 7, 8]),
            ("c", &[8, 9, 10, 11]),
        ],
    )
}

#[test]
fn a_frame_makes_a_body_for_each_node_a_hub_for_each_edge_and_a_spring_for_each_membership() {
    let mut app = topology_app(blocking());
    app.update();
    show(&mut app, frame(5, &[("a", &[0, 1, 2]), ("b", &[2, 3, 4])]));
    run(&mut app, 3);
    assert_eq!(count::<TopologyNode>(&mut app), 5);
    assert_eq!(count::<TopologyHub>(&mut app), 2);
    assert_eq!(count::<Spoke>(&mut app), 6);
    let c = app.world().resource::<Collected>();
    assert!(c.refused.is_empty());
    assert_eq!(c.solved.len(), 1);
}

#[test]
fn a_membership_at_zero_gets_no_spring() {
    let mut app = topology_app(blocking());
    app.update();
    let mut f = frame(3, &[("a", &[0, 1, 2])]);
    f.edges[0].members[1].weights[0] = 0.0;
    show(&mut app, f);
    run(&mut app, 2);
    assert_eq!(count::<Spoke>(&mut app), 2);
}

/// The heart of the view: once it rests, every body stands exactly on the layout the core
/// measures for the frame, to the last bit of an `f32`, and the report sent is that layout's.
#[test]
fn at_rest_every_body_stands_on_the_measured_layout() {
    let config = blocking();
    let f = three_groups();
    let mut app = topology_app(config.clone());
    app.update();
    show(&mut app, f.clone());
    until_settled(&mut app, 3000);
    let want = measured(&f, &config);
    for (id, x, y) in places(&mut app) {
        let p = want.nodes.get(&id).unwrap();
        assert_eq!(
            (x.to_bits(), y.to_bits()),
            ((p.0 as f32).to_bits(), (p.1 as f32).to_bits()),
            "{id}"
        );
    }
    for (id, x, y) in hub_places(&mut app) {
        let p = want.edges.get(&id).unwrap();
        assert_eq!(
            (x.to_bits(), y.to_bits()),
            ((p.0 as f32).to_bits(), (p.1 as f32).to_bits()),
            "{id}"
        );
    }
    let c = app.world().resource::<Collected>();
    assert_eq!(c.solved.len(), 1);
    assert_eq!(c.solved[0].lens, "weight");
    assert_eq!(c.solved[0].report, want.report);
}

/// A later frame's layout is turned to face the last one, which changes no distance: at rest,
/// every distance between two nodes is the one the core measures.
#[test]
fn a_later_frame_rests_on_its_layout_turned_but_not_bent() {
    let config = blocking();
    let mut app = topology_app(config.clone());
    app.update();
    show(&mut app, three_groups());
    until_settled(&mut app, 3000);
    let next = frame(
        13,
        &[
            ("a", &[0, 1, 2, 3]),
            ("b", &[3, 5, 6, 7, 8, 12]),
            ("d", &[1, 9, 11]),
        ],
    );
    show(&mut app, next.clone());
    until_settled(&mut app, 3000);
    rests_on(&mut app, &measured(&next, &config));
}

#[test]
fn the_next_frame_unmakes_what_is_gone_and_moves_what_stays_from_where_it_stands() {
    let mut app = topology_app(blocking());
    app.update();
    show(&mut app, frame(5, &[("a", &[0, 1, 2]), ("b", &[2, 3, 4])]));
    run(&mut app, 120);
    let before = places(&mut app);
    show(&mut app, frame(4, &[("a", &[0, 1, 2])]));
    app.update();
    let after = places(&mut app);
    assert_eq!(count::<TopologyNode>(&mut app), 4);
    assert_eq!(count::<TopologyHub>(&mut app), 1);
    assert_eq!(count::<Spoke>(&mut app), 3);
    // n0 keeps its body: it moves on from where it was, not from a new start.
    let d = (after[0].1 - before[0].1).hypot(after[0].2 - before[0].2);
    assert!(d < 0.5, "n0 jumped {d}");
}

#[test]
fn a_bad_frame_is_refused_and_the_view_stays() {
    let mut app = topology_app(blocking());
    app.update();
    show(&mut app, frame(3, &[("a", &[0, 1, 2])]));
    run(&mut app, 2);
    let mut bad = frame(3, &[("a", &[0, 1, 2])]);
    bad.edges[0]
        .members
        .push(MemberFrame::new("ghost", vec![1.0]));
    show(&mut app, bad);
    run(&mut app, 2);
    let refused = &app.world().resource::<Collected>().refused;
    assert_eq!(refused.len(), 1);
    assert!(matches!(refused[0].0, TopologyError::UnknownMember { .. }));
    assert_eq!(count::<TopologyNode>(&mut app), 3);
    assert_eq!(count::<Spoke>(&mut app), 3);
}

#[test]
fn a_frame_too_large_to_lay_out_is_refused_and_the_view_stays() {
    let config = TopologyConfig {
        max_vertices: 6,
        ..blocking()
    };
    let mut app = topology_app(config);
    app.update();
    show(&mut app, frame(3, &[("a", &[0, 1, 2])]));
    run(&mut app, 2);
    show(&mut app, frame(6, &[("a", &[0, 1, 2, 3, 4, 5])]));
    run(&mut app, 2);
    let refused = &app.world().resource::<Collected>().refused;
    assert_eq!(
        refused.iter().map(|r| r.0.clone()).collect::<Vec<_>>(),
        vec![TopologyError::Geometry(GeometryError::TooManyVertices {
            vertices: 7,
            limit: 6
        })]
    );
    assert_eq!(count::<TopologyNode>(&mut app), 3);
}

#[test]
fn at_rest_nothing_moves() {
    let mut app = topology_app(blocking());
    app.update();
    show(&mut app, three_groups());
    until_settled(&mut app, 3000);
    let end = places(&mut app);
    run(&mut app, 30);
    assert_eq!(end, places(&mut app));
}

#[test]
fn the_same_frames_give_the_same_bits() {
    let script = |app: &mut bevy::prelude::App| {
        app.update();
        show(
            app,
            frame(
                20,
                &[
                    ("a", &[0, 1, 2, 3, 4, 5, 6]),
                    ("b", &[6, 7, 8, 9, 10]),
                    ("c", &[10, 11, 12, 13, 14, 15, 16, 17, 18, 19]),
                ],
            ),
        );
        run(app, 40);
        show(
            app,
            frame(
                22,
                &[
                    ("a", &[0, 1, 2, 3]),
                    ("b", &[6, 7, 8, 9, 10, 20, 21]),
                    ("d", &[1, 11, 19]),
                ],
            ),
        );
        run(app, 40);
        places(app)
            .into_iter()
            .map(|(id, x, y)| (id, x.to_bits(), y.to_bits()))
            .collect::<Vec<_>>()
    };
    let a = script(&mut topology_app(blocking()));
    let b = script(&mut topology_app(blocking()));
    assert_eq!(a.len(), 22);
    assert_eq!(a, b);
}

#[test]
fn a_heavier_membership_holds_its_member_closer_to_the_hub() {
    let mut app = topology_app(blocking());
    app.update();
    let mut f = frame(6, &[("a", &[0, 1, 2, 3, 4, 5])]);
    f.edges[0].members[0].weights[0] = 10.0;
    show(&mut app, f);
    until_settled(&mut app, 3000);
    let hub = hub_places(&mut app)[0].clone();
    let p = places(&mut app);
    let d = |i: usize| (p[i].1 - hub.1).hypot(p[i].2 - hub.2);
    let heavy = d(0);
    let light = (1..6).map(d).fold(f32::INFINITY, f32::min);
    assert!(heavy < light, "heavy {heavy} vs light {light}");
}

/// Measured in the background or within the update, the answer is the same.
#[test]
fn a_layout_measured_in_the_background_rests_on_the_same_places() {
    let f = three_groups();
    let mut inline = topology_app(blocking());
    inline.update();
    show(&mut inline, f.clone());
    until_settled(&mut inline, 3000);
    let mut background = topology_app(TopologyConfig::default());
    background.update();
    show(&mut background, f);
    let mut waited = 0;
    while background.world().resource::<Collected>().solved.is_empty() {
        background.update();
        waited += 1;
        assert!(waited < 10_000, "the background layout never arrived");
    }
    until_settled(&mut background, 3000);
    assert_eq!(places(&mut inline), places(&mut background));
}

#[test]
fn reduced_motion_rests_the_same_way() {
    let config = TopologyConfig {
        motion: Motion::Reduced,
        ..blocking()
    };
    let mut app = topology_app(config);
    app.update();
    show(&mut app, frame(6, &[("a", &[0, 1, 2]), ("b", &[3, 4, 5])]));
    until_settled(&mut app, 3000);
}

/// The first measure is the lens until another is asked for; then the view rests on the
/// layout under that measure, turned but not bent, and says so.
#[test]
fn a_lens_switch_rests_on_the_layout_under_that_measure() {
    let config = blocking();
    let f = three_lenses();
    let mut app = topology_app(config.clone());
    app.update();
    show(&mut app, f.clone());
    until_settled(&mut app, 3000);
    rests_on(&mut app, &measured_by(&f, &config, 0));
    let springs = count::<Spoke>(&mut app);
    for (name, i) in [("money", 2), ("hours", 1), ("membership", 0)] {
        lens(&mut app, name);
        until_settled(&mut app, 3000);
        rests_on(&mut app, &measured_by(&f, &config, i));
        let last = app.world().resource::<Collected>().solved.last().unwrap();
        assert_eq!(last.lens, name);
        assert_eq!(last.report, measured_by(&f, &config, i).report);
        // Under money one membership is at zero: it loses its spring, and gets it back.
        let want = if name == "money" {
            springs - 1
        } else {
            springs
        };
        assert_eq!(count::<Spoke>(&mut app), want, "{name}");
        assert_eq!(count::<TopologyNode>(&mut app), 12);
        assert_eq!(count::<TopologyHub>(&mut app), 3);
    }
}

#[test]
fn a_lens_that_is_no_measure_is_refused_and_the_view_stays() {
    let mut app = topology_app(blocking());
    app.update();
    show(&mut app, three_lenses());
    until_settled(&mut app, 3000);
    let before = places(&mut app);
    lens(&mut app, "time");
    run(&mut app, 30);
    let c = app.world().resource::<Collected>();
    assert_eq!(
        c.refused.iter().map(|r| r.0.clone()).collect::<Vec<_>>(),
        vec![TopologyError::UnknownMeasure("time".into())]
    );
    assert_eq!(c.solved.len(), 1);
    assert_eq!(places(&mut app), before);
}

/// The lens holds across frames; a frame without it is laid out by its first measure, and the
/// lens comes back with a frame that has it.
#[test]
fn the_lens_holds_across_frames() {
    let config = blocking();
    let mut app = topology_app(config.clone());
    app.update();
    show(&mut app, three_lenses());
    until_settled(&mut app, 3000);
    lens(&mut app, "hours");
    until_settled(&mut app, 3000);
    let mut next = three_lenses();
    next.edges[0].members[0].weights[1] = 30.0;
    show(&mut app, next.clone());
    until_settled(&mut app, 3000);
    rests_on(&mut app, &measured_by(&next, &config, 1));
    show(&mut app, three_groups());
    until_settled(&mut app, 3000);
    show(&mut app, next);
    until_settled(&mut app, 3000);
    let lenses: Vec<String> = app
        .world()
        .resource::<Collected>()
        .solved
        .iter()
        .map(|s| s.lens.clone())
        .collect();
    assert_eq!(lenses, ["membership", "hours", "hours", "weight", "hours"]);
}

/// Under a lens that cannot be laid out the view stays, and the lens goes back to the one in
/// force.
#[test]
fn a_lens_too_large_to_lay_out_is_refused_and_the_lens_goes_back() {
    let config = TopologyConfig {
        max_vertices: 12,
        ..blocking()
    };
    // Under `few` only n0..n4 are joined to `a`; under `all` every node is, past the limit.
    let mut f = frame(12, &[("a", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11])]);
    f.measures = vec![Measure::new("few", 1.0), Measure::new("all", 1.0)];
    for (j, m) in f.edges[0].members.iter_mut().enumerate() {
        m.weights = vec![if j < 5 { 1.0 } else { 0.0 }, 1.0];
    }
    let mut app = topology_app(config);
    app.update();
    show(&mut app, f);
    until_settled(&mut app, 3000);
    let before = places(&mut app);
    lens(&mut app, "all");
    run(&mut app, 30);
    let c = app.world().resource::<Collected>();
    assert_eq!(c.refused.len(), 1);
    assert!(matches!(
        c.refused[0].0,
        TopologyError::Geometry(GeometryError::TooManyVertices { .. })
    ));
    assert_eq!(c.solved.len(), 1);
    assert_eq!(places(&mut app), before);
    // The lens went back: a new frame is laid out by `few` again.
    let mut g = frame(12, &[("a", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11])]);
    g.measures = vec![Measure::new("few", 1.0), Measure::new("all", 1.0)];
    for (j, m) in g.edges[0].members.iter_mut().enumerate() {
        m.weights = vec![if j < 4 { 1.0 } else { 0.0 }, 1.0];
    }
    show(&mut app, g);
    run(&mut app, 2);
    let c = app.world().resource::<Collected>();
    assert_eq!(c.solved.last().unwrap().lens, "few");
}

/// In the background the other lenses are measured ahead; a switch rests on the same places
/// as one measured within the update.
#[test]
fn a_lens_switch_in_the_background_rests_on_the_same_places() {
    let f = three_lenses();
    let mut inline = topology_app(blocking());
    inline.update();
    show(&mut inline, f.clone());
    until_settled(&mut inline, 3000);
    lens(&mut inline, "money");
    until_settled(&mut inline, 3000);

    let mut background = topology_app(TopologyConfig::default());
    background.update();
    show(&mut background, f);
    let mut waited = 0;
    while background.world().resource::<Collected>().solved.is_empty() {
        background.update();
        waited += 1;
        assert!(waited < 10_000, "the background layout never arrived");
    }
    until_settled(&mut background, 3000);
    lens(&mut background, "money");
    while background.world().resource::<Collected>().solved.len() < 2 {
        background.update();
        waited += 1;
        assert!(waited < 20_000, "the money layout never arrived");
    }
    until_settled(&mut background, 3000);
    assert_eq!(places(&mut inline), places(&mut background));
}
