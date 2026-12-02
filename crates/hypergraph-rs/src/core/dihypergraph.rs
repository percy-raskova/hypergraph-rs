//! The directed hypergraph data structure.
//!
//! Like [`Hypergraph`](super::hypergraph::Hypergraph), a `DiHypergraph` IS a
//! bipartite `StableDiGraph`, but every directed membership edge is oriented
//! Agent -> Hyperedge and carries a [`DiRole`] flag distinguishing the tail
//! (senders) from the head (receivers). XGI parity: `xgi.DiHypergraph`
//! (dihypergraph.py). Note XGI's `DiHypergraph` is NOT a subclass of
//! `Hypergraph`, and neither is this.

use rustworkx_core::petgraph::stable_graph::{EdgeIndex, NodeIndex, StableDiGraph};
use rustworkx_core::petgraph::visit::EdgeRef;
use rustworkx_core::petgraph::visit::NodeIndexable;
use rustworkx_core::petgraph::Direction;

use super::error::{EdgeError, MembershipError, NodeError};
use super::idmap::IdMap;
use super::kinds::{DiMembershipEdge, DiRole, NodeKind};
use super::views::group_by_key;
use std::collections::BTreeSet;

/// Deduplicate a Vec of ids, preserving first-seen order.
fn dedup_preserve(items: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    items
        .into_iter()
        .filter(|x| seen.insert(x.clone()))
        .collect()
}

/// The ids in `items` other than `own`, each with the number of times it occurs, in first-seen
/// order.
fn count_shared(items: impl Iterator<Item = String>, own: &str) -> Vec<(String, usize)> {
    let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut counts: Vec<(String, usize)> = Vec::new();
    for id in items.filter(|id| id != own) {
        match index.get(&id) {
            Some(&i) => counts[i].1 += 1,
            None => {
                index.insert(id.clone(), counts.len());
                counts.push((id, 1));
            }
        }
    }
    counts
}

/// The ids counted at least `s` times (at least once whatever `s` is).
fn at_least(counts: Vec<(String, usize)>, s: usize) -> Vec<String> {
    counts
        .into_iter()
        .filter(|&(_, k)| k >= s)
        .map(|(id, _)| id)
        .collect()
}

/// The ids as a set, for comparing memberships without regard to order.
fn sorted_set(ids: Vec<String>) -> BTreeSet<String> {
    ids.into_iter().collect()
}

/// A directed hypergraph. XGI parity: `xgi.DiHypergraph`.
///
/// # Type Parameters
/// - `N` — node attribute type (default `serde_json::Value`)
/// - `E` — hyperedge attribute type (default `serde_json::Value`)
/// - `M` — per-membership attribute type (default `serde_json::Value`)
pub struct DiHypergraph<N = serde_json::Value, E = serde_json::Value, M = serde_json::Value> {
    /// Bipartite substrate. All membership edges are Agent -> Hyperedge with a
    /// DiRole flag. StableDiGraph preserves insertion order under removal.
    inner: StableDiGraph<NodeKind<N, E>, DiMembershipEdge<M>>,
    agent_ids: IdMap,
    hyperedge_ids: IdMap,
    edge_uid_counter: u64,
    graph_attrs: serde_json::Map<String, serde_json::Value>,
    frozen: bool,
}

impl<N, E, M> Default for DiHypergraph<N, E, M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<N, E, M> DiHypergraph<N, E, M> {
    /// Create an empty directed hypergraph.
    pub fn new() -> Self {
        Self {
            inner: StableDiGraph::new(),
            agent_ids: IdMap::new(),
            hyperedge_ids: IdMap::new(),
            edge_uid_counter: 0,
            graph_attrs: serde_json::Map::new(),
            frozen: false,
        }
    }

    /// Number of nodes. XGI parity: `DH.num_nodes`.
    pub fn num_nodes(&self) -> usize {
        self.agent_ids.len()
    }

    /// Number of edges. XGI parity: `DH.num_edges`.
    pub fn num_edges(&self) -> usize {
        self.hyperedge_ids.len()
    }

    /// Whether a node exists. XGI parity: `n in DH`.
    pub fn has_node(&self, node_id: &str) -> bool {
        self.agent_ids.contains_key(node_id)
    }

    /// Whether an edge exists. XGI parity: `e in DH.edges`.
    pub fn has_edge(&self, edge_id: &str) -> bool {
        self.hyperedge_ids.contains_key(edge_id)
    }

    fn assert_not_frozen(&self) {
        if self.frozen {
            panic!("Frozen higher-order network can't be modified");
        }
    }

    /// Ensure an agent node exists, creating it (with `N::default()`) if absent.
    fn ensure_agent(&mut self, node_id: &str)
    where
        N: Default,
    {
        if !self.agent_ids.contains_key(node_id) {
            let idx = self.inner.add_node(NodeKind::Agent(N::default()));
            self.agent_ids.insert(node_id.to_string(), idx);
        }
    }

