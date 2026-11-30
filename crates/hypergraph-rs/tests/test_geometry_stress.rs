#![cfg(feature = "geometry")]

use hypergraph_rs::geometry::{
    incidence_stress_layout, stress_layout, GeometryError, Point, Positions, StressLayout,
    StressParams,
};
use hypergraph_rs::Hypergraph;

type Edges<'a> = Vec<(&'a str, Vec<(&'a str, f64)>)>;
type OwnedEdges = Vec<(String, Vec<(String, f64)>)>;

fn tight() -> StressParams {
    let mut p = StressParams::new(1.0);
    p.tolerance = 1e-15;
    p.max_sweeps = 100_000;
    p
}

fn lay(nodes: &[&str], edges: &Edges<'_>, params: &StressParams) -> StressLayout {
    incidence_stress_layout(nodes, edges, params).expect("a valid layout")
}

fn at(p: &Positions, id: &str) -> Point {
    p.get(id).expect("placed")
}

fn dist(a: Point, b: Point) -> f64 {
    ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt()
}

fn bits(p: &Positions) -> Vec<(String, u64, u64)> {
    p.iter()
        .map(|(id, (x, y))| (id.to_string(), x.to_bits(), y.to_bits()))
        .collect()
}

/// A chain node - edge - node is a tree with a straight drawing, so its stress is zero and every distance is exact.
#[test]
fn a_chain_is_drawn_exactly() {
    let edges: Edges = vec![("e", vec![("a", 1.0), ("b", 2.0)])];
    let l = lay(&["a", "b"], &edges, &tight());
    let (a, b, e) = (at(&l.nodes, "a"), at(&l.nodes, "b"), at(&l.edges, "e"));
    assert!((dist(a, e) - 1.0).abs() < 1e-9, "{}", dist(a, e));
    assert!((dist(e, b) - 2.0).abs() < 1e-9, "{}", dist(e, b));
    assert!((dist(a, b) - 3.0).abs() < 1e-9, "{}", dist(a, b));
    assert!(l.report.rms_error < 1e-9);
    assert!(l.report.converged);
    assert_eq!(l.report.pairs, 3);
    assert_eq!(l.report.components, 1);
}

/// A star of three members has a known best drawing: the members at 120 degrees on a circle of radius
/// r = (1 + sqrt(3)/2) / (7/4), where the hub-member error and the member-member error balance.
#[test]
fn a_star_of_three_finds_its_known_optimum() {
    let edges: Edges = vec![("hub", vec![("a", 1.0), ("b", 1.0), ("c", 1.0)])];
    let l = lay(&["a", "b", "c"], &edges, &tight());
    let r = (1.0 + 3.0_f64.sqrt() / 2.0) / 1.75;
    let hub = at(&l.edges, "hub");
    for id in ["a", "b", "c"] {
        let d = dist(at(&l.nodes, id), hub);
        assert!((d - r).abs() < 1e-6, "{id}: {d} vs {r}");
    }
    for (p, q) in [("a", "b"), ("b", "c"), ("a", "c")] {
        let d = dist(at(&l.nodes, p), at(&l.nodes, q));
        assert!((d - r * 3.0_f64.sqrt()).abs() < 1e-6, "{p}{q}: {d}");
    }
    let best = 3.0 * (r - 1.0) * (r - 1.0) + 3.0 * (r * 3.0_f64.sqrt() / 2.0 - 1.0).powi(2);
    assert!(
        (l.report.stress - best).abs() < 1e-9,
        "{} vs {best}",
        l.report.stress
    );
    assert!(l.report.max_gradient < 1e-6, "{}", l.report.max_gradient);
}

fn web() -> (Vec<String>, OwnedEdges) {
    // Twenty nodes in eight overlapping edges of uneven lengths, and a bridge between the even and odd nodes:
    // one connected part with no exact drawing.
    let nodes: Vec<String> = (0..20).map(|i| format!("n{i}")).collect();
    let mut edges: OwnedEdges = (0..8)
        .map(|e| {
            let members = (0..5)
                .map(|k| {
                    let n = (e * 3 + k * 2) % 20;
                    (format!("n{n}"), 1.0 + ((e + k) % 3) as f64 * 0.5)
                })
                .collect();
            (format!("e{e}"), members)
        })
        .collect();
    edges.push((
        "bridge".to_string(),
        vec![("n0".to_string(), 1.0), ("n1".to_string(), 1.0)],
    ));
    (nodes, edges)
}

fn borrow<'a>(
    nodes: &'a [String],
    edges: &'a [(String, Vec<(String, f64)>)],
) -> (Vec<&'a str>, Edges<'a>) {
    (
        nodes.iter().map(String::as_str).collect(),
        edges
            .iter()
            .map(|(e, ms)| {
                (
                    e.as_str(),
                    ms.iter().map(|(n, l)| (n.as_str(), *l)).collect(),
                )
            })
            .collect(),
    )
}

