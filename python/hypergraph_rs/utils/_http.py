"""HTTP requests for the online data loaders.

XGI parity: ``request_from_url``, ``request_from_url_cached`` and their private helpers are XGI's code
from ``xgi/utils/utilities.py`` (which re-exports them here at XGI's import path). A request is a GET
with ``requests``, which checks certificates by default, retried on 5xx responses and connection
errors. ``requests`` is an optional extra (``pip install 'hypergraph-rs[online]'``), imported only
when a request is made, as XGI imports it.
"""

import time
from functools import cache

from ..exception import XGIError

__all__ = ["request_from_url", "request_from_url_cached"]

# Retry policy for HTTP requests against external hosts.
# 5xx responses and connection errors retry with exponential backoff.
# 4xx responses do not retry: those indicate a real client-side problem
# (bad URL, missing dataset) that will not be fixed by waiting.
_HTTP_RETRY_ATTEMPTS = 3
_HTTP_RETRY_BACKOFF_SECONDS = (1.0, 2.0, 4.0)




def _get_with_retry(url, retries=_HTTP_RETRY_ATTEMPTS, sleep=time.sleep):
    """Issue an HTTP GET with retry on 5xx responses and connection errors.

    4xx responses are not retried: a bad URL or missing dataset will not
    heal with a wait. Connection errors and 5xx responses are retried up to
    ``retries`` times total with exponential backoff from
    ``_HTTP_RETRY_BACKOFF_SECONDS``. Values of ``retries`` larger than the
    backoff schedule reuse the last entry.
    """
    try:
        import requests
    except ImportError as e:
        raise ImportError(
            "The online data loaders request with requests, an optional extra: "
            "`pip install 'hypergraph-rs[online]'`."
        ) from e

    retries = max(1, int(retries))
    last_status = None
    for attempt in range(retries):
        try:
            r = requests.get(url)
        except requests.ConnectionError:
            if attempt == retries - 1:
                raise XGIError("Connection Error!")
            sleep(_backoff_for_attempt(attempt))
            continue

        if r.ok:
            return r
        last_status = r.status_code
        if 500 <= r.status_code < 600 and attempt < retries - 1:
            sleep(_backoff_for_attempt(attempt))
            continue
        break

    raise XGIError(f"Error: HTTP response {last_status}")


def _backoff_for_attempt(attempt):
    """Pick the backoff seconds for a given attempt index.

    Attempts beyond the configured schedule reuse the final entry so that
    callers who set ``retries`` higher than the default do not fall off
    the schedule.
    """
    idx = min(attempt, len(_HTTP_RETRY_BACKOFF_SECONDS) - 1)
    return _HTTP_RETRY_BACKOFF_SECONDS[idx]


def _parse_response(r, mode):
    match mode:
        case "json":
            return r.json()
        case "raw":
            return r.content
        case "text":
            return r.text
        case _:
            raise ValueError(f"Invalid mode: {mode}. Must be 'json', 'raw', or 'text'.")


def request_from_url(url, mode="json", retries=_HTTP_RETRY_ATTEMPTS):
    """HTTP request a URL and return its parsed content.

    Retries on 5xx responses or connection errors with exponential backoff
    to absorb transient outages.

    Parameters
    ----------
    url : str
        The url to request.
    mode : str, optional
        The mode of the request. Can be "json", "raw", or "text".
        If "json", the response is parsed as JSON and returned as a dict.
        If "raw", the raw response content is returned as bytes.
        If "text", the response is returned as a string.
        By default, "json".
    retries : int, optional
        Maximum number of attempts, including the first. Defaults to
        ``_HTTP_RETRY_ATTEMPTS``. 4xx responses never retry regardless of
        this value.

    Returns
    -------
    dict, bytes, or str
        The parsed response in the format selected by ``mode``.

    Raises
    ------
    XGIError
        If the connection fails after retries or if there is a bad HTTP
        request.
    """
    return _parse_response(_get_with_retry(url, retries=retries), mode)


@cache
def request_from_url_cached(url, mode="json", retries=_HTTP_RETRY_ATTEMPTS):
    """HTTP request a URL and return its parsed content, cached by URL.

    Retries on 5xx responses or connection errors (see
    :func:`request_from_url` for the policy). Successful responses are
    cached for the lifetime of the process.

    Parameters
    ----------
    url : str
        The url to request.
    mode : str, optional
        The mode of the request. Can be "json", "raw", or "text".
        If "json", the response is parsed as JSON and returned as a dict.
        If "raw", the raw response content is returned as bytes.
        If "text", the response is returned as a string.
        By default, "json".
    retries : int, optional
        Maximum number of attempts, including the first. Defaults to
        ``_HTTP_RETRY_ATTEMPTS``. Note that the cache key includes
        ``mode`` and ``retries``, so calls with different values are
        cached separately.

    Returns
    -------
    dict, bytes, or str
        The parsed response in the format selected by ``mode``.

    Raises
    ------
    XGIError
        If the connection fails after retries or if there is a bad HTTP
        request.
    """
    return _parse_response(_get_with_retry(url, retries=retries), mode)
