"""Read from and write to the HIF Standard.

For more information on the HIF standard, see the
HIF `project <https://github.com/pszufe/HIF_validators>`_.

XGI parity: ``xgi/readwrite/hif.py``. The files are opened, decompressed and compressed as
xopen would, by the library's own file handling.
"""

import json
from collections import defaultdict
from os.path import dirname, join

from .._hypergraph_rs_core import _read_text, _write_text
from ..convert.hif_dict import from_hif_dict, to_hif_dict

__all__ = ["write_hif", "write_hif_collection", "read_hif", "read_hif_collection"]


def write_hif(H, path, **kwargs):
    """
    A function to write a higher-order network according to the HIF standard.

    For more information, see the HIF `project <https://github.com/pszufe/HIF_validators>`_.

    Parameters
    ----------
    H: Hypergraph, DiHypergraph, or SimplicialComplex object
        The specified higher-order network
    path: string
        The path of the file to read from
    **kwargs : keyword arguments
        Additional keyword arguments to pass to xopen for compression options
        (e.g., compresslevel, threads, format).
        Ignored when writing to plain-text.
    """
    data = to_hif_dict(H, convert_nans=True)

    datastring = json.dumps(data, indent=2)

    _write_text(path, datastring, **kwargs)


def write_hif_collection(H, path, collection_name, **kwargs):
    """
    A function to write a collection of higher-order network according to the HIF standard.

    For more information, see the HIF `project <https://github.com/pszufe/HIF_validators>`_.

    Parameters
    ----------
    H: list or dict of Hypergraph, DiHypergraph, or SimplicialComplex objects
        The specified higher-order network
    path: string
        The path of the file to read from
    collection_name : str
        Name for the collection (used in file names)
    **kwargs : keyword arguments
        Additional keyword arguments to pass to xopen for compression options
        (e.g., compresslevel, threads, format).
    """
    if isinstance(H, list):
        items = enumerate(H)
    elif isinstance(H, dict):
        items = H.items()
    else:
        return
    collection_data = defaultdict(dict)
    for name, network in items:
        fname = f"{path}/{collection_name}_{name}.json"
        collection_data["datasets"][name] = {
            "relative-path": f"{collection_name}_{name}.json"
        }
        write_hif(network, fname, **kwargs)
    collection_data["type"] = "collection"
    datastring = json.dumps(collection_data, indent=2)
    _write_text(f"{path}/{collection_name}_collection_information.json", datastring, **kwargs)


def read_hif(path, nodetype=None, edgetype=None):
    """
    A function to read a file created according to the HIF format.

    For more information, see the HIF `project <https://github.com/pszufe/HIF_validators>`_.

    Parameters
    ----------
    path: str
        The path to the json file
    nodetype: type, optional
        type that the node IDs will be cast to
    edgetype: type, optional
        type that the edge IDs will be cast to

    Returns
    -------
    A Hypergraph, SimplicialComplex, or DiHypergraph object
        The loaded network
    """
    data = json.loads(_read_text(path))

    return from_hif_dict(data, nodetype=nodetype, edgetype=edgetype)


def read_hif_collection(path, nodetype=None, edgetype=None):
    """
    A function to read a collection of files created according to the HIF format.

    There must be a collection information JSON file which has a top-level field "datasets"
    with subfields "relative-path", indicating each dataset's location relative to the
    collection file

    For more information, see the HIF `project <https://github.com/pszufe/HIF_validators>`_.

    Parameters
    ----------
    path: str
        A path to the collection json file.
    nodetype: type, optional
        type that the node IDs will be cast to
    edgetype: type, optional
        type that the edge IDs will be cast to

    Returns
    -------
    A dictionary of Hypergraph, SimplicialComplex, or DiHypergraph objects
        The collection of networks
    """
    with open(path) as file:
        jsondata = json.loads(file.read())

    try:
        collection = {}
        for name, data in jsondata["datasets"].items():
            relpath = data["relative-path"]
            H = read_hif(
                join(dirname(path), relpath), nodetype=nodetype, edgetype=edgetype
            )
            collection[name] = H
        return collection
    except KeyError as e:
        raise ValueError("Data collection is in the wrong format!") from e