/// Each sweep lowers the stress or leaves it as it is: a run of s sweeps is the first s sweeps of a longer run.
#[test]
fn no_sweep_raises_the_stress() {
    let (n, e) = web();
    let (nodes, edges) = borrow(&n, &e);
    let mut last = f64::INFINITY;
    for s in 1..=40 {
        let mut p = tight();
        p.max_sweeps = s;
        let l = lay(&nodes, &edges, &p);
        assert!(
            l.report.stress <= last * (1.0 + 1e-12),
            "sweep {s}: {} after {last}",
            l.report.stress
        );
        last = l.report.stress;
    }
}

/// At convergence the gradient is near zero: the result is a point where the stress stops falling.
#[test]
fn a_converged_layout_is_a_stationary_point() {
    let (n, e) = web();
    let (nodes, edges) = borrow(&n, &e);
    let l = lay(&nodes, &edges, &tight());
    assert!(l.report.converged);
    assert!(l.report.max_gradient < 1e-5, "{}", l.report.max_gradient);
    assert!(l.report.rms_error > 0.0 && l.report.rms_error < 0.5);
    assert_eq!(l.report.pairs, 29 * 28 / 2);
    assert_eq!(l.report.components, 1);
}

/// The report's stress is the stress of the positions it returns, measured here from scratch.
#[test]
fn the_report_matches_the_positions() {
    let (n, e) = web();
    let (nodes, edges) = borrow(&n, &e);
    let l = lay(&nodes, &edges, &StressParams::new(1.0));
    // Distances by Floyd-Warshall over the incidence graph, independently of the library.
    let ids: Vec<(bool, &str)> = nodes
        .iter()
        .map(|n| (false, *n))
        .chain(edges.iter().map(|(e, _)| (true, *e)))
        .collect();
    let k = ids.len();
    let mut d = vec![f64::INFINITY; k * k];
    for i in 0..k {
        d[i * k + i] = 0.0;
    }
    for (ei, (_, ms)) in edges.iter().enumerate() {
        let e = nodes.len() + ei;
        for (m, len) in ms {
            let n = nodes.iter().position(|x| x == m).unwrap();
            d[n * k + e] = d[n * k + e].min(*len);
            d[e * k + n] = d[e * k + n].min(*len);
        }
    }
    for m in 0..k {
        for i in 0..k {
            for j in 0..k {
                let t = d[i * k + m] + d[m * k + j];
                if t < d[i * k + j] {
                    d[i * k + j] = t;
                }
            }
        }
    }
    let place = |i: usize| {
        let (is_edge, id) = ids[i];
        if is_edge {
            at(&l.edges, id)
        } else {
            at(&l.nodes, id)
        }
    };
    let mut stress = 0.0;
    for i in 0..k {
        for j in (i + 1)..k {
            let e = dist(place(i), place(j)) / d[i * k + j] - 1.0;
            stress += e * e;
        }
    }
    assert!(
        (stress - l.report.stress).abs() <= 1e-9 * stress,
        "{stress} vs {}",
        l.report.stress
    );
    let rms = (stress / l.report.pairs as f64).sqrt();
    assert!((rms - l.report.rms_error).abs() < 1e-9);
}

#[test]
fn the_same_input_gives_the_same_bits() {
    let (n, e) = web();
    let (nodes, edges) = borrow(&n, &e);
    let a = lay(&nodes, &edges, &StressParams::new(1.0));
    let b = lay(&nodes, &edges, &StressParams::new(1.0));
    assert_eq!(bits(&a.nodes), bits(&b.nodes));
    assert_eq!(bits(&a.edges), bits(&b.edges));
    assert_eq!(a.report, b.report);
}

