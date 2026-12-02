use hypergraph_rs::{DiHypergraph, EdgeError};

fn v() -> serde_json::Value {
    serde_json::Value::Null
}

#[test]
fn test_dihypergraph_new_is_empty() {
    let dh: DiHypergraph = DiHypergraph::new();
    assert_eq!(dh.num_nodes(), 0);
    assert_eq!(dh.num_edges(), 0);
}

#[test]
fn test_dihypergraph_add_node() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    assert!(dh.add_node("a", v()));
    assert!(!dh.add_node("a", v()));
    assert!(dh.has_node("a"));
    assert_eq!(dh.num_nodes(), 1);
}

#[test]
fn test_dihypergraph_add_edge_creates_members() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    let id = dh
        .add_edge(
            vec!["1".into(), "2".into()],
            vec!["3".into()],
            Some("e0".into()),
            v(),
        )
        .unwrap();
    assert_eq!(id, "e0");
    assert_eq!(dh.num_edges(), 1);
    assert_eq!(dh.num_nodes(), 3);
    assert!(dh.has_edge("e0"));
}

#[test]
fn test_dihypergraph_add_edge_auto_id() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    let a = dh
        .add_edge(vec!["1".into()], vec!["2".into()], None, v())
        .unwrap();
    let b = dh
        .add_edge(vec!["3".into()], vec!["4".into()], None, v())
        .unwrap();
    assert_eq!(a, "0");
    assert_eq!(b, "1");
}

#[test]
fn test_dihypergraph_add_edge_one_sided_allowed() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    // all-senders edge (empty head) is allowed
    let id = dh
        .add_edge(vec!["3".into(), "4".into()], vec![], Some("e0".into()), v())
        .unwrap();
    assert_eq!(id, "e0");
    assert_eq!(dh.num_nodes(), 2);
}

#[test]
fn test_dihypergraph_add_edge_both_empty_allowed() {
    // D1: XGI runtime CREATES an empty (tail, head) edge.
    let mut dh: DiHypergraph = DiHypergraph::new();
    let r = dh.add_edge(vec![], vec![], Some("e0".into()), v());
    assert!(r.is_ok());
    assert_eq!(r.unwrap(), "e0");
    assert_eq!(dh.num_edges(), 1);
    assert_eq!(dh.num_nodes(), 0);
}

#[test]
fn test_dihypergraph_add_edge_duplicate_idx_errors() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    let r = dh.add_edge(vec!["3".into()], vec!["4".into()], Some("e0".into()), v());
    assert!(matches!(r, Err(EdgeError::AlreadyExists { .. })));
    assert_eq!(dh.num_edges(), 1);
}

use hypergraph_rs::DiRole;

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

#[test]
fn test_dihypergraph_dimembers_head_tail() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(
        vec!["1".into(), "2".into()],
        vec!["3".into(), "4".into()],
        Some("e0".into()),
        v(),
    )
    .unwrap();
    let (tail, head) = dh.dimembers("e0").unwrap();
    assert_eq!(sorted(tail), vec!["1".to_string(), "2".to_string()]);
    assert_eq!(sorted(head), vec!["3".to_string(), "4".to_string()]);
    assert_eq!(
        sorted(dh.tail("e0").unwrap()),
        vec!["1".to_string(), "2".to_string()]
    );
    assert_eq!(
        sorted(dh.head("e0").unwrap()),
        vec!["3".to_string(), "4".to_string()]
    );
    assert_eq!(
        sorted(dh.members("e0").unwrap()),
        vec![
            "1".to_string(),
            "2".to_string(),
            "3".to_string(),
            "4".to_string()
        ]
    );
}

#[test]
fn test_dihypergraph_dimemberships() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    // node "2" is a receiver (head) of e0 and a sender (tail) of e1
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    dh.add_edge(vec!["2".into()], vec!["3".into()], Some("e1".into()), v())
        .unwrap();
    let (in_edges, out_edges) = dh.dimemberships("2").unwrap();
    assert_eq!(in_edges, vec!["e0".to_string()]); // receiver in e0
    assert_eq!(out_edges, vec!["e1".to_string()]); // sender in e1
    assert_eq!(
        sorted(dh.memberships("2").unwrap()),
        vec!["e0".to_string(), "e1".to_string()]
    );
}

#[test]
fn test_dihypergraph_remove_edge() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    dh.remove_edge("e0").unwrap();
    assert!(!dh.has_edge("e0"));
    assert!(dh.has_node("1"));
    assert!(dh.memberships("1").unwrap().is_empty());
}

