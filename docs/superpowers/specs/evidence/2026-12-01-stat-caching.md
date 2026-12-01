# Register changes from the 2026-12-01 stat-caching pass

A pass that followed the attribute-store pass. It closes D28, the one gap left between the library's views and
XGI 1.1's.

XGI's networks build `_nodeview` and `_edgeview` once, in `__init__` and `__setstate__`, and return them from
`nodes` and `edges`. Each view keeps a stat in its `__dict__` the first time it is asked for. The built-in stats
go through `_stat_property`, a non-data descriptor; a registered stat goes through `IDView.__getattr__`. So
`H.nodes is H.nodes` and `H.nodes.degree is H.nodes.degree`. Before this pass the library made a new view on
each access, and the view a new stat. The values agreed, since a stat is lazy in both, but identity did not.

Now:

- A network keeps its two views. Each is made on the first access, so the networks the library builds
  internally carry no views until they are asked for. They are not copied by `copy`, pickling or any other
  constructor: the new network makes its own.
- A view has a `__dict__`. The stat getters and `__getattr__` look a stat up there first, and store a new stat
  there. Filtered views (`H.nodes.filterby(...)`, `H.nodes(bunch)`) are new on each call, as in XGI, and keep
  their own stats.
- The network reports its views to the cycle collector, and lets go of them in `__clear__`. That cycle is
  network → view → view's `__dict__` → stat → network.
- While a method of the network is running and has called back into Python (the network is borrowed
  mutably), the view slot cannot be read or filled. A new view is then made and not kept. This can happen only
  when user code that such a method calls (a generator passed to `add_edges_from`, say) reads `H.nodes`; the
  getter then still returns a working view instead of failing.

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`) against the library built with
`maturin develop --release`. `tests/ported/test_view_caching_differential.py` (17 cases) runs each case on
both libraries for all three classes:

- view and stat identity;
- a registered stat is kept, and an unknown name is not;
- a kept stat still reads the network as it is;
- a copy and an unpickled network have their own views;
- a network whose view keeps a stat is collected;
- weak references.

XGI's own `core/test_views.py::test_stat_caching` now runs and passes.

## Fixes with no register entry

- **`weakref.ref(H)` raised `TypeError`** for all three classes and for the views. XGI's are plain Python
  objects, which take weak references. The networks and the four views now take them too.

## Not changed

- **Pickling a view** fails in both libraries. XGI's `IDView.__getstate__` leaves out `_id_kind`, a class
  attribute, and `__setstate__` reads it from the state: `pickle.dumps(H.nodes)` succeeds, but `pickle.loads`
  raises `KeyError: '_id_kind'`. The library raises `TypeError: cannot pickle 'hypergraph_rs.NodeView'
  object`. Neither pickles a stat, which holds its view. A network pickles in both.

## Verdicts

65 entries ship: 1 retired.

- **D28**, retired. `H.nodes is H.nodes` and `H.nodes.degree is H.nodes.degree` are true, as in XGI. The
  exclusion of `core/test_views.py::test_stat_caching` is removed.