/// Parts with no chain between them are laid out alone and kept at least `gap` apart; within each part the
/// distances are what that part alone would give.
#[test]
fn parts_are_laid_out_alone_and_kept_apart() {
    let edges: Edges = vec![
        ("left", vec![("a", 1.0), ("b", 1.0), ("c", 1.0)]),
        ("right", vec![("x", 2.0), ("y", 2.0)]),
        ("empty", vec![]),
    ];
    let gap = 3.0;
    let mut p = tight();
    p.gap = gap;
    let l = lay(&["a", "b", "c", "x", "y", "lone"], &edges, &p);
    assert_eq!(l.report.components, 4);
    assert_eq!(l.report.pairs, 6 + 3);
    // The pair x - right - y is a chain: exact.
    assert!((dist(at(&l.nodes, "x"), at(&l.nodes, "y")) - 4.0).abs() < 1e-9);
    // Alone, the left star has the same distances as here.
    let alone = lay(
        &["a", "b", "c"],
        &vec![("left", vec![("a", 1.0), ("b", 1.0), ("c", 1.0)])],
        &tight(),
    );
    for (p, q) in [("a", "b"), ("b", "c"), ("a", "c")] {
        let here = dist(at(&l.nodes, p), at(&l.nodes, q));
        let there = dist(at(&alone.nodes, p), at(&alone.nodes, q));
        assert!((here - there).abs() < 1e-12, "{p}{q}: {here} vs {there}");
    }
    // Boxes of different parts are at least `gap` apart on one axis.
    let boxed = |pts: &[Point]| {
        let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in pts {
            b = (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1));
        }
        b
    };
    let parts = [
        boxed(&[
            at(&l.nodes, "a"),
            at(&l.nodes, "b"),
            at(&l.nodes, "c"),
            at(&l.edges, "left"),
        ]),
        boxed(&[at(&l.nodes, "x"), at(&l.nodes, "y"), at(&l.edges, "right")]),
        boxed(&[at(&l.edges, "empty")]),
        boxed(&[at(&l.nodes, "lone")]),
    ];
    for i in 0..parts.len() {
        for j in (i + 1)..parts.len() {
            let (p, q) = (parts[i], parts[j]);
            let apart = (q.0 - p.2).max(p.0 - q.2).max(q.1 - p.3).max(p.1 - q.3);
            assert!(apart >= gap - 1e-9, "parts {i} and {j} are {apart} apart");
        }
    }
}

#[test]
fn the_hypergraph_reader_matches_the_plain_one() {
    let mut h: Hypergraph<(), (), f64> = Hypergraph::new();
    for (node, edge, weight) in [
        ("a", "top", 2.0),
        ("b", "top", 1.0),
        ("b", "bottom", 4.0),
        ("c", "bottom", 1.0),
        ("c", "side", 1.0),
        ("a", "side", 2.0),
    ] {
        h.add_node_to_edge_with_data(edge, node, weight).unwrap();
    }
    assert!(h.add_node("d", ()));
    let params = StressParams::new(1.0);
    let from_h = stress_layout(&h, |w| 1.0 / *w, &params).unwrap();
    let node_ids = h.node_ids();
    let edge_ids = h.edge_ids();
    let nodes: Vec<&str> = node_ids.iter().map(String::as_str).collect();
    let members: Vec<Vec<(String, f64)>> = edge_ids
        .iter()
        .map(|e| {
            h.members_with_data(e)
                .unwrap()
                .into_iter()
                .map(|(n, w)| (n, 1.0 / *w))
                .collect()
        })
        .collect();
    let edges: Edges = edge_ids
        .iter()
        .zip(&members)
        .map(|(e, ms)| {
            (
                e.as_str(),
                ms.iter().map(|(n, l)| (n.as_str(), *l)).collect(),
            )
        })
        .collect();
    let plain = lay(&nodes, &edges, &params);
    assert_eq!(bits(&from_h.nodes), bits(&plain.nodes));
    assert_eq!(bits(&from_h.edges), bits(&plain.edges));
    assert_eq!(from_h.report.components, 2);
}