#[test]
fn test_dihypergraph_remove_node_weak() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(
        vec!["1".into(), "2".into()],
        vec!["3".into()],
        Some("e0".into()),
        v(),
    )
    .unwrap();
    dh.remove_node("1", false, true).unwrap();
    assert!(!dh.has_node("1"));
    assert!(dh.has_edge("e0"));
    assert_eq!(sorted(dh.tail("e0").unwrap()), vec!["2".to_string()]);
}

#[test]
fn test_dihypergraph_remove_node_weak_removes_empty_edge() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec![], Some("e0".into()), v())
        .unwrap();
    dh.remove_node("1", false, true).unwrap();
    assert!(!dh.has_edge("e0")); // edge became empty -> removed
}

#[test]
fn test_dihypergraph_remove_node_strong() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    dh.add_edge(vec!["1".into()], vec!["3".into()], Some("e1".into()), v())
        .unwrap();
    dh.remove_node("1", true, true).unwrap();
    assert!(!dh.has_edge("e0"));
    assert!(!dh.has_edge("e1"));
    assert!(dh.has_node("2"));
}

#[test]
fn test_dihypergraph_add_node_to_edge() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    dh.add_node_to_edge("e0", "9", DiRole::Head).unwrap();
    assert_eq!(
        sorted(dh.head("e0").unwrap()),
        vec!["2".to_string(), "9".to_string()]
    );
}

#[test]
fn test_dihypergraph_add_node_to_edge_numeric_id_bumps_counter() {
    // D11-extension: XGI's DiHypergraph.add_node_to_edge does NOT bump
    // the uid counter (probed: next auto id 0 after auto-creating edge
    // 5); the Rust core bumps iff the id parses as u64 — the D3/D11 rule
    // extended to DiHypergraph.
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_node_to_edge("5", "x", DiRole::Tail).unwrap();
    let auto = dh.add_edge(vec!["y".into()], vec![], None, v()).unwrap();
    assert_eq!(auto, "6");
    // Non-numeric ids don't bump.
    let mut dh2: DiHypergraph = DiHypergraph::new();
    dh2.add_node_to_edge("e", "x", DiRole::Tail).unwrap();
    let auto2 = dh2.add_edge(vec!["y".into()], vec![], None, v()).unwrap();
    assert_eq!(auto2, "0");
}

#[test]
fn test_dihypergraph_remove_node_from_edge() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(
        vec!["1".into(), "2".into()],
        vec!["3".into()],
        Some("e0".into()),
        v(),
    )
    .unwrap();
    dh.remove_node_from_edge("e0", "1", DiRole::Tail, true)
        .unwrap();
    assert_eq!(sorted(dh.tail("e0").unwrap()), vec!["2".to_string()]);
    // removing a node not in the named role errors
    assert!(dh
        .remove_node_from_edge("e0", "1", DiRole::Tail, true)
        .is_err());
}

// D2: MembershipError family for Di remove_node_from_edge (Task 6).
#[test]
fn test_dihypergraph_remove_node_from_edge_missing_edge_returns_membership_error() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    let err = dh
        .remove_node_from_edge("e1", "a", DiRole::Tail, true)
        .unwrap_err();
    assert_eq!(
        err,
        hypergraph_rs::MembershipError::EdgeNotFound {
            edge_id: "e1".to_string()
        }
    );
}

#[test]
fn test_dihypergraph_remove_node_from_edge_missing_node_returns_membership_error() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["a".into()], vec![], Some("e1".into()), v())
        .unwrap();
    let err = dh
        .remove_node_from_edge("e1", "ghost", DiRole::Tail, true)
        .unwrap_err();
    assert_eq!(
        err,
        hypergraph_rs::MembershipError::NodeNotFound {
            node_id: "ghost".to_string()
        }
    );
}

#[test]
fn test_dihypergraph_remove_node_from_edge_node_not_a_member_returns_membership_error() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["a".into()], vec![], Some("e1".into()), v())
        .unwrap();
    dh.add_node("b", v());
    let err = dh
        .remove_node_from_edge("e1", "b", DiRole::Tail, true)
        .unwrap_err();
    assert_eq!(
        err,
        hypergraph_rs::MembershipError::NotAMember {
            node_id: "b".to_string(),
            edge_id: "e1".to_string()
        }
    );
}

