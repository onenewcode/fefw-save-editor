//! Atomic memory splice & pointer relocation engine for SaveTree AST.
//!
//! Enables safe resizing edits (adding a skill, inserting a class, appending a flag)
//! by rewriting all internal and external pointers, and enforcing bit-exact AST readback invariants.

use std::collections::HashSet;

use tracing::{debug, error, trace};

use super::endian::{read_u32_le, write_u32_le};

use super::ast::SaveTree;
use super::pointer::{decode_ptr_usize, encode_ptr, ptr_top_byte};
use crate::error::{Result, SaveError};

/// Splice new byte content into the payload at offset `at`, replacing `length` bytes.
///
/// Rewrites all biased 24-bit pointers across the AST, validates boundaries,
/// and re-reads the modified payload to ensure zero orphaned or cut objects.
pub fn splice(
    tree: &SaveTree,
    payload: &[u8],
    owner: usize,
    at: usize,
    length: usize,
    insert: &[u8],
) -> Result<Vec<u8>> {
    Ok(splice_with_tree(tree, payload, owner, at, length, insert)?.payload)
}

pub(crate) struct SpliceResult {
    pub(crate) payload: Vec<u8>,
    pub(crate) tree: SaveTree,
}

pub(crate) fn splice_with_tree(
    tree: &SaveTree,
    payload: &[u8],
    owner: usize,
    at: usize,
    length: usize,
    insert: &[u8],
) -> Result<SpliceResult> {
    if owner >= tree.nodes.len() {
        return Err(SaveError::Corrupted(format!(
            "Splice owner index {} out of range ({})",
            owner,
            tree.nodes.len()
        )));
    }

    let node = &tree.nodes[owner];
    let Some(stop) = at.checked_add(length) else {
        return Err(SaveError::Corrupted(
            "Splice range end overflows usize".to_string(),
        ));
    };
    let delta = insert.len() as i128 - length as i128;

    trace!(
        owner,
        at = format_args!("{at:#08x}"),
        length,
        insert_len = insert.len(),
        delta,
        "initiating AST splice operation"
    );

    if delta.rem_euclid(4) != 0 {
        return Err(SaveError::Corrupted(
            "Splice size delta must be 4-byte aligned".to_string(),
        ));
    }

    let limit = if node.is_struct {
        let Some(header_end) = node.start.checked_add(4) else {
            return Err(SaveError::Corrupted(
                "Splice owner start overflows usize".to_string(),
            ));
        };
        if header_end > payload.len() {
            return Err(SaveError::PayloadTooShort(payload.len(), header_end));
        }
        let v = read_u32_le(&payload[node.start..header_end]);
        match decode_ptr_usize(v) {
            Some(b) => b,
            None => {
                return Err(SaveError::Corrupted(
                    "Invalid struct base pointer during splice".to_string(),
                ));
            }
        }
    } else {
        node.end
    };

    let Some(content_start) = node.start.checked_add(4) else {
        return Err(SaveError::Corrupted(
            "Splice owner start overflows usize".to_string(),
        ));
    };
    if at < content_start || stop > limit || stop > payload.len() {
        return Err(SaveError::Corrupted(format!(
            "Splice range [0x{:X}..0x{:X}] is outside object content [0x{:X}..0x{:X}]",
            at, stop, content_start, limit
        )));
    }

    // Ensure the range does not slice through any other object boundary
    for n in &tree.nodes {
        if (n.start < at && at < n.end && n.end < stop)
            || (at < n.start && n.start < stop && stop < n.end)
        {
            return Err(SaveError::Corrupted(format!(
                "Splice range [0x{:X}..0x{:X}] cuts through object at 0x{:X}..0x{:X}",
                at, stop, n.start, n.end
            )));
        }
    }

    // Construct new payload
    let new_len = usize::try_from(payload.len() as i128 + delta).map_err(|_| {
        SaveError::Corrupted("Splice resulting payload length is outside usize".to_string())
    })?;
    let mut new_payload = Vec::with_capacity(new_len);
    new_payload.extend_from_slice(&payload[..at]);
    new_payload.extend_from_slice(insert);
    new_payload.extend_from_slice(&payload[stop..]);

    // Relocate all pointer references
    for r in &tree.refs {
        if at <= r.at && r.at < stop {
            // Replaced by insert; skip
            continue;
        }

        let pos = if r.at >= stop {
            usize::try_from(r.at as i128 + delta).map_err(|_| {
                SaveError::Corrupted("Repositioned pointer offset is outside usize".to_string())
            })?
        } else {
            r.at
        };
        let Some(word_end) = pos.checked_add(4) else {
            return Err(SaveError::Corrupted(
                "Repositioned pointer offset overflows usize".to_string(),
            ));
        };
        if word_end > new_payload.len() {
            return Err(SaveError::PayloadTooShort(new_payload.len(), word_end));
        }

        let mut target = r.target;
        // A surviving non-end pointer that targets the start of a *pure deletion* would
        // silently alias whatever object shifts into `at`, so reject it. End pointers of
        // the preceding object legitimately end exactly at `at` and are allowed.
        let deleting = insert.is_empty() && at < stop;
        let points_into_removed = if deleting && !r.is_end {
            at <= target && target < stop
        } else {
            at < target && target < stop
        };
        if points_into_removed {
            return Err(SaveError::Corrupted(format!(
                "Pointer at 0x{:X} points into replaced range 0x{:X}..0x{:X}",
                r.at, at, stop
            )));
        }

        if target > stop
            || (target == stop && (!r.is_end || tree.is_ancestor_or_self(r.owner, owner)))
        {
            target = usize::try_from(target as i128 + delta).map_err(|_| {
                SaveError::Corrupted("Repositioned pointer target is outside usize".to_string())
            })?;
        }

        let orig_word = read_u32_le(&new_payload[pos..word_end]);
        let top_byte = ptr_top_byte(orig_word);
        let new_word = encode_ptr(target, top_byte);
        write_u32_le(&mut new_payload[pos..word_end], new_word);
    }

    // Verify AST invariant readback
    let check_tree = SaveTree::read(&new_payload)?;

    let mapped = |x: usize| -> Result<usize> {
        if x < stop {
            Ok(x)
        } else {
            usize::try_from(x as i128 + delta)
                .map_err(|_| SaveError::Corrupted("Mapped AST offset is outside usize".to_string()))
        }
    };

    let mut want = HashSet::with_capacity(tree.nodes.len());
    for (i, n) in tree.nodes.iter().enumerate() {
        if n.start < at || n.start >= stop {
            let end = if n.end > stop || (n.end == stop && tree.is_ancestor_or_self(i, owner)) {
                usize::try_from(n.end as i128 + delta).map_err(|_| {
                    SaveError::Corrupted("Mapped AST end is outside usize".to_string())
                })?
            } else {
                n.end
            };
            want.insert((mapped(n.start)?, end));
        }
    }

    let have: HashSet<(usize, usize)> = check_tree.nodes.iter().map(|n| (n.start, n.end)).collect();
    let lost: Vec<_> = want.difference(&have).collect();
    let gained: Vec<_> = have
        .difference(&want)
        .filter(|(s, e)| *s < at || *e > at + insert.len())
        .collect();

    if !lost.is_empty() || !gained.is_empty() {
        error!(
            lost_count = lost.len(),
            gained_count = gained.len(),
            "splice invariant failed: AST node mismatch after edit"
        );
        return Err(SaveError::Corrupted(format!(
            "Splice invariant failed: lost {:?}, gained {:?}",
            lost, gained
        )));
    }

    debug!(
        owner,
        at = format_args!("{at:#08x}"),
        old_len = payload.len(),
        new_len = new_payload.len(),
        "splice succeeded with verified AST read-back"
    );

    Ok(SpliceResult {
        payload: new_payload,
        tree: check_tree,
    })
}

