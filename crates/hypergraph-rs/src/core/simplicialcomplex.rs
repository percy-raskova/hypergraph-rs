//! The simplicial complex data structure.
//!
//! A `SimplicialComplex` composes a [`Hypergraph`] and enforces closure under
//! faces: adding a simplex also adds every missing subface of size >= 2. A
//! lazily-computed [`FaceLattice`] caches the immediate-face relation; it is
//! invalidated on every mutation. XGI parity: `xgi.SimplicialComplex`
//! (simplicialcomplex.py).
//!
//! The free functions of this module ([`add_simplex`], [`close`],
//! [`remove_simplex_id`] and the rest) are the operations a complex is built
//! from, applied to a plain [`Hypergraph`]: each keeps a hypergraph that is
//! closed under faces closed. `SimplicialComplex` calls them on the hypergraph
//! it holds. They are public for the Python bindings, whose `SimplicialComplex`
//! is a subclass of `Hypergraph`, as in XGI, and so holds a plain hypergraph.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use super::error::SimplexError;
use super::hypergraph::Hypergraph;

/// The cached immediate-face relation: each simplex id maps to the ids of the
/// codimension-1 simplices present in the complex that are its faces.
#[derive(Debug, Clone, Default)]
pub struct FaceLattice {
    /// simplex id -> ids of its codim-1 faces present in the complex.
    pub immediate_faces: BTreeMap<String, Vec<String>>,
}

/// A simplicial complex (undirected, closed under faces).
pub struct SimplicialComplex<N = serde_json::Value, E = serde_json::Value, M = serde_json::Value> {
    inner: Hypergraph<N, E, M>,
    face_lattice: OnceCell<FaceLattice>,
}

/// Deduplicate a Vec of ids into a sorted set-vector (deterministic order).
fn as_sorted_set(items: &[String]) -> Vec<String> {
    let set: BTreeSet<String> = items.iter().cloned().collect();
    set.into_iter().collect()
}

/// `items` without repeats, each kept where it first appears.
fn unique_in_order(items: &[String]) -> Vec<String> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    items
        .iter()
        .filter(|i| seen.insert(i.as_str()))
        .cloned()
        .collect()
}

/// The faces of the simplex `members` that a complex holds besides the
/// simplex itself: its subsets of sizes from `len - 1` down to 2 (never
/// singletons), each size in the lexicographic order of the positions of
/// `members`. A repeated member counts once. XGI parity: `_subfaces`
/// (simplicialcomplex.py:334-361), which enumerates them in this order.
pub fn subfaces(members: &[String]) -> Vec<Vec<String>> {
    let set = unique_in_order(members);
    let k = set.len();
    let mut out: Vec<Vec<String>> = Vec::new();
    // sizes k-1, k-2, ..., 2
    let mut size = k.saturating_sub(1);
    while size >= 2 {
        combinations(&set, size, &mut out);
        size -= 1;
    }
    out
}

/// The faces of the simplex `members` of sizes from 2 up to `max_size`
/// (capped at `len - 1`), each size in the lexicographic order of the
/// positions of `members`; a repeated member counts once. This is what
/// `add_simplices_from(..., max_order=k)` adds for a simplex it drops, with
/// `max_size = k + 1`. XGI enumerates the same sizes in the same order
/// (`powerset(members, include_singletons=False)`) but up to `len - 1`
/// whatever `k` is (D44).
pub fn faces_up_to(members: &[String], max_size: usize) -> Vec<Vec<String>> {
    let set = unique_in_order(members);
    let top = max_size.min(set.len().saturating_sub(1));
    let mut out: Vec<Vec<String>> = Vec::new();
    for size in 2..=top {
        combinations(&set, size, &mut out);
    }
    out
}