#[test]
fn test_dihypergraph_node_stats() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    dh.add_edge(vec!["2".into()], vec!["3".into()], Some("e1".into()), v())
        .unwrap();
    assert_eq!(dh.degree("2"), 2);
    assert_eq!(dh.in_degree("2"), 1); // receiver in e0
    assert_eq!(dh.out_degree("2"), 1); // sender in e1
}

#[test]
fn test_dihypergraph_edge_stats() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(
        vec!["1".into(), "2".into()],
        vec!["3".into()],
        Some("e0".into()),
        v(),
    )
    .unwrap();
    assert_eq!(dh.size("e0"), 3);
    assert_eq!(dh.order("e0"), 2);
    assert_eq!(dh.tail_size("e0"), 2);
    assert_eq!(dh.head_size("e0"), 1);
    assert_eq!(dh.tail_order("e0"), 1);
    assert_eq!(dh.head_order("e0"), 0);
}

#[test]
fn test_dihypergraph_isolates() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    dh.add_node("lonely", v());
    assert_eq!(dh.isolate_node_ids(), vec!["lonely".to_string()]);
}

#[test]
fn test_dihypergraph_copy_is_independent() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    let mut c = dh.copy();
    c.add_node("x", v());
    assert!(!dh.has_node("x"));
    assert_eq!(c.num_nodes(), 3);
}

#[test]
fn test_dihypergraph_clear() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    dh.clear();
    assert_eq!(dh.num_nodes(), 0);
    assert_eq!(dh.num_edges(), 0);
}

#[test]
fn test_dihypergraph_freeze() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_node("a", v());
    dh.freeze();
    assert!(dh.is_frozen());
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut dh = dh;
        dh.add_node("b", v());
    }));
    assert!(r.is_err());
}

#[test]
fn test_dihypergraph_copy_of_frozen_is_frozen() {
    // D13: the frozen flag carries into copy() (XGI's swizzled copy does not).
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_node("a", v());
    dh.freeze();
    let cp = dh.copy();
    assert!(cp.is_frozen());
}

#[test]
fn test_dihypergraph_freeze_guards_add_node_to_edge() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    dh.freeze();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut dh = dh;
        dh.add_node_to_edge("e0", "9", DiRole::Head).unwrap();
    }));
    assert!(r.is_err());
}

#[test]
fn test_dihypergraph_freeze_guards_remove_node_from_edge() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    dh.freeze();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut dh = dh;
        dh.remove_node_from_edge("e0", "1", DiRole::Tail, true)
            .unwrap();
    }));
    assert!(r.is_err());
}

#[test]
fn test_dihypergraph_eq_and_debug() {
    let mut a: DiHypergraph = DiHypergraph::new();
    a.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    let mut b: DiHypergraph = DiHypergraph::new();
    b.add_edge(vec!["1".into()], vec!["2".into()], Some("e0".into()), v())
        .unwrap();
    assert!(a == b);
    b.add_node("x", v());
    assert!(a != b);
    let repr = format!("{a:?}");
    assert!(repr.contains("DiHypergraph"));
}

// ---------------------------------------------------------------------------
// D5 owner upgrade (2026-07-22): DiHypergraph queries are insertion-ordered,
// not sorted/hash-unordered. members() = tail-then-head first-seen order;
// memberships() = first-seen edge order; dimembers/tail/head preserve
// membership-add order.
// ---------------------------------------------------------------------------

/// e1 = tail [a, b], head [b, c] (b is in BOTH directions);
/// e2 = tail [c], head [a].
fn two_edge_fixture() -> DiHypergraph {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(
        vec!["a".into(), "b".into()],
        vec!["b".into(), "c".into()],
        Some("e1".into()),
        v(),
    )
    .unwrap();
    dh.add_edge(vec!["c".into()], vec!["a".into()], Some("e2".into()), v())
        .unwrap();
    dh
}

#[test]
fn test_dihypergraph_tail_head_dimembers_insertion_order() {
    let dh = two_edge_fixture();
    assert_eq!(
        dh.tail("e1").unwrap(),
        vec!["a".to_string(), "b".to_string()]
    );
    assert_eq!(
        dh.head("e1").unwrap(),
        vec!["b".to_string(), "c".to_string()]
    );
    assert_eq!(
        dh.dimembers("e1").unwrap(),
        (
            vec!["a".to_string(), "b".to_string()],
            vec!["b".to_string(), "c".to_string()]
        )
    );
    assert_eq!(dh.tail("e2").unwrap(), vec!["c".to_string()]);
    assert_eq!(dh.head("e2").unwrap(), vec!["a".to_string()]);
}

