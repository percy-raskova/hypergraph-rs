//! Turning a new layout to face the way the last one did.
//!
//! A layout is a measurement of distances; which way it faces carries no information. So that a
//! change in the hypergraph does not spin the picture, each new layout is moved by the rigid
//! motion (a turn, maybe a mirror, and a shift) that best lays the vertices it shares with the
//! last one onto their old places. A rigid motion changes no distance, so the measurement is
//! untouched.

use hypergraph_rs::geometry::Point;

/// A turn, perhaps after a mirror in the x axis, then a shift: `p -> R(m(p)) + shift`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidMotion {
    /// The cosine of the turn.
    pub cos: f64,
    /// The sine of the turn.
    pub sin: f64,
    /// Whether `y` is negated before the turn.
    pub mirror: bool,
    /// The shift after the turn.
    pub shift: Point,
}

impl RigidMotion {
    /// The motion that moves nothing.
    pub const IDENTITY: Self = Self {
        cos: 1.0,
        sin: 0.0,
        mirror: false,
        shift: (0.0, 0.0),
    };

    /// Where `p` goes.
    #[must_use]
    pub fn apply(&self, p: Point) -> Point {
        let (x, y) = if self.mirror { (p.0, -p.1) } else { p };
        (
            self.cos * x - self.sin * y + self.shift.0,
            self.sin * x + self.cos * y + self.shift.1,
        )
    }
}

/// The rigid motion that lays `from[i]` closest to `to[i]` in the least-squares sense
/// (orthogonal Procrustes in the plane, with a mirror allowed).
///
/// With no pairs it is the identity; with one pair, or pairs that all share one point, it is
/// the shift that lays their mean on its mean. Only `+ - * /` and `sqrt` are used.
///
/// # Panics
///
/// When `from` and `to` differ in length.
#[must_use]
pub fn rigid_fit(from: &[Point], to: &[Point]) -> RigidMotion {
    assert_eq!(from.len(), to.len(), "rigid_fit takes pairs");
    if from.is_empty() {
        return RigidMotion::IDENTITY;
    }
    let n = from.len() as f64;
    let mean = |ps: &[Point]| {
        let (mut x, mut y) = (0.0, 0.0);
        for p in ps {
            x += p.0;
            y += p.1;
        }
        (x / n, y / n)
    };
    let (fm, tm) = (mean(from), mean(to));
    // For each choice of mirror: the dot and cross sums of the centred pairs. The best turn is
    // the direction of (dot, cross), and its fit grows with that vector's length.
    let sums = |mirror: bool| {
        let (mut dot, mut cross) = (0.0, 0.0);
        for (f, t) in from.iter().zip(to) {
            let fx = f.0 - fm.0;
            let fy = if mirror { -(f.1 - fm.1) } else { f.1 - fm.1 };
            let tx = t.0 - tm.0;
            let ty = t.1 - tm.1;
            dot += fx * tx + fy * ty;
            cross += fx * ty - fy * tx;
        }
        (dot, cross)
    };
    let plain = sums(false);
    let mirrored = sums(true);
    let len = |s: (f64, f64)| (s.0 * s.0 + s.1 * s.1).sqrt();
    let mirror = len(mirrored) > len(plain);
    let (dot, cross) = if mirror { mirrored } else { plain };
    let l = len((dot, cross));
    let (cos, sin) = if l > 0.0 {
        (dot / l, cross / l)
    } else {
        (1.0, 0.0)
    };
    let turned = RigidMotion {
        cos,
        sin,
        mirror,
        shift: (0.0, 0.0),
    }
    .apply(fm);
    RigidMotion {
        cos,
        sin,
        mirror,
        shift: (tm.0 - turned.0, tm.1 - turned.1),
    }
}
