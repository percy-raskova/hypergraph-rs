//! Spectral centralities and the adjacency tensor, against values known in
//! closed form (Benson, "Three hypergraph eigenvector centralities", for the
//! sunflowers) and against the eigen-equations they solve.
#![cfg(feature = "algorithms")]

use hypergraph_rs::algorithms::centrality::{
    clique_eigenvector_centrality, h_eigenvector_centrality, line_vector_centrality,
    node_edge_centrality, node_edge_centrality_with, uniform_h_eigenvector_centrality,
    z_eigenvector_centrality, CentralityError,
};
use hypergraph_rs::linalg::{adjacency_tensor, adjacency_tensor_entries};
use hypergraph_rs::utils::tensor::ttsv1;
use hypergraph_rs::Hypergraph;

fn build(edges: &[&[&str]]) -> Hypergraph {
    let mut h: Hypergraph = Hypergraph::new();
    for e in edges {
        h.add_edge(
            e.iter().map(|v| v.to_string()).collect(),
            None,
            serde_json::Value::Null,
        )
        .unwrap();
    }
    h
}

/// A sunflower: `petals` edges of `size` nodes sharing the core node "0".
fn sunflower(petals: usize, size: usize) -> Hypergraph {
    let mut h: Hypergraph = Hypergraph::new();
    let mut next = 1;
    for _ in 0..petals {
        let mut e = vec!["0".to_string()];
        for _ in 1..size {
            e.push(next.to_string());
            next += 1;
        }
        h.add_edge(e, None, serde_json::Value::Null).unwrap();
    }
    h
}

fn values(c: &indexmap::IndexMap<String, f64>) -> Vec<f64> {
    c.values().copied().collect()
}

#[test]
fn clique_eigenvector_is_the_perron_vector_on_bipartite_graphs() {
    // Path 0-1-2: Perron vector (1, √2, 1) / (2 + √2). Power iteration
    // oscillates here; ARPACK's largest magnitude can return the −√2 vector.
    let c = clique_eigenvector_centrality(&build(&[&["0", "1"], &["1", "2"]]), 1e-12, 1000);
    let s2 = 2f64.sqrt();
    let want = [1.0 / (2.0 + s2), s2 / (2.0 + s2), 1.0 / (2.0 + s2)];
    for (g, w) in values(&c).iter().zip(want) {
        assert!((g - w).abs() < 1e-12, "{g} vs {w}");
    }
    // Star with 3 leaves: centre √3 times a leaf.
    let c = clique_eigenvector_centrality(
        &build(&[&["0", "1"], &["0", "2"], &["0", "3"]]),
        1e-12,
        1000,
    );
    assert!((c["0"] / c["1"] - 3f64.sqrt()).abs() < 1e-10);
    // A single node scores 1.
    let c = clique_eigenvector_centrality(&build(&[&["0"]]), 1e-6, 1000);
    assert_eq!(c["0"], 1.0);
}