#[test]
fn test_dihypergraph_members_is_tail_then_head_first_seen_order() {
    let dh = two_edge_fixture();
    // e1: dedup(tail ++ head) = dedup([a, b] ++ [b, c]) = [a, b, c].
    assert_eq!(
        dh.members("e1").unwrap(),
        vec!["a".to_string(), "b".to_string(), "c".to_string()]
    );
    // e2: dedup(tail ++ head) = dedup([c] ++ [a]) = [c, a] -- tail-first,
    // NOT global node-insertion order (which would be [a, c]).
    assert_eq!(
        dh.members("e2").unwrap(),
        vec!["c".to_string(), "a".to_string()]
    );
}

#[test]
fn test_dihypergraph_memberships_is_first_seen_edge_order() {
    let dh = two_edge_fixture();
    // "a" joins e1 (as tail) before e2 (as head): memberships = [e1, e2].
    assert_eq!(
        dh.memberships("a").unwrap(),
        vec!["e1".to_string(), "e2".to_string()]
    );
    // "b" joins e1 in both directions (dedup to one entry).
    assert_eq!(dh.memberships("b").unwrap(), vec!["e1".to_string()]);
    // "c" joins e1 (as head) before e2 (as tail): memberships = [e1, e2].
    assert_eq!(
        dh.memberships("c").unwrap(),
        vec!["e1".to_string(), "e2".to_string()]
    );
}

#[test]
fn test_dihypergraph_queries_insertion_ordered_under_interleaved_adds() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(vec!["n1".into()], vec!["n2".into()], Some("e1".into()), v())
        .unwrap();
    dh.add_edge(vec!["n2".into()], vec!["n1".into()], Some("e2".into()), v())
        .unwrap();
    dh.add_edge(vec!["n3".into()], vec!["n1".into()], Some("e3".into()), v())
        .unwrap();
    // n1 is: tail of e1, head of e2, head of e3 -- arcs added in that order.
    assert_eq!(
        dh.dimemberships("n1").unwrap(),
        (
            vec!["e2".to_string(), "e3".to_string()],
            vec!["e1".to_string()]
        )
    );
    assert_eq!(
        dh.memberships("n1").unwrap(),
        vec!["e1".to_string(), "e2".to_string(), "e3".to_string()]
    );
    assert_eq!(dh.head("e2").unwrap(), vec!["n1".to_string()]);
    assert_eq!(dh.tail("e3").unwrap(), vec!["n3".to_string()]);
}

#[test]
fn test_add_node_existing_replaces_attrs() {
    // D6 parity with the undirected core: re-adding an existing node
    // REPLACES its attrs (XGI merges; a generic N cannot -- the binding
    // merges before calling).
    let mut h: DiHypergraph = DiHypergraph::new();
    assert!(h.add_node("a", serde_json::json!({"x": 1})));
    assert!(!h.add_node("a", serde_json::json!({"y": 2})));
    assert_eq!(h.num_nodes(), 1);
    assert_eq!(h.node_attrs("a").unwrap(), &serde_json::json!({"y": 2}));
}

#[test]
fn next_edge_id_follows_auto_ids_and_explicit_numeric_ids() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    assert_eq!(dh.next_edge_id(), 0);
    dh.add_edge(vec!["a".into()], vec!["b".into()], None, v())
        .unwrap();
    dh.add_edge(vec!["b".into()], vec!["c".into()], Some("7".into()), v())
        .unwrap();
    assert_eq!(dh.next_edge_id(), 8);
    dh.update_uid_counter(3);
    assert_eq!(dh.next_edge_id(), 8);
    dh.update_uid_counter(10);
    assert_eq!(dh.next_edge_id(), 11);
}

#[test]
fn update_uid_counter_saturates_at_u64_max() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.update_uid_counter(u64::MAX);
    assert_eq!(dh.next_edge_id(), u64::MAX);
}

#[test]
fn an_explicit_edge_id_of_u64_max_does_not_overflow_the_counter() {
    let max = u64::MAX.to_string();
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_edge(
        vec!["a".into()],
        vec!["b".into()],
        Some(max.clone()),
        Default::default(),
    )
    .unwrap();
    assert_eq!(dh.next_edge_id(), u64::MAX);
    let mut dh: DiHypergraph = DiHypergraph::new();
    dh.add_node_to_edge(&max, "a", DiRole::Tail).unwrap();
    assert_eq!(dh.next_edge_id(), u64::MAX);
}

