//! A layout that is a measurement: nodes and hyperedges placed so that the distance between any two of them on the
//! plane is as close as it can be to their distance in the hypergraph.
//!
//! # What is measured
//!
//! A hypergraph is read as its incidence graph: one vertex for each node, one for each hyperedge, and one link for
//! each membership, as long as the length the caller gives that membership. The distance `d(i, j)` between two
//! vertices is the length of the shortest chain of memberships between them. The layout lowers the stress
//!
//! ```text
//! stress(x) = sum over pairs i < j joined by some chain of ( |x_i - x_j| / d(i, j) - 1 )^2
//! ```
//!
//! the sum of the squared relative errors of the drawn distances. This is Kamada and Kawai's energy (weights
//! `d^-2`) on the incidence graph. [`StressReport::rms_error`] is `sqrt(stress / pairs)`: the drawn distances miss
//! the hypergraph's by that fraction, root mean square. No two-dimensional picture of most hypergraphs has zero
//! stress; the report says how far this one is from it.
//!
//! # How it is lowered
//!
//! Stress majorization (Gansner, Koren and North, 2004), one vertex at a time in a fixed order, so no sweep raises
//! the stress. It starts from pivot classical scaling (Brandes and Pich, 2007) on at most 64 pivots, chosen
//! farthest first, nudged by about `1e-9` of the part's largest distance in a direction chosen from each vertex's
//! id, so that no two vertices start on one spot.
//! It stops when a sweep lowers the stress by no more than `tolerance` of it, or after `max_sweeps` sweeps; the
//! report says which, and gives the largest gradient left. The result is a point where the stress stops falling,
//! which need not be the lowest stress there is.
//!
//! # Parts that are not joined
//!
//! Two vertices with no chain between them have no distance, so no pair across two connected parts is in the
//! stress. Each part is laid out alone, turned so that its long axis runs along x, and the parts are set in rows,
//! the largest first, `gap` apart. The distance between two parts means nothing.
//!
//! # Determinism and cost
//!
//! Only `+ - * /`, `sqrt` and `abs` touch a float and every loop runs in a fixed order, so the same input gives the
//! same bits on every machine. Ties are broken by ids, never by the order of the input. A part of `k` vertices
//! keeps a `k * k` table of distances (`8 k^2` bytes), and each sweep costs about `1.5 k^2` square roots;
//! `max_vertices` bounds `k`.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use indexmap::IndexMap;

use super::spread::fnv1a;
use super::{GeometryError, Point, Positions};
use crate::core::hypergraph::Hypergraph;

/// The default limit on the vertices (nodes and hyperedges) of one connected part.
pub const DEFAULT_MAX_VERTICES: usize = 4096;

/// The default relative tolerance: a sweep that lowers the stress by no more than this fraction of it ends the run.
pub const DEFAULT_TOLERANCE: f64 = 1e-6;

/// The default cap on sweeps.
pub const DEFAULT_MAX_SWEEPS: u32 = 2000;

/// The most pivots the starting layout uses.
const PIVOTS: usize = 64;

/// The cap on power-iteration steps for each of the two axes of the starting layout.
const POWER_STEPS: u32 = 1000;

/// The nudge that keeps vertices off one spot at the start, as a fraction of the part's largest distance. Large
/// enough to give two vertices on one spot a direction apart, small enough to leave a straight start straight to
/// within the precision the tests ask for.
const NUDGE: f64 = 1e-9;

/// The sine and cosine of 45 degrees (a constant, so no trigonometry runs).
const H: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Sixteen unit vectors at multiples of 22.5 degrees, as literals so no trigonometry runs.
const DIRECTIONS: [Point; 16] = [
    (1.0, 0.0),
    (0.9238795325112867, 0.3826834323650898),
    (H, H),
    (0.3826834323650898, 0.9238795325112867),
    (0.0, 1.0),
    (-0.3826834323650898, 0.9238795325112867),
    (-H, H),
    (-0.9238795325112867, 0.3826834323650898),
    (-1.0, 0.0),
    (-0.9238795325112867, -0.3826834323650898),
    (-H, -H),
    (-0.3826834323650898, -0.9238795325112867),
    (0.0, -1.0),
    (0.3826834323650898, -0.9238795325112867),
    (H, -H),
    (0.9238795325112867, -0.3826834323650898),
];

