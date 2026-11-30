mod common;

use hypergraph_rs::Hypergraph;
use hypergraph_rs_topology::{EdgeFrame, NodeFrame, TopologyError, TopologyFrame};

fn good() -> TopologyFrame {
    common::frame(3, &[("club", &[0, 1, 2])])
}

#[test]
fn a_good_frame_passes() {
    assert_eq!(good().validate(3), Ok(()));
}

#[test]
fn a_duplicate_node_is_named() {
    let mut f = good();
    f.nodes.push(NodeFrame::new("n1", 0));
    assert_eq!(f.validate(3), Err(TopologyError::DuplicateId("n1".into())));
}

#[test]
fn a_duplicate_edge_is_named() {
    let mut f = good();
    f.edges.push(f.edges[0].clone());
    assert_eq!(
        f.validate(3),
        Err(TopologyError::DuplicateId("club".into()))
    );
}

#[test]
fn a_member_twice_in_one_edge_is_named() {
    let mut f = good();
    f.edges[0].members.push(("n0".into(), 2.0));
    assert_eq!(
        f.validate(3),
        Err(TopologyError::DuplicateId("n0 in club".into()))
    );
}

#[test]
fn a_member_that_is_no_node_is_named() {
    let mut f = good();
    f.edges[0].members.push(("ghost".into(), 1.0));
    assert_eq!(
        f.validate(3),
        Err(TopologyError::UnknownMember {
            edge: "club".into(),
            member: "ghost".into()
        })
    );
}

#[test]
fn a_swatch_past_the_palette_is_named() {
    let mut f = good();
    f.nodes[2].swatch = 3;
    assert!(matches!(
        f.validate(3),
        Err(TopologyError::UnknownSwatch {
            index: 3,
            len: 3,
            ..
        })
    ));
}

#[test]
fn bad_numbers_are_named() {
    let mut f = good();
    f.nodes[0].size = 0.0;
    assert!(matches!(
        f.validate(3),
        Err(TopologyError::BadNumber { what: "size", .. })
    ));
    let mut f = good();
    f.nodes[0].glow = 1.5;
    assert!(matches!(
        f.validate(3),
        Err(TopologyError::BadNumber { what: "glow", .. })
    ));
    let mut f = good();
    f.edges[0].activity = f32::NAN;
    assert!(matches!(
        f.validate(3),
        Err(TopologyError::BadNumber {
            what: "activity",
            ..
        })
    ));
    let mut f = good();
    f.edges[0].members[0].1 = -1.0;
    assert!(matches!(
        f.validate(3),
        Err(TopologyError::BadNumber { .. })
    ));
    let mut f = good();
    f.nodes[0].pin = Some((f64::INFINITY, 0.0));
    assert!(matches!(f.validate(3), Err(TopologyError::Geometry(_))));
}

#[test]
fn a_frame_is_read_from_a_hypergraph_in_its_order() {
    let mut h: Hypergraph<(), (), f64> = Hypergraph::new();
    for (node, edge, w) in [("a", "club", 2.0), ("b", "club", 0.0), ("c", "team", 1.0)] {
        h.add_node_to_edge_with_data(edge, node, w).unwrap();
    }
    let f = TopologyFrame::from_hypergraph(
        &h,
        &[("team", 2, 0.5), ("club", 1, 0.0)],
        |id| NodeFrame::new(id, 0),
        |w| *w,
    )
    .unwrap();
    let ids: Vec<&str> = f.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert_eq!(
        f.edges,
        vec![
            EdgeFrame {
                id: "team".into(),
                swatch: 2,
                activity: 0.5,
                members: vec![("c".into(), 1.0)]
            },
            EdgeFrame {
                id: "club".into(),
                swatch: 1,
                activity: 0.0,
                members: vec![("a".into(), 2.0), ("b".into(), 0.0)]
            },
        ]
    );
    assert_eq!(f.validate(3), Ok(()));
    assert!(TopologyFrame::from_hypergraph(
        &h,
        &[("nope", 0, 0.0)],
        |id| NodeFrame::new(id, 0),
        |w| *w
    )
    .is_err());
}
