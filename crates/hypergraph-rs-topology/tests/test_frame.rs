mod common;

use hypergraph_rs::Hypergraph;
use hypergraph_rs_topology::{
    EdgeFrame, Measure, MemberFrame, NodeFrame, TopologyError, TopologyFrame,
};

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
    f.edges[0].members.push(MemberFrame::new("n0", vec![2.0]));
    assert_eq!(
        f.validate(3),
        Err(TopologyError::DuplicateId("n0 in club".into()))
    );
}

#[test]
fn a_member_that_is_no_node_is_named() {
    let mut f = good();
    f.edges[0]
        .members
        .push(MemberFrame::new("ghost", vec![1.0]));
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
    f.edges[0].members[0].weights[0] = -1.0;
    assert!(matches!(
        f.validate(3),
        Err(TopologyError::BadNumber { .. })
    ));
}

#[test]
fn a_frame_is_read_from_a_hypergraph_in_its_order() {
    let mut h: Hypergraph<(), (), f64> = Hypergraph::new();
    for (node, edge, w) in [("a", "club", 2.0), ("b", "club", 0.0), ("c", "team", 1.0)] {
        h.add_node_to_edge_with_data(edge, node, w).unwrap();
    }
    let measures = vec![Measure::new("weight", 1.0), Measure::new("twice", 2.0)];
    let f = TopologyFrame::from_hypergraph(
        &h,
        measures.clone(),
        &[("team", 2, 0.5), ("club", 1, 0.0)],
        |id| NodeFrame::new(id, 0),
        |w| vec![*w, 2.0 * *w],
    )
    .unwrap();
    assert_eq!(f.measures, measures);
    let ids: Vec<&str> = f.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert_eq!(
        f.edges,
        vec![
            EdgeFrame {
                id: "team".into(),
                swatch: 2,
                activity: 0.5,
                members: vec![MemberFrame::new("c", vec![1.0, 2.0])]
            },
            EdgeFrame {
                id: "club".into(),
                swatch: 1,
                activity: 0.0,
                members: vec![
                    MemberFrame::new("a", vec![2.0, 4.0]),
                    MemberFrame::new("b", vec![0.0, 0.0])
                ]
            },
        ]
    );
    assert_eq!(f.validate(3), Ok(()));
    assert!(TopologyFrame::from_hypergraph(
        &h,
        measures,
        &[("nope", 0, 0.0)],
        |id| NodeFrame::new(id, 0),
        |w| vec![*w, *w]
    )
    .is_err());
}

#[test]
fn a_frame_needs_a_measure() {
    let mut f = good();
    f.measures.clear();
    assert_eq!(f.validate(3), Err(TopologyError::NoMeasure));
}

#[test]
fn a_measure_named_twice_is_named() {
    let mut f = good();
    f.measures.push(Measure::new("weight", 2.0));
    for m in &mut f.edges[0].members {
        m.weights.push(1.0);
    }
    assert_eq!(
        f.validate(3),
        Err(TopologyError::DuplicateId("measure weight".into()))
    );
}

#[test]
fn a_reference_must_be_above_zero() {
    for r in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let mut f = good();
        f.measures[0].reference = r;
        assert!(
            matches!(
                f.validate(3),
                Err(TopologyError::BadNumber {
                    what: "reference",
                    ..
                })
            ),
            "{r}"
        );
    }
}

#[test]
fn a_membership_carries_one_value_for_each_measure() {
    let mut f = good();
    f.edges[0].members[1].weights.push(3.0);
    assert_eq!(
        f.validate(3),
        Err(TopologyError::WeightCount {
            edge: "club".into(),
            member: "n1".into(),
            given: 2,
            measures: 1
        })
    );
}

#[test]
fn measures_are_found_by_name() {
    let mut f = good();
    f.measures.push(Measure::new("hours", 8.0));
    assert_eq!(f.measure_index("weight"), Some(0));
    assert_eq!(f.measure_index("hours"), Some(1));
    assert_eq!(f.measure_index("money"), None);
}
