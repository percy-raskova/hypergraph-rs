//! Where a new body first appears. Nothing here is random.

use hypergraph_rs::geometry::Point;

use crate::forces::DIRECTIONS;

/// The `k`th point of a spiral round `centre`: sixteen directions, a ring further out every
/// sixteen points, each ring turned half a step from the last so rings do not line up.
#[must_use]
pub fn spiral(centre: Point, k: usize, step: f64) -> Point {
    let ring = k / DIRECTIONS.len();
    let turn = if ring % 2 == 1 { 1 } else { 0 };
    let index = (k * 7 + turn) % DIRECTIONS.len();
    let (ux, uy) = DIRECTIONS[index];
    let r = step * (1.0 + ring as f64) * (0.6 + 0.4 * ((k % 3) as f64));
    (centre.0 + r * f64::from(ux), centre.1 + r * f64::from(uy))
}

/// The weighted mean of `points`, or `None` when the weights sum to zero.
#[must_use]
pub fn mean(points: &[(Point, f64)]) -> Option<Point> {
    let (mut w, mut x, mut y) = (0.0, 0.0, 0.0);
    for &((px, py), pw) in points {
        w += pw;
        x += pw * px;
        y += pw * py;
    }
    (w > 0.0).then(|| (x / w, y / w))
}
