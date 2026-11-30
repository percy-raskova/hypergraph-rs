//! Opening files the way XGI's readwrite functions do, through `xopen` (xopen 2.x).
//!
//! A file is a path (`str`, `bytes` or `os.PathLike`) or a file object. Writing picks the
//! compression from `format=` or else from the extension (`.gz`, `.bz2`, `.xz`, `.zst`); reading
//! picks it from the extension or else from the first bytes. gzip runs in Rust (flate2); bzip2 and
//! xz go through Python's `bz2` and `lzma`, zstd through `compression.zstd` (Python 3.14) or the
//! `zstandard` package. Text is decoded and encoded with the codec named by `encoding`.

use std::io::{Read, Write};
use std::path::PathBuf;

use pyo3::exceptions::{PyImportError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyString};

/// A compression format xopen knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Compression {
    Plain,
    Gzip,
    Bzip2,
    Xz,
    Zstd,
}

impl Compression {
    /// xopen's `format=` names.
    fn from_name(name: &str) -> PyResult<Self> {
        match name {
            "gz" => Ok(Self::Gzip),
            "bz2" => Ok(Self::Bzip2),
            "xz" => Ok(Self::Xz),
            "zst" => Ok(Self::Zstd),
            _ => Err(PyValueError::new_err(format!(
                "Format not supported: {name}. Choose one of: 'gz', 'xz', 'bz2', 'zst'"
            ))),
        }
    }

    /// xopen's `_detect_format_from_extension`.
    fn from_extension(name: &str) -> Self {
        for (ext, format) in [
            (".bz2", Self::Bzip2),
            (".xz", Self::Xz),
            (".gz", Self::Gzip),
            (".zst", Self::Zstd),
        ] {
            if name.ends_with(ext) {
                return format;
            }
        }
        Self::Plain
    }

    /// xopen's `_detect_format_from_content`.
    fn from_magic(bytes: &[u8]) -> Self {
        if bytes.starts_with(b"\x1f\x8b") {
            Self::Gzip
        } else if bytes.starts_with(b"BZh") {
            Self::Bzip2
        } else if bytes.starts_with(b"\xfd7zXZ\x00") {
            Self::Xz
        } else if bytes.starts_with(b"\x28\xb5\x2f\xfd") {
            Self::Zstd
        } else {
            Self::Plain
        }
    }

    /// xopen's `XOPEN_DEFAULT_*_COMPRESSION`.
    fn default_level(self) -> i64 {
        match self {
            Self::Plain => 0,
            Self::Gzip => 1,
            Self::Bzip2 => 9,
            Self::Xz => 6,
            Self::Zstd => 3,
        }
    }
}

/// Where a file is read from or written to.
enum Target<'py> {
    Path(PathBuf),
    /// A file object, with its `name` when it has a `str` one (xopen detects the format from it).
    File(Bound<'py, PyAny>, Option<String>),
}

impl<'py> Target<'py> {
    fn new(obj: &Bound<'py, PyAny>) -> PyResult<Self> {
        let py = obj.py();
        let os = py.import("os")?;
        if obj.is_instance_of::<PyString>()
            || obj.is_instance_of::<PyBytes>()
            || obj.is_instance(&os.getattr("PathLike")?)?
        {
            let path: String = os.call_method1("fsdecode", (obj,))?.extract()?;
            return Ok(Self::Path(PathBuf::from(path)));
        }
        if obj.hasattr("read")? || obj.hasattr("write")? {
            let name = obj
                .getattr("name")
                .ok()
                .and_then(|n| n.extract::<String>().ok());
            return Ok(Self::File(obj.clone(), name));
        }
        Err(PyTypeError::new_err(format!(
            "expected str, bytes, os.PathLike or a file object, not {}",
            obj.get_type().name()?
        )))
    }

    fn name(&self) -> Option<String> {
        match self {
            Self::Path(p) => Some(p.to_string_lossy().into_owned()),
            Self::File(_, name) => name.clone(),
        }
    }
}