/// Push every `choose`-sized combination of `set` into `out`, in the
/// lexicographic order of positions, each keeping the order of `set`. Bounded by `total = n_choose_k(set.len(), choose)`,
/// computed BEFORE the loop (Power-of-10 rule 2 — 2026-07-19 preflight
/// correction, defect P2-D2: the prior `loop { ... }` form terminated via an
/// internal `return` after C(n,k) iterations, which is provably-but-not
/// *statically* bounded; this form gives a checkable `for` bound instead).
fn combinations(set: &[String], choose: usize, out: &mut Vec<Vec<String>>) {
    let n = set.len();
    if choose == 0 || choose > n {
        return;
    }
    let total = n_choose_k(n, choose);
    // index-based lexicographic combinations; bounded by n choose k.
    let mut idx: Vec<usize> = (0..choose).collect();
    for _ in 0..total {
        out.push(idx.iter().map(|&i| set[i].clone()).collect());
        // Advance to the next combination: find the rightmost index that can
        // still be incremented (bounded by `choose`, known before this
        // sub-loop starts).
        let mut pivot: Option<usize> = None;
        for i in (0..choose).rev() {
            if idx[i] != i + n - choose {
                pivot = Some(i);
                break;
            }
        }
        let i = match pivot {
            Some(i) => i,
            None => return, // exhausted (the final combination was just pushed)
        };
        idx[i] += 1;
        for j in (i + 1)..choose {
            idx[j] = idx[j - 1] + 1;
        }
    }
}

/// `n` choose `k`, via the multiplicative formula (no factorials — this
/// crate's `n` is always small, but the formula avoids any needless overflow
/// risk regardless).
fn n_choose_k(n: usize, k: usize) -> usize {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut result: usize = 1;
    for i in 0..k {
        result = result * (n - i) / (i + 1);
    }
    result
}

/// Whether `h` has an edge whose member set is exactly `members`, by
/// members, not id. XGI parity: `S.has_simplex(simplex)`
/// (simplicialcomplex.py:790-813).
pub fn has_simplex<N, E, M>(h: &Hypergraph<N, E, M>, members: &[String]) -> bool {
    let want: BTreeSet<&str> = members.iter().map(String::as_str).collect();
    h.edge_ids().iter().any(|e| {
        let got = h.members(e).unwrap_or_default();
        got.len() == want.len() && got.iter().all(|m| want.contains(m.as_str()))
    })
}

/// Add the simplex `members` to `h` and then every missing subface of two or
/// more nodes, in the order of [`subfaces`], without attributes and with the
/// next free ids. Returns the ids added, the simplex's first; empty when the call
/// is a no-op: a simplex with these members is already in `h`, or `idx` is
/// taken. The members are stored in the order given, a repeat dropped; the
/// faces are numbered in that order too, so the same simplex given in another
/// order can number its faces differently. [`SimplicialComplex::add_simplex`]
/// sorts the members first, so its numbering does not depend on the order.
/// XGI parity: `S.add_simplex(members, idx, **attr)`
/// (simplicialcomplex.py:256-338), except that XGI puts the faces through a
/// Python `set` first, so its order follows their hashes; the Python bindings
/// hand the faces over in that order.
pub fn add_simplex<N, E, M>(
    h: &mut Hypergraph<N, E, M>,
    members: Vec<String>,
    idx: Option<String>,
    attrs: E,
) -> Vec<String>
where
    N: Default,
    E: Default,
    M: Default + Clone,
{
    let faces = subfaces(&members);
    let mut added = add_simplex_without_faces(h, members, idx, attrs);
    if !added.is_empty() {
        added.extend(add_faces(h, faces));
    }
    added
}

/// Add only the simplex `members`, none of its subfaces: `h` is not closed
/// until they are added, by [`add_faces`] with its [`subfaces`] or by
/// [`close`]. XGI's `add_simplices_from` adds every simplex of its input this
/// way first and their faces after, which numbers the simplices given before
/// any face. Returns the id added, or nothing for a no-op, by the rules of
/// [`add_simplex`]; the members are stored in the order given, a repeat
/// dropped.
pub fn add_simplex_without_faces<N, E, M>(
    h: &mut Hypergraph<N, E, M>,
    members: Vec<String>,
    idx: Option<String>,
    attrs: E,
) -> Vec<String>
where
    N: Default,
    E: Default,
    M: Default + Clone,
{
    let set = unique_in_order(&members);
    // D1: XGI's docstring claims empty simplices cannot be added; the
    // runtime CREATES one. A repeat empty add is a no-op via the
    // has_simplex check below (an empty set is a member of itself).
    if has_simplex(h, &set) {
        return Vec::new();
    }
    if let Some(id) = &idx {
        if h.has_edge(id) {
            return Vec::new(); // duplicate idx -> no-op (XGI warns+returns)
        }
    }
    // `add_edge` accepts an empty member list as it accepts any other (the
    // documentation-defect fix on `Hypergraph::add_empty_edge`, D1).
    h.add_edge(set, idx, attrs).into_iter().collect()
}

