//! Edgelist read/write (XGI `xgi/readwrite/edgelist.py` port): one edge per line, its members
//! separated by a delimiter.

use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use serde_json::Value;

use super::{lines_of, ReadWriteError};
use crate::Hypergraph;

/// The members on one line, as XGI's `line.strip().split(delimiter)` gives them: split on runs of
/// whitespace when `delimiter` is `None`, else on every occurrence of `delimiter`, keeping empty
/// and unstripped pieces (`"1, 2"` with `","` gives `"1"` and `" 2"`).
///
/// One difference: a line that is empty after stripping gives no members whatever the delimiter
/// (an empty edge). XGI's `"".split(",")` is `[""]`, an edge holding a node named `""`, so an empty
/// edge written with `delimiter=","` reads back as that node; registered as an upstream bug.
pub(crate) fn split_members<'a>(
    line: &'a str,
    delimiter: Option<&str>,
) -> Result<Vec<&'a str>, ReadWriteError> {
    let line = line.trim();
    match delimiter {
        None => Ok(line.split_whitespace().collect()),
        Some("") => Err(ReadWriteError::Format("empty separator".into())),
        Some(_) if line.is_empty() => Ok(Vec::new()),
        Some(d) => Ok(line.split(d).collect()),
    }
}

/// The part of `line` before the first `comments` token, or `None` when that part is empty and
/// the line is to be skipped. XGI skips only a line that is empty after cutting the comment, so a
/// line holding just a newline is kept (it is an empty edge), and with `comments = None` nothing
/// is cut or skipped.
pub(crate) fn strip_comment<'a>(line: &'a str, comments: Option<&str>) -> Option<&'a str> {
    let Some(c) = comments else {
        return Some(line);
    };
    let line = match line.find(c) {
        Some(p) => &line[..p],
        None => line,
    };
    (!line.is_empty()).then_some(line)
}

/// Parse lines into a hypergraph, one edge per line, edge ids auto-assigned from `0`. XGI
/// `parse_edgelist`. Lines may keep their line terminators, as a file read line by line gives
/// them: a line holding only `"\n"` is an empty edge, an empty string is skipped.
///
/// ```
/// use hypergraph_rs::readwrite::edgelist::parse_edgelist;
///
/// let h = parse_edgelist(["1 2 3", "# a comment", "3 4"], None, Some("#")).unwrap();
/// assert_eq!(h.num_edges(), 2);
/// assert_eq!(h.num_nodes(), 4);
/// ```
pub fn parse_edgelist<I, S>(
    lines: I,
    delimiter: Option<&str>,
    comments: Option<&str>,
) -> Result<Hypergraph, ReadWriteError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut h = Hypergraph::new();
    for raw in lines {
        let Some(line) = strip_comment(raw.as_ref(), comments) else {
            continue;
        };
        let members = split_members(line, delimiter)?
            .into_iter()
            .map(str::to_string)
            .collect();
        h.add_edge(members, None, Value::Null)
            .map_err(|e| ReadWriteError::Format(format!("bad edge line: {e}")))?;
    }
    Ok(h)
}

/// Read an edgelist from any reader. See [`parse_edgelist`].
pub fn read_edgelist_from<R: Read>(
    reader: R,
    delimiter: Option<&str>,
    comments: Option<&str>,
) -> Result<Hypergraph, ReadWriteError> {
    let mut text = String::new();
    BufReader::new(reader).read_to_string(&mut text)?;
    parse_edgelist(lines_of(&text), delimiter, comments)
}

/// Read an edgelist file. XGI `read_edgelist`.
pub fn read_edgelist(
    path: impl AsRef<Path>,
    delimiter: Option<&str>,
    comments: Option<&str>,
) -> Result<Hypergraph, ReadWriteError> {
    read_edgelist_from(std::fs::File::open(path)?, delimiter, comments)
}

/// Write one line per edge, its members joined by `delimiter`. XGI `write_edgelist`.
pub fn write_edgelist_to<W: Write>(
    h: &Hypergraph,
    writer: W,
    delimiter: &str,
) -> Result<(), ReadWriteError> {
    let mut w = BufWriter::new(writer);
    for eid in h.edge_ids() {
        let members = h.members(&eid).unwrap_or_default();
        w.write_all(members.join(delimiter).as_bytes())?;
        w.write_all(b"\n")?;
    }
    w.flush()?;
    Ok(())
}

/// Write an edgelist file. XGI `write_edgelist`.
pub fn write_edgelist(
    h: &Hypergraph,
    path: impl AsRef<Path>,
    delimiter: &str,
) -> Result<(), ReadWriteError> {
    write_edgelist_to(h, std::fs::File::create(path)?, delimiter)
}
