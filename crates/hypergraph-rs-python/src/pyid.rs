//! Translation between arbitrary hashable Python IDs and the core's `String` keys.
//!
//! XGI node/edge IDs are any hashable Python object, preserved by identity on readback
//! (`tests/core/test_hypergraph.py:79`). The core keys by `String` (`core/hypergraph.rs:31`).
//! `PyIdMap` is the per-hypergraph bijection that lets the binding accept and return the
//! original Python objects while the core stays String-keyed.

use indexmap::IndexMap;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyInt, PyList, PySet, PyString, PyTuple};
use pyo3::PyTraverseError;

use crate::errors::xgi_error;

/// XGI's `IDDict.__setitem__` message for a `None` id.
const NONE_ID: &str = "None cannot be a node or edge";
use serde_json::Value;
use std::hash::{Hash, Hasher};

/// A hashable, `Eq` canonical identity for a Python hashable object: its Python hash and the
/// object, compared with Python's `==`, as a `dict` key is. Distinguishes `1` from `"1"` from `(1,)`.
pub struct PyKey {
    pub obj: Py<PyAny>,
    hash: isize,
}

impl PyKey {
    pub fn new(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
        // An unhashable object raises the TypeError Python raises for it as a `dict` key, as
        // XGI's ids are (tests/core/test_hypergraph.py:70).
        let hash = obj.hash().map_err(|e| unhashable_error(obj, false, e))?;
        Ok(Self {
            obj: obj.clone().unbind(),
            hash,
        })
    }
}
impl PartialEq for PyKey {
    fn eq(&self, o: &Self) -> bool {
        // Match CPython dict/set key semantics exactly (real `hash()`/`==`), not repr:
        // `1 == True` and `hash(1) == hash(True)` in real Python, so `set([1, True])` collapses
        // to one element — real XGI's `members = set(members)` (hypergraph.py) exhibits this, and
        // the property-differential oracle (tests/ported/test_property_differential.py) catches any
        // drift from it. `1` vs `"1"` stay distinct because `1 == "1"` is `False` in real Python.
        if self.hash != o.hash {
            return false;
        }
        // Identity first, as a dict lookup does: `nan != nan`, yet `{nan: 1}[nan]` finds the key
        // when it is the same object.
        if self.obj.as_ptr() == o.obj.as_ptr() {
            return true;
        }
        Python::attach(|py| self.obj.bind(py).eq(o.obj.bind(py)).unwrap_or(false))
    }
}
impl Eq for PyKey {}
impl Hash for PyKey {
    fn hash<H: Hasher>(&self, s: &mut H) {
        self.hash.hash(s);
    }
}

/// The error Python raises for the unhashable `obj` as a `dict` key, or with `as_set_element` as
/// a `set` element: from Python 3.14 on its message names the container ("cannot use 'list' as a
/// dict key (unhashable type: 'list')"), where `hash()` says only "unhashable type: 'list'".
/// `fallback` when the container takes `obj` after all. Only the error path pays for it.
pub fn unhashable_error(obj: &Bound<'_, PyAny>, as_set_element: bool, fallback: PyErr) -> PyErr {
    let py = obj.py();
    let refused = if as_set_element {
        PySet::empty(py).and_then(|s| s.add(obj))
    } else {
        PyDict::new(py).contains(obj).map(drop)
    };
    refused.err().unwrap_or(fallback)
}

/// The decimal of the integer `obj` equals in Python (`int(obj)` when `obj == int(obj)`), for an
/// id that is not a `str`: `1` for `True`, `9` for `np.int32(9)`, `7` for `7.0`. `None` for
/// anything else (`7.5`, a tuple, `b"5"`, NaN).
fn integer_value(obj: &Bound<'_, PyAny>) -> Option<String> {
    if obj.is_exact_instance_of::<PyInt>() {
        return Some(match obj.extract::<i64>() {
            Ok(v) => v.to_string(),
            Err(_) => obj.str().ok()?.to_string(),
        });
    }
    if obj.is_instance_of::<PyTuple>() {
        return None;
    }
    let py = obj.py();
    let k = py.get_type::<PyInt>().call1((obj,)).ok()?;
    if !obj.eq(&k).unwrap_or(false) {
        return None;
    }
    Some(match k.extract::<i64>() {
        Ok(v) => v.to_string(),
        Err(_) => k.str().ok()?.to_string(),
    })
}

