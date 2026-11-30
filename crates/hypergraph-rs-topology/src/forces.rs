//! Repulsion between bodies: the one force Rapier does not have.
//!
//! Bodies go into square cells of the side `cutoff`; each meets only the bodies of the nine
//! cells around its own, at most `max_neighbours` of them, so the cost is `n * max_neighbours`
//! and never `n * n`. Pairs are visited in index order and the hash map is only looked up,
//! never iterated, so the same input gives the same bits.

use std::collections::HashMap;

/// The parameters of [`repulsion`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepulsionParams {
    /// How hard two bodies of charge 1 push apart at distance 1.
    pub strength: f32,
    /// The distance beyond which nothing pushes. Finite and above zero.
    pub cutoff: f32,
    /// The most partners one body examines (the first ones in cell order). At least 1.
    pub max_neighbours: usize,
    /// A pull toward the origin, per unit of distance.
    pub centering: f32,
}

/// Sixteen unit vectors at multiples of 22.5 degrees, as literals so no trigonometry runs.
pub(crate) const DIRECTIONS: [(f32, f32); 16] = [
    (1.0, 0.0),
    (0.923_879_5, 0.382_683_43),
    (0.707_106_77, 0.707_106_77),
    (0.382_683_43, 0.923_879_5),
    (0.0, 1.0),
    (-0.382_683_43, 0.923_879_5),
    (-0.707_106_77, 0.707_106_77),
    (-0.923_879_5, 0.382_683_43),
    (-1.0, 0.0),
    (-0.923_879_5, -0.382_683_43),
    (-0.707_106_77, -0.707_106_77),
    (-0.382_683_43, -0.923_879_5),
    (0.0, -1.0),
    (0.382_683_43, -0.923_879_5),
    (0.707_106_77, -0.707_106_77),
    (0.923_879_5, -0.382_683_43),
];

fn cell_of(p: (f32, f32), side: f32) -> (i32, i32) {
    // `as` saturates, so a far point lands in an edge cell rather than wrapping.
    ((p.0 / side).floor() as i32, (p.1 / side).floor() as i32)
}

/// The force on each body from every other within `cutoff`, plus the pull toward the origin.
///
/// Two bodies at distance `d` push apart with `strength * qa * qb * (1/d² - 1/cutoff²)`, which
/// falls smoothly to zero at the cutoff. Below a tenth of the cutoff the distance counts as a
/// tenth, so the push stays finite. Two bodies on one spot are pushed along a direction chosen
/// from their two indices.
///
/// `points` and `charges` must have the same length; extra charges are ignored and missing
/// ones count as zero.
#[must_use]
pub fn repulsion(
    points: &[(f32, f32)],
    charges: &[f32],
    params: &RepulsionParams,
) -> Vec<(f32, f32)> {
    let n = points.len();
    let mut force: Vec<(f32, f32)> = points
        .iter()
        .map(|p| (-params.centering * p.0, -params.centering * p.1))
        .collect();
    if params.strength == 0.0 || n < 2 {
        return force;
    }
    let side = params.cutoff;
    let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, p) in points.iter().enumerate() {
        cells.entry(cell_of(*p, side)).or_default().push(i);
    }
    let cut2 = side * side;
    let floor = side * 0.1;
    let floor2 = floor * floor;
    let tail = 1.0 / cut2;
    for i in 0..n {
        let qi = charges.get(i).copied().unwrap_or(0.0);
        if qi == 0.0 {
            continue;
        }
        let (cx, cy) = cell_of(points[i], side);
        let mut seen = 0usize;
        'cells: for dy in -1..=1 {
            for dx in -1..=1 {
                let Some(list) = cells.get(&(cx.saturating_add(dx), cy.saturating_add(dy))) else {
                    continue;
                };
                for &j in list {
                    if j <= i {
                        continue;
                    }
                    if seen >= params.max_neighbours {
                        break 'cells;
                    }
                    seen += 1;
                    let qj = charges.get(j).copied().unwrap_or(0.0);
                    if qj == 0.0 {
                        continue;
                    }
                    let rx = points[i].0 - points[j].0;
                    let ry = points[i].1 - points[j].1;
                    let d2 = rx * rx + ry * ry;
                    if d2 >= cut2 {
                        continue;
                    }
                    let (ux, uy, inv2) = if d2 > 1e-12 {
                        let d = d2.sqrt();
                        (rx / d, ry / d, 1.0 / d2.max(floor2))
                    } else {
                        let k = (i.wrapping_mul(7) ^ j.wrapping_mul(13)) % DIRECTIONS.len();
                        let (ux, uy) = DIRECTIONS[k];
                        (ux, uy, 1.0 / floor2)
                    };
                    let f = params.strength * qi * qj * (inv2 - tail);
                    force[i].0 += f * ux;
                    force[i].1 += f * uy;
                    force[j].0 -= f * ux;
                    force[j].1 -= f * uy;
                }
            }
        }
    }
    force
}
