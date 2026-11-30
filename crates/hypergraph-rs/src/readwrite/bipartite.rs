//! Bipartite edgelist read/write (XGI `xgi/readwrite/bipartite.py` port): one `node edge`
//! membership per line.

use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use super::edgelist::strip_comment;
use super::{lines_of, ReadWriteError};
use crate::Hypergraph;

/// The message XGI raises for a line with fewer than two entries.
pub const SHORT_LINE: &str = "Each line must contain at least two entries!";

/// Parse a bipartite edgelist: on each line the node is entry 0 and the edge entry 1 (swapped
/// when `dual`); further entries are ignored. XGI `parse_bipartite_edgelist`. Entries are split
/// as XGI's `line.strip().split(delimiter)` splits them, so with a delimiter, empty and
/// unstripped entries are kept. A line with fewer than two entries is an error, a whitespace-only
/// line included; only a line that is empty after cutting the comment is skipped.
///
/// ```
/// use hypergraph_rs::readwrite::bipartite::parse_bipartite_edgelist;
///
/// let h = parse_bipartite_edgelist(["1 e0", "2 e0", "2 e1"], None, Some("#"), false).unwrap();
/// assert_eq!(h.num_edges(), 2);
/// ```
pub fn parse_bipartite_edgelist<I, S>(
    lines: I,
    delimiter: Option<&str>,
    comments: Option<&str>,
    dual: bool,
) -> Result<Hypergraph, ReadWriteError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut h = Hypergraph::new();
    let (node_col, edge_col) = if dual { (1, 0) } else { (0, 1) };
    for raw in lines {
        let Some(line) = strip_comment(raw.as_ref(), comments) else {
            continue;
        };
        let line = line.trim();
        let toks: Vec<&str> = match delimiter {
            None => line.split_whitespace().collect(),
            Some("") => return Err(ReadWriteError::Format("empty separator".into())),
            Some(d) => line.split(d).collect(),
        };
        if toks.len() < 2 {
            return Err(ReadWriteError::Format(SHORT_LINE.into()));
        }
        h.add_node_to_edge(toks[edge_col], toks[node_col])
            .map_err(|e| ReadWriteError::Format(format!("bad incidence: {e}")))?;
    }
    Ok(h)
}

/// Read a bipartite edgelist from any reader. See [`parse_bipartite_edgelist`].
pub fn read_bipartite_edgelist_from<R: Read>(
    reader: R,
    delimiter: Option<&str>,
    comments: Option<&str>,
    dual: bool,
) -> Result<Hypergraph, ReadWriteError> {
    let mut text = String::new();
    BufReader::new(reader).read_to_string(&mut text)?;
    parse_bipartite_edgelist(lines_of(&text), delimiter, comments, dual)
}

/// Read a bipartite edgelist file. XGI `read_bipartite_edgelist`.
pub fn read_bipartite_edgelist(
    path: impl AsRef<Path>,
    delimiter: Option<&str>,
    comments: Option<&str>,
    dual: bool,
) -> Result<Hypergraph, ReadWriteError> {
    read_bipartite_edgelist_from(std::fs::File::open(path)?, delimiter, comments, dual)
}

/// Write one `node<delimiter>edge` line per membership. XGI `write_bipartite_edgelist`.
pub fn write_bipartite_edgelist_to<W: Write>(
    h: &Hypergraph,
    writer: W,
    delimiter: &str,
) -> Result<(), ReadWriteError> {
    let mut w = BufWriter::new(writer);
    for eid in h.edge_ids() {
        for node in h.members(&eid).unwrap_or_default() {
            w.write_all(node.as_bytes())?;
            w.write_all(delimiter.as_bytes())?;
            w.write_all(eid.as_bytes())?;
            w.write_all(b"\n")?;
        }
    }
    w.flush()?;
    Ok(())
}

/// Write a bipartite edgelist file. XGI `write_bipartite_edgelist`.
pub fn write_bipartite_edgelist(
    h: &Hypergraph,
    path: impl AsRef<Path>,
    delimiter: &str,
) -> Result<(), ReadWriteError> {
    write_bipartite_edgelist_to(h, std::fs::File::create(path)?, delimiter)
}
