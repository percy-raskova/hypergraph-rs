//! Incidence-matrix read/write (XGI `xgi/readwrite/incidence.py` port): rows are nodes, columns
//! are edges, a nonzero cell is a membership.
//!
//! Differences from XGI, both registered: the writer emits integer `0`/`1` cells where numpy's
//! `savetxt` writes `%.18e` floats, and the reader keeps every row as a node (an all-zero row is an
//! isolated node) with edges in column order, where XGI's `from_incidence_matrix` adds only nodes
//! that belong to an edge, in row-major order of first appearance.

use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use serde_json::Value;

use super::{lines_of, ReadWriteError};
use crate::Hypergraph;

/// Parse a dense incidence matrix the way `numpy.loadtxt` reads one: text after the first
/// `comments` token is cut, blank lines are skipped, cells are split on `delimiter` (whitespace
/// when `None`) and read as floats. A cell that is not a number, or a row whose length differs
/// from the first row's, is an error. Node ids are the row indices and edge ids the column
/// indices, as strings; a column without a nonzero cell gives no edge.
///
/// ```
/// use hypergraph_rs::readwrite::incidence::parse_incidence_matrix;
///
/// let h = parse_incidence_matrix(["1 0", "1 1", "0 0"], None, Some("#")).unwrap();
/// assert_eq!(h.num_nodes(), 3);
/// assert_eq!(h.members("1").unwrap(), vec!["1".to_string()]);
/// ```
pub fn parse_incidence_matrix<I, S>(
    lines: I,
    delimiter: Option<&str>,
    comments: Option<&str>,
) -> Result<Hypergraph, ReadWriteError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut rows: Vec<Vec<f64>> = Vec::new();
    for (lineno, raw) in lines.into_iter().enumerate() {
        let mut line = raw.as_ref();
        if let Some(c) = comments.filter(|c| !c.is_empty()) {
            if let Some(p) = line.find(c) {
                line = &line[..p];
            }
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let cells: Vec<&str> = match delimiter {
            None => line.split_whitespace().collect(),
            Some("") => return Err(ReadWriteError::Format("empty separator".into())),
            Some(d) => line.split(d).map(str::trim).collect(),
        };
        let row = cells
            .iter()
            .map(|c| {
                c.parse::<f64>().map_err(|_| {
                    ReadWriteError::Format(format!(
                        "could not convert string {c:?} to float64 at row {lineno}"
                    ))
                })
            })
            .collect::<Result<Vec<f64>, _>>()?;
        if let Some(first) = rows.first() {
            if first.len() != row.len() {
                return Err(ReadWriteError::Format(format!(
                    "the number of columns changed from {} to {} at row {lineno}",
                    first.len(),
                    row.len()
                )));
            }
        }
        rows.push(row);
    }

    let n_nodes = rows.len();
    let n_edges = rows.first().map_or(0, Vec::len);
    let mut h = Hypergraph::new();
    h.add_nodes_from((0..n_nodes).map(|i| (i.to_string(), Value::Null)));
    let mut columns: Vec<Vec<String>> = vec![Vec::new(); n_edges];
    for (r, row) in rows.iter().enumerate() {
        for (column, &cell) in columns.iter_mut().zip(row) {
            // NaN is nonzero, as in scipy's coo_array.
            if cell != 0.0 {
                column.push(r.to_string());
            }
        }
    }
    for (e, members) in columns.into_iter().enumerate() {
        if members.is_empty() {
            continue;
        }
        h.add_edge(members, Some(e.to_string()), Value::Null)
            .map_err(|err| ReadWriteError::Format(format!("column {e}: {err}")))?;
    }
    Ok(h)
}

/// Read an incidence matrix from any reader. See [`parse_incidence_matrix`].
pub fn read_incidence_matrix_from<R: Read>(
    reader: R,
    delimiter: Option<&str>,
    comments: Option<&str>,
) -> Result<Hypergraph, ReadWriteError> {
    let mut text = String::new();
    BufReader::new(reader).read_to_string(&mut text)?;
    parse_incidence_matrix(lines_of(&text), delimiter, comments)
}

/// Read an incidence-matrix file. XGI `read_incidence_matrix`.
pub fn read_incidence_matrix(
    path: impl AsRef<Path>,
    delimiter: Option<&str>,
    comments: Option<&str>,
) -> Result<Hypergraph, ReadWriteError> {
    read_incidence_matrix_from(std::fs::File::open(path)?, delimiter, comments)
}

/// Write the dense incidence matrix: rows are nodes and columns edges, both in insertion order,
/// a cell `1` for a membership and `0` otherwise. XGI `write_incidence_matrix`.
pub fn write_incidence_matrix_to<N, E, M, W: Write>(
    h: &Hypergraph<N, E, M>,
    writer: W,
    delimiter: &str,
) -> Result<(), ReadWriteError> {
    let nodes = h.node_ids();
    let row_of: std::collections::HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect();
    let edges = h.edge_ids();
    let mut cells = vec![vec![false; edges.len()]; nodes.len()];
    for (col, e) in edges.iter().enumerate() {
        for m in h.members(e).unwrap_or_default() {
            if let Some(&row) = row_of.get(m.as_str()) {
                cells[row][col] = true;
            }
        }
    }
    let mut w = BufWriter::new(writer);
    for row in cells {
        let line: Vec<&str> = row.iter().map(|&c| if c { "1" } else { "0" }).collect();
        w.write_all(line.join(delimiter).as_bytes())?;
        w.write_all(b"\n")?;
    }
    w.flush()?;
    Ok(())
}

/// Write an incidence-matrix file. XGI `write_incidence_matrix`.
pub fn write_incidence_matrix(
    h: &Hypergraph,
    path: impl AsRef<Path>,
    delimiter: &str,
) -> Result<(), ReadWriteError> {
    write_incidence_matrix_to(h, std::fs::File::create(path)?, delimiter)
}
