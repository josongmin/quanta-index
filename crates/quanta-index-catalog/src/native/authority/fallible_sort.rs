use std::cmp::Ordering;

use quanta_index_core::index::IndexError;

/// In-place heapsort whose comparator can refuse work before inspecting keys.
/// An error leaves only unpublished scratch partially ordered.
pub(super) fn sort_by<T>(
    values: &mut [T],
    mut compare: impl FnMut(&T, &T) -> Result<Ordering, IndexError>,
) -> Result<(), IndexError> {
    let len = values.len();
    for root in (0..(len >> 1)).rev() {
        sift_down(values, root, len, &mut compare)?;
    }
    for end in (1..len).rev() {
        values.swap(0, end);
        sift_down(values, 0, end, &mut compare)?;
    }
    Ok(())
}

fn sift_down<T>(
    values: &mut [T],
    mut root: usize,
    end: usize,
    compare: &mut impl FnMut(&T, &T) -> Result<Ordering, IndexError>,
) -> Result<(), IndexError> {
    while let Some(left) = root.checked_mul(2).and_then(|root| root.checked_add(1))
        && left < end
    {
        let right = left.checked_add(1).ok_or(IndexError::DigestConflict)?;
        let mut child = left;
        if right < end && compare_at(values, left, right, compare)? == Ordering::Less {
            child = right;
        }
        if compare_at(values, root, child, compare)? != Ordering::Less {
            break;
        }
        values.swap(root, child);
        root = child;
    }
    Ok(())
}

fn compare_at<T>(
    values: &[T],
    left: usize,
    right: usize,
    compare: &mut impl FnMut(&T, &T) -> Result<Ordering, IndexError>,
) -> Result<Ordering, IndexError> {
    compare(
        values.get(left).ok_or(IndexError::DigestConflict)?,
        values.get(right).ok_or(IndexError::DigestConflict)?,
    )
}
