//! Code-size-minimized sorting helpers for Wasm targets.
//!
//! On native targets, these forward directly to `slice::sort_*` for zero overhead.
//! On `wasm32`, each call site delegates to a single non-generic `#[inline(never)]`
//! index-based mergesort (stable) or heapsort (unstable) plus an in-place cycle
//! permutation applier, eliminating per-closure and per-type machine-code bloat
//! with zero `unsafe`.

use std::cmp::Ordering;

/// Stable sort equivalent to `slice.sort_by(cmp)`.
#[inline(always)]
pub fn sort_by<T, F: FnMut(&T, &T) -> Ordering>(slice: &mut [T], cmp: F) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        slice.sort_by(cmp);
    }
    #[cfg(target_arch = "wasm32")]
    {
        sort_stable_erased(slice, cmp);
    }
}

/// Stable key sort equivalent to `slice.sort_by_key(key)`.
#[inline(always)]
pub fn sort_by_key<T, K: Ord, F: FnMut(&T) -> K>(slice: &mut [T], mut key: F) {
    sort_by(slice, |a, b| key(a).cmp(&key(b)));
}

/// Unstable sort equivalent to `slice.sort_unstable_by(cmp)`.
#[inline(always)]
pub fn sort_unstable_by<T, F: FnMut(&T, &T) -> Ordering>(slice: &mut [T], cmp: F) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        slice.sort_unstable_by(cmp);
    }
    #[cfg(target_arch = "wasm32")]
    {
        sort_unstable_erased(slice, cmp);
    }
}

/// Unstable key sort equivalent to `slice.sort_unstable_by_key(key)`.
#[inline(always)]
pub fn sort_unstable_by_key<T, K: Ord, F: FnMut(&T) -> K>(slice: &mut [T], mut key: F) {
    sort_unstable_by(slice, |a, b| key(a).cmp(&key(b)));
}

#[cfg(any(target_arch = "wasm32", test))]
fn sort_stable_erased<T, F: FnMut(&T, &T) -> Ordering>(slice: &mut [T], mut cmp: F) {
    let len = slice.len();
    if len <= 1 {
        return;
    }
    let mut perm = mergesort_indices(len, &mut |i, j| cmp(&slice[i], &slice[j]));
    apply_permutation(&mut perm, &mut |i, j| slice.swap(i, j));
}

#[cfg(any(target_arch = "wasm32", test))]
fn sort_unstable_erased<T, F: FnMut(&T, &T) -> Ordering>(slice: &mut [T], mut cmp: F) {
    let len = slice.len();
    if len <= 1 {
        return;
    }
    let mut perm = heapsort_indices(len, &mut |i, j| cmp(&slice[i], &slice[j]));
    apply_permutation(&mut perm, &mut |i, j| slice.swap(i, j));
}

/// Compute a stable sorted index permutation using bottom-up mergesort.
///
/// The returned `perm` satisfies `result[k] = original[perm[k]]`.
#[cfg(any(target_arch = "wasm32", test))]
#[inline(never)]
fn mergesort_indices(len: usize, cmp: &mut dyn FnMut(usize, usize) -> Ordering) -> Vec<usize> {
    if len <= 1 {
        return (0..len).collect();
    }
    let mut src: Vec<usize> = (0..len).collect();
    let mut dst: Vec<usize> = vec![0; len];
    let mut width = 1;
    while width < len {
        let mut left = 0;
        while left < len {
            let mid = (left + width).min(len);
            let right = (left + width * 2).min(len);
            let mut i = left;
            let mut j = mid;
            let mut k = left;
            while i < mid && j < right {
                if cmp(src[i], src[j]) != Ordering::Greater {
                    dst[k] = src[i];
                    i += 1;
                } else {
                    dst[k] = src[j];
                    j += 1;
                }
                k += 1;
            }
            if i < mid {
                dst[k..right].copy_from_slice(&src[i..mid]);
            } else if j < right {
                dst[k..right].copy_from_slice(&src[j..right]);
            }
            left = right;
        }
        std::mem::swap(&mut src, &mut dst);
        width *= 2;
    }
    src
}

/// Compute a sorted index permutation using in-place heapsort (O(n log n) worst case).
///
/// The returned `perm` satisfies `result[k] = original[perm[k]]`.
#[cfg(any(target_arch = "wasm32", test))]
#[inline(never)]
fn heapsort_indices(len: usize, cmp: &mut dyn FnMut(usize, usize) -> Ordering) -> Vec<usize> {
    fn sift_down(
        idx: &mut [usize],
        mut root: usize,
        end: usize,
        cmp: &mut dyn FnMut(usize, usize) -> Ordering,
    ) {
        loop {
            let left = root * 2 + 1;
            if left >= end {
                break;
            }
            let mut max_child = left;
            let right = left + 1;
            if right < end && cmp(idx[left], idx[right]) == Ordering::Less {
                max_child = right;
            }
            if cmp(idx[root], idx[max_child]) != Ordering::Less {
                break;
            }
            idx.swap(root, max_child);
            root = max_child;
        }
    }

    let mut idx: Vec<usize> = (0..len).collect();
    if len <= 1 {
        return idx;
    }
    let mut start = len / 2;
    while start > 0 {
        start -= 1;
        sift_down(&mut idx, start, len, cmp);
    }
    let mut end = len;
    while end > 1 {
        end -= 1;
        idx.swap(0, end);
        sift_down(&mut idx, 0, end, cmp);
    }
    idx
}

