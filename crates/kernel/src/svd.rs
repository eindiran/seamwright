//! Singular values of a small dense matrix, by one-sided Jacobi rotations.

/// `columns = U S V^T`, with `U S` in `scaled` and the columns of `V` in `right`. A column of
/// `scaled` has the length of its singular value.
pub(crate) struct Svd {
    pub scaled: Vec<Vec<f64>>,
    pub right: Vec<Vec<f64>>,
}

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Decomposes a matrix given as its columns.
pub(crate) fn svd(columns: Vec<Vec<f64>>) -> Svd {
    /// Far more than the handful of sweeps that a matrix of this size takes.
    const MAX_SWEEPS: usize = 60;
    let count = columns.len();
    let mut scaled = columns;
    let mut right: Vec<Vec<f64>> = (0..count)
        .map(|i| (0..count).map(|j| f64::from(u8::from(i == j))).collect())
        .collect();
    for _ in 0..MAX_SWEEPS {
        let mut is_done = true;
        for i in 0..count {
            for j in i + 1..count {
                let (norm_i, norm_j) = (dot(&scaled[i], &scaled[i]), dot(&scaled[j], &scaled[j]));
                let overlap = dot(&scaled[i], &scaled[j]);
                if overlap.abs() <= 1e-15 * (norm_i * norm_j).sqrt() || overlap == 0.0 {
                    continue;
                }
                is_done = false;
                let slope = (norm_j - norm_i) / (2.0 * overlap);
                let tangent = slope.signum() / (slope.abs() + slope.hypot(1.0));
                let cosine = 1.0 / tangent.hypot(1.0);
                let sine = cosine * tangent;
                for matrix in [&mut scaled, &mut right] {
                    let (head, tail) = matrix.split_at_mut(j);
                    for (a, b) in head[i].iter_mut().zip(&mut tail[0]) {
                        (*a, *b) = (cosine * *a - sine * *b, sine * *a + cosine * *b);
                    }
                }
            }
        }
        if is_done {
            break;
        }
    }
    Svd { scaled, right }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        /// Multiplying the parts gives the matrix back, and both sets of directions are square
        /// to each other. Matrices with fewer rows than columns are included.
        #[test]
        fn the_parts_make_the_matrix(
            rows in 1_usize..6,
            entries in prop::collection::vec(-10.0..10.0_f64, 30),
        ) {
            let columns: Vec<Vec<f64>> = entries.chunks(rows).take(4).map(<[f64]>::to_vec).collect();
            let columns: Vec<_> = columns.into_iter().filter(|c| c.len() == rows).collect();
            let parts = svd(columns.clone());
            for (j, column) in columns.iter().enumerate() {
                for (row, entry) in column.iter().enumerate() {
                    let sum: f64 =
                        parts.scaled.iter().zip(&parts.right).map(|(s, v)| s[row] * v[j]).sum();
                    prop_assert!((sum - entry).abs() < 1e-9, "{sum} {entry}");
                }
            }
            for i in 0..columns.len() {
                prop_assert!((dot(&parts.right[i], &parts.right[i]) - 1.0).abs() < 1e-9);
                for j in 0..i {
                    prop_assert!(dot(&parts.right[i], &parts.right[j]).abs() < 1e-9);
                    prop_assert!(dot(&parts.scaled[i], &parts.scaled[j]).abs() < 1e-9);
                }
            }
        }
    }
}
