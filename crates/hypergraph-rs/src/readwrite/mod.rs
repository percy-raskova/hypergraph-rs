//! Read/write hypergraphs in various formats (XGI `xgi/readwrite/*.py` port).

pub mod bigg;
pub mod bipartite;
pub mod edgelist;
pub mod hif;
pub mod incidence;

use thiserror::Error;

/// Error raised by a read/write operation.
#[derive(Debug, Error)]
pub enum ReadWriteError {
    /// The underlying file could not be read or written.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The bytes were not valid JSON.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// The data was structurally invalid for the target format.
    #[error("format error: {0}")]
    Format(String),
}

/// The lines of `text` with their terminators kept, as iterating over a file in Python gives
/// them. The line parsers tell a line holding only `"\n"` (kept) from an empty string (skipped).
pub fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.split_inclusive('\n')
}

pub use bigg::bigg_dict_to_dihypergraph;
pub use bipartite::{
    parse_bipartite_edgelist, read_bipartite_edgelist, read_bipartite_edgelist_from,
    write_bipartite_edgelist, write_bipartite_edgelist_to,
};
pub use edgelist::{
    parse_edgelist, read_edgelist, read_edgelist_from, write_edgelist, write_edgelist_to,
};
pub use hif::{from_hif_dict, read_hif, to_hif_dict, write_hif};
pub use incidence::{
    parse_incidence_matrix, read_incidence_matrix, read_incidence_matrix_from,
    write_incidence_matrix, write_incidence_matrix_to,
};
