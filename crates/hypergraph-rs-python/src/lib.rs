//! PyO3 bindings for hypergraph-rs — the `_core` extension module.
//!
//! The pure-Python `hypergraph_rs/` package (mirroring XGI's `__init__.py`) imports from this
//! extension. Deliberate core deviations (spec Sec3.1) are shimmed back to XGI behavior HERE.
//!
//! The functions and methods bound here carry XGI's own docstrings, included from `xgi-docs/` (see
//! `tools/xgi_docstrings.py`): numpydoc for Python's `help()`, not Markdown for rustdoc, so the
//! Markdown lints on doc comments do not apply to them.
#![allow(clippy::doc_lazy_continuation)]

use pyo3::prelude::*;

mod algorithms; // Task 9
mod attrs;
mod convert; // Task 12
mod dihypergraph; // Task 6
mod errors;
mod fileio;
mod generators; // Task 10
mod hypergraph;
mod linalg; // Task 8
mod network;
mod pyid;
#[cfg(feature = "cells3d")]
mod raster; // Phase I Task 8
mod readwrite; // Task 12
mod seed; // Task 7
mod simplicial; // Task 7
mod spectral; // parity batch 7
mod stats; // Task 11
mod utils; // Task 12
mod views; // Task 5

#[pymodule]
fn _hypergraph_rs_core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    errors::register(m)?;
    hypergraph::register(m)?;
    views::register(m)?;
    dihypergraph::register(m)?;
    simplicial::register(m)?;
    linalg::register(m)?;
    spectral::register(m)?;
    algorithms::register(m)?;
    generators::register(m)?;
    stats::register(m)?;
    convert::register(m)?;
    readwrite::register(m)?;
    utils::register(m)?;
    #[cfg(feature = "cells3d")]
    raster::register(m)?;
    Ok(())
}