    /// Add a node with attributes. Returns `true` if newly created.
    /// XGI parity: `DH.add_node(node, **attr)` (dihypergraph.py:327-349).
    /// If `node_id` already exists, its stored attrs are REPLACED (XGI's
    /// binding merges the incoming dict into the existing one before
    /// calling; a generic `N` can't merge, so the core replaces and the
    /// PyO3 layer composes the merge on top — divergence D6).
    pub fn add_node(&mut self, node_id: &str, attrs: N) -> bool {
        self.assert_not_frozen();
        if let Some(idx) = self.agent_ids.get(node_id) {
            if let Some(NodeKind::Agent(existing)) = self.inner.node_weight_mut(*idx) {
                *existing = attrs;
            }
            return false;
        }
        let idx = self.inner.add_node(NodeKind::Agent(attrs));
        self.agent_ids.insert(node_id.to_string(), idx);
        true
    }

    /// Read a graph-level attribute. XGI parity: `DH["name"]`.
    pub fn graph_attr(&self, key: &str) -> Option<&serde_json::Value> {
        self.graph_attrs.get(key)
    }

    /// Set a graph-level attribute. XGI parity: `DH["name"] = value`.
    pub fn set_graph_attr(&mut self, key: &str, value: serde_json::Value) {
        self.graph_attrs.insert(key.to_string(), value);
    }

    /// Read a node's attributes. XGI parity: `DH.nodes[n]`.
    pub fn node_attrs(&self, node_id: &str) -> Option<&N> {
        let idx = self.agent_ids.get(node_id)?;
        match self.inner.node_weight(*idx)? {
            NodeKind::Agent(attrs) => Some(attrs),
            _ => None,
        }
    }

    /// Mutably access a node's attributes, in place: the node keeps its position.
    pub fn node_attrs_mut(&mut self, node_id: &str) -> Option<&mut N> {
        let idx = *self.agent_ids.get(node_id)?;
        match self.inner.node_weight_mut(idx)? {
            NodeKind::Agent(attrs) => Some(attrs),
            _ => None,
        }
    }

    /// Read a hyperedge's attributes. XGI parity: `DH.edges[e]`.
    pub fn edge_attrs(&self, edge_id: &str) -> Option<&E> {
        let idx = self.hyperedge_ids.get(edge_id)?;
        match self.inner.node_weight(*idx)? {
            NodeKind::Hyperedge(attrs) => Some(attrs),
            _ => None,
        }
    }

    /// Mutably access a hyperedge's attributes, in place: the edge keeps its position and
    /// its members.
    pub fn edge_attrs_mut(&mut self, edge_id: &str) -> Option<&mut E> {
        let idx = *self.hyperedge_ids.get(edge_id)?;
        match self.inner.node_weight_mut(idx)? {
            NodeKind::Hyperedge(attrs) => Some(attrs),
            _ => None,
        }
    }