#[test]
fn test_attrs_mut_edits_in_place() {
    let mut dh: DiHypergraph = DiHypergraph::new();
    for (tail, head) in [("1", "2"), ("2", "3"), ("3", "1")] {
        dh.add_edge(vec![tail.into()], vec![head.into()], None, v())
            .unwrap();
    }
    *dh.edge_attrs_mut("1").unwrap() = serde_json::json!({"w": 2});
    *dh.node_attrs_mut("2").unwrap() = serde_json::json!({"c": "red"});
    assert_eq!(dh.edge_ids(), vec!["0", "1", "2"]);
    assert_eq!(dh.node_ids(), vec!["1", "2", "3"]);
    assert_eq!(dh.edge_attrs("1"), Some(&serde_json::json!({"w": 2})));
    assert_eq!(dh.node_attrs("2"), Some(&serde_json::json!({"c": "red"})));
    assert_eq!(
        dh.dimembers("1"),
        Some((vec!["2".into()], vec!["3".into()]))
    );
    assert!(dh.edge_attrs_mut("9").is_none());
    assert!(dh.node_attrs_mut("9").is_none());
}

/// A directed hypergraph whose edges have the given ids, tails and heads, in that order.
fn directed(edges: &[(&str, &[&str], &[&str])]) -> DiHypergraph {
    let mut dh: DiHypergraph = DiHypergraph::new();
    let ids = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    for (id, tail, head) in edges {
        dh.add_edge(ids(tail), ids(head), Some(id.to_string()), v())
            .unwrap();
    }
    dh
}

#[test]
fn neighbors_count_shared_edges_in_either_direction() {
    let dh = directed(&[
        ("e0", &["1", "2"], &["3"]),
        ("e1", &["3"], &["1", "2"]),
        ("e2", &["4"], &["5"]),
    ]);
    assert_eq!(dh.node_neighbors("1", 1).unwrap(), vec!["2", "3"]);
    assert_eq!(dh.node_neighbors("1", 2).unwrap(), vec!["2", "3"]);
    assert_eq!(dh.node_neighbors("1", 3).unwrap(), Vec::<String>::new());
    assert_eq!(dh.node_neighbors("4", 0).unwrap(), vec!["5"]);
    assert_eq!(dh.edge_neighbors("e0", 1).unwrap(), vec!["e1"]);
    assert_eq!(dh.edge_neighbors("e0", 3).unwrap(), vec!["e1"]);
    assert_eq!(dh.edge_neighbors("e2", 1).unwrap(), Vec::<String>::new());
    assert!(dh.node_neighbors("9", 1).is_none());
    assert!(dh.edge_neighbors("e9", 1).is_none());
}

#[test]
fn lookup_matches_tail_and_head_together() {
    let dh = directed(&[
        ("e0", &["1", "2"], &["3"]),
        ("e1", &["3"], &["1", "2"]),
        ("e2", &["4"], &["5"]),
    ]);
    let s = |x: &[&str]| x.iter().map(|y| y.to_string()).collect::<Vec<String>>();
    assert_eq!(dh.edge_lookup(&s(&["3", "2", "1"])), vec!["e0", "e1"]);
    assert_eq!(dh.edge_lookup(&s(&["1", "2"])), Vec::<String>::new());
    assert_eq!(dh.node_lookup(&s(&["e1", "e0"])), vec!["1", "2", "3"]);
    assert_eq!(dh.node_lookup(&s(&["e2"])), vec!["4", "5"]);
}

#[test]
fn duplicate_groups_respect_direction() {
    let dh = directed(&[
        ("e0", &["1", "2"], &["3"]),
        ("e1", &["3"], &["1", "2"]),
        ("e2", &["2", "1"], &["3"]),
        ("e3", &["4"], &["5"]),
        ("e4", &["5"], &["4"]),
    ]);
    assert_eq!(dh.edge_duplicate_groups(), vec![vec!["e0", "e2"]]);
    // 1 and 2 are in the same tails and heads; 4 and 5 swap sides between e3 and e4.
    assert_eq!(dh.node_duplicate_groups(), vec![vec!["1", "2"]]);
    assert!(directed(&[]).edge_duplicate_groups().is_empty());
}