/// The parameters of [`stress_layout`] and [`incidence_stress_layout`].
#[derive(Clone, Debug, PartialEq)]
pub struct StressParams {
    /// A sweep that lowers the stress by no more than this fraction of it ends the run. Above zero and below one.
    pub tolerance: f64,
    /// The most sweeps. At least 1.
    pub max_sweeps: u32,
    /// The space between two connected parts, in the units of the lengths. Finite and not negative.
    pub gap: f64,
    /// The most vertices (nodes and hyperedges) one connected part may hold. At least 1.
    pub max_vertices: usize,
}

impl StressParams {
    /// Parameters with the given `gap` and the default tolerance, sweeps and limit.
    #[must_use]
    pub fn new(gap: f64) -> Self {
        Self {
            tolerance: DEFAULT_TOLERANCE,
            max_sweeps: DEFAULT_MAX_SWEEPS,
            gap,
            max_vertices: DEFAULT_MAX_VERTICES,
        }
    }

    fn check(&self) -> Result<(), GeometryError> {
        if !(self.tolerance > 0.0 && self.tolerance < 1.0) {
            return Err(GeometryError::BadParameter {
                name: "tolerance",
                value: self.tolerance,
            });
        }
        if self.max_sweeps == 0 {
            return Err(GeometryError::BadParameter {
                name: "max_sweeps",
                value: 0.0,
            });
        }
        if !(self.gap.is_finite() && self.gap >= 0.0) {
            return Err(GeometryError::BadParameter {
                name: "gap",
                value: self.gap,
            });
        }
        if self.max_vertices == 0 {
            return Err(GeometryError::BadParameter {
                name: "max_vertices",
                value: 0.0,
            });
        }
        Ok(())
    }
}

/// How well a layout fits, and how the run that made it ended.
#[derive(Clone, Debug, PartialEq)]
pub struct StressReport {
    /// The stress of the result, summed over every connected part.
    pub stress: f64,
    /// The pairs of vertices in the stress: the pairs within each connected part.
    pub pairs: u64,
    /// `sqrt(stress / pairs)`, or zero with no pairs: the root mean square relative error of the drawn distances.
    pub rms_error: f64,
    /// The largest length of the stress gradient at any vertex, in inverse units of the lengths. Small when the run
    /// has converged.
    pub max_gradient: f64,
    /// The most sweeps any connected part took.
    pub sweeps: u32,
    /// Whether every part stopped on the tolerance rather than on `max_sweeps`.
    pub converged: bool,
    /// The count of connected parts, each lone node and each edge with no members counted as one.
    pub components: usize,
}

/// A layout: where each node and each hyperedge sits, and how well that fits.
#[derive(Clone, Debug, PartialEq)]
pub struct StressLayout {
    /// The nodes, in input order.
    pub nodes: Positions,
    /// The hyperedges, in input order.
    pub edges: Positions,
    /// The fit and the run.
    pub report: StressReport,
}

/// A vertex of the incidence graph: its kind (`0` a node, `1` an edge) and its id.
#[derive(Clone, Copy)]
struct Vertex<'a> {
    kind: u8,
    id: &'a str,
    key: u64,
}

impl<'a> Vertex<'a> {
    fn new(kind: u8, id: &'a str) -> Self {
        let mut bytes = Vec::with_capacity(id.len() + 1);
        bytes.push(kind);
        bytes.extend_from_slice(id.as_bytes());
        Self {
            kind,
            id,
            key: mix(fnv1a(&bytes)),
        }
    }

    /// The order used to break ties: the hash of kind and id, then kind and id themselves.
    fn rank(&self, other: &Self) -> Ordering {
        self.key
            .cmp(&other.key)
            .then(self.kind.cmp(&other.kind))
            .then(self.id.cmp(other.id))
    }
}