    /// Every node's and every edge's attributes, each once, in storage order (not id order):
    /// `NodeKind::Agent` holds a node's, `NodeKind::Hyperedge` an edge's. For visiting every
    /// value the network owns, such as the Python references a binding must report to a garbage
    /// collector, without allocating.
    ///
    /// ```
    /// use hypergraph_rs::{DiHypergraph, NodeKind};
    ///
    /// let mut dh: DiHypergraph<u32, u32, ()> = DiHypergraph::new();
    /// dh.add_node("a", 1);
    /// dh.add_node("b", 2);
    /// dh.add_edge(vec!["a".into()], vec!["b".into()], None, 10).unwrap();
    /// let (mut nodes, mut edges) = (0, 0);
    /// for a in dh.attrs() {
    ///     match a {
    ///         NodeKind::Agent(n) => nodes += n,
    ///         NodeKind::Hyperedge(e) => edges += e,
    ///     }
    /// }
    /// assert_eq!((nodes, edges), (3, 10));
    /// ```
    pub fn attrs(&self) -> impl Iterator<Item = NodeKind<&N, &E>> + '_ {
        self.inner.node_weights().map(|w| match w {
            NodeKind::Agent(n) => NodeKind::Agent(n),
            NodeKind::Hyperedge(e) => NodeKind::Hyperedge(e),
        })
    }

    /// The id the next edge added without an explicit id will get.
    /// XGI parity: `DH._edge_uid`.
    pub fn next_edge_id(&self) -> u64 {
        self.edge_uid_counter
    }

    /// Raise the counter past `idx`: if `next_edge_id() <= idx`, it becomes
    /// `idx + 1`. XGI parity: `update_uid_counter`. Not a structural change,
    /// so it is allowed on a frozen hypergraph. At `idx == u64::MAX` the
    /// counter saturates there instead of overflowing.
    pub fn update_uid_counter(&mut self, idx: u64) {
        if self.edge_uid_counter <= idx {
            self.edge_uid_counter = idx.saturating_add(1);
        }
    }

    /// Add a directed hyperedge with the given tail (senders) and head
    /// (receivers). Auto-creates member nodes. XGI parity:
    /// `DH.add_edge((tail, head), idx=)` (dihypergraph.py:525-585).
    ///
    /// Deviations: `Err(EdgeError::AlreadyExists)` on a duplicate `idx`
    /// (deviation #2). D1: an all-empty (tail, head) pair creates an empty
    /// edge, matching the XGI runtime.
    pub fn add_edge(
        &mut self,
        tail: Vec<String>,
        head: Vec<String>,
        idx: Option<String>,
        attrs: E,
    ) -> Result<String, EdgeError>
    where
        N: Default,
        M: Default + Clone,
    {
        self.assert_not_frozen();

        let edge_id = match &idx {
            Some(id) => {
                if self.hyperedge_ids.contains_key(id) {
                    return Err(EdgeError::AlreadyExists {
                        edge_id: id.clone(),
                    });
                }
                id.clone()
            }
            None => self.edge_uid_counter.to_string(),
        };

        // Advance the uid counter (fixing XGI's falsy-id bug, as in Phase 1).
        if let Some(id) = &idx {
            if let Ok(n) = id.parse::<u64>() {
                if n >= self.edge_uid_counter {
                    self.edge_uid_counter = n.saturating_add(1);
                }
            }
        } else {
            self.edge_uid_counter = self.edge_uid_counter.saturating_add(1);
        }

        let he = self.inner.add_node(NodeKind::Hyperedge(attrs));
        self.hyperedge_ids.insert(edge_id.clone(), he);

        for node in &dedup_preserve(tail) {
            self.ensure_agent(node);
            let a = self.agent_ids[node];
            self.inner.add_edge(
                a,
                he,
                DiMembershipEdge {
                    member_data: M::default(),
                    role: DiRole::Tail,
                },
            );
        }
        for node in &dedup_preserve(head) {
            self.ensure_agent(node);
            let a = self.agent_ids[node];
            self.inner.add_edge(
                a,
                he,
                DiMembershipEdge {
                    member_data: M::default(),
                    role: DiRole::Head,
                },
            );
        }

        Ok(edge_id)
    }

    /// All node ids, insertion order. XGI parity: `list(DH.nodes)`.
    pub fn node_ids(&self) -> Vec<String> {
        self.agent_ids.keys().cloned().collect()
    }

    /// All edge ids, insertion order. XGI parity: `list(DH.edges)`.
    pub fn edge_ids(&self) -> Vec<String> {
        self.hyperedge_ids.keys().cloned().collect()
    }

    /// Map a hyperedge NodeIndex back to its id, in constant time.
    fn edge_id_of(&self, idx: NodeIndex) -> Option<String> {
        self.hyperedge_ids.id_of(idx).map(str::to_string)
    }

    /// Map an agent NodeIndex back to its id, in constant time.
    fn node_id_of(&self, idx: NodeIndex) -> Option<String> {
        self.agent_ids.id_of(idx).map(str::to_string)
    }

    /// (tail, head) node ids of an edge, in membership-add order (D5 owner
    /// upgrade: petgraph's `edges_directed` walks each node's adjacency list
    /// in REVERSE insertion order, so we collect + reverse before splitting
    /// by role). XGI parity: `DH.edges.dimembers(e)` = (edge["in"],
    /// edge["out"]) (views.py:1017-1071), except XGI's sets are
    /// hash-unordered; we are strictly more defined.
    pub fn dimembers(&self, edge_id: &str) -> Option<(Vec<String>, Vec<String>)> {
        let he = *self.hyperedge_ids.get(edge_id)?;
        let mut incoming: Vec<_> = self.inner.edges_directed(he, Direction::Incoming).collect();
        incoming.reverse();
        let mut tail = Vec::new();
        let mut head = Vec::new();
        for er in incoming {
            if let Some(nid) = self.node_id_of(er.source()) {
                match er.weight().role {
                    DiRole::Tail => tail.push(nid),
                    DiRole::Head => head.push(nid),
                }
            }
        }
        Some((tail, head))
    }

    /// Tail (sender) node ids. XGI parity: `DH.edges.tail(e)`.
    pub fn tail(&self, edge_id: &str) -> Option<Vec<String>> {
        self.dimembers(edge_id).map(|(t, _)| t)
    }

    /// Head (receiver) node ids. XGI parity: `DH.edges.head(e)`.
    pub fn head(&self, edge_id: &str) -> Option<Vec<String>> {
        self.dimembers(edge_id).map(|(_, h)| h)
    }

    /// Union of tail and head, tail-then-head first-seen order (D5 owner
    /// upgrade). XGI parity: `DH.edges.members(e)`.
    pub fn members(&self, edge_id: &str) -> Option<Vec<String>> {
        self.dimembers(edge_id).map(|(mut t, h)| {
            t.extend(h);
            dedup_preserve(t)
        })
    }

    /// (in, out) edge ids for a node: `in` = edges where the node is a head
    /// (receiver), `out` = edges where it is a tail (sender), in
    /// membership-add order (D5 owner upgrade; see [`Self::dimembers`] for
    /// the reverse-adjacency correction). XGI parity: `DH.nodes.dimemberships(n)`
    /// = (node["in"], node["out"]) (views.py:889-918).
    pub fn dimemberships(&self, node_id: &str) -> Option<(Vec<String>, Vec<String>)> {
        let a = *self.agent_ids.get(node_id)?;
        let mut outgoing: Vec<_> = self.inner.edges_directed(a, Direction::Outgoing).collect();
        outgoing.reverse();
        let mut in_edges = Vec::new();
        let mut out_edges = Vec::new();
        for er in outgoing {
            if let Some(eid) = self.edge_id_of(er.target()) {
                match er.weight().role {
                    DiRole::Head => in_edges.push(eid),
                    DiRole::Tail => out_edges.push(eid),
                }
            }
        }
        Some((in_edges, out_edges))
    }

    /// All edge ids the node belongs to (head or tail), first-seen edge
    /// order (D5 owner upgrade): the raw chronological order in which the
    /// node was added to each edge, deduped (a node in both directions of
    /// the same edge counts once, at its first occurrence). XGI parity:
    /// `DH.nodes.memberships(n)`.
    pub fn memberships(&self, node_id: &str) -> Option<Vec<String>> {
        let a = *self.agent_ids.get(node_id)?;
        let mut outgoing: Vec<_> = self.inner.edges_directed(a, Direction::Outgoing).collect();
        outgoing.reverse();
        let ids: Vec<String> = outgoing
            .into_iter()
            .filter_map(|er| self.edge_id_of(er.target()))
            .collect();
        Some(dedup_preserve(ids))
    }

    /// Remove an edge. XGI parity: `DH.remove_edge(idx)` (dihypergraph.py:834-860).
    pub fn remove_edge(&mut self, edge_id: &str) -> Result<(), EdgeError> {
        self.assert_not_frozen();
        let he = *self.hyperedge_ids.get(edge_id).ok_or(EdgeError::NotFound {
            edge_id: edge_id.to_string(),
        })?;
        self.inner.remove_node(he);
        self.hyperedge_ids.shift_remove(edge_id);
        Ok(())
    }

    /// Remove a node. Weak removal detaches the node from its edges and drops
    /// edges that become empty (when `remove_empty`); strong removal drops all
    /// containing edges. XGI parity: `DH.remove_node(n, strong, remove_empty)`
    /// (dihypergraph.py:385-436).
    pub fn remove_node(
        &mut self,
        node_id: &str,
        strong: bool,
        remove_empty: bool,
    ) -> Result<(), NodeError> {
        self.assert_not_frozen();
        let a = *self.agent_ids.get(node_id).ok_or(NodeError::NotFound {
            node_id: node_id.to_string(),
        })?;
        let (in_e, out_e) = self.dimemberships(node_id).unwrap_or_default();
        let incident: std::collections::BTreeSet<String> = in_e.into_iter().chain(out_e).collect();

        if strong {
            for eid in &incident {
                let _ = self.remove_edge(eid);
            }
        } else {
            // Detach: remove all of the agent's outgoing membership edges.
            let eidxs: Vec<_> = self.inner.edges(a).map(|er| er.id()).collect();
            for e in eidxs {
                self.inner.remove_edge(e);
            }
            // Drop now-empty edges.
            for eid in &incident {
                if let Some(he) = self.hyperedge_ids.get(eid).copied() {
                    let empty = self
                        .inner
                        .edges_directed(he, Direction::Incoming)
                        .next()
                        .is_none();
                    if empty && remove_empty {
                        self.inner.remove_node(he);
                        self.hyperedge_ids.shift_remove(eid);
                    }
                }
            }
        }

        self.inner.remove_node(a);
        self.agent_ids.shift_remove(node_id);
        Ok(())
    }

    /// Add a node to an edge in the given role. Auto-creates both if missing.
    /// XGI parity: `DH.add_node_to_edge(edge, node, direction)`
    /// (dihypergraph.py:794-832).
    pub fn add_node_to_edge(
        &mut self,
        edge_id: &str,
        node_id: &str,
        role: DiRole,
    ) -> Result<(), EdgeError>
    where
        N: Default,
        E: Default,
        M: Default + Clone,
    {
        self.assert_not_frozen();
        if !self.hyperedge_ids.contains_key(edge_id) {
            let he = self.inner.add_node(NodeKind::Hyperedge(E::default()));
            self.hyperedge_ids.insert(edge_id.to_string(), he);
            if let Ok(n) = edge_id.parse::<u64>() {
                if n >= self.edge_uid_counter {
                    self.edge_uid_counter = n.saturating_add(1);
                }
            }
        }
        self.ensure_agent(node_id);
        let a = self.agent_ids[node_id];
        let he = self.hyperedge_ids[edge_id];
        let exists = self
            .inner
            .edges_directed(he, Direction::Incoming)
            .any(|er| er.source() == a && er.weight().role == role);
        if !exists {
            self.inner.add_edge(
                a,
                he,
                DiMembershipEdge {
                    member_data: M::default(),
                    role,
                },
            );
        }
        Ok(())
    }

    /// Find the stored membership edge of `node_id` in `edge_id` with `role`,
    /// naming what is missing.
    fn resolve_membership(
        &self,
        edge_id: &str,
        node_id: &str,
        role: DiRole,
    ) -> Result<EdgeIndex, MembershipError> {
        let he = *self
            .hyperedge_ids
            .get(edge_id)
            .ok_or_else(|| MembershipError::EdgeNotFound {
                edge_id: edge_id.to_string(),
            })?;
        let a = *self
            .agent_ids
            .get(node_id)
            .ok_or_else(|| MembershipError::NodeNotFound {
                node_id: node_id.to_string(),
            })?;
        self.inner
            .edges_directed(he, Direction::Incoming)
            .find(|er| er.source() == a && er.weight().role == role)
            .map(|er| er.id())
            .ok_or_else(|| MembershipError::NotAMember {
                node_id: node_id.to_string(),
                edge_id: edge_id.to_string(),
            })
    }

    /// The value the membership of `node_id` in `edge_id` in the given role
    /// carries. `None` when the edge or the node does not exist, or the node
    /// is not in that role of the edge. A node in both the tail and the head
    /// has two memberships with separate values.
    ///
    /// A membership made by any constructor carries `M::default()` until a
    /// value is written. XGI has no value on a membership, so the
    /// XGI-compatible formats do not carry it.
    ///
    /// ```
    /// use hypergraph_rs::{DiHypergraph, DiRole};
    ///
    /// let mut d: DiHypergraph<(), (), u64> = DiHypergraph::new();
    /// d.add_edge(vec!["x".into()], vec!["y".into()], Some("e".into()), ()).unwrap();
    /// assert_eq!(d.member_data("e", "x", DiRole::Tail), Some(&0));
    /// assert_eq!(d.member_data("e", "x", DiRole::Head), None);
    /// ```
    pub fn member_data(&self, edge_id: &str, node_id: &str, role: DiRole) -> Option<&M> {
        let e = self.resolve_membership(edge_id, node_id, role).ok()?;
        self.inner.edge_weight(e).map(|m| &m.member_data)
    }

    /// Replace that value. Refuses an unknown edge, an unknown node, and a
    /// node that is not in that role of the edge. Panics on a frozen
    /// directed hypergraph, like every mutator.
    ///
    /// ```
    /// use hypergraph_rs::{DiHypergraph, DiRole};
    ///
    /// let mut d: DiHypergraph<(), (), u64> = DiHypergraph::new();
    /// d.add_edge(vec!["x".into()], vec!["y".into()], Some("e".into()), ()).unwrap();
    /// d.set_member_data("e", "x", DiRole::Tail, 3).unwrap();
    /// assert_eq!(d.member_data("e", "x", DiRole::Tail), Some(&3));
    /// assert!(d.set_member_data("e", "x", DiRole::Head, 3).is_err());
    /// ```
    pub fn set_member_data(
        &mut self,
        edge_id: &str,
        node_id: &str,
        role: DiRole,
        data: M,
    ) -> Result<(), MembershipError> {
        self.assert_not_frozen();
        let e = self.resolve_membership(edge_id, node_id, role)?;
        if let Some(w) = self.inner.edge_weight_mut(e) {
            w.member_data = data;
        }
        Ok(())
    }

    /// (tail with values, head with values), each in the order of
    /// [`Self::dimembers`]. `None` when the edge does not exist.
    ///
    /// ```
    /// use hypergraph_rs::{DiHypergraph, DiRole};
    ///
    /// let mut d: DiHypergraph<(), (), u64> = DiHypergraph::new();
    /// d.add_edge(vec!["x".into()], vec!["y".into()], Some("e".into()), ()).unwrap();
    /// d.set_member_data("e", "y", DiRole::Head, 4).unwrap();
    /// assert_eq!(
    ///     d.dimembers_with_data("e"),
    ///     Some((vec![("x".to_string(), &0)], vec![("y".to_string(), &4)]))
    /// );
    /// ```
    #[allow(clippy::type_complexity)]
    pub fn dimembers_with_data(
        &self,
        edge_id: &str,
    ) -> Option<(Vec<(String, &M)>, Vec<(String, &M)>)> {
        let he = *self.hyperedge_ids.get(edge_id)?;
        let mut incoming: Vec<_> = self.inner.edges_directed(he, Direction::Incoming).collect();
        incoming.reverse();
        let mut tail = Vec::new();
        let mut head = Vec::new();
        for er in incoming {
            if let Some(nid) = self.node_id_of(er.source()) {
                let entry = (nid, &er.weight().member_data);
                match er.weight().role {
                    DiRole::Tail => tail.push(entry),
                    DiRole::Head => head.push(entry),
                }
            }
        }
        Some((tail, head))
    }

    /// [`Self::add_node_to_edge`], with the value the new membership carries.
    /// Auto-creates the edge and the node if missing. If the node is already
    /// in that role of the edge, its value is replaced.
    ///
    /// ```
    /// use hypergraph_rs::{DiHypergraph, DiRole};
    ///
    /// let mut d: DiHypergraph<(), (), u64> = DiHypergraph::new();
    /// d.add_node_to_edge_with_data("e", "a", DiRole::Head, 5).unwrap();
    /// d.add_node_to_edge_with_data("e", "a", DiRole::Head, 9).unwrap();
    /// assert_eq!(d.member_data("e", "a", DiRole::Head), Some(&9));
    /// ```
    pub fn add_node_to_edge_with_data(
        &mut self,
        edge_id: &str,
        node_id: &str,
        role: DiRole,
        data: M,
    ) -> Result<(), EdgeError>
    where
        N: Default,
        E: Default,
    {
        self.assert_not_frozen();
        if !self.hyperedge_ids.contains_key(edge_id) {
            let he = self.inner.add_node(NodeKind::Hyperedge(E::default()));
            self.hyperedge_ids.insert(edge_id.to_string(), he);
            if let Ok(n) = edge_id.parse::<u64>() {
                if n >= self.edge_uid_counter {
                    self.edge_uid_counter = n.saturating_add(1);
                }
            }
        }
        self.ensure_agent(node_id);
        let a = self.agent_ids[node_id];
        let he = self.hyperedge_ids[edge_id];
        let existing = self
            .inner
            .edges_directed(he, Direction::Incoming)
            .find(|er| er.source() == a && er.weight().role == role)
            .map(|er| er.id());
        match existing {
            Some(e) => {
                if let Some(w) = self.inner.edge_weight_mut(e) {
                    w.member_data = data;
                }
            }
            None => {
                self.inner.add_edge(
                    a,
                    he,
                    DiMembershipEdge {
                        member_data: data,
                        role,
                    },
                );
            }
        }
        Ok(())
    }

    /// Remove a node from an edge's given role. Errors if the edge/node is
    /// missing or the node is not in that role-set; drops the edge if empty and
    /// `remove_empty`. XGI parity: `DH.remove_node_from_edge(edge, node,
    /// direction, remove_empty)` (dihypergraph.py:891-943). XGI raises
    /// `XGIError` for a missing edge, a missing node, or a node not a
    /// member in that direction — the core returns the matching
    /// [`MembershipError`] variant and the PyO3 binding translates
    /// `Err` -> raise, reproducing XGI's exact per-direction messages
    /// (D2 error channel).
    pub fn remove_node_from_edge(
        &mut self,
        edge_id: &str,
        node_id: &str,
        role: DiRole,
        remove_empty: bool,
    ) -> Result<(), MembershipError> {
        self.assert_not_frozen();
        let he = *self
            .hyperedge_ids
            .get(edge_id)
            .ok_or(MembershipError::EdgeNotFound {
                edge_id: edge_id.to_string(),
            })?;
        let a = *self
            .agent_ids
            .get(node_id)
            .ok_or(MembershipError::NodeNotFound {
                node_id: node_id.to_string(),
            })?;
        let target = self
            .inner
            .edges_directed(he, Direction::Incoming)
            .find(|er| er.source() == a && er.weight().role == role)
            .map(|er| er.id());
        match target {
            Some(e) => {
                self.inner.remove_edge(e);
            }
            None => {
                return Err(MembershipError::NotAMember {
                    node_id: node_id.to_string(),
                    edge_id: edge_id.to_string(),
                });
            }
        }
        if remove_empty
            && self
                .inner
                .edges_directed(he, Direction::Incoming)
                .next()
                .is_none()
        {
            self.inner.remove_node(he);
            self.hyperedge_ids.shift_remove(edge_id);
        }
        Ok(())
    }

    /// Node degree: number of distinct edges it belongs to. XGI parity:
    /// `DH.nodes.degree` (dinodestats.py:138-139).
    pub fn degree(&self, node_id: &str) -> usize {
        self.memberships(node_id).map_or(0, |m| m.len())
    }

    /// Node in-degree: edges where the node is a head (receiver).
    pub fn in_degree(&self, node_id: &str) -> usize {
        self.dimemberships(node_id).map_or(0, |(i, _)| i.len())
    }

    /// Node out-degree: edges where the node is a tail (sender).
    pub fn out_degree(&self, node_id: &str) -> usize {
        self.dimemberships(node_id).map_or(0, |(_, o)| o.len())
    }

    /// Edge size: |tail ∪ head|. XGI parity: `DH.edges.size`.
    pub fn size(&self, edge_id: &str) -> usize {
        self.members(edge_id).map_or(0, |m| m.len())
    }

    /// Edge order: size − 1. XGI parity: `DH.edges.order`.
    pub fn order(&self, edge_id: &str) -> usize {
        self.size(edge_id).saturating_sub(1)
    }

    /// Number of tail (sender) members.
    pub fn tail_size(&self, edge_id: &str) -> usize {
        self.tail(edge_id).map_or(0, |t| t.len())
    }

    /// Number of head (receiver) members.
    pub fn head_size(&self, edge_id: &str) -> usize {
        self.head(edge_id).map_or(0, |h| h.len())
    }

    /// Tail size − 1.
    pub fn tail_order(&self, edge_id: &str) -> usize {
        self.tail_size(edge_id).saturating_sub(1)
    }

    /// Head size − 1.
    pub fn head_order(&self, edge_id: &str) -> usize {
        self.head_size(edge_id).saturating_sub(1)
    }

    /// Node ids with degree 0. XGI parity: `DH.nodes.isolates()`.
    pub fn isolate_node_ids(&self) -> Vec<String> {
        self.node_ids()
            .into_iter()
            .filter(|n| self.degree(n) == 0)
            .collect()
    }

    /// The node ids that share at least `s` edges with `node_id`, and at least one whatever `s`
    /// is, an edge being shared when both nodes are in it, in its tail or its head (as
    /// [`Self::memberships`] counts them). `node_id` itself is left out; the rest come in first-seen
    /// order. `None` when the node is absent. The Python binding's `DH.nodes.neighbors(n, s)`;
    /// XGI's raises `IDNotFound` on every directed network (D40).
    pub fn node_neighbors(&self, node_id: &str, s: usize) -> Option<Vec<String>> {
        let edges = self.memberships(node_id)?;
        let shared = count_shared(
            edges
                .iter()
                .flat_map(|e| self.members(e).unwrap_or_default()),
            node_id,
        );
        Some(at_least(shared, s))
    }

    /// The edge ids that share at least `s` nodes with `edge_id`, and at least one whatever `s`
    /// is, a node being shared when it is in both edges, in the tail or the head (as
    /// [`Self::members`] counts them). `edge_id` itself is left out; the rest come in first-seen
    /// order. `None` when the edge is absent. The Python binding's `DH.edges.neighbors(e, s)`;
    /// XGI's raises `IDNotFound` on every directed network (D40).
    pub fn edge_neighbors(&self, edge_id: &str, s: usize) -> Option<Vec<String>> {
        let nodes = self.members(edge_id)?;
        let shared = count_shared(
            nodes
                .iter()
                .flat_map(|n| self.memberships(n).unwrap_or_default()),
            edge_id,
        );
        Some(at_least(shared, s))
    }

    /// The node ids whose memberships, tail and head together, are exactly `edges`, in node
    /// order. The Python binding's `DH.nodes.lookup(edges)`; XGI's finds nothing on a directed
    /// network (D40).
    pub fn node_lookup(&self, edges: &[String]) -> Vec<String> {
        let sought: BTreeSet<&str> = edges.iter().map(String::as_str).collect();
        self.node_ids()
            .into_iter()
            .filter(|n| {
                let got = self.memberships(n).unwrap_or_default();
                got.len() == sought.len() && got.iter().all(|e| sought.contains(e.as_str()))
            })
            .collect()
    }

    /// The edge ids whose members, tail and head together, are exactly `nodes`, in edge order:
    /// `([1, 2], [3])` and `([3], [1, 2])` are both found by `[1, 2, 3]`. The Python binding's
    /// `DH.edges.lookup(nodes)`; XGI's finds nothing on a directed network (D40).
    pub fn edge_lookup(&self, nodes: &[String]) -> Vec<String> {
        let sought: BTreeSet<&str> = nodes.iter().map(String::as_str).collect();
        self.edge_ids()
            .into_iter()
            .filter(|e| {
                let got = self.members(e).unwrap_or_default();
                got.len() == sought.len() && got.iter().all(|n| sought.contains(n.as_str()))
            })
            .collect()
    }

    /// Groups of node ids with the same in-edges and the same out-edges, so that swapping two
    /// nodes of a group leaves every edge's tail and head as they were. Only groups of two or
    /// more, in order of first occurrence, each in node order. The Python binding's
    /// `DH.nodes.duplicate_groups()`; XGI's puts every node in one group (D40).
    pub fn node_duplicate_groups(&self) -> Vec<Vec<String>> {
        group_by_key(self.node_ids().into_iter().map(|n| {
            let (i, o) = self.dimemberships(&n).unwrap_or_default();
            (n, (sorted_set(i), sorted_set(o)))
        }))
    }

    /// Groups of edge ids with the same tail and the same head: parallel directed edges.
    /// `([1], [2])` and `([2], [1])` are not in one group. Only groups of two or more, in order of
    /// first occurrence, each in edge order. The Python binding's `DH.edges.duplicate_groups()`;
    /// XGI's puts every edge in one group (D40).
    pub fn edge_duplicate_groups(&self) -> Vec<Vec<String>> {
        group_by_key(self.edge_ids().into_iter().map(|e| {
            let (t, h) = self.dimembers(&e).unwrap_or_default();
            (e, (sorted_set(t), sorted_set(h)))
        }))
    }

    /// Remove all nodes and edges (keeps the uid counter, like Phase 1).
    /// XGI parity: `DH.clear()` (dihypergraph.py:1000-1017).
    pub fn clear(&mut self) {
        self.assert_not_frozen();
        self.inner = StableDiGraph::new();
        self.agent_ids.clear();
        self.hyperedge_ids.clear();
        self.graph_attrs.clear();
    }

    /// An independent deep copy. XGI parity: `DH.copy()`.
    /// D13: the copy carries `frozen`, unlike XGI's `copy()` — XGI's
    /// freeze is per-instance method-swizzling that a fresh instance
    /// never inherits, but the core's `frozen` is data, so the safety
    /// property must propagate.
    pub fn copy(&self) -> Self
    where
        N: Clone,
        E: Clone,
        M: Clone,
    {
        Self {
            inner: self.inner.clone(),
            agent_ids: self.agent_ids.clone(),
            hyperedge_ids: self.hyperedge_ids.clone(),
            edge_uid_counter: self.edge_uid_counter,
            graph_attrs: self.graph_attrs.clone(),
            frozen: self.frozen,
        }
    }

    /// A copy whose node and edge attributes are mapped by `node` and `edge`, and may change type.
    /// Everything else is kept: the nodes, edges, tails and heads with their ids, the iteration
    /// order, the edge-id counter, the graph attributes and the frozen state. The first error
    /// stops the mapping and is returned. See [`Hypergraph::try_map_attrs`](crate::Hypergraph::try_map_attrs).
    pub fn try_map_attrs<N2, E2, Err>(
        &self,
        mut node: impl FnMut(&N) -> Result<N2, Err>,
        mut edge: impl FnMut(&E) -> Result<E2, Err>,
    ) -> Result<DiHypergraph<N2, E2, M>, Err>
    where
        M: Clone,
    {
        let mut slots: Vec<Option<NodeKind<N2, E2>>> = Vec::new();
        slots.resize_with(self.inner.node_bound(), || None);
        for i in self.inner.node_indices() {
            slots[i.index()] = Some(match &self.inner[i] {
                NodeKind::Agent(a) => NodeKind::Agent(node(a)?),
                NodeKind::Hyperedge(e) => NodeKind::Hyperedge(edge(e)?),
            });
        }
        // `map` keeps every index, vacancy and free list, and visits exactly the live nodes
        // filled above, each once.
        let inner = self.inner.map(
            |i, _| {
                slots[i.index()]
                    .take()
                    .expect("every live node was mapped above")
            },
            |_, m| m.clone(),
        );
        Ok(DiHypergraph {
            inner,
            agent_ids: self.agent_ids.clone(),
            hyperedge_ids: self.hyperedge_ids.clone(),
            edge_uid_counter: self.edge_uid_counter,
            graph_attrs: self.graph_attrs.clone(),
            frozen: self.frozen,
        })
    }

    /// Freeze against modification. XGI parity: `DH.freeze()`.
    pub fn freeze(&mut self) {
        self.frozen = true;
    }

    /// Whether the dihypergraph is frozen. XGI parity: `DH.is_frozen`.
    pub fn is_frozen(&self) -> bool {
        self.frozen
    }
}

