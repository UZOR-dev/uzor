//! Lossless division of money in minor units, seats or layout units.
use std::cmp::Reverse;

/// Allocate signed integer units by largest remainder, ties resolved by input order.
/// Empty or all-zero weights have no distribution. Zero-weight rows stay zero.
pub fn allocate(total: i64, weights: &[u32]) -> Option<Vec<i64>> {
    let weight_sum: u128 = weights.iter().map(|&weight| u128::from(weight)).sum();
    if weight_sum == 0 {
        return None;
    }

    let magnitude = u128::from(total.unsigned_abs());
    let mut shares = Vec::with_capacity(weights.len());
    let mut remainders = Vec::with_capacity(weights.len());
    let mut remaining = magnitude;

    for (index, &weight) in weights.iter().enumerate() {
        let numerator = magnitude * u128::from(weight);
        let share = numerator / weight_sum;
        let remainder = numerator % weight_sum;
        shares.push(share);
        remaining -= share;
        if remainder != 0 {
            remainders.push((Reverse(remainder), index));
        }
    }

    remainders.sort_unstable();
    for (_, index) in remainders.into_iter().take(remaining as usize) {
        shares[index] += 1;
    }

    let sign = i128::from(total.signum());
    Some(
        shares
            .into_iter()
            .map(|share| (sign * share as i128) as i64)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_remainders_and_minimum_signed_value() {
        assert_eq!(allocate(-5, &[1,0,1,1]), Some(vec![-2,0,-2,-1]));
        assert_eq!(allocate(i64::MIN, &[0,u32::MAX]), Some(vec![0,i64::MIN]));
        assert_eq!(allocate(i64::MAX, &[u32::MAX; 2]), Some(vec![1<<62,(1<<62)-1]));
        assert_eq!(allocate(0, &[1]), Some(vec![0]));
        assert_eq!(allocate(1, &[]), None);
        assert_eq!(allocate(0, &[0,0]), None);
    }
    #[test]
    fn sums_and_sign_are_preserved() {
        for t in -99..=99 {
            for w in [[1,2,0,3], [u32::MAX,8,7,u32::MAX], [1,1,1,1]] {
                let v = allocate(t, &w).unwrap();
                assert_eq!(v.iter().sum::<i64>(), t);
                assert!(v.iter().all(|n| *n == 0 || n.signum() == t.signum()));
            }
        }
    }
}