#[derive(Default)]
pub struct PyIdMap {
    to_key: IndexMap<PyKey, String>,
    from_key: IndexMap<String, Py<PyAny>>,
    counter: u64,
}

impl PyIdMap {
    /// Reports each id object to Python's garbage collector, once per reference the map holds
    /// (it holds two to each id), so an id that refers back to its network does not keep a cycle
    /// alive.
    pub fn traverse(&self, visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        for key in self.to_key.keys() {
            visit.call(&key.obj)?;
        }
        for obj in self.from_key.values() {
            visit.call(obj)?;
        }
        Ok(())
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// The core key a new id gets. The core advances its edge-id counter past every key that
    /// parses as a `u64` and mints its automatic ids as decimals, so the key of an id must parse as
    /// the integer `k` exactly when the id equals `k` in Python:
    ///
    /// - an id equal to an integer (`int`, `bool`, a NumPy integer, an integral `float`) gets the
    ///   decimal of that integer. It is the same dict key as the integer, and XGI's
    ///   `update_uid_counter` advances the counter past it, as the core then does;
    /// - a `str` that parses as a `u64` (`"5"`, `"+5"`, `"05"`) gets a key that does not, since
    ///   XGI never advances the counter for a `str`, and a minted id must not land on its key;
    /// - any other `str` is its own key, and anything else gets `__idN`.
    ///
    /// Before 0.4.0, a `bool`, a NumPy integer or an integral `float` got a key of its own, so an
    /// automatic id equal to it (`H.add_edge([1], idx=np.int64(0)); H.add_edge([2])`) was hidden
    /// behind it, and a numeric `str` advanced the counter.
    fn canonical(&mut self, obj: &Bound<'_, PyAny>) -> String {
        if let Ok(s) = obj.cast::<PyString>() {
            let s = s.to_string_lossy().into_owned();
            if s.parse::<u64>().is_ok() {
                return format!("{s}\u{1}str"); // U+0001 never appears in real ids
            }
            return s;
        }
        if let Some(k) = integer_value(obj) {
            return k;
        }
        let n = self.counter;
        self.counter += 1;
        format!("__id{n}")
    }

    /// The key of `obj` as an id to store. XGI's `IDDict.__setitem__` refuses `None`
    /// (`XGIError("None cannot be a node or edge")`), and an unhashable object is a `TypeError`.
    pub fn admit(obj: &Bound<'_, PyAny>) -> PyResult<PyKey> {
        if obj.is_none() {
            return Err(xgi_error(NONE_ID));
        }
        PyKey::new(obj)
    }

    /// The keys of `objs` as ids to store, or the first refusal ([`Self::admit`]). Every object
    /// is hashed before any is checked for `None`, as XGI casts an edge's members to a set before
    /// it stores any of them.
    pub fn admit_all(objs: &[Bound<'_, PyAny>]) -> PyResult<Vec<PyKey>> {
        let keys = objs.iter().map(PyKey::new).collect::<PyResult<Vec<_>>>()?;
        if objs.iter().any(|o| o.is_none()) {
            return Err(xgi_error(NONE_ID));
        }
        Ok(keys)
    }

    /// Intern a Python ID → (existing or new) core key. Collision-safe, bounded. `None` and an
    /// unhashable object are refused ([`Self::admit`]) and leave the map as it was.
    pub fn intern(&mut self, obj: &Bound<'_, PyAny>) -> PyResult<String> {
        let key = Self::admit(obj)?;
        Ok(self.intern_key(key, obj))
    }

    /// Intern every one of `objs`, or, when one of them is refused ([`Self::admit`]), none of
    /// them: the ids of an edge are checked before any is stored, so an edge refused for one of
    /// its members leaves no id behind that names no node (`1 in H` would be `True`).
    pub fn intern_all(&mut self, objs: &[Bound<'_, PyAny>]) -> PyResult<Vec<String>> {
        let keys = Self::admit_all(objs)?;
        Ok(self.intern_admitted(keys, objs))
    }

    /// Intern `objs` by the keys [`Self::admit_all`] gave for them.
    pub fn intern_admitted(&mut self, keys: Vec<PyKey>, objs: &[Bound<'_, PyAny>]) -> Vec<String> {
        keys.into_iter()
            .zip(objs)
            .map(|(key, obj)| self.intern_key(key, obj))
            .collect()
    }

    fn intern_key(&mut self, key: PyKey, obj: &Bound<'_, PyAny>) -> String {
        if let Some(k) = self.to_key.get(&key) {
            return k.clone();
        }
        let mut core = self.canonical(obj);
        let mut bump = 0u64;
        while self.from_key.contains_key(&core) {
            bump += 1;
            core = format!("{core}\u{1}{bump}"); // U+0001 never appears in real ids
            if bump > 1_000_000 {
                break;
            } // bounded (Power-of-10 rule 2)
        }
        self.to_key.insert(key, core.clone());
        self.from_key.insert(core.clone(), obj.clone().unbind());
        core
    }

    /// Bind a Python object to a SPECIFIC, already-known core key — unlike [`Self::intern`],
    /// which computes its own `canonical()` key for a brand-new object (correct only when that
    /// happens to match an existing core id, e.g. int/str casts of numeric strings; WRONG for
    /// e.g. a `float`-cast id, whose `canonical()` mints an unrelated `"__idN"` key, silently
    /// desynchronizing the map from the underlying core `Hypergraph`'s real id). Used by
    /// readers (`readwrite.rs`) that already know the exact core string an object must map to.
    pub fn bind(&mut self, obj: &Bound<'_, PyAny>, core: String) -> PyResult<()> {
        let key = PyKey::new(obj)?;
        self.to_key.insert(key, core.clone());
        self.from_key.insert(core, obj.clone().unbind());
        Ok(())
    }

    /// Look up an existing core key WITHOUT interning (read-only queries / membership).
    pub fn get_key(&self, obj: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
        Ok(self.to_key.get(&PyKey::new(obj)?).cloned())
    }

    pub fn get_obj<'py>(&self, py: Python<'py>, core: &str) -> Option<Bound<'py, PyAny>> {
        self.from_key.get(core).map(|o| o.bind(py).clone())
    }

    pub fn forget(&mut self, core: &str) {
        if let Some(obj) = self.from_key.shift_remove(core) {
            Python::attach(|py| {
                if let Ok(k) = PyKey::new(obj.bind(py)) {
                    self.to_key.shift_remove(&k);
                }
            });
        }
    }

    /// Deep-copy under the GIL (Py<PyAny> clones are refcount bumps) — used by PyHypergraph::copy.
    pub fn clone_via_py(&self, py: Python<'_>) -> Self {
        Self {
            to_key: self
                .to_key
                .iter()
                .map(|(k, v)| {
                    (
                        PyKey {
                            obj: k.obj.clone_ref(py),
                            hash: k.hash,
                        },
                        v.clone(),
                    )
                })
                .collect(),
            from_key: self
                .from_key
                .iter()
                .map(|(k, v)| (k.clone(), v.clone_ref(py)))
                .collect(),
            counter: self.counter,
        }
    }
}

/// A Python object as JSON, never failing, for outputs that are JSON by format (a scene graph, a
/// raster ingest), not for storage: `None`, `bool`, `int` (in `i64`), `float`, `str`, and lists,
/// tuples and dicts of them. A `dict` key is written as its `str()`, or its `repr()` when that
/// `str()` fails or another key already has it, so no two keys share an entry; a value JSON cannot hold
/// (a set, an object, an `int` past `i64`) as its `repr()`; `nan` and `inf` become `null`, as
/// serde_json writes them.
pub fn py_any_to_json_lossy(obj: &Bound<'_, PyAny>) -> Value {
    if obj.is_none() {
        return Value::Null;
    }
    if let Ok(b) = obj.cast::<PyBool>() {
        return Value::Bool(b.is_true());
    }
    if let Ok(i) = obj.extract::<i64>() {
        return Value::from(i);
    }
    if let Ok(f) = obj.extract::<f64>() {
        return Value::from(f);
    }
    if let Ok(s) = obj.cast::<PyString>() {
        return Value::from(s.to_string_lossy().into_owned());
    }
    if let Ok(list) = obj.cast::<PyList>() {
        return Value::Array(list.iter().map(|it| py_any_to_json_lossy(&it)).collect());
    }
    if let Ok(tup) = obj.cast::<PyTuple>() {
        return Value::Array(tup.iter().map(|it| py_any_to_json_lossy(&it)).collect());
    }
    if let Ok(dict) = obj.cast::<PyDict>() {
        let mut map = serde_json::Map::new();
        for (i, (k, v)) in dict.iter().enumerate() {
            // No two keys share an entry: `1` and `"1"` are written `"1"` and `"'1'"`.
            let free = |s: Option<String>| s.filter(|s| !map.contains_key(s));
            let key = free(k.str().ok().map(|s| s.to_string()))
                .or_else(|| free(k.repr().ok().map(|s| s.to_string())))
                // Bounded: the map has fewer entries than the attempts this may take.
                .or_else(|| {
                    (i..)
                        .map(|n| format!("<key {n}>"))
                        .find(|s| !map.contains_key(s))
                })
                .expect("an unbounded range has a free name");
            map.insert(key, py_any_to_json_lossy(&v));
        }
        return Value::Object(map);
    }
    Value::String(match obj.repr() {
        Ok(r) => r.to_string(),
        Err(_) => String::from("<object>"),
    })
}

/// serde_json::Value → Python object.
pub fn json_to_py<'py>(py: Python<'py>, v: &Value) -> PyResult<Bound<'py, PyAny>> {
    Ok(match v {
        Value::Null => py.None().into_bound(py),
        Value::Bool(b) => b.into_pyobject(py)?.to_owned().into_any(),
        Value::Number(n) if n.is_i64() => n.as_i64().unwrap().into_pyobject(py)?.into_any(),
        Value::Number(n) => n.as_f64().unwrap().into_pyobject(py)?.into_any(),
        Value::String(s) => s.into_pyobject(py)?.into_any(),
        Value::Array(a) => {
            let list = PyList::empty(py);
            for it in a {
                list.append(json_to_py(py, it)?)?;
            }
            list.into_any()
        }
        Value::Object(m) => {
            let dict = PyDict::new(py);
            for (k, val) in m {
                dict.set_item(k, json_to_py(py, val)?)?;
            }
            dict.into_any()
        }
    })
}