/// Add each of `faces` in turn, unless it is empty or its member set is
/// already in `h` (a repeat in `faces` included), without attributes and with
/// the next free ids, which it returns in the order added. A face's members
/// are stored in the order given, a repeat dropped. The faces of the simplices
/// that [`add_simplex_without_faces`] added are [`subfaces`] of each, in turn;
/// XGI's `add_simplices_from` collects the same list and adds it after its
/// loop, through a Python `set` whose order follows the hashes; the Python
/// bindings hand the faces over in that order.
pub fn add_faces<N, E, M>(
    h: &mut Hypergraph<N, E, M>,
    faces: impl IntoIterator<Item = Vec<String>>,
) -> Vec<String>
where
    N: Default,
    E: Default,
    M: Default + Clone,
{
    // The member sets of `h`, kept current as faces are added: one pass over
    // the edges instead of one per face.
    let mut present: std::collections::HashSet<BTreeSet<String>> = h
        .edge_ids()
        .iter()
        .filter_map(|e| h.members(e))
        .map(|m| m.into_iter().collect())
        .collect();
    let mut added = Vec::new();
    for face in faces {
        let face = unique_in_order(&face);
        if face.is_empty() {
            continue;
        }
        let key: BTreeSet<String> = face.iter().cloned().collect();
        if present.contains(&key) {
            continue;
        }
        if let Ok(id) = h.add_edge(face, None, E::default()) {
            present.insert(key);
            added.push(id);
        }
    }
    added
}

/// Add every missing subface of size >= 2 of every edge of `h`: the
/// [`subfaces`] of each edge, the edges in id order, without attributes and
/// with the next free ids, which it returns in the order added. XGI parity:
/// `S.close()` (simplicialcomplex.py:645-669), which goes through the edges in
/// the same order and adds each one's `_subfaces` in order, the members in
/// the iteration order of its frozenset.
pub fn close<N, E, M>(h: &mut Hypergraph<N, E, M>) -> Vec<String>
where
    N: Default,
    E: Default,
    M: Default + Clone,
{
    let faces: Vec<Vec<String>> = h
        .edge_ids()
        .iter()
        .filter_map(|e| h.members(e))
        .flat_map(|members| subfaces(&members))
        .collect();
    add_faces(h, faces)
}

/// Remove the edge `idx` of `h` and every edge whose member set strictly
/// contains its own (its supfaces), which keeps a closed hypergraph closed.
/// Returns the ids removed, the supfaces in id order and `idx` last. XGI
/// parity: `S.remove_simplex_id(idx)` (simplicialcomplex.py:733-763).
pub fn remove_simplex_id<N, E, M>(
    h: &mut Hypergraph<N, E, M>,
    idx: &str,
) -> Result<Vec<String>, SimplexError> {
    let Some(target) = h.members(idx) else {
        return Err(SimplexError::NotFound {
            idx: idx.to_string(),
        });
    };
    let target: BTreeSet<String> = target.into_iter().collect();
    let mut removed: Vec<String> = h
        .edge_ids()
        .into_iter()
        .filter(|e| {
            let m = h.members(e).unwrap_or_default();
            m.len() > target.len() && target.iter().all(|t| m.contains(t))
        })
        .collect();
    for s in &removed {
        let _ = h.remove_edge(s);
    }
    let _ = h.remove_edge(idx);
    removed.push(idx.to_string());
    Ok(removed)
}

/// Remove several edges of `h` by id, each with its supfaces; an id that is
/// not (or no longer) in `h` is skipped. Returns every id removed.
pub fn remove_simplex_ids_from<N, E, M>(
    h: &mut Hypergraph<N, E, M>,
    ids: &[String],
) -> Vec<String> {
    let mut removed = Vec::new();
    for idx in ids {
        // A supface removal earlier may already have removed this id.
        if let Ok(mut r) = remove_simplex_id(h, idx) {
            removed.append(&mut r);
        }
    }
    removed
}