/// Clones an object node from the payload and relocates all its internal relative pointers.
pub fn copy_object(
    tree: &SaveTree,
    payload: &[u8],
    node_idx: usize,
    new_start: usize,
) -> Result<Vec<u8>> {
    if node_idx >= tree.nodes.len() {
        return Err(SaveError::Corrupted("Node index out of range".to_string()));
    }

    let n = &tree.nodes[node_idx];
    if n.start > n.end || n.end > payload.len() {
        return Err(SaveError::Corrupted(format!(
            "Object bounds [0x{:X}..0x{:X}] are outside payload",
            n.start, n.end
        )));
    }
    trace!(
        node_idx,
        orig_start = format_args!("{:#08x}", n.start),
        new_start = format_args!("{new_start:#08x}"),
        len = n.end - n.start,
        "cloning AST object node"
    );
    let mut buf = payload[n.start..n.end].to_vec();
    let shift = new_start as i128 - n.start as i128;

    for r in &tree.refs {
        if n.start <= r.at && r.at < n.end {
            if r.target < n.start || r.target > n.end {
                return Err(SaveError::Corrupted(format!(
                    "Object at 0x{:X} references external pointer at 0x{:X}",
                    n.start, r.at
                )));
            }

            let rel_pos = r.at - n.start;
            let Some(rel_end) = rel_pos.checked_add(4) else {
                return Err(SaveError::Corrupted(
                    "Object pointer offset overflows usize".to_string(),
                ));
            };
            if rel_end > buf.len() {
                return Err(SaveError::PayloadTooShort(buf.len(), rel_end));
            }
            let new_target = usize::try_from(r.target as i128 + shift).map_err(|_| {
                SaveError::Corrupted("Relocated pointer target is outside usize".to_string())
            })?;
            let orig_word = read_u32_le(&buf[rel_pos..rel_end]);
            let top_byte = ptr_top_byte(orig_word);
            let new_word = encode_ptr(new_target, top_byte);
            write_u32_le(&mut buf[rel_pos..rel_end], new_word);
        }
    }

    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::ast::{Node, Ref};
    use crate::infra::pointer::encode_ptr;

    #[test]
    fn test_splice_and_readback_relocation() {
        // Alignment error check
        let dummy_tree = SaveTree {
            nodes: vec![Node {
                start: 0,
                end: 64,
                is_struct: false,
                parent: -1,
                leaf: true,
            }],
            refs: vec![],
            u_starts: vec![],
            u_ends: vec![],
        };
        assert!(splice(&dummy_tree, &[0u8; 64], 0, 4, 0, &[1, 2, 3]).is_err());

        // Negative delta overflow check
        assert!(splice(&dummy_tree, &[0u8; 64], 0, 4, 100, &[]).is_err());

        assert!(splice(&dummy_tree, &[0u8; 64], 0, usize::MAX, 4, &[]).is_err());

        let misaligned_tree = SaveTree {
            nodes: vec![Node {
                start: 0,
                end: 64,
                is_struct: false,
                parent: -1,
                leaf: true,
            }],
            refs: vec![Ref {
                at: 64,
                target: 64,
                is_end: true,
                owner: 0,
            }],
            u_starts: vec![],
            u_ends: vec![],
        };
        assert!(splice(&misaligned_tree, &[0u8; 64], 0, 4, 0, &[0; 4]).is_err());

        let invalid_bounds_tree = SaveTree {
            nodes: vec![Node {
                start: 0,
                end: usize::MAX,
                is_struct: false,
                parent: -1,
                leaf: true,
            }],
            refs: vec![],
            u_starts: vec![],
            u_ends: vec![],
        };
        assert!(copy_object(&invalid_bounds_tree, &[0u8; 64], 0, 4).is_err());

        // Construct a synthetic 80-byte payload with 2 members and 1 table
        // 0: struct pointing to 64 with 2 members
        // 4..32: Member 1 (ends at 32)
        // 32..64: Member 2 (ends at 64)
        // 64..80: Table (two 8-byte entries pointing to 4 and 32)
        let mut p = vec![0u8; 80];
        write_u32_le(&mut p[0..4], encode_ptr(64, 2));
        write_u32_le(&mut p[4..8], encode_ptr(32, 0));
        write_u32_le(&mut p[32..36], encode_ptr(64, 0));

        write_u32_le(&mut p[64..68], 0x1111);
        write_u32_le(&mut p[68..72], encode_ptr(4, 0));
        write_u32_le(&mut p[72..76], 0x2222);
        write_u32_le(&mut p[76..80], encode_ptr(32, 0));

        let tree = SaveTree::read(&p).expect("read tree");
        assert_eq!(tree.nodes.len(), 3);
        assert_eq!(
            tree.nodes[0],
            Node {
                start: 0,
                end: 80,
                is_struct: true,
                parent: -1,
                leaf: false
            }
        );
        assert_eq!(
            tree.nodes[1],
            Node {
                start: 4,
                end: 32,
                is_struct: false,
                parent: 0,
                leaf: false
            }
        );
        assert_eq!(
            tree.nodes[2],
            Node {
                start: 32,
                end: 64,
                is_struct: false,
                parent: 0,
                leaf: false
            }
        );

        let owner = tree.innermost(8, 8).expect("owner");
        assert_eq!(owner, 1);

        // Insert 4 bytes at offset 8 in Member 1
        let insert_bytes = [0xAA, 0xBB, 0xCC, 0xDD];
        let new_p = splice(&tree, &p, owner, 8, 0, &insert_bytes).expect("splice success");
        assert_eq!(new_p.len(), 84);
        assert_eq!(&new_p[8..12], &insert_bytes);

        // Verify readback AST
        let check = SaveTree::read(&new_p).expect("read check");
        assert_eq!(check.nodes.len(), 3);
        assert_eq!(check.nodes[0].start, 0);
        assert_eq!(check.nodes[0].end, 84);
        assert_eq!(check.nodes[1].start, 4);
        assert_eq!(check.nodes[1].end, 36);
        assert_eq!(check.nodes[2].start, 36);
        assert_eq!(check.nodes[2].end, 68);
    }

    /// Two members `[4,32)` and `[32,64)` plus a member table at `64..80` whose entries
    /// point at `4` and `32`.
    fn two_member_payload() -> Vec<u8> {
        let mut p = vec![0u8; 80];
        write_u32_le(&mut p[0..4], encode_ptr(64, 2));
        write_u32_le(&mut p[4..8], encode_ptr(32, 0));
        write_u32_le(&mut p[32..36], encode_ptr(64, 0));
        write_u32_le(&mut p[64..68], 0x1111);
        write_u32_le(&mut p[68..72], encode_ptr(4, 0));
        write_u32_le(&mut p[72..76], 0x2222);
        write_u32_le(&mut p[76..80], encode_ptr(32, 0));
        p
    }

    #[test]
    fn test_pure_deletion_rejects_pointer_to_deleted_start() {
        let p = two_member_payload();
        let tree = SaveTree::read(&p).expect("read tree");

        // Deleting the whole first member `[4,32)` would let the table entry that
        // pointed at `4` alias the second member shifted into `4`. The readback only
        // compares node ranges, so the splice itself must reject the surviving pointer.
        let error = splice(&tree, &p, 0, 4, 28, &[])
            .expect_err("pointer to deleted start must be rejected");
        assert!(matches!(error, SaveError::Corrupted(_)));
    }
}
