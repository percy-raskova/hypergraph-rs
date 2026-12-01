//! The largest eigenpair of a symmetric matrix, for the spectral centralities.
//!
//! [`largest_eigenpair`] runs the Lanczos method with full
//! reorthogonalization, restarted from the best Ritz vector, and reads the
//! Ritz pairs off the tridiagonal matrix with the implicit QL method. It
//! returns the eigenpair of the largest *algebraic* eigenvalue: for a
//! nonnegative irreducible matrix that is the Perron root, whose eigenvector
//! is the only positive one. Power iteration and ARPACK's `which="LM"` (the
//! largest magnitude, which XGI asks for) cannot tell `ρ` from `−ρ`, which a
//! bipartite graph has as well (register D71); the algebraic order can.
//!
//! The matrix is given by its product, so dense and sparse matrices share the
//! solver. Every loop is bounded by the number of products allowed.

/// Dimension of the Krylov space built between restarts.
const KRYLOV_DIM: usize = 40;

/// The eigenpair [`largest_eigenpair`] found.
#[derive(Debug, Clone)]
pub(crate) struct Eigenpair {
    /// The Rayleigh quotient `uᵀMu` of `vector`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub value: f64,
    /// A unit eigenvector (2-norm 1), with the sign the iteration left it.
    pub vector: Vec<f64>,
    /// Whether `‖Mu − value·u‖₂ ≤ tol · |value|` was reached.
    pub converged: bool,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn norm2(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// `y += alpha * x`.
fn axpy(alpha: f64, x: &[f64], y: &mut [f64]) {
    for (yi, xi) in y.iter_mut().zip(x) {
        *yi += alpha * xi;
    }
}

/// `v / ‖v‖₂`, or the uniform unit vector when `v` is zero.
fn unit(v: &[f64]) -> Vec<f64> {
    let norm = norm2(v);
    if norm > 0.0 && norm.is_finite() {
        v.iter().map(|x| x / norm).collect()
    } else {
        let c = 1.0 / (v.len() as f64).sqrt();
        vec![c; v.len()]
    }
}

/// Eigenvalues and eigenvectors of the symmetric tridiagonal matrix with
/// diagonal `d` and off-diagonal `e` (`e[i]` joins `i` and `i + 1`; `e` has
/// `d.len() − 1` entries), by the implicit QL method with Wilkinson shifts
/// (`tql2`/`tqli`). On return `d` holds the eigenvalues and column `k` of the
/// result (`z[i][k]`) the unit eigenvector of `d[k]`.
fn tridiagonal_eigen(d: &mut [f64], e: &[f64]) -> Vec<Vec<f64>> {
    let n = d.len();
    let mut e: Vec<f64> = e.iter().copied().chain(std::iter::once(0.0)).collect();
    let mut z = vec![vec![0.0f64; n]; n];
    for (i, row) in z.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for l in 0..n {
        // 60 sweeps per eigenvalue is far more than QL ever needs (it
        // converges cubically); the bound keeps the loop finite.
        for _ in 0..60 {
            let mut m = l;
            while m + 1 < n {
                let dd = d[m].abs() + d[m + 1].abs();
                if e[m].abs() <= f64::EPSILON * dd {
                    break;
                }
                m += 1;
            }
            if m == l {
                break;
            }
            let mut g = (d[l + 1] - d[l]) / (2.0 * e[l]);
            let mut r = g.hypot(1.0);
            g = d[m] - d[l] + e[l] / (g + if g >= 0.0 { r } else { -r });
            let (mut s, mut c, mut p) = (1.0f64, 1.0f64, 0.0f64);
            let mut deflated = false;
            let mut i = m;
            while i > l {
                i -= 1;
                let f = s * e[i];
                let b = c * e[i];
                r = f.hypot(g);
                e[i + 1] = r;
                if r == 0.0 {
                    d[i + 1] -= p;
                    e[m] = 0.0;
                    deflated = true;
                    break;
                }
                s = f / r;
                c = g / r;
                g = d[i + 1] - p;
                r = (d[i] - g) * s + 2.0 * c * b;
                p = s * r;
                d[i + 1] = g + p;
                g = c * r - b;
                for row in z.iter_mut() {
                    let f = row[i + 1];
                    row[i + 1] = s * row[i] + c * f;
                    row[i] = c * row[i] - s * f;
                }
            }
            if deflated {
                continue;
            }
            d[l] -= p;
            e[l] = g;
            e[m] = 0.0;
        }
    }
    z
}

/// The eigenpair of the largest algebraic eigenvalue of the symmetric
/// `n × n` matrix `M`, given as `matvec(x, y)` setting `y = Mx`.
///
/// `start` seeds the Krylov space; it must not be orthogonal to the wanted
/// eigenvector (a positive vector never is, for the Perron vector of a
/// nonnegative irreducible matrix). Stops when the residual
/// `‖Mu − θu‖₂ ≤ tol · |θ|`, or after `max_matvecs` products (each restart
/// may finish its Krylov space first, so the bound can be passed by at most
/// one cycle's worth).
pub(crate) fn largest_eigenpair(
    n: usize,
    mut matvec: impl FnMut(&[f64], &mut [f64]),
    start: &[f64],
    tol: f64,
    max_matvecs: usize,
) -> Eigenpair {
    assert_eq!(start.len(), n, "start vector has the wrong length");
    if n == 0 {
        return Eigenpair {
            value: 0.0,
            vector: Vec::new(),
            converged: true,
        };
    }
    let krylov = n.min(KRYLOV_DIM);
    let mut q = unit(start);
    let mut used = 0usize;
    let mut w = vec![0.0f64; n];
    let mut norm_est = 0.0f64;
    loop {
        let mut basis: Vec<Vec<f64>> = vec![q];
        let mut alphas: Vec<f64> = Vec::with_capacity(krylov);
        let mut betas: Vec<f64> = Vec::with_capacity(krylov);
        loop {
            let j = basis.len() - 1;
            matvec(&basis[j], &mut w);
            used += 1;
            let alpha = dot(&basis[j], &w);
            axpy(-alpha, &basis[j], &mut w);
            if j > 0 {
                axpy(-betas[j - 1], &basis[j - 1], &mut w);
            }
            // Full reorthogonalization, twice ("twice is enough").
            for _ in 0..2 {
                for v in &basis {
                    let c = dot(v, &w);
                    axpy(-c, v, &mut w);
                }
            }
            alphas.push(alpha);
            let beta = norm2(&w);
            norm_est = norm_est.max(alpha.abs() + beta);
            let breakdown = beta <= 1e-13 * norm_est || !beta.is_finite();
            if breakdown || basis.len() == krylov || used >= max_matvecs {
                break;
            }
            betas.push(beta);
            basis.push(w.iter().map(|x| x / beta).collect());
        }
        let k = alphas.len();
        let mut d = alphas;
        let z = tridiagonal_eigen(&mut d, &betas[..k - 1]);
        let mut top = 0;
        for (i, &v) in d.iter().enumerate() {
            if v > d[top] {
                top = i;
            }
        }
        let mut u = vec![0.0f64; n];
        for (i, v) in basis.iter().enumerate() {
            axpy(z[i][top], v, &mut u);
        }
        let u = unit(&u);
        matvec(&u, &mut w);
        used += 1;
        let theta = dot(&u, &w);
        axpy(-theta, &u, &mut w);
        let residual = norm2(&w);
        let converged = residual <= tol * theta.abs();
        if converged || used >= max_matvecs {
            return Eigenpair {
                value: theta,
                vector: u,
                converged,
            };
        }
        q = u;
    }
}

/// `y = Mx` for a CSR matrix.
pub(crate) fn csr_matvec(m: &sprs::CsMat<f64>, x: &[f64], y: &mut [f64]) {
    for (row, vec) in m.outer_iterator().enumerate() {
        y[row] = vec.iter().map(|(col, v)| v * x[col]).sum();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dense(m: &[Vec<f64>]) -> impl FnMut(&[f64], &mut [f64]) + '_ {
        move |x, y| {
            for (row, out) in m.iter().zip(y.iter_mut()) {
                *out = dot(row, x);
            }
        }
    }

    fn path(n: usize) -> Vec<Vec<f64>> {
        let mut a = vec![vec![0.0; n]; n];
        for i in 0..n - 1 {
            a[i][i + 1] = 1.0;
            a[i + 1][i] = 1.0;
        }
        a
    }

    #[test]
    fn tridiagonal_eigen_of_a_path() {
        // The path on 6 nodes has eigenvalues 2 cos(kπ/7).
        let mut d = vec![0.0; 6];
        let z = tridiagonal_eigen(&mut d, &[1.0; 5]);
        let mut got = d.clone();
        got.sort_by(f64::total_cmp);
        let mut want: Vec<f64> = (1..=6)
            .map(|k| 2.0 * (k as f64 * std::f64::consts::PI / 7.0).cos())
            .collect();
        want.sort_by(f64::total_cmp);
        for (g, w) in got.iter().zip(&want) {
            assert!((g - w).abs() < 1e-14);
        }
        // columns are orthonormal eigenvectors
        let a = path(6);
        for k in 0..6 {
            let v: Vec<f64> = (0..6).map(|i| z[i][k]).collect();
            assert!((norm2(&v) - 1.0).abs() < 1e-14);
            for i in 0..6 {
                assert!((dot(&a[i], &v) - d[k] * v[i]).abs() < 1e-13);
            }
        }
    }

    #[test]
    fn bipartite_graphs_give_the_perron_pair() {
        // Paths and stars have −ρ in their spectrum; the largest algebraic
        // eigenvalue is ρ and its eigenvector is positive.
        for n in [2usize, 3, 4, 7, 50, 200] {
            let a = path(n);
            let pair = largest_eigenpair(n, dense(&a), &vec![1.0; n], 1e-12, 100_000);
            let rho = 2.0 * (std::f64::consts::PI / (n as f64 + 1.0)).cos();
            assert!(pair.converged, "path {n}");
            assert!(
                (pair.value - rho).abs() < 1e-10,
                "path {n}: {} vs {rho}",
                pair.value
            );
            let sign = pair.vector.iter().sum::<f64>().signum();
            assert!(pair.vector.iter().all(|x| sign * x > 0.0), "path {n}");
        }
        let n = 101;
        let mut star = vec![vec![0.0; n]; n];
        for i in 1..n {
            star[0][i] = 1.0;
            star[i][0] = 1.0;
        }
        let pair = largest_eigenpair(n, dense(&star), &vec![1.0; n], 1e-12, 10_000);
        assert!((pair.value - 10.0).abs() < 1e-10);
        let v0 = pair.vector[0].abs();
        assert!((v0 - 1.0 / 2f64.sqrt()).abs() < 1e-10);
    }

    #[test]
    fn zero_and_tiny_matrices() {
        let pair = largest_eigenpair(1, |_x, y| y[0] = 0.0, &[3.0], 1e-12, 10);
        assert!(pair.converged);
        assert_eq!(pair.vector, vec![1.0]);
        let pair = largest_eigenpair(3, |_x, y| y.fill(0.0), &[1.0, 1.0, 1.0], 1e-12, 10);
        assert!(pair.converged);
        assert_eq!(pair.value, 0.0);
        let empty = largest_eigenpair(0, |_x, _y| {}, &[], 1e-12, 10);
        assert!(empty.vector.is_empty());
    }

    #[test]
    fn the_product_budget_bounds_the_work() {
        let a = path(500);
        let mut calls = 0usize;
        let pair = largest_eigenpair(
            500,
            |x, y| {
                calls += 1;
                for (i, out) in y.iter_mut().enumerate() {
                    *out = dot(&a[i], x);
                }
            },
            &vec![1.0; 500],
            1e-15,
            50,
        );
        assert!(!pair.converged);
        assert!(calls <= 50 + KRYLOV_DIM + 1, "{calls}");
    }
}