/// The finaliser of SplitMix64. FNV-1a alone leaves ids that differ in their last byte with nearly equal high bits,
/// and the starting layout reads numbers from the high bits.
fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A distance and a vertex, ordered so that a `BinaryHeap` pops the nearest, then the lowest index.
#[derive(Clone, Copy, PartialEq)]
struct Reach(f64, usize);

impl Eq for Reach {}

impl Ord for Reach {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.total_cmp(&self.0).then(other.1.cmp(&self.1))
    }
}

impl PartialOrd for Reach {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Lays out a hypergraph by stress on its incidence graph (see the module documentation).
///
/// `length` gives the length of a membership from its data; it must be finite and above zero. Nodes and edges are
/// read through `node_ids`, `edge_ids` and `members_with_data`.
///
/// # Errors
///
/// [`GeometryError::BadLength`] for a length that is not finite and above zero,
/// [`GeometryError::TooManyVertices`] for a connected part above `max_vertices`, and
/// [`GeometryError::BadParameter`] for parameters out of range.
pub fn stress_layout<N, E, M>(
    h: &Hypergraph<N, E, M>,
    length: impl Fn(&M) -> f64,
    params: &StressParams,
) -> Result<StressLayout, GeometryError> {
    let node_ids = h.node_ids();
    let edge_ids = h.edge_ids();
    let mut edges: Vec<(&str, Vec<(String, f64)>)> = Vec::with_capacity(edge_ids.len());
    for edge in &edge_ids {
        let members = h
            .members_with_data(edge)
            .ok_or_else(|| GeometryError::UnknownEdge(edge.clone()))?;
        edges.push((
            edge.as_str(),
            members.into_iter().map(|(n, m)| (n, length(m))).collect(),
        ));
    }
    let nodes: Vec<&str> = node_ids.iter().map(String::as_str).collect();
    let borrowed: Vec<(&str, Vec<(&str, f64)>)> = edges
        .iter()
        .map(|(e, ms)| (*e, ms.iter().map(|(n, l)| (n.as_str(), *l)).collect()))
        .collect();
    incidence_stress_layout(&nodes, &borrowed, params)
}

/// Lays out `nodes` and `edges` by stress on their incidence graph (see the module documentation).
///
/// Each edge is its id and its members, each member with the length of its membership.
///
/// # Errors
///
/// [`GeometryError::DuplicateId`] for a node or edge id given twice, [`GeometryError::UnknownNode`] for a member
/// that is not among `nodes`, [`GeometryError::DuplicateMember`] for a member listed twice in one edge,
/// [`GeometryError::BadLength`] for a length that is not finite and above zero,
/// [`GeometryError::TooManyVertices`] for a connected part above `max_vertices`, and
/// [`GeometryError::BadParameter`] for parameters out of range.
pub fn incidence_stress_layout(
    nodes: &[&str],
    edges: &[(&str, Vec<(&str, f64)>)],
    params: &StressParams,
) -> Result<StressLayout, GeometryError> {
    params.check()?;
    let (vertices, links) = incidence(nodes, edges)?;
    let parts = components(&links);
    for part in &parts {
        if part.len() > params.max_vertices {
            return Err(GeometryError::TooManyVertices {
                vertices: part.len(),
                limit: params.max_vertices,
            });
        }
    }

    let mut at: Vec<Point> = vec![(0.0, 0.0); vertices.len()];
    let mut report = StressReport {
        stress: 0.0,
        pairs: 0,
        rms_error: 0.0,
        max_gradient: 0.0,
        sweeps: 0,
        converged: true,
        components: parts.len(),
    };
    let mut laid: Vec<Laid> = Vec::with_capacity(parts.len());
    for part in parts {
        let one = lay_part(&part, &vertices, &links, params);
        report.stress += one.stress;
        report.pairs += one.pairs;
        report.max_gradient = report.max_gradient.max(one.max_gradient);
        report.sweeps = report.sweeps.max(one.sweeps);
        report.converged &= one.converged;
        laid.push(Laid {
            first: lowest(&part, &vertices),
            part,
            points: one.points,
        });
    }
    if report.pairs > 0 {
        report.rms_error = (report.stress / report.pairs as f64).sqrt();
    }
    pack(&mut laid, &vertices, params.gap, &mut at);

    let mut out_nodes = Positions::new();
    for (k, id) in nodes.iter().enumerate() {
        out_nodes.insert(*id, at[k]);
    }
    let mut out_edges = Positions::new();
    for (k, (id, _)) in edges.iter().enumerate() {
        out_edges.insert(*id, at[nodes.len() + k]);
    }
    Ok(StressLayout {
        nodes: out_nodes,
        edges: out_edges,
        report,
    })
}

/// The incidence graph: the vertices (nodes first, then edges) and, for each, its links `(vertex, length)` in input
/// order.
type Links = Vec<Vec<(usize, f64)>>;

fn incidence<'a>(
    nodes: &[&'a str],
    edges: &[(&'a str, Vec<(&'a str, f64)>)],
) -> Result<(Vec<Vertex<'a>>, Links), GeometryError> {
    let mut index: IndexMap<&str, usize> = IndexMap::with_capacity(nodes.len());
    for (k, id) in nodes.iter().enumerate() {
        if index.insert(id, k).is_some() {
            return Err(GeometryError::DuplicateId((*id).to_string()));
        }
    }
    let mut seen_edges: IndexMap<&str, ()> = IndexMap::with_capacity(edges.len());
    for (id, _) in edges {
        if seen_edges.insert(id, ()).is_some() {
            return Err(GeometryError::DuplicateId((*id).to_string()));
        }
    }
    let mut vertices: Vec<Vertex<'a>> = nodes.iter().map(|id| Vertex::new(0, id)).collect();
    vertices.extend(edges.iter().map(|(id, _)| Vertex::new(1, id)));
    let mut links: Links = vec![Vec::new(); vertices.len()];
    for (k, (edge, members)) in edges.iter().enumerate() {
        let e = nodes.len() + k;
        let mut members_seen: IndexMap<&str, ()> = IndexMap::with_capacity(members.len());
        for (node, len) in members {
            let Some(&n) = index.get(node) else {
                return Err(GeometryError::UnknownNode {
                    edge: (*edge).to_string(),
                    node: (*node).to_string(),
                });
            };
            if members_seen.insert(node, ()).is_some() {
                return Err(GeometryError::DuplicateMember {
                    edge: (*edge).to_string(),
                    node: (*node).to_string(),
                });
            }
            if !(len.is_finite() && *len > 0.0) {
                return Err(GeometryError::BadLength {
                    edge: (*edge).to_string(),
                    node: (*node).to_string(),
                    value: *len,
                });
            }
            links[e].push((n, *len));
            links[n].push((e, *len));
        }
    }
    Ok((vertices, links))
}