#[test]
fn h_eigenvector_on_sunflowers() {
    // ratio core / petal node = petals^(1/size)
    for (petals, size) in [(3usize, 5usize), (5, 7)] {
        let h = sunflower(petals, size);
        let c = h_eigenvector_centrality(&h, None, 1000, 1e-10).unwrap();
        assert!(c.converged);
        let v = values(&c.scores);
        let want = (petals as f64).powf(1.0 / size as f64);
        for petal in &v[1..] {
            assert!(
                (v[0] / petal - want).abs() < 1e-6,
                "{} vs {want}",
                v[0] / petal
            );
        }
        assert!((v.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }
}

#[test]
fn h_eigenvector_solves_the_eigen_equation_on_a_nonuniform_hypergraph() {
    let h = build(&[&["1", "2"], &["2", "3", "4"], &["4", "5"], &["1", "5", "6"]]);
    let c =
        h_eigenvector_centrality(&h, Some(&[0.3, 0.1, 0.2, 0.1, 0.2, 0.1]), 1000, 1e-12).unwrap();
    assert!(c.converged);
    let x = values(&c.scores);
    let edges = vec![vec![0, 1], vec![1, 2, 3], vec![3, 4], vec![0, 4, 5]];
    let mut memberships = vec![Vec::new(); 6];
    for (e, m) in edges.iter().enumerate() {
        for &v in m {
            memberships[v].push(e);
        }
    }
    let y = ttsv1(&memberships, &edges, 3, &x).unwrap();
    let ratios: Vec<f64> = y.iter().zip(&x).map(|(a, b)| a / (b * b)).collect();
    for r in &ratios {
        assert!((r / ratios[0] - 1.0).abs() < 1e-10, "{ratios:?}");
    }
}

#[test]
fn z_eigenvector_on_sunflowers_and_graphs() {
    // ratio core / petal node = √petals
    let h = sunflower(3, 5);
    let c = z_eigenvector_centrality(&h, 1000, 1e-10);
    assert!(c.converged);
    let v = values(&c.scores);
    for petal in &v[1..] {
        assert!((v[0] / petal - 3f64.sqrt()).abs() < 1e-6);
    }
    // On a graph it is the eigenvector centrality: path on 4 nodes is
    // (1, φ, φ, 1) normalized, a bipartite case.
    let c = z_eigenvector_centrality(
        &build(&[&["0", "1"], &["1", "2"], &["2", "3"]]),
        1000,
        1e-12,
    );
    assert!(c.converged);
    let phi = (1.0 + 5f64.sqrt()) / 2.0;
    let v = values(&c.scores);
    assert!((v[1] / v[0] - phi).abs() < 1e-8, "{v:?}");
}

#[test]
fn uniform_h_eigenvector_on_sunflowers_and_singletons() {
    let h = sunflower(3, 5);
    let c = uniform_h_eigenvector_centrality(&h, None, 1000, 1e-12).unwrap();
    assert!(c.converged);
    let v = values(&c.scores);
    for petal in &v[1..] {
        assert!((v[0] / petal - 3f64.powf(0.2)).abs() < 1e-6);
    }
    // Singleton edges leave the triangle's result alone.
    let tri = build(&[&["0", "1"], &["1", "2"], &["0", "2"]]);
    let with = build(&[&["0"], &["0", "1"], &["1", "2"], &["0", "2"]]);
    let a = uniform_h_eigenvector_centrality(&tri, Some(&[0.2, 0.3, 0.5]), 1000, 1e-12).unwrap();
    let b = uniform_h_eigenvector_centrality(&with, Some(&[0.2, 0.3, 0.5]), 1000, 1e-12).unwrap();
    assert_eq!(a.scores, b.scores);
    assert_eq!(
        uniform_h_eigenvector_centrality(&build(&[&["0", "1"], &["1", "2", "3"]]), None, 10, 1e-6),
        Err(CentralityError::NotUniform)
    );
    // max_iter = 0 returns the normalized start, unconverged.
    let c = uniform_h_eigenvector_centrality(&tri, Some(&[1.0, 1.0, 2.0]), 0, 1e-6).unwrap();
    assert!(!c.converged);
    assert_eq!(values(&c.scores), vec![0.25, 0.25, 0.5]);
}

#[test]
fn node_edge_centrality_basics() {
    let c = node_edge_centrality(&build(&[&["0", "1", "2", "3", "4"]]), 100, 1e-6);
    assert!(c.converged);
    for v in c.nodes.values() {
        assert!((v - 0.2).abs() < 1e-12);
    }
    assert_eq!(values(&c.edges), vec![1.0]);
    let c = node_edge_centrality(&build(&[&["0", "1"], &["1", "2"]]), 100, 1e-6);
    let e = values(&c.edges);
    assert!((e[0] - e[1]).abs() < 1e-12);
    // disconnected: NaN everywhere
    let c = node_edge_centrality(&build(&[&["0", "1"], &["2", "3"]]), 100, 1e-6);
    assert!(c.nodes.values().chain(c.edges.values()).all(|v| v.is_nan()));
    // a failing function's error comes back
    let fail = |_: &[f64]| Err::<Vec<f64>, &str>("boom");
    let ok = |v: &[f64]| Ok::<Vec<f64>, &str>(v.to_vec());
    let r = node_edge_centrality_with(&build(&[&["0", "1"]]), ok, fail, ok, ok, 10, 1e-6);
    assert_eq!(r.unwrap_err(), "boom");
}

#[test]
fn line_vector_centrality_counts_every_edge_and_takes_any_ids() {
    // Line graph of {a,b},{a,b},{b,c} is a triangle: every edge 1/√3.
    let c = line_vector_centrality(&build(&[&["a", "b"], &["a", "b"], &["b", "c"]])).unwrap();
    let x = 1.0 / 3f64.sqrt();
    assert!((c["a"][0] - 2.0 * x / 2.0).abs() < 1e-12);
    assert!((c["b"][0] - 3.0 * x / 2.0).abs() < 1e-12);
    assert!((c["c"][0] - x / 2.0).abs() < 1e-12);
    // sizes 2..=3, one entry each
    let c = line_vector_centrality(&build(&[&["x", "y"], &["y", "z", "w"]])).unwrap();
    assert_eq!(c["x"].len(), 2);
    assert_eq!(c["x"][1], 0.0);
    assert_eq!(
        line_vector_centrality(&build(&[&["0", "1"], &["2", "3"]])),
        Err(CentralityError::Disconnected)
    );
    let mut lone: Hypergraph = Hypergraph::new();
    lone.add_node("only", serde_json::Value::Null);
    assert_eq!(
        line_vector_centrality(&lone).unwrap()["only"],
        Vec::<f64>::new()
    );
}

#[test]
fn single_node_networks_score_one() {
    let h = build(&[&["0"]]);
    assert_eq!(
        values(&h_eigenvector_centrality(&h, None, 10, 1e-6).unwrap().scores),
        vec![1.0]
    );
    assert_eq!(
        values(&z_eigenvector_centrality(&h, 10, 1e-6).scores),
        vec![1.0]
    );
    let mut lone: Hypergraph = Hypergraph::new();
    lone.add_node("0", serde_json::Value::Null);
    assert_eq!(
        values(
            &h_eigenvector_centrality(&lone, None, 10, 1e-6)
                .unwrap()
                .scores
        ),
        vec![1.0]
    );
    assert_eq!(
        uniform_h_eigenvector_centrality(&lone, None, 10, 1e-6),
        Err(CentralityError::NotUniform)
    );
}

#[test]
fn adjacency_tensor_of_mixed_orders() {
    let h = build(&[&["1", "2", "3"], &["3", "4"], &["5"]]);
    let (b, ids) = adjacency_tensor(&h, 2, true).unwrap();
    assert_eq!(ids, vec!["1", "2", "3", "4", "5"]);
    assert_eq!(b.shape(), &[5, 5, 5]);
    assert!((b.sum() - 3.0).abs() < 1e-12); // 6 orderings of 1/2! each
    assert_eq!(b[[0, 1, 2]], 0.5);
    assert_eq!(b[[2, 1, 0]], 0.5);
    assert_eq!(b[[0, 0, 0]], 0.0);
    let (b, _) = adjacency_tensor(&h, 1, false).unwrap();
    assert_eq!(b.sum(), 2.0);
    let (b, _) = adjacency_tensor(&h, 0, true).unwrap();
    assert_eq!(
        b.to_owned().into_raw_vec_and_offset().0,
        vec![0.0, 0.0, 0.0, 0.0, 1.0]
    );
    let (b, ids) = adjacency_tensor(&h, 3, true).unwrap();
    assert_eq!(b.sum(), 0.0);
    assert_eq!(ids.len(), 5);
    assert_eq!(adjacency_tensor_entries(&h, 2).0.len(), 6);
    let mut big: Hypergraph = Hypergraph::new();
    for i in 0..100_000 {
        big.add_node(&i.to_string(), serde_json::Value::Null);
    }
    assert!(adjacency_tensor(&big, 5, true).is_err());
}
