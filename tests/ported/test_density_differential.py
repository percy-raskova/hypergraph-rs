"""Differential test of ``density`` against the real XGI 1.1 (the test-only oracle) and against exact rationals.

XGI divides Python integers: the count of possible edges is exact at any size, and the quotient is correctly
rounded while the count converts to a float. The library counts exactly in 128 bits and as a scaled float past
that. Below 2**53 possible edges the two quotients are the same float; above, the library's is within a few
units in the last place of the exact rational (the scaled count is a product of at most n / 2 rounded
factors). Past 1.8e308 possible edges XGI raises ``OverflowError`` converting the count to a float, and the
library gives the rational, subnormal or 0 (D85).
"""

import random
from fractions import Fraction
from math import comb

import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402


def _edges(rnd, n, sizes, count):
    sizes = [s for s in sizes if s <= n]
    return [rnd.sample(range(n), rnd.choice(sizes)) for _ in range(count)] + [[u] for u in range(0, n, 7)]


def _exact(edges, n, order=None, max_order=None, ignore_singletons=False) -> Fraction:
    orders = [len(set(e)) - 1 for e in edges]
    if order is not None:
        if ignore_singletons and order == 0:
            return Fraction(0)
        return Fraction(orders.count(order), comb(n, order + 1))
    if max_order is not None:
        numer = sum(o <= max_order for o in orders)
        denom = sum(comb(n, o + 1) for o in range(max_order + 1))
    else:
        numer, denom = len(edges), 2**n - 1
    if ignore_singletons:
        numer -= orders.count(0)
        denom -= n
    if denom == 0:  # no edge of two or more nodes is possible: both libraries give 0
        return Fraction(0)
    return Fraction(numer, denom)


def _kwargs(rnd, n):
    out = [{}, {"ignore_singletons": True}]
    for o in sorted({0, 1, 2, n // 3, n // 2, n - 1, rnd.randrange(n)}):
        out += [{"order": o}, {"max_order": o}, {"max_order": o, "ignore_singletons": True}]
    return out


@pytest.mark.parametrize("seed", range(10))
@pytest.mark.parametrize("n", [6, 40, 99, 130, 300])
def test_density_is_the_exact_quotient(seed, n):
    rnd = random.Random(seed * 1000 + n)
    edges = _edges(rnd, n, (2, 3, 5, 21, n // 2), 25)
    H, X = hr.Hypergraph(edges), xgi_real.Hypergraph(edges)
    n = H.num_nodes  # a node in no edge is not in the network
    assert X.num_nodes == n
    for kwargs in _kwargs(rnd, n):
        exact = _exact(edges, n, **kwargs)
        ours = hr.density(H, **kwargs)
        if exact.denominator < 2**53 and exact.numerator < 2**53:
            assert ours == float(exact), kwargs
        else:
            assert ours == pytest.approx(float(exact), rel=n * 2**-52, abs=0), kwargs
        assert ours == pytest.approx(xgi_real.density(X, **kwargs), rel=n * 2**-52, abs=0), kwargs


def test_d85_more_possible_edges_than_a_float_holds():
    n = 1040
    edges = [list(range(520)), list(range(500, n)), [0, 1], [5, 6, 7]]
    H, X = hr.Hypergraph(edges), xgi_real.Hypergraph(edges)
    for kwargs in [{"order": 519}, {"order": 539}, {"max_order": 519}, {}, {"ignore_singletons": True}]:
        exact = float(_exact(edges, n, **kwargs))
        assert 0 < exact < 2.3e-308  # subnormal
        assert hr.density(H, **kwargs) == pytest.approx(exact, rel=1e-12, abs=0)
        with pytest.raises(OverflowError, match="int too large to convert to float"):
            xgi_real.density(X, **kwargs)
    # With no edge of the order, XGI raises all the same; the library gives 0.
    assert hr.density(H, order=520) == 0.0
    with pytest.raises(OverflowError):
        xgi_real.density(X, order=520)
    # Below the float range both agree, here exactly.
    assert hr.density(H, order=1) == xgi_real.density(X, order=1) == float(_exact(edges, n, order=1))