/// The connected parts, each a list of vertices in ascending order, listed by their lowest vertex.
fn components(links: &Links) -> Vec<Vec<usize>> {
    let mut part_of = vec![usize::MAX; links.len()];
    let mut parts: Vec<Vec<usize>> = Vec::new();
    for start in 0..links.len() {
        if part_of[start] != usize::MAX {
            continue;
        }
        let p = parts.len();
        let mut part = vec![start];
        part_of[start] = p;
        let mut next = 0;
        while next < part.len() {
            let v = part[next];
            next += 1;
            for &(u, _) in &links[v] {
                if part_of[u] == usize::MAX {
                    part_of[u] = p;
                    part.push(u);
                }
            }
        }
        part.sort_unstable();
        parts.push(part);
    }
    parts
}

/// The vertex of `part` that comes first in the tie-breaking order.
fn lowest(part: &[usize], vertices: &[Vertex<'_>]) -> usize {
    let mut best = part[0];
    for &v in &part[1..] {
        if vertices[v].rank(&vertices[best]) == Ordering::Less {
            best = v;
        }
    }
    best
}

/// One part laid out on its own, centred and turned, with its fit.
struct PartFit {
    points: Vec<Point>,
    stress: f64,
    pairs: u64,
    max_gradient: f64,
    sweeps: u32,
    converged: bool,
}

/// A laid-out part waiting to be packed.
struct Laid {
    part: Vec<usize>,
    first: usize,
    points: Vec<Point>,
}

fn lay_part(
    part: &[usize],
    vertices: &[Vertex<'_>],
    links: &Links,
    params: &StressParams,
) -> PartFit {
    let k = part.len();
    if k == 1 {
        return PartFit {
            points: vec![(0.0, 0.0)],
            stress: 0.0,
            pairs: 0,
            max_gradient: 0.0,
            sweeps: 0,
            converged: true,
        };
    }
    let local: Vec<Vertex<'_>> = part.iter().map(|&v| vertices[v]).collect();
    let d = distances(part, links);
    let mut x = start(&d, &local);
    let (stress, sweeps, converged) = majorize(&d, &mut x, params);
    let max_gradient = gradient(&d, &x);
    turn(&mut x, &local);
    PartFit {
        points: x,
        stress,
        pairs: (k as u64) * (k as u64 - 1) / 2,
        max_gradient,
        sweeps,
        converged,
    }
}

/// The table of shortest-chain distances within a part, `k * k`, row by row. Each pair is measured once, from its
/// lower vertex, so the table is symmetric bit for bit.
fn distances(part: &[usize], links: &Links) -> Vec<f64> {
    let k = part.len();
    let mut local = vec![usize::MAX; links.len()];
    for (i, &v) in part.iter().enumerate() {
        local[v] = i;
    }
    let mut d = vec![0.0; k * k];
    let mut best = vec![f64::INFINITY; k];
    let mut done = vec![false; k];
    let mut heap: BinaryHeap<Reach> = BinaryHeap::new();
    for s in 0..k {
        best.fill(f64::INFINITY);
        done.fill(false);
        best[s] = 0.0;
        heap.clear();
        heap.push(Reach(0.0, s));
        while let Some(Reach(dist, i)) = heap.pop() {
            if done[i] {
                continue;
            }
            done[i] = true;
            for &(u, len) in &links[part[i]] {
                let j = local[u];
                let through = dist + len;
                if through < best[j] {
                    best[j] = through;
                    heap.push(Reach(through, j));
                }
            }
        }
        for t in (s + 1)..k {
            d[s * k + t] = best[t];
            d[t * k + s] = best[t];
        }
    }
    d
}

/// A number in `[-1, 1)` from a vertex's hash.
fn signed_unit(key: u64) -> f64 {
    (key >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

/// The starting layout: pivot classical scaling, nudged off coincidences, scaled to fit the distances best.
fn start(d: &[f64], local: &[Vertex<'_>]) -> Vec<Point> {
    let k = local.len();
    let pivots = farthest_first(d, local);
    let p = pivots.len();

    // c = -1/2 (D^2 doubly centred), k rows by p columns.
    let mut c = vec![0.0; k * p];
    let mut col_mean = vec![0.0; p];
    let mut row_mean = vec![0.0; k];
    let mut grand = 0.0;
    for i in 0..k {
        for (j, &q) in pivots.iter().enumerate() {
            let v = d[i * k + q];
            let sq = v * v;
            c[i * p + j] = sq;
            col_mean[j] += sq;
            row_mean[i] += sq;
            grand += sq;
        }
    }
    for m in &mut col_mean {
        *m /= k as f64;
    }
    for m in &mut row_mean {
        *m /= p as f64;
    }
    grand /= (k * p) as f64;
    for i in 0..k {
        for j in 0..p {
            let sq = c[i * p + j];
            c[i * p + j] = -0.5 * (sq - row_mean[i] - col_mean[j] + grand);
        }
    }

    // m = c^T c, p by p.
    let mut m = vec![0.0; p * p];
    for a in 0..p {
        for b in a..p {
            let mut s = 0.0;
            for i in 0..k {
                s += c[i * p + a] * c[i * p + b];
            }
            m[a * p + b] = s;
            m[b * p + a] = s;
        }
    }
    let seed1: Vec<f64> = pivots.iter().map(|&q| signed_unit(local[q].key)).collect();
    let seed2: Vec<f64> = pivots
        .iter()
        .map(|&q| signed_unit(local[q].key.rotate_left(29)))
        .collect();
    let v1 = top_vector(&m, p, seed1, None);
    let v2 = top_vector(&m, p, seed2, Some(&v1));

    let mut x: Vec<Point> = (0..k)
        .map(|i| {
            let row = &c[i * p..(i + 1) * p];
            let mut a = 0.0;
            let mut b = 0.0;
            for j in 0..p {
                a += row[j] * v1[j];
                b += row[j] * v2[j];
            }
            (a, b)
        })
        .collect();

    // The best single scale for this shape: argmin over s of sum (s r / d - 1)^2.
    let mut num = 0.0;
    let mut den = 0.0;
    for i in 0..k {
        for j in (i + 1)..k {
            let dij = d[i * k + j];
            let r = dist(x[i], x[j]) / dij;
            num += r;
            den += r * r;
        }
    }
    let scale = if den > 0.0 { num / den } else { 1.0 };
    let mut largest = 0.0_f64;
    for v in d {
        largest = largest.max(*v);
    }
    let nudge = NUDGE * largest;
    // Each vertex moves by between half and all of `nudge`, in one of sixteen directions, both from its hash.
    for (pt, v) in x.iter_mut().zip(local) {
        let dir = DIRECTIONS[(v.key & 15) as usize];
        let amount = nudge * (0.75 + 0.25 * signed_unit(v.key.rotate_left(17)));
        pt.0 = pt.0 * scale + dir.0 * amount;
        pt.1 = pt.1 * scale + dir.1 * amount;
    }
    x
}

/// Up to [`PIVOTS`] vertices, the first lowest in tie-breaking order, each next the farthest from those chosen.
fn farthest_first(d: &[f64], local: &[Vertex<'_>]) -> Vec<usize> {
    let k = local.len();
    let p = k.min(PIVOTS);
    let mut first = 0;
    for i in 1..k {
        if local[i].rank(&local[first]) == Ordering::Less {
            first = i;
        }
    }
    let mut pivots = vec![first];
    let mut near: Vec<f64> = (0..k).map(|i| d[first * k + i]).collect();
    let mut chosen = vec![false; k];
    chosen[first] = true;
    while pivots.len() < p {
        let mut next = usize::MAX;
        for i in 0..k {
            if chosen[i] {
                continue;
            }
            if next == usize::MAX
                || near[i] > near[next]
                || (near[i] == near[next] && local[i].rank(&local[next]) == Ordering::Less)
            {
                next = i;
            }
        }
        chosen[next] = true;
        pivots.push(next);
        for i in 0..k {
            near[i] = near[i].min(d[next * k + i]);
        }
    }
    pivots
}

/// The leading eigenvector of the symmetric `p * p` matrix `m` by power iteration from `seed`, kept orthogonal to
/// `against` when given. A zero vector when the matrix has no such direction.
fn top_vector(m: &[f64], p: usize, seed: Vec<f64>, against: Option<&[f64]>) -> Vec<f64> {
    let mut v = seed;
    if let Some(a) = against {
        remove_along(&mut v, a);
    }
    if !normalize(&mut v) {
        return vec![0.0; p];
    }
    let mut w = vec![0.0; p];
    for _ in 0..POWER_STEPS {
        for a in 0..p {
            let mut s = 0.0;
            for b in 0..p {
                s += m[a * p + b] * v[b];
            }
            w[a] = s;
        }
        if let Some(a) = against {
            remove_along(&mut w, a);
        }
        if !normalize(&mut w) {
            return vec![0.0; p];
        }
        let mut change = 0.0_f64;
        for a in 0..p {
            change = change.max((w[a] - v[a]).abs());
        }
        std::mem::swap(&mut v, &mut w);
        if change <= 1e-13 {
            break;
        }
    }
    v
}

fn remove_along(v: &mut [f64], a: &[f64]) {
    let mut dot = 0.0;
    for (x, y) in v.iter().zip(a) {
        dot += x * y;
    }
    for (x, y) in v.iter_mut().zip(a) {
        *x -= dot * y;
    }
}

/// Scales `v` to length one. False when it has no length to scale.
fn normalize(v: &mut [f64]) -> bool {
    let mut sq = 0.0;
    for x in v.iter() {
        sq += x * x;
    }
    let len = sq.sqrt();
    if !len.is_finite() || len <= 1e-300 {
        return false;
    }
    for x in v.iter_mut() {
        *x /= len;
    }
    true
}

fn dist(a: Point, b: Point) -> f64 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    (dx * dx + dy * dy).sqrt()
}

/// The stress of `x` against the table `d`.
fn stress_of(d: &[f64], x: &[Point]) -> f64 {
    let k = x.len();
    let mut s = 0.0;
    for i in 0..k {
        for j in (i + 1)..k {
            let e = dist(x[i], x[j]) / d[i * k + j] - 1.0;
            s += e * e;
        }
    }
    s
}

/// Sweeps of stress majorization, one vertex at a time in index order. Returns the final stress, the sweeps run,
/// and whether the run stopped on the tolerance.
fn majorize(d: &[f64], x: &mut [Point], params: &StressParams) -> (f64, u32, bool) {
    let k = x.len();
    // The sum of the weights 1 / d^2 of each row, inverted once.
    let inv: Vec<f64> = (0..k)
        .map(|i| {
            let mut s = 0.0;
            for j in 0..k {
                if j != i {
                    let dij = d[i * k + j];
                    s += 1.0 / (dij * dij);
                }
            }
            1.0 / s
        })
        .collect();
    let mut stress = stress_of(d, x);
    let mut sweeps = 0;
    while sweeps < params.max_sweeps {
        if stress <= 0.0 {
            return (stress, sweeps, true);
        }
        for i in 0..k {
            let (xi, yi) = x[i];
            let mut sx = 0.0;
            let mut sy = 0.0;
            for j in 0..k {
                if j == i {
                    continue;
                }
                let dij = d[i * k + j];
                let w = 1.0 / (dij * dij);
                let (xj, yj) = x[j];
                let dx = xi - xj;
                let dy = yi - yj;
                let r = (dx * dx + dy * dy).sqrt();
                if r > 0.0 {
                    let f = dij / r;
                    sx += w * (xj + f * dx);
                    sy += w * (yj + f * dy);
                } else {
                    sx += w * xj;
                    sy += w * yj;
                }
            }
            x[i] = (sx * inv[i], sy * inv[i]);
        }
        sweeps += 1;
        let next = stress_of(d, x);
        let fell = stress - next;
        stress = next;
        if fell <= params.tolerance * (stress + fell) {
            return (stress, sweeps, true);
        }
    }
    (stress, sweeps, false)
}

/// The largest length of the stress gradient at any vertex.
fn gradient(d: &[f64], x: &[Point]) -> f64 {
    let k = x.len();
    let mut most = 0.0_f64;
    for i in 0..k {
        let mut gx = 0.0;
        let mut gy = 0.0;
        for j in 0..k {
            if j == i {
                continue;
            }
            let dij = d[i * k + j];
            let dx = x[i].0 - x[j].0;
            let dy = x[i].1 - x[j].1;
            let r = (dx * dx + dy * dy).sqrt();
            if r > 0.0 {
                let f = 2.0 * (r / dij - 1.0) / (dij * r);
                gx += f * dx;
                gy += f * dy;
            }
        }
        most = most.max((gx * gx + gy * gy).sqrt());
    }
    most
}

/// Centres a part on its mean and turns it so its long axis runs along x; then flips each axis, if needed, so that
/// the part's first vertex in tie-breaking order has no negative coordinate.
fn turn(x: &mut [Point], local: &[Vertex<'_>]) {
    let k = x.len() as f64;
    let mut mx = 0.0;
    let mut my = 0.0;
    for p in x.iter() {
        mx += p.0;
        my += p.1;
    }
    mx /= k;
    my /= k;
    let mut a = 0.0;
    let mut b = 0.0;
    let mut c = 0.0;
    for p in x.iter_mut() {
        p.0 -= mx;
        p.1 -= my;
        a += p.0 * p.0;
        b += p.0 * p.1;
        c += p.1 * p.1;
    }
    let (mut ex, mut ey) = if b == 0.0 {
        if a >= c {
            (1.0, 0.0)
        } else {
            (0.0, 1.0)
        }
    } else {
        let half = (a - c) / 2.0;
        let top = (a + c) / 2.0 + (half * half + b * b).sqrt();
        (top - c, b)
    };
    let len = (ex * ex + ey * ey).sqrt();
    ex /= len;
    ey /= len;
    for p in x.iter_mut() {
        let (px, py) = *p;
        *p = (ex * px + ey * py, -ey * px + ex * py);
    }
    let mut first = 0;
    for i in 1..local.len() {
        if local[i].rank(&local[first]) == Ordering::Less {
            first = i;
        }
    }
    let (fx, fy) = x[first];
    let sx = if fx < 0.0 { -1.0 } else { 1.0 };
    let sy = if fy < 0.0 { -1.0 } else { 1.0 };
    for p in x.iter_mut() {
        p.0 *= sx;
        p.1 *= sy;
    }
}

/// Sets the parts in rows, the largest first (ties by their first vertex in tie-breaking order), `gap` apart, and
/// centres the whole on the origin. Writes each vertex's place into `at`.
fn pack(laid: &mut [Laid], vertices: &[Vertex<'_>], gap: f64, at: &mut [Point]) {
    if laid.is_empty() {
        return;
    }
    laid.sort_by(|p, q| {
        q.part
            .len()
            .cmp(&p.part.len())
            .then(vertices[p.first].rank(&vertices[q.first]))
    });
    // Each part's box.
    let boxes: Vec<(f64, f64, f64, f64)> = laid
        .iter()
        .map(|l| {
            let mut b = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for p in &l.points {
                b.0 = b.0.min(p.0);
                b.1 = b.1.min(p.1);
                b.2 = b.2.max(p.0);
                b.3 = b.3.max(p.1);
            }
            b
        })
        .collect();
    let mut area = 0.0;
    let mut widest = 0.0_f64;
    for b in &boxes {
        let w = b.2 - b.0;
        let h = b.3 - b.1;
        area += (w + gap) * (h + gap);
        widest = widest.max(w);
    }
    let row_limit = widest.max(area.sqrt());
    let mut cursor = 0.0;
    let mut top = 0.0;
    let mut row_height = 0.0_f64;
    let mut placed: Vec<(f64, f64)> = Vec::with_capacity(laid.len());
    for (n, b) in boxes.iter().enumerate() {
        let w = b.2 - b.0;
        let h = b.3 - b.1;
        if n > 0 && cursor + w > row_limit {
            top -= row_height + gap;
            cursor = 0.0;
            row_height = 0.0;
        }
        // The shift that puts this box's left edge at the cursor and its top edge at the row's top.
        placed.push((cursor - b.0, top - b.3));
        cursor += w + gap;
        row_height = row_height.max(h);
    }
    let mut whole = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for (b, s) in boxes.iter().zip(&placed) {
        whole.0 = whole.0.min(b.0 + s.0);
        whole.1 = whole.1.min(b.1 + s.1);
        whole.2 = whole.2.max(b.2 + s.0);
        whole.3 = whole.3.max(b.3 + s.1);
    }
    let cx = (whole.0 + whole.2) / 2.0;
    let cy = (whole.1 + whole.3) / 2.0;
    for (l, s) in laid.iter().zip(&placed) {
        for (&v, p) in l.part.iter().zip(&l.points) {
            at[v] = (p.0 + s.0 - cx, p.1 + s.1 - cy);
        }
    }
}