impl<N, E, M> Default for SimplicialComplex<N, E, M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<N, E, M> SimplicialComplex<N, E, M> {
    /// Create an empty simplicial complex.
    pub fn new() -> Self {
        Self {
            inner: Hypergraph::new(),
            face_lattice: OnceCell::new(),
        }
    }

    /// The id the next simplex added without an explicit id will get.
    /// XGI parity: `S._edge_uid`.
    pub fn next_edge_id(&self) -> u64 {
        self.inner.next_edge_id()
    }

    /// Raise the counter past `idx` (see [`Hypergraph::update_uid_counter`]).
    pub fn update_uid_counter(&mut self, idx: u64) {
        self.inner.update_uid_counter(idx);
    }

    /// Rebuild a complex from its nodes and its simplices in id order, as
    /// `node_ids()` and `edge_ids()` list them, adding no face: every subface
    /// of size >= 2 of each simplex must be in the list. The first simplex
    /// with a face missing gives `SimplexError::NotClosed { idx }`.
    ///
    /// An entry is skipped, and the first one kept, when its id is already
    /// taken or when its member set is already in the complex: the two cases
    /// in which `add_simplex` is a no-op. No complex built by `add_simplex`
    /// can list such an entry, so a state pickled from a real complex never
    /// loses one here; only a hand-made list can. Each simplex keeps its
    /// members in the order given, a repeat dropped.
    pub fn from_closed_simplices(
        nodes: Vec<(String, N)>,
        simplices: Vec<(String, Vec<String>, E)>,
    ) -> Result<Self, SimplexError>
    where
        N: Default,
        E: Default,
        M: Default + Clone,
    {
        let present: BTreeSet<Vec<String>> = simplices
            .iter()
            .map(|(_, members, _)| as_sorted_set(members))
            .collect();
        for (id, members, _) in &simplices {
            let set = as_sorted_set(members);
            if subfaces(&set)
                .iter()
                .any(|face| !face.is_empty() && !present.contains(face))
            {
                return Err(SimplexError::NotClosed { idx: id.clone() });
            }
        }
        let mut complex = Self::new();
        complex.add_nodes_from(nodes);
        let mut added: std::collections::HashSet<Vec<String>> = std::collections::HashSet::new();
        for (id, members, attrs) in simplices {
            let set = as_sorted_set(&members);
            if added.contains(&set) || complex.inner.has_edge(&id) {
                continue;
            }
            added.insert(set);
            complex
                .inner
                .add_edge(unique_in_order(&members), Some(id), attrs)
                .expect("the id was checked free just above");
        }
        Ok(complex)
    }

    /// Number of nodes. XGI parity: `S.num_nodes`.
    pub fn num_nodes(&self) -> usize {
        self.inner.num_nodes()
    }

    /// Number of simplices. XGI parity: `S.num_edges`.
    pub fn num_edges(&self) -> usize {
        self.inner.num_edges()
    }

    /// Whether a node exists.
    pub fn has_node(&self, node_id: &str) -> bool {
        self.inner.has_node(node_id)
    }

    /// Whether a simplex id exists.
    pub fn has_edge(&self, edge_id: &str) -> bool {
        self.inner.has_edge(edge_id)
    }

    /// The members of a simplex (by id).
    pub fn members(&self, edge_id: &str) -> Option<Vec<String>> {
        self.inner.members(edge_id)
    }

    /// A node's attributes.
    pub fn node_attrs(&self, node_id: &str) -> Option<&N> {
        self.inner.node_attrs(node_id)
    }

    /// A simplex's attributes.
    pub fn edge_attrs(&self, edge_id: &str) -> Option<&E> {
        self.inner.edge_attrs(edge_id)
    }

    /// All node ids (insertion order).
    pub fn node_ids(&self) -> Vec<String> {
        self.inner.node_ids()
    }

    /// Add a node (no simplices). XGI parity: `S.add_node(id, **attr)`.
    /// (Phase 4 Task 9 addition: the generator `random_simplicial_complex`
    /// must add all `N` nodes up front regardless of which simplices are
    /// sampled — XGI's own generator does `S.add_nodes_from(nodes)` before
    /// `S.add_simplices_from(simplices)`. This method was not part of the
    /// Phase-2 surface the Task-9 plan text assumed; it mirrors
    /// `Hypergraph::add_node` exactly and required no other change.)
    pub fn add_node(&mut self, node_id: &str, attrs: N) -> bool {
        self.invalidate();
        self.inner.add_node(node_id, attrs)
    }