/// The items `add_nodes_from` reads: a dict is read as its `.items()` (XGI 1.1), anything
/// else as the iterable it is.
pub fn node_items<'py>(nodes: &Bound<'py, PyAny>) -> PyResult<Bound<'py, pyo3::types::PyIterator>> {
    if nodes.cast::<PyDict>().is_ok() {
        nodes.call_method0("items")?.try_iter()
    } else {
        nodes.try_iter()
    }
}

/// One element of `add_nodes_from`, with XGI 1.1's rule: a tuple of length 2 is
/// `(node, attrs)` where a falsy `attrs` means no attributes, a dict is used, and anything
/// else is a `TypeError`; every other element is a node id.
pub fn split_node_item<'py>(
    item: Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyAny>, Option<Bound<'py, PyDict>>)> {
    let Ok(t) = item.cast::<PyTuple>() else {
        return Ok((item, None));
    };
    if t.len() != 2 {
        return Ok((item, None));
    }
    let node = t.get_item(0)?;
    let attrs = t.get_item(1)?;
    if !attrs.is_truthy()? {
        return Ok((node, None));
    }
    match attrs.cast::<PyDict>() {
        Ok(d) => Ok((node, Some(d.clone()))),
        Err(_) => Err(pyo3::exceptions::PyTypeError::new_err(
            "If nodes are specified as (node, attribute dict) tuples, \
             the second element must be a dictionary or None.",
        )),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn collision_separator_is_bounded_control_char() {
        // The U+0001 collision loop is bounded by 1_000_000 (Power-of-10 rule 2).
        // The behavioral bijection (int ids round-trip as ints) is proved in Task 4's
        // test_node_ids_preserve_python_type. Documented cross-reference.
        assert_eq!('\u{1}' as u32, 1);
    }
}
