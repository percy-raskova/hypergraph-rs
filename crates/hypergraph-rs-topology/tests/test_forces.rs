use hypergraph_rs_topology::{mean, repulsion, spiral, RepulsionParams};

fn params() -> RepulsionParams {
    RepulsionParams {
        strength: 1.0,
        cutoff: 4.0,
        max_neighbours: 32,
        centering: 0.0,
    }
}

#[test]
fn two_bodies_push_apart_equally_and_oppositely() {
    let f = repulsion(&[(0.0, 0.0), (1.0, 0.0)], &[1.0, 1.0], &params());
    assert!(f[0].0 < 0.0 && f[1].0 > 0.0);
    assert_eq!(f[0].0, -f[1].0);
    assert_eq!((f[0].1, f[1].1), (0.0, 0.0));
    // 1/1 - 1/16
    assert!((f[1].0 - 0.9375).abs() < 1e-6);
}

#[test]
fn nothing_pushes_beyond_the_cutoff() {
    let f = repulsion(&[(0.0, 0.0), (4.0, 0.0)], &[1.0, 1.0], &params());
    assert_eq!(f, vec![(0.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn bodies_on_one_spot_are_parted_and_the_push_is_finite() {
    let f = repulsion(&[(2.0, 2.0), (2.0, 2.0)], &[1.0, 1.0], &params());
    assert!(f[0].0.is_finite() && f[0].1.is_finite());
    assert!(f[0].0.hypot(f[0].1) > 0.0);
    assert_eq!((f[0].0, f[0].1), (-f[1].0, -f[1].1));
}

#[test]
fn a_body_without_charge_neither_pushes_nor_is_pushed() {
    let f = repulsion(&[(0.0, 0.0), (1.0, 0.0)], &[1.0, 0.0], &params());
    assert_eq!(f, vec![(0.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn centering_pulls_toward_the_origin() {
    let p = RepulsionParams {
        centering: 0.5,
        ..params()
    };
    let f = repulsion(&[(10.0, -4.0)], &[1.0], &p);
    assert_eq!(f, vec![(-5.0, 2.0)]);
}

#[test]
fn the_neighbour_cap_bounds_the_work_and_the_result_repeats() {
    let points: Vec<(f32, f32)> = (0..400)
        .map(|i| ((i % 20) as f32 * 0.1, (i / 20) as f32 * 0.1))
        .collect();
    let charges = vec![1.0; points.len()];
    let p = RepulsionParams {
        max_neighbours: 8,
        ..params()
    };
    let a = repulsion(&points, &charges, &p);
    let b = repulsion(&points, &charges, &p);
    let bits = |v: &[(f32, f32)]| {
        v.iter()
            .map(|(x, y)| (x.to_bits(), y.to_bits()))
            .collect::<Vec<_>>()
    };
    assert_eq!(bits(&a), bits(&b));
    assert!(a.iter().all(|(x, y)| x.is_finite() && y.is_finite()));
}

#[test]
fn far_points_land_in_edge_cells_without_overflow() {
    let f = repulsion(&[(1e30, 1e30), (1e30, 1e30)], &[1.0, 1.0], &params());
    assert!(f.iter().all(|(x, y)| x.is_finite() && y.is_finite()));
}

#[test]
fn the_spiral_gives_distinct_points_and_the_mean_weighs() {
    let pts: Vec<(f64, f64)> = (0..64).map(|k| spiral((1.0, 1.0), k, 1.0)).collect();
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            assert!(pts[i] != pts[j], "{i} and {j} coincide");
        }
    }
    assert_eq!(
        mean(&[((0.0, 0.0), 1.0), ((4.0, 0.0), 3.0)]),
        Some((3.0, 0.0))
    );
    assert_eq!(mean(&[((0.0, 0.0), 0.0)]), None);
}