impl<N: PartialEq, E: PartialEq, M> PartialEq for DiHypergraph<N, E, M> {
    /// Equal iff same nodes (with attrs), same edges (with (tail,head) sets and
    /// attrs), and same graph attrs.
    fn eq(&self, other: &Self) -> bool {
        if self.agent_ids.len() != other.agent_ids.len() {
            return false;
        }
        for (nid, &idx) in &self.agent_ids {
            let a = match self.inner.node_weight(idx) {
                Some(NodeKind::Agent(a)) => a,
                _ => return false,
            };
            let b_idx = match other.agent_ids.get(nid) {
                Some(i) => *i,
                None => return false,
            };
            match other.inner.node_weight(b_idx) {
                Some(NodeKind::Agent(b)) if a == b => {}
                _ => return false,
            }
        }
        if self.hyperedge_ids.len() != other.hyperedge_ids.len() {
            return false;
        }
        for (eid, &idx) in &self.hyperedge_ids {
            let a = match self.inner.node_weight(idx) {
                Some(NodeKind::Hyperedge(a)) => a,
                _ => return false,
            };
            let b_idx = match other.hyperedge_ids.get(eid) {
                Some(i) => *i,
                None => return false,
            };
            match other.inner.node_weight(b_idx) {
                Some(NodeKind::Hyperedge(b)) if a == b => {}
                _ => return false,
            }
            let mut a_dm = self.dimembers(eid).unwrap_or_default();
            let mut b_dm = other.dimembers(eid).unwrap_or_default();
            a_dm.0.sort();
            a_dm.1.sort();
            b_dm.0.sort();
            b_dm.1.sort();
            if a_dm != b_dm {
                return false;
            }
        }
        self.graph_attrs == other.graph_attrs
    }
}

impl<N, E, M> std::fmt::Debug for DiHypergraph<N, E, M> {
    /// XGI parity: `__repr__` = `DiHypergraph([(tail, head), ...])`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DiHypergraph(")?;
        let edges: Vec<String> = self
            .edge_ids()
            .iter()
            .map(|eid| {
                let (t, h) = self.dimembers(eid).unwrap_or_default();
                format!("({{{}}}, {{{}}})", t.join(", "), h.join(", "))
            })
            .collect();
        write!(f, "[{}])", edges.join(", "))
    }
}
