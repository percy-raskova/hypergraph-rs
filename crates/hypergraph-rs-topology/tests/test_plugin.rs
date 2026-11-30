mod common;

use common::{count, frame, places, run, show, topology_app, Collected};
use hypergraph_rs_bevy::Motion;
use hypergraph_rs_topology::{Spoke, TopologyConfig, TopologyError, TopologyHub, TopologyNode};

fn spread(p: &[(String, f32, f32)]) -> f32 {
    let mut least = f32::INFINITY;
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            least = least.min((p[i].1 - p[j].1).hypot(p[i].2 - p[j].2));
        }
    }
    least
}

#[test]
fn a_frame_makes_a_body_for_each_node_a_hub_for_each_edge_and_a_spring_for_each_membership() {
    let mut app = topology_app(TopologyConfig::default());
    app.update();
    show(&mut app, frame(5, &[("a", &[0, 1, 2]), ("b", &[2, 3, 4])]));
    run(&mut app, 3);
    assert_eq!(count::<TopologyNode>(&mut app), 5);
    assert_eq!(count::<TopologyHub>(&mut app), 2);
    assert_eq!(count::<Spoke>(&mut app), 6);
    assert!(app.world().resource::<Collected>().refused.is_empty());
}

#[test]
fn a_membership_at_zero_gets_no_spring() {
    let mut app = topology_app(TopologyConfig::default());
    app.update();
    let mut f = frame(3, &[("a", &[0, 1, 2])]);
    f.edges[0].members[1].1 = 0.0;
    show(&mut app, f);
    run(&mut app, 2);
    assert_eq!(count::<Spoke>(&mut app), 2);
}

#[test]
fn the_next_frame_unmakes_what_is_gone_and_keeps_what_stays_in_place() {
    let mut app = topology_app(TopologyConfig::default());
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
    let mut app = topology_app(TopologyConfig::default());
    app.update();
    show(&mut app, frame(3, &[("a", &[0, 1, 2])]));
    run(&mut app, 2);
    let mut bad = frame(3, &[("a", &[0, 1, 2])]);
    bad.edges[0].members.push(("ghost".into(), 1.0));
    show(&mut app, bad);
    run(&mut app, 2);
    let refused = &app.world().resource::<Collected>().refused;
    assert_eq!(refused.len(), 1);
    assert!(matches!(refused[0].0, TopologyError::UnknownMember { .. }));
    assert_eq!(count::<TopologyNode>(&mut app), 3);
    assert_eq!(count::<Spoke>(&mut app), 3);
}

#[test]
fn bodies_part_and_the_view_comes_to_rest() {
    let mut app = topology_app(TopologyConfig::default());
    app.update();
    show(
        &mut app,
        frame(
            12,
            &[
                ("a", &[0, 1, 2, 3, 4, 5]),
                ("b", &[5, 6, 7, 8]),
                ("c", &[8, 9, 10, 11]),
            ],
        ),
    );
    run(&mut app, 2);
    let start = spread(&places(&mut app));
    let mut rested_at = None;
    for i in 0..3000 {
        app.update();
        if app.world().resource::<Collected>().settled > 0 {
            rested_at = Some(i);
            break;
        }
    }
    let rested_at = rested_at.expect("the view never rested");
    let end = places(&mut app);
    assert!(spread(&end) > start, "bodies did not part");
    // Two radii apart at the least: no two bodies overlap.
    assert!(spread(&end) > 2.0 * TopologyConfig::default().node_radius * 0.95);
    // At rest, nothing moves.
    run(&mut app, 30);
    let still = places(&mut app);
    assert_eq!(
        end, still,
        "moved after rest (rested at update {rested_at})"
    );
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
        run(app, 150);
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
        run(app, 150);
        places(app)
            .into_iter()
            .map(|(id, x, y)| (id, x.to_bits(), y.to_bits()))
            .collect::<Vec<_>>()
    };
    let a = script(&mut topology_app(TopologyConfig::default()));
    let b = script(&mut topology_app(TopologyConfig::default()));
    assert_eq!(a.len(), 22);
    assert_eq!(a, b);
}

#[test]
fn a_heavier_membership_holds_its_member_closer_to_the_hub() {
    let mut app = topology_app(TopologyConfig::default());
    app.update();
    let mut f = frame(6, &[("a", &[0, 1, 2, 3, 4, 5])]);
    f.edges[0].members[0].1 = 10.0;
    show(&mut app, f);
    run(&mut app, 1200);
    let mut q = app
        .world_mut()
        .query::<(&TopologyHub, &bevy::prelude::Transform)>();
    let hub = q.iter(app.world()).next().unwrap().1.translation;
    let p = places(&mut app);
    let d = |i: usize| (p[i].1 - hub.x).hypot(p[i].2 + hub.z);
    let heavy = d(0);
    let light = (1..6).map(d).fold(0.0_f32, f32::max);
    assert!(heavy < light, "heavy {heavy} vs light {light}");
}

#[test]
fn reduced_motion_rests_the_same_way() {
    let config = TopologyConfig {
        motion: Motion::Reduced,
        ..TopologyConfig::default()
    };
    let mut app = topology_app(config);
    app.update();
    show(&mut app, frame(6, &[("a", &[0, 1, 2]), ("b", &[3, 4, 5])]));
    run(&mut app, 2500);
    assert!(app.world().resource::<Collected>().settled > 0);
}