/// Rearrange elements in place according to `perm` where `result[k] = original[perm[k]]`.
///
/// Runs in O(n) time with zero heap allocations and minimal swaps.
#[cfg(any(target_arch = "wasm32", test))]
#[inline(never)]
fn apply_permutation(perm: &mut [usize], swap: &mut dyn FnMut(usize, usize)) {
    for i in 0..perm.len() {
        let mut dst = i;
        let mut src = perm[dst];
        if src == dst {
            continue;
        }
        while src != i {
            swap(dst, src);
            perm[dst] = dst;
            dst = src;
            src = perm[dst];
        }
        perm[dst] = dst;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg_next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    fn check_all_variants(input: Vec<(i32, usize)>) {
        let mut expected_stable = input.clone();
        expected_stable.sort_by(|a, b| a.0.cmp(&b.0));

        let mut via_public_stable = input.clone();
        sort_by(&mut via_public_stable, |a, b| a.0.cmp(&b.0));
        assert_eq!(via_public_stable, expected_stable);

        let mut via_public_stable_key = input.clone();
        sort_by_key(&mut via_public_stable_key, |x| x.0);
        assert_eq!(via_public_stable_key, expected_stable);

        let mut via_mergesort = input.clone();
        sort_stable_erased(&mut via_mergesort, |a, b| a.0.cmp(&b.0));
        assert_eq!(via_mergesort, expected_stable, "mergesort must preserve exact stability");

        let expected_keys: Vec<i32> = expected_stable.iter().map(|x| x.0).collect();

        let mut via_public_unstable = input.clone();
        sort_unstable_by(&mut via_public_unstable, |a, b| a.0.cmp(&b.0));
        assert_eq!(via_public_unstable.iter().map(|x| x.0).collect::<Vec<_>>(), expected_keys);

        let mut via_public_unstable_key = input.clone();
        sort_unstable_by_key(&mut via_public_unstable_key, |x| x.0);
        assert_eq!(via_public_unstable_key.iter().map(|x| x.0).collect::<Vec<_>>(), expected_keys);

        let mut via_heapsort = input.clone();
        sort_unstable_erased(&mut via_heapsort, |a, b| a.0.cmp(&b.0));
        let mut sorted_pairs = via_heapsort.clone();
        sorted_pairs.sort();
        let mut expected_pairs = input;
        expected_pairs.sort();
        assert_eq!(via_heapsort.iter().map(|x| x.0).collect::<Vec<_>>(), expected_keys);
        assert_eq!(sorted_pairs, expected_pairs, "heapsort must be a true permutation");
    }

    #[test]
    fn boundary_sizes() {
        check_all_variants(vec![]);
        check_all_variants(vec![(42, 0)]);
        check_all_variants(vec![(1, 0), (2, 1)]);
        check_all_variants(vec![(2, 0), (1, 1)]);
        check_all_variants(vec![(5, 0), (5, 1)]);
    }

    #[test]
    fn duplicates_and_reverse() {
        check_all_variants((0..200).rev().map(|i| (i, 200 - i as usize)).collect());
        check_all_variants((0..128).map(|i| (7, i)).collect());
        check_all_variants((0..128_usize).map(|i| (((i * 37) % 5) as i32, i)).collect());
    }

    #[test]
    fn random_sequences_match_std() {
        let mut state = 0x9E37_79B9_7F4A_7C15;
        for &len in &[3, 4, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 257, 1024] {
            let input: Vec<(i32, usize)> = (0..len)
                .map(|i| ((lcg_next(&mut state) % 30) as i32 - 15, i))
                .collect();
            check_all_variants(input);
        }
    }

    #[test]
    fn direct_mergesort_and_heapsort_indices() {
        let data = vec!['a', 'b', 'c'];
        let mut perm = vec![2, 0, 1];
        let mut applied = data.clone();
        apply_permutation(&mut perm, &mut |i, j| applied.swap(i, j));
        assert_eq!(applied, vec!['c', 'a', 'b']);

        let items = vec![(3, 'a'), (1, 'b'), (3, 'c'), (2, 'd'), (1, 'e'), (0, 'f')];
        let mut mperm = mergesort_indices(items.len(), &mut |i, j| items[i].0.cmp(&items[j].0));
        let mut m_applied = items.clone();
        apply_permutation(&mut mperm, &mut |i, j| m_applied.swap(i, j));
        assert_eq!(
            m_applied,
            vec![(0, 'f'), (1, 'b'), (1, 'e'), (2, 'd'), (3, 'a'), (3, 'c')]
        );

        let mut hperm = heapsort_indices(items.len(), &mut |i, j| items[i].0.cmp(&items[j].0));
        let mut h_applied = items.clone();
        apply_permutation(&mut hperm, &mut |i, j| h_applied.swap(i, j));
        assert_eq!(
            h_applied.iter().map(|x| x.0).collect::<Vec<_>>(),
            vec![0, 1, 1, 2, 3, 3]
        );
    }

    #[test]
    fn floats_total_cmp_and_reverse_comparator() {
        let mut values = vec![3.0_f64, -0.0, f64::NAN, 1.5, 0.0, -2.0];
        let mut expected = values.clone();
        expected.sort_by(f64::total_cmp);

        sort_unstable_erased(&mut values, f64::total_cmp);
        assert_eq!(
            values.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            expected.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
    }
}
