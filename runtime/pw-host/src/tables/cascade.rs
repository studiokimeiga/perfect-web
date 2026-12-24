//! Bounded discovery for ADR-0441. The key includes the source, table and
//! entire primary key. The caller supplies the approved edges from one staged
//! snapshot. This module grants no authority and performs no writes.

#[cfg(feature = "engine")]
pub use super::plan::Root;
#[cfg(feature = "engine")]
pub(crate) use super::plan::binding;
pub use super::plan::{LifetimeIds, preview_work, validate_deployment};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    /// Includes the root. A root with no children has depth zero.
    pub rows: usize,
    pub depth: usize,
    pub children: usize,
}

/// Discover the complete subtree before staging any deletes. The loader must
/// bound each indexed read and validate its edge and full parent key. Distinct
/// paths to one row are invalid even when the row has no children.
///
/// Reversing discovery order puts every child before its parent. This is
/// separate from the deterministic key order for acquiring database locks.
pub fn deletion_order<K: Ord + Clone, I: IntoIterator<Item = K>>(
    root: K,
    bounds: Bounds,
    children: impl FnMut(&K) -> Result<I, String>,
) -> Result<Vec<K>, String> {
    walk(root, bounds, children, String::from)
}

// Preserve adapter errors, in particular PostgreSQL's serialization refusal.
pub(super) fn walk<K: Ord + Clone, I: IntoIterator<Item = K>, E>(
    root: K,
    bounds: Bounds,
    mut children: impl FnMut(&K) -> Result<I, E>,
    failure: impl Fn(&'static str) -> E,
) -> Result<Vec<K>, E> {
    if bounds.rows == 0 {
        return Err(failure("cascade row limit"));
    }
    let mut seen = BTreeSet::from([root.clone()]);
    let mut pending = vec![(root, 0usize)];
    let mut order = Vec::new();
    while let Some((parent, depth)) = pending.pop() {
        for (i, child) in children(&parent)?.into_iter().enumerate() {
            if i >= bounds.children {
                return Err(failure("cascade child limit"));
            }
            if depth >= bounds.depth {
                return Err(failure("cascade depth limit"));
            }
            if !seen.insert(child.clone()) {
                return Err(failure("repeated cascade key"));
            }
            if seen.len() > bounds.rows {
                return Err(failure("cascade row limit"));
            }
            pending.push((child, depth + 1));
        }
        order.push(parent);
    }
    order.reverse();
    Ok(order)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOUR: Bounds = Bounds {
        rows: 4,
        depth: 2,
        children: 2,
    };

    #[test]
    fn a_tree_is_child_first_and_each_key_is_read_once() {
        let mut visits = Vec::new();
        let order = deletion_order(0, FOUR, |key| {
            visits.push(*key);
            Ok(match key {
                0 => vec![1, 2],
                1 => vec![3],
                _ => vec![],
            })
        })
        .unwrap();
        visits.sort();
        assert_eq!(visits, [0, 1, 2, 3]);
        assert_eq!(
            order.iter().copied().collect::<BTreeSet<_>>(),
            BTreeSet::from([0, 1, 2, 3])
        );
        assert_eq!(order.last(), Some(&0));
        assert_eq!(order.len(), 4);
        assert!(order.iter().position(|&k| k == 3) < order.iter().position(|&k| k == 1));
    }

    #[test]
    fn cycles_duplicates_converging_paths_and_incomplete_reads_have_no_order() {
        for edges in [
            [vec![0], vec![], vec![], vec![]],
            [vec![1], vec![0], vec![], vec![]],
            [vec![1, 1], vec![], vec![], vec![]],
            [vec![1, 2], vec![3], vec![3], vec![]],
        ] {
            assert_eq!(
                deletion_order(0usize, FOUR, |&i| Ok(edges[i].clone())),
                Err("repeated cascade key".into())
            );
        }
        assert_eq!(
            deletion_order(0, FOUR, |&i| if i == 0 {
                Ok(vec![1])
            } else {
                Err("read failed".into())
            }),
            Err("read failed".into())
        );
    }

    #[test]
    fn no_bound_truncates_a_subtree() {
        for (bounds, reason) in [
            (Bounds { rows: 3, ..FOUR }, "cascade row limit"),
            (Bounds { depth: 1, ..FOUR }, "cascade depth limit"),
            (
                Bounds {
                    children: 1,
                    ..FOUR
                },
                "cascade child limit",
            ),
        ] {
            assert_eq!(
                deletion_order(0, bounds, |key| Ok(match key {
                    0 => vec![1, 2],
                    1 => vec![3],
                    _ => vec![],
                })),
                Err(reason.into())
            );
        }
        let empty = Bounds { rows: 0, ..FOUR };
        assert_eq!(
            deletion_order(0, empty, |_| -> Result<Vec<i32>, String> {
                panic!("read without budget")
            }),
            Err("cascade row limit".into())
        );
    }
}
