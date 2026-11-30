use hypergraph_rs_topology::{mean, rigid_fit, spiral, RigidMotion};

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

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-12 && (a.1 - b.1).abs() < 1e-12
}

#[test]
fn a_rigid_fit_undoes_a_turn_a_mirror_and_a_shift() {
    let from = [(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (-1.0, 3.0)];
    for (cos, sin, mirror) in [
        (1.0, 0.0, false),
        (0.6, 0.8, false),
        (-0.28, 0.96, true),
        (0.0, -1.0, true),
    ] {
        let m = RigidMotion {
            cos,
            sin,
            mirror,
            shift: (5.0, -2.5),
        };
        let to: Vec<(f64, f64)> = from.iter().map(|p| m.apply(*p)).collect();
        let fit = rigid_fit(&from, &to);
        for (f, t) in from.iter().zip(&to) {
            assert!(close(fit.apply(*f), *t), "{fit:?}");
        }
    }
}

#[test]
fn a_rigid_fit_keeps_every_distance() {
    let from = [(0.0, 0.0), (3.0, 0.0), (1.0, 2.0)];
    let to = [(10.0, 10.0), (10.5, 13.0), (8.0, 11.0)];
    let fit = rigid_fit(&from, &to);
    let d = |a: (f64, f64), b: (f64, f64)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    for i in 0..3 {
        for j in 0..3 {
            let before = d(from[i], from[j]);
            let after = d(fit.apply(from[i]), fit.apply(from[j]));
            assert!((before - after).abs() < 1e-12);
        }
    }
}

#[test]
fn a_rigid_fit_of_too_little_is_a_shift_or_nothing() {
    assert_eq!(rigid_fit(&[], &[]), RigidMotion::IDENTITY);
    let one = rigid_fit(&[(1.0, 1.0)], &[(4.0, -2.0)]);
    assert!(close(one.apply((1.0, 1.0)), (4.0, -2.0)));
    assert!(close(one.apply((2.0, 1.0)), (5.0, -2.0)));
}