    /// Add many nodes (no simplices). XGI parity: `S.add_nodes_from(nbunch)`.
    pub fn add_nodes_from(&mut self, nodes: impl IntoIterator<Item = (String, N)>) {
        for (node_id, attrs) in nodes {
            self.add_node(&node_id, attrs);
        }
    }

    /// All simplex ids (insertion order).
    pub fn edge_ids(&self) -> Vec<String> {
        self.inner.edge_ids()
    }

    /// The ids of the simplices a node is a member of, in insertion order. XGI parity:
    /// `S.nodes.memberships(n)`.
    pub fn memberships(&self, node_id: &str) -> Option<Vec<String>> {
        self.inner.memberships(node_id)
    }

    /// Node ids with the same simplex-membership set, grouped over the whole complex: groups of two
    /// or more, in order of first occurrence. XGI parity: `S.nodes.duplicate_groups()`.
    pub fn node_duplicate_groups(&self) -> Vec<Vec<String>> {
        self.inner.nodes().duplicate_groups()
    }

    /// Simplex ids with the same member set, grouped over the whole complex (empty for a valid
    /// complex). XGI parity: `S.edges.duplicate_groups()`.
    pub fn edge_duplicate_groups(&self) -> Vec<Vec<String>> {
        self.inner.edges().duplicate_groups()
    }

    /// Whether a simplex with exactly these members is present (by member-set,
    /// not id). XGI parity: `S.has_simplex(simplex)` (simplicialcomplex.py:790-813).
    pub fn has_simplex(&self, members: &[String]) -> bool {
        has_simplex(&self.inner, members)
    }

    /// Add a simplex and all its missing subfaces (size >= 2). XGI parity:
    /// `S.add_simplex(members, idx, **attr)` (simplicialcomplex.py:256-338).
    /// Duplicate members or a duplicate `idx` are silent no-ops (deviation #5).
    /// The members are sorted first, so the simplex and its faces are stored
    /// sorted and the faces numbered in an order that does not depend on the
    /// order the members were given in. See the free function
    /// [`add_simplex`], which keeps the order given and reports the ids added.
    pub fn add_simplex(
        &mut self,
        members: Vec<String>,
        idx: Option<String>,
        attrs: E,
    ) -> Result<(), SimplexError>
    where
        N: Default,
        E: Default,
        M: Default + Clone,
    {
        if !add_simplex(&mut self.inner, as_sorted_set(&members), idx, attrs).is_empty() {
            self.invalidate();
        }
        Ok(())
    }

    /// Add only the top simplex, its members sorted, leaving its subfaces out: the complex is
    /// not closed until [`close`](Self::close) runs. See the free function
    /// [`add_simplex_without_faces`].
    pub fn add_simplex_without_faces(
        &mut self,
        members: Vec<String>,
        idx: Option<String>,
        attrs: E,
    ) -> Result<(), SimplexError>
    where
        N: Default,
        E: Default,
        M: Default + Clone,
    {
        if !add_simplex_without_faces(&mut self.inner, as_sorted_set(&members), idx, attrs)
            .is_empty()
        {
            self.invalidate();
        }
        Ok(())
    }

    /// `add_edge` is not available on a simplicial complex.
    /// XGI parity: raises XGIError (simplicialcomplex.py:135-139).
    pub fn add_edge(
        &mut self,
        _members: Vec<String>,
        _idx: Option<String>,
        _attrs: E,
    ) -> Result<(), SimplexError> {
        Err(SimplexError::NotAvailable {
            method: "add_edge".to_string(),
            alternative: "add_simplex".to_string(),
        })
    }

    /// `remove_edge` is not available on a simplicial complex.
    /// XGI parity: raises XGIError (simplicialcomplex.py:153-157).
    pub fn remove_edge(&mut self, _edge_id: &str) -> Result<(), SimplexError> {
        Err(SimplexError::NotAvailable {
            method: "remove_edge".to_string(),
            alternative: "remove_simplex_id".to_string(),
        })
    }