#[test]
fn nothing_gives_an_empty_layout() {
    let l = lay(&[], &vec![], &StressParams::new(1.0));
    assert!(l.nodes.is_empty() && l.edges.is_empty());
    assert_eq!(l.report.pairs, 0);
    assert_eq!(l.report.rms_error, 0.0);
    assert!(l.report.converged);
}

#[test]
fn a_cap_on_sweeps_is_reported() {
    let (n, e) = web();
    let (nodes, edges) = borrow(&n, &e);
    let mut p = tight();
    p.max_sweeps = 2;
    let l = lay(&nodes, &edges, &p);
    assert!(!l.report.converged);
    assert_eq!(l.report.sweeps, 2);
}

#[test]
fn bad_input_is_refused() {
    let p = StressParams::new(1.0);
    let err =
        |nodes: &[&str], edges: Edges| incidence_stress_layout(nodes, &edges, &p).unwrap_err();
    assert_eq!(
        err(&["a", "a"], vec![]),
        GeometryError::DuplicateId("a".into())
    );
    assert_eq!(
        err(&["a"], vec![("e", vec![]), ("e", vec![])]),
        GeometryError::DuplicateId("e".into())
    );
    assert_eq!(
        err(&["a"], vec![("e", vec![("z", 1.0)])]),
        GeometryError::UnknownNode {
            edge: "e".into(),
            node: "z".into()
        }
    );
    assert_eq!(
        err(&["a"], vec![("e", vec![("a", 1.0), ("a", 1.0)])]),
        GeometryError::DuplicateMember {
            edge: "e".into(),
            node: "a".into()
        }
    );
    for bad in [0.0, -1.0, f64::INFINITY] {
        assert_eq!(
            err(&["a"], vec![("e", vec![("a", bad)])]),
            GeometryError::BadLength {
                edge: "e".into(),
                node: "a".into(),
                value: bad
            }
        );
    }
    assert!(matches!(
        err(&["a"], vec![("e", vec![("a", f64::NAN)])]),
        GeometryError::BadLength { .. }
    ));
    let mut small = StressParams::new(1.0);
    small.max_vertices = 2;
    assert_eq!(
        incidence_stress_layout(&["a", "b"], &[("e", vec![("a", 1.0), ("b", 1.0)])], &small)
            .unwrap_err(),
        GeometryError::TooManyVertices {
            vertices: 3,
            limit: 2
        }
    );
}

#[test]
fn bad_parameters_are_refused() {
    let edges: Edges = vec![];
    for (name, change) in [
        (
            "tolerance",
            (|p: &mut StressParams| p.tolerance = 0.0) as fn(&mut StressParams),
        ),
        ("tolerance", |p| p.tolerance = 1.0),
        ("tolerance", |p| p.tolerance = f64::NAN),
        ("max_sweeps", |p| p.max_sweeps = 0),
        ("gap", |p| p.gap = -1.0),
        ("gap", |p| p.gap = f64::INFINITY),
        ("max_vertices", |p| p.max_vertices = 0),
    ] {
        let mut p = StressParams::new(1.0);
        change(&mut p);
        match incidence_stress_layout(&[], &edges, &p) {
            Err(GeometryError::BadParameter { name: got, .. }) => assert_eq!(got, name),
            other => panic!("{name}: {other:?}"),
        }
    }
}

/// Two nodes with the same memberships start on one spot in the scaling; the nudge gives them a direction apart and
/// the sweeps take them to their distance.
#[test]
fn twins_are_taken_apart() {
    let edges: Edges = vec![
        ("p", vec![("a", 1.0), ("b", 1.0)]),
        ("q", vec![("a", 1.0), ("b", 1.0)]),
    ];
    let l = lay(&["a", "b"], &edges, &tight());
    assert!(l.report.converged);
    // The best drawing is a square of side s with diagonals both s * sqrt(2): four sides at 1, two diagonals at 2.
    // stress = 4 (s - 1)^2 + 2 (s sqrt(2) / 2 - 1)^2 is least at s = (4 + sqrt(2)) / 5.
    let s = (4.0 + 2.0_f64.sqrt()) / 5.0;
    let ab = dist(at(&l.nodes, "a"), at(&l.nodes, "b"));
    assert!((ab - s * 2.0_f64.sqrt()).abs() < 1e-6, "{ab}");
}
