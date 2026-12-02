# Register changes from the 2026-12-02 id-validation pass

A pass that followed the directed-connectivity pass. It makes every way of adding a node, edge or simplex refuse
the ids XGI refuses, `None` and unhashable objects, with XGI's errors, and rewords D7. No entry is added or
retired.

## What was wrong

- **`None` was accepted as an id.** `H.add_node(None)` added a node `None`, `H.add_edge([1, None])` an edge
  holding it, and `H.add_edges_from({None: [1]})` an edge `None`, on all three classes. XGI's `IDDict` refuses
  it: `XGIError("None cannot be a node or edge")`. Of 27 calls measured before the change, 26 accepted it;
  `add_simplex([1, None])` raised XGI's `ValueError`.
- **An edge refused part-way left ids behind.** The binding stored each member's id as it read it, so
  `D.add_edge(([1], [[2]]))` raised for the unhashable `[2]` after storing `1`: `1 in D` was `True` with no
  node 1.
- **An unhashable member in `add_edges_from`** raised `TypeError`; XGI's raises
  `XGIError("Invalid ebunch format")` for a Hypergraph and `ValueError("Invalid ebunch format")` for a
  DiHypergraph. An unhashable id elsewhere raised `TypeError("unhashable type: 'list'")`, where XGI's raises
  Python's error for a dict key or a set element, which from Python 3.14 names the container ("cannot use
  'list' as a dict key (unhashable type: 'list')").
- **The duplicate-id warning of `Hypergraph.add_edges_from`** printed the members as a set
  (`cannot add edge {5}.`); XGI's prints them as given (`cannot add edge [5].`). The warning of
  `add_simplices_from` printed them with `repr()`, where XGI's f-string uses `str()`.

## What changed

The binding's id map refuses `None` with XGI's error wherever an id is stored, and an unhashable object with
Python's error for a dict key. An edge's members and id are all checked before any is stored, so an edge, a
directed edge or a simplex refused for one of them is not added at all and leaves no id behind; the items of a
bunch before it stay added, as in XGI. The faces collected for a simplex dropped by `max_order` are checked
together before any is stored. `add_edges_from` turns an unhashable member into XGI's
`"Invalid ebunch format"` error, and the list forms of `add_simplices_from` cast the members to a frozenset
first, as XGI's `has_simplex` does, so an unhashable member raises Python's error for a set element.

XGI raises the same errors after storing the edge part-way (D7, reworded as an upstream bug): an empty edge, or
an edge holding `None`, which is no node. That edge breaks XGI's own later calls on the network.

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`), against the library built with
`maturin develop --release`. `tests/ported/test_id_validation_differential.py`:

- On 37 calls with a `None` id or member (`add_node`, `add_nodes_from`, `add_edge`, `add_edges_from` in
  each of its forms, `add_node_to_edge`, `update` and the constructors of all three classes, and
  `add_simplex` and `add_simplices_from`), the error is XGI's, type and message. The network afterwards
  equals what XGI builds from the items before the refused one, and every id tried is in the network exactly
  when it is a node. On 16 of them XGI's network afterwards holds part of the refused edge.
- On 8 calls with an unhashable id or member, the same, with Python's own messages; on 1 of them XGI's
  network keeps part of the refused edge.
- `add_simplices_from([[1, 2, None]], max_order=1)` raises XGI's error and adds none of the faces of the
  dropped simplex.
- After a refused edge, the next automatic id is the one XGI gives when the edge is never tried.
- The duplicate-id warnings of `add_edge`, `add_edges_from` (each form), `add_simplex` and
  `add_simplices_from` print XGI's text.
- Looking up `None` (`None in H`, `H.nodes[None]`, `remove_node(None)`, `neighbors(None)`) agrees with XGI on
  all three classes, as it did before.

What XGI's partial edge breaks: after `H.add_edges_from([[1], [2, None]])` raises, XGI's `H.remove_edge(1)`
raises `IDNotFound("ID None not found")`, `xgi.incidence_matrix(H)` raises `KeyError(None)`, and `H.copy()`
raises `IDNotFound("ID 1 not found")`.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D7"
api = "Adding an id XGI refuses (None, or an unhashable object): add_node, add_nodes_from, add_edge, add_edges_from, add_node_to_edge and update of Hypergraph, DiHypergraph and SimplicialComplex, add_simplex, add_simplices_from, and the constructors"
ours = "XGI's error: XGIError('None cannot be a node or edge'), add_simplex's ValueError('None cannot be a node'), add_edges_from's 'Invalid ebunch format' for an unhashable member, or Python's TypeError for an unhashable id. The edge, directed edge or simplex refused is not added at all: none of its members is added, its id is not taken and no automatic id is spent. The items of a bunch before it stay added, as in XGI. H.add_edge([1, None, 2]) on an empty Hypergraph raises and leaves it empty, and the next add_edge([3]) gets the id 0."
xgi = "The same errors, raised after the edge is stored part-way: H.add_edge([1, None, 2]) leaves an empty edge 0, so add_edge([3]) gets the id 1; H.add_edges_from([[1], [2, None]]) leaves the edge 1 = {2, None}, whose None is no node; DiHypergraph.add_edge(([1], [[2]])) leaves the node 1 and an edge 0 with the tail {1}; SimplicialComplex.add_simplices_from([[1, None]]) leaves the simplex {1, None}."
class = "upstream-bug"
reason = "An error that leaves part of an edge behind breaks the network: an edge can hold a member that is no node, and XGI's own calls then fail on it (after H.add_edges_from([[1], [2, None]]), remove_edge(1) raises IDNotFound('ID None not found'), incidence_matrix(H) KeyError(None) and H.copy() IDNotFound('ID 1 not found')). Refusing the whole edge keeps every member a node. Until the 2026-12-02 id-validation pass the library accepted None as an id, where XGI refuses it."
```

## Verdicts

67 entries ship: D7 reworded.