/// `OSError(errno, strerror, filename)`, which Python turns into `FileNotFoundError` and the other
/// subclasses, with the message `open()` gives.
fn os_error(py: Python<'_>, e: std::io::Error, path: &std::path::Path) -> PyErr {
    let Some(errno) = e.raw_os_error() else {
        return e.into();
    };
    let build = || -> PyResult<PyErr> {
        let strerror = py.import("os")?.call_method1("strerror", (errno,))?;
        let err = py.import("builtins")?.getattr("OSError")?.call1((
            errno,
            strerror,
            path.to_string_lossy().into_owned(),
        ))?;
        Ok(PyErr::from_value(err))
    };
    build().unwrap_or_else(|err| err)
}

/// The zstd module: `compression.zstd` (Python 3.14) or the `zstandard` package.
fn zstd_module(py: Python<'_>) -> PyResult<(Bound<'_, PyModule>, bool)> {
    if let Ok(m) = py.import("compression.zstd") {
        return Ok((m, true));
    }
    py.import("zstandard").map(|m| (m, false)).map_err(|_| {
        PyImportError::new_err("zstd needs Python 3.14 (compression.zstd) or the zstandard package")
    })
}

fn decompress(py: Python<'_>, format: Compression, data: Vec<u8>) -> PyResult<Vec<u8>> {
    let via = |module: &str| -> PyResult<Vec<u8>> {
        py.import(module)?
            .call_method1("decompress", (PyBytes::new(py, &data),))?
            .extract()
    };
    match format {
        Compression::Plain => Ok(data),
        Compression::Gzip => {
            let mut out = Vec::new();
            flate2::read::MultiGzDecoder::new(data.as_slice())
                .read_to_end(&mut out)
                .map_err(|e| {
                    py.import("gzip")
                        .and_then(|g| g.getattr("BadGzipFile"))
                        .and_then(|t| t.call1((e.to_string(),)))
                        .map(PyErr::from_value)
                        .unwrap_or_else(|err| err)
                })?;
            Ok(out)
        }
        Compression::Bzip2 => via("bz2"),
        Compression::Xz => via("lzma"),
        Compression::Zstd => {
            let (m, stdlib) = zstd_module(py)?;
            let raw = PyBytes::new(py, &data);
            if stdlib {
                m.call_method1("decompress", (raw,))?.extract()
            } else {
                m.getattr("ZstdDecompressor")?
                    .call0()?
                    .call_method0("decompressobj")?
                    .call_method1("decompress", (raw,))?
                    .extract()
            }
        }
    }
}

fn compress(py: Python<'_>, format: Compression, level: i64, data: Vec<u8>) -> PyResult<Vec<u8>> {
    let raw = || PyBytes::new(py, &data);
    match format {
        Compression::Plain => Ok(data),
        Compression::Gzip => {
            let level = u32::try_from(level)
                .ok()
                .filter(|l| *l <= 9)
                .ok_or_else(|| PyValueError::new_err("Invalid initialization option"))?;
            let mut enc =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(level));
            enc.write_all(&data)?;
            Ok(enc.finish()?)
        }
        Compression::Bzip2 => py
            .import("bz2")?
            .call_method1("compress", (raw(), level))?
            .extract(),
        Compression::Xz => {
            let kwargs = PyDict::new(py);
            kwargs.set_item("preset", level)?;
            py.import("lzma")?
                .call_method("compress", (raw(),), Some(&kwargs))?
                .extract()
        }
        Compression::Zstd => {
            let (m, stdlib) = zstd_module(py)?;
            let kwargs = PyDict::new(py);
            kwargs.set_item("level", level)?;
            if stdlib {
                m.call_method("compress", (raw(),), Some(&kwargs))?
                    .extract()
            } else {
                m.getattr("ZstdCompressor")?
                    .call((), Some(&kwargs))?
                    .call_method1("compress", (raw(),))?
                    .extract()
            }
        }
    }
}

fn is_utf8(py: Python<'_>, encoding: &str) -> PyResult<bool> {
    let name: String = py
        .import("codecs")?
        .call_method1("lookup", (encoding,))?
        .getattr("name")?
        .extract()?;
    Ok(name == "utf-8")
}