    /// The lazily-computed face lattice (immediate-face relation), rebuilt on
    /// first access after a mutation.
    pub fn face_lattice(&self) -> &FaceLattice {
        self.face_lattice
            .get_or_init(|| self.compute_face_lattice())
    }

    fn compute_face_lattice(&self) -> FaceLattice {
        // Precompute each simplex's member-set.
        let sets: Vec<(String, BTreeSet<String>)> = self
            .inner
            .edge_ids()
            .into_iter()
            .map(|e| {
                let s: BTreeSet<String> = self
                    .inner
                    .members(&e)
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
                (e, s)
            })
            .collect();
        let mut immediate_faces: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (eid, me) in &sets {
            let faces: Vec<String> = sets
                .iter()
                .filter(|(fid, mf)| fid != eid && mf.len() + 1 == me.len() && mf.is_subset(me))
                .map(|(fid, _)| fid.clone())
                .collect();
            immediate_faces.insert(eid.clone(), faces);
        }
        FaceLattice { immediate_faces }
    }

    /// Invalidate the cached face lattice (called after any mutation).
    fn invalidate(&mut self) {
        self.face_lattice = OnceCell::new();
    }

    /// Add many simplices, each with its members sorted, and then their
    /// missing subfaces: the simplices given are numbered before any face, as
    /// in XGI. XGI parity: `S.add_simplices_from(ebunch)` — 3-tuple form
    /// (simplicialcomplex.py:373-636); XGI orders the faces by their hashes,
    /// this by [`subfaces`] of each simplex in turn.
    pub fn add_simplices_from(&mut self, simplices: Vec<(Vec<String>, Option<String>, E)>)
    where
        N: Default,
        E: Default,
        M: Default + Clone,
    {
        let mut faces = Vec::new();
        let mut changed = false;
        for (members, idx, attrs) in simplices {
            let set = as_sorted_set(&members);
            if !add_simplex_without_faces(&mut self.inner, set.clone(), idx, attrs).is_empty() {
                changed = true;
                faces.extend(subfaces(&set));
            }
        }
        changed |= !add_faces(&mut self.inner, faces).is_empty();
        if changed {
            self.invalidate();
        }
    }

    /// Add all missing subfaces of every existing simplex.
    /// XGI parity: `S.close()` (simplicialcomplex.py:645-669).
    pub fn close(&mut self)
    where
        N: Default,
        E: Default,
        M: Default + Clone,
    {
        if !close(&mut self.inner).is_empty() {
            self.invalidate();
        }
    }

    /// Remove a simplex AND every simplex that strictly contains it (its
    /// supfaces), preserving closure. XGI parity: `S.remove_simplex_id(idx)`
    /// (simplicialcomplex.py:733-763).
    pub fn remove_simplex_id(&mut self, idx: &str) -> Result<(), SimplexError> {
        remove_simplex_id(&mut self.inner, idx)?;
        self.invalidate();
        Ok(())
    }

    /// Remove several simplices by id (each with its supfaces).
    pub fn remove_simplex_ids_from(&mut self, ids: &[String]) {
        if !remove_simplex_ids_from(&mut self.inner, ids).is_empty() {
            self.invalidate();
        }
    }

    /// The hypergraph the complex holds, closed under faces.
    pub fn as_hypergraph(&self) -> &Hypergraph<N, E, M> {
        &self.inner
    }

    /// The hypergraph the complex holds, closed under faces, giving up the
    /// guarantee: nothing keeps it closed after this.
    pub fn into_hypergraph(self) -> Hypergraph<N, E, M> {
        self.inner
    }

    /// An independent deep copy (face lattice recomputed lazily).
    /// XGI parity: `S.copy()`.
    pub fn copy(&self) -> Self
    where
        N: Clone,
        E: Clone,
        M: Clone,
    {
        Self {
            inner: self.inner.copy(),
            face_lattice: OnceCell::new(),
        }
    }

    /// Freeze against modification (via the inner hypergraph's frozen guard).
    /// XGI parity: `S.freeze()`.
    pub fn freeze(&mut self) {
        self.inner.freeze();
    }

    /// Whether the complex is frozen. XGI parity: `S.is_frozen`.
    pub fn is_frozen(&self) -> bool {
        self.inner.is_frozen()
    }
}