/// The text of `file`: decompressed as xopen would, then decoded with `encoding`. A file object
/// whose `read()` gives `str` is used as it is, as XGI's readers do with text lines.
pub(crate) fn read_text(file: &Bound<'_, PyAny>, encoding: &str) -> PyResult<String> {
    let py = file.py();
    let target = Target::new(file)?;
    let data: Vec<u8> = match &target {
        Target::Path(p) => std::fs::read(p).map_err(|e| os_error(py, e, p))?,
        Target::File(f, _) => {
            let got = f.call_method0("read")?;
            if let Ok(s) = got.cast::<PyString>() {
                return Ok(s.to_str()?.to_owned());
            }
            got.extract()?
        }
    };
    let format = match target.name().map(|n| Compression::from_extension(&n)) {
        Some(Compression::Plain) | None => Compression::from_magic(&data),
        Some(f) => f,
    };
    let data = decompress(py, format, data)?;
    if is_utf8(py, encoding)? {
        if let Ok(s) = String::from_utf8(data.clone()) {
            return Ok(s);
        }
    }
    // Any other codec, and the error for undecodable UTF-8, come from Python's own `decode`.
    PyBytes::new(py, &data)
        .call_method1("decode", (encoding,))?
        .extract()
}

/// The `**kwargs` XGI's writers pass on to `xopen(path, "wb", **kwargs)`.
pub(crate) struct WriteOptions {
    format: Option<Compression>,
    level: Option<i64>,
    /// `encoding=`, which xopen takes only in text mode (`write_hif`).
    pub(crate) encoding: Option<String>,
}

impl WriteOptions {
    pub(crate) fn none() -> Self {
        Self {
            format: None,
            level: None,
            encoding: None,
        }
    }

    /// `compresslevel` and `format` take effect, and in `text_mode` `encoding` too; `threads`
    /// (parallel compression) and `errors` / `newline` (text mode only) are accepted and change
    /// nothing. Any other keyword is the `TypeError` xopen raises.
    pub(crate) fn from_kwargs(
        kwargs: Option<&Bound<'_, PyDict>>,
        text_mode: bool,
    ) -> PyResult<Self> {
        let mut out = Self::none();
        let Some(kwargs) = kwargs else {
            return Ok(out);
        };
        for (k, v) in kwargs.iter() {
            let key: String = k.extract()?;
            match key.as_str() {
                "compresslevel" => out.level = v.extract()?,
                "format" => {
                    out.format = v
                        .extract::<Option<String>>()?
                        .map(|f| Compression::from_name(&f))
                        .transpose()?
                }
                "encoding" if text_mode => out.encoding = Some(v.extract()?),
                "threads" | "errors" | "newline" => {}
                _ => {
                    return Err(PyTypeError::new_err(format!(
                        "xopen() got an unexpected keyword argument '{key}'"
                    )))
                }
            }
        }
        Ok(out)
    }
}

/// Encode `text` with `encoding`, compress it as `options` and the file name say, and write it.
pub(crate) fn write_text(
    file: &Bound<'_, PyAny>,
    text: &str,
    encoding: &str,
    options: &WriteOptions,
) -> PyResult<()> {
    let py = file.py();
    let target = Target::new(file)?;
    let data: Vec<u8> = if is_utf8(py, encoding)? {
        text.as_bytes().to_vec()
    } else {
        PyString::new(py, text)
            .call_method1("encode", (encoding,))?
            .extract()?
    };
    let format = options.format.unwrap_or_else(|| {
        target
            .name()
            .map_or(Compression::Plain, |n| Compression::from_extension(&n))
    });
    let level = options.level.unwrap_or_else(|| format.default_level());
    let data = compress(py, format, level, data)?;
    match &target {
        Target::Path(p) => std::fs::write(p, data).map_err(|e| os_error(py, e, p)),
        Target::File(f, _) => {
            f.call_method1("write", (PyBytes::new(py, &data),))?;
            Ok(())
        }
    }
}
