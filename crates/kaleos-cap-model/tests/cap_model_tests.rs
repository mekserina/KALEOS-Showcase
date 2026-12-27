// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Integration and conformance tests for `kaleos-cap-model`.

use kaleos_cap_model::cdt::{next_generation, CapError, CdtTable};
use kaleos_cap_model::{constant_time_eq, is_subset, rights, siphash_2_4, CapabilityToken, Handle};

fn sample_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = (i as u8).wrapping_mul(17).wrapping_add(0x3D);
    }
    key
}

#[derive(Clone, Copy)]
struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

#[test]
fn handle_pack_unpack_zero() {
    let h = Handle::new(0, 0);
    assert_eq!(h.index(), 0);
    assert_eq!(h.generation(), 0);
    assert_eq!(h.raw(), 0);
    assert!(h.is_null());
}

#[test]
fn handle_pack_unpack_one() {
    let h = Handle::new(1, 1);
    assert_eq!(h.index(), 1);
    assert_eq!(h.generation(), 1);
    assert_eq!(h.raw(), (1u64 << 32) | 1);
    assert!(!h.is_null());
}

#[test]
fn handle_pack_unpack_u32_max() {
    let h = Handle::new(u32::MAX, u32::MAX);
    assert_eq!(h.index(), u32::MAX);
    assert_eq!(h.generation(), u32::MAX);
    assert_eq!(h.raw(), u64::MAX);
    assert!(!h.is_null());
}

#[test]
fn handle_pack_unpack_asymmetric_extremes() {
    let a = Handle::new(u32::MAX, 0);
    assert_eq!(a.index(), u32::MAX);
    assert_eq!(a.generation(), 0);
    assert_eq!(a.raw(), 0x0000_0000_FFFF_FFFF);
    assert!(!a.is_null());

    let b = Handle::new(0, u32::MAX);
    assert_eq!(b.index(), 0);
    assert_eq!(b.generation(), u32::MAX);
    assert_eq!(b.raw(), 0xFFFF_FFFF_0000_0000);
    assert!(!b.is_null());
}

#[test]
fn handle_null_and_default_match() {
    assert_eq!(Handle::NULL, Handle::default());
    assert!(Handle::NULL.is_null());
    assert_eq!(Handle::NULL.raw(), 0);
}

#[test]
fn siphash_deterministic_for_identical_inputs() {
    let key = sample_key();
    let h = Handle::new(42, 7);
    let t1 = siphash_2_4(&key, h, 10, 3);
    let t2 = siphash_2_4(&key, h, 10, 3);
    assert_eq!(t1, t2);
}

#[test]
fn siphash_sensitive_to_every_key_byte() {
    let key = sample_key();
    let h = Handle::new(11, 2);
    let baseline = siphash_2_4(&key, h, 5, 9);
    for i in 0..32 {
        let mut modified = key;
        modified[i] ^= 0x01;
        assert_ne!(
            siphash_2_4(&modified, h, 5, 9),
            baseline,
            "key byte {i} must affect the tag"
        );
    }
}

#[test]
fn siphash_sensitive_to_every_key_bit() {
    let key = sample_key();
    let h = Handle::new(3, 5);
    let baseline = siphash_2_4(&key, h, 8, 12);
    for bit in 0..256 {
        let mut modified = key;
        modified[bit / 8] ^= 1u8 << (bit % 8);
        assert_ne!(
            siphash_2_4(&modified, h, 8, 12),
            baseline,
            "key bit {bit} must affect the tag"
        );
    }
}

#[test]
fn siphash_sensitive_to_handle_index_and_generation() {
    let key = sample_key();
    let base = siphash_2_4(&key, Handle::new(10, 2), 1, 1);
    assert_ne!(siphash_2_4(&key, Handle::new(11, 2), 1, 1), base);
    assert_ne!(siphash_2_4(&key, Handle::new(10, 3), 1, 1), base);
}

#[test]
fn siphash_sensitive_to_task_id_and_cap_type() {
    let key = sample_key();
    let h = Handle::new(10, 2);
    let base = siphash_2_4(&key, h, 100, 200);
    assert_ne!(siphash_2_4(&key, h, 101, 200), base);
    assert_ne!(siphash_2_4(&key, h, 100, 201), base);
}

#[test]
fn constant_time_eq_accepts_identical_and_rejects_single_bit_diff() {
    let a = sample_key();
    assert!(constant_time_eq(&a, &a));
    for bit in 0..256 {
        let mut b = a;
        b[bit / 8] ^= 1u8 << (bit % 8);
        assert!(!constant_time_eq(&a, &b));
    }
}

#[test]
fn token_valid_round_trip() {
    let key = sample_key();
    let h = Handle::new(5, 1);
    let token = CapabilityToken::mint(&key, h, 7, 3);
    assert!(token.verify(&key, 7, h, 3));
}

#[test]
fn token_rejects_100_distinct_forged_tags() {
    let key = sample_key();
    let h = Handle::new(9, 4);
    let valid = CapabilityToken::mint(&key, h, 15, 6);
    let mut rng = XorShift64(0xDEAD_BEEF_CAFE_BABE);
    let mut rejected = 0usize;

    for i in 0..100usize {
        let mut forged = valid;
        if i < 64 {
            let bit = i * 4;
            forged.tag[bit / 8] ^= 1u8 << (bit % 8);
        } else {
            let mut delta = [0u8; 32];
            for word in 0..4usize {
                delta[word * 8..word * 8 + 8].copy_from_slice(&rng.next().to_le_bytes());
            }
            if delta == [0u8; 32] {
                delta[0] = 1;
            }
            for (dst, d) in forged.tag.iter_mut().zip(delta.iter()) {
                *dst ^= *d;
            }
        }
        assert_ne!(forged.tag, valid.tag);
        if !forged.verify(&key, 15, h, 6) {
            rejected += 1;
        }
    }

    assert_eq!(rejected, 100);
}

#[test]
fn token_rejects_all_256_single_bit_tag_flips() {
    let key = sample_key();
    let h = Handle::new(2, 9);
    let valid = CapabilityToken::mint(&key, h, 4, 2);
    for bit in 0..256 {
        let mut forged = valid;
        forged.tag[bit / 8] ^= 1u8 << (bit % 8);
        assert!(
            !forged.verify(&key, 4, h, 2),
            "tag bit flip {bit} must be rejected"
        );
    }
}

#[test]
fn token_rejects_cross_task_mismatch() {
    let key = sample_key();
    let h = Handle::new(1, 1);
    let token = CapabilityToken::mint(&key, h, 10, 2);
    assert!(!token.verify(&key, 11, h, 2));
    assert!(!token.verify(&key, 0, h, 2));
}

#[test]
fn token_rejects_cross_type_mismatch() {
    let key = sample_key();
    let h = Handle::new(1, 1);
    let token = CapabilityToken::mint(&key, h, 10, 2);
    assert!(!token.verify(&key, 10, h, 3));
    assert!(!token.verify(&key, 10, h, 0));
}

#[test]
fn token_rejects_wrong_master_key_first_half() {
    let key = sample_key();
    let mut wrong = key;
    wrong[0] ^= 0x80;
    let h = Handle::new(4, 2);
    let token = CapabilityToken::mint(&key, h, 3, 1);
    assert!(!token.verify(&wrong, 3, h, 1));
}

#[test]
fn token_rejects_wrong_master_key_second_half() {
    let key = sample_key();
    let mut wrong = key;
    wrong[31] ^= 0x01;
    let h = Handle::new(4, 2);
    let token = CapabilityToken::mint(&key, h, 3, 1);
    assert!(!token.verify(&wrong, 3, h, 1));
}

#[test]
fn token_rejects_zero_generation_handle() {
    let key = sample_key();
    let h_zero = Handle::new(5, 0);
    let token = CapabilityToken::mint(&key, h_zero, 1, 1);
    assert!(!token.verify(&key, 1, h_zero, 1));
}

#[test]
fn token_rejects_forged_handle_field_even_with_valid_tag() {
    let key = sample_key();
    let h = Handle::new(5, 1);
    let mut forged = CapabilityToken::mint(&key, h, 1, 1);
    forged.handle = Handle::new(6, 1);
    assert!(!forged.verify(&key, 1, h, 1));
}

#[test]
fn cdt_is_subset_truth_table() {
    assert!(is_subset(rights::NONE, rights::NONE));
    assert!(is_subset(rights::NONE, rights::ALL));
    assert!(is_subset(rights::READ, rights::READ | rights::WRITE));
    assert!(is_subset(rights::ALL, rights::ALL));
    assert!(!is_subset(rights::WRITE, rights::READ));
    assert!(!is_subset(rights::READ | rights::EXEC, rights::READ));
    assert!(!is_subset(1 << 15, rights::ALL));
}

#[test]
fn cdt_mint_root_never_issues_zero_generation() {
    let mut table: CdtTable<4> = CdtTable::new();
    for _ in 0..8 {
        let h = table
            .mint_root(rights::ALL, 1, 1)
            .expect("mint must succeed");
        assert_ne!(h.generation(), 0);
        assert_eq!(table.revoke(h), Ok(1));
    }
}

#[test]
fn cdt_aba_replay_rejected_across_all_apis() {
    let key = sample_key();
    let mut table: CdtTable<4> = CdtTable::new();

    let h1 = table.mint_root(rights::ALL, 7, 100).expect("mint h1");
    let old_token = CapabilityToken::mint(&key, h1, 100, 7);
    assert!(table.is_alive(h1));
    assert!(old_token.verify(&key, 100, h1, 7));

    assert_eq!(table.revoke(h1), Ok(1));
    assert!(!table.is_alive(h1));
    assert_eq!(table.get_node(h1), None);
    assert_eq!(table.rights_of(h1), None);

    let h2 = table.mint_root(rights::READ, 7, 200).expect("mint h2");
    assert_eq!(h1.index(), h2.index());
    assert_ne!(h1.generation(), h2.generation());
    assert!(table.is_alive(h2));

    assert!(!table.is_alive(h1));
    assert_eq!(table.get_node(h1), None);
    assert_eq!(table.rights_of(h1), None);
    assert_eq!(
        table.derive_child(h1, rights::READ, 300),
        Err(CapError::GenerationMismatch)
    );
    assert_eq!(table.revoke(h1), Err(CapError::GenerationMismatch));
    assert!(!old_token.verify(&key, 200, h2, 7));
    assert!(!old_token.verify(&key, 100, h2, 7));
}

#[test]
fn cdt_generation_wraps_past_u32_max_skipping_zero() {
    assert_eq!(next_generation(0), 1);
    assert_eq!(next_generation(1), 2);
    assert_eq!(next_generation(u32::MAX - 1), u32::MAX);
    assert_eq!(next_generation(u32::MAX), 1);
}

#[test]
fn cdt_derive_child_attenuation_and_type_inheritance() {
    let mut table: CdtTable<4> = CdtTable::new();
    let root = table
        .mint_root(rights::READ | rights::WRITE, 42, 1)
        .expect("mint root");
    let child = table
        .derive_child(root, rights::READ, 2)
        .expect("derive child");

    let node = table.get_node(child).expect("child node");
    assert_eq!(node.rights, rights::READ);
    assert_eq!(node.cap_type, 42);
    assert_eq!(node.task_id, 2);
    assert_eq!(node.parent, Some(root.index() as usize));
    assert!(table.is_descendant(child.index() as usize, root.index() as usize));
    assert!(!table.is_descendant(root.index() as usize, child.index() as usize));
}

#[test]
fn cdt_derive_child_rejects_every_single_bit_privilege_escalation() {
    let mut table: CdtTable<4> = CdtTable::new();
    let parent_rights: u16 = 0b0010_0101_0001_0010;
    let parent = table.mint_root(parent_rights, 1, 1).expect("mint parent");

    for bit in 0..16u16 {
        let mask = 1u16 << bit;
        if (parent_rights & mask) == 0 {
            let res = table.derive_child(parent, parent_rights | mask, 2);
            assert_eq!(
                res,
                Err(CapError::RightsEscalation),
                "escalating bit {bit} must be rejected"
            );
        }
    }
    assert_eq!(table.alive_count(), 1);
}

#[test]
fn cdt_derive_child_rejects_invalid_and_dead_parents() {
    let mut table: CdtTable<4> = CdtTable::new();
    assert_eq!(
        table.derive_child(Handle::new(4, 1), rights::READ, 2),
        Err(CapError::InvalidParent)
    );
    assert_eq!(
        table.derive_child(Handle::new(0, 1), rights::READ, 2),
        Err(CapError::SlotDead)
    );
}

#[test]
fn cdt_derive_child_rejects_zero_generation_parent() {
    let mut table: CdtTable<4> = CdtTable::new();
    let _ = table.mint_root(rights::ALL, 1, 1).expect("mint");
    assert_eq!(
        table.derive_child(Handle::new(0, 0), rights::READ, 2),
        Err(CapError::InvalidParent)
    );
}

#[test]
fn cdt_deep_chain_revocation_depths_1_to_16_zero_zombies() {
    for depth in 1..=16usize {
        let mut table: CdtTable<20> = CdtTable::new();
        let mut handles = Vec::with_capacity(depth + 1);
        let root = table.mint_root(rights::ALL, 9, 0).expect("mint root");
        handles.push(root);

        for i in 1..=depth {
            let parent = handles[i - 1];
            let child = table
                .derive_child(parent, rights::ALL, i as u32)
                .expect("derive chain child");
            handles.push(child);
        }

        assert_eq!(table.alive_count(), depth + 1);
        let revoked = table.revoke(root).expect("revoke deep chain");
        assert_eq!(revoked, depth + 1);
        assert_eq!(table.alive_count(), 0);

        for &h in &handles {
            assert!(!table.is_alive(h), "no zombie allowed at depth {depth}");
        }
    }
}

#[test]
fn cdt_multi_sibling_fanout_revocation_preserves_siblings() {
    let mut table: CdtTable<16> = CdtTable::new();
    let root = table.mint_root(rights::ALL, 1, 0).expect("mint root");

    let s1 = table.derive_child(root, rights::ALL, 1).expect("s1");
    let s1_a = table.derive_child(s1, rights::READ, 11).expect("s1_a");
    let s1_b = table.derive_child(s1, rights::WRITE, 12).expect("s1_b");

    let s2 = table.derive_child(root, rights::ALL, 2).expect("s2");
    let s2_a = table.derive_child(s2, rights::EXEC, 21).expect("s2_a");

    let s3 = table.derive_child(root, rights::READ, 3).expect("s3");

    assert_eq!(table.revoke(s1), Ok(3));
    assert!(!table.is_alive(s1));
    assert!(!table.is_alive(s1_a));
    assert!(!table.is_alive(s1_b));

    assert!(table.is_alive(root));
    assert!(table.is_alive(s2));
    assert!(table.is_alive(s2_a));
    assert!(table.is_alive(s3));
    assert_eq!(table.alive_count(), 4);
}

#[test]
fn cdt_disjoint_subtrees_isolated_on_revoke() {
    let mut table: CdtTable<12> = CdtTable::new();
    let root_a = table.mint_root(rights::ALL, 10, 1).expect("root_a");
    let a1 = table
        .derive_child(root_a, rights::READ | rights::WRITE, 2)
        .expect("a1");
    let a2 = table.derive_child(a1, rights::READ, 3).expect("a2");

    let root_b = table.mint_root(rights::ALL, 20, 4).expect("root_b");
    let b1 = table
        .derive_child(root_b, rights::EXEC | rights::GRANT, 5)
        .expect("b1");
    let b2 = table.derive_child(b1, rights::EXEC, 6).expect("b2");

    let pre_rb = table.get_node(root_b).copied();
    let pre_b1 = table.get_node(b1).copied();
    let pre_b2 = table.get_node(b2).copied();

    assert_eq!(table.revoke(root_a), Ok(3));
    assert!(!table.is_alive(root_a));
    assert!(!table.is_alive(a1));
    assert!(!table.is_alive(a2));

    assert_eq!(table.get_node(root_b).copied(), pre_rb);
    assert_eq!(table.get_node(b1).copied(), pre_b1);
    assert_eq!(table.get_node(b2).copied(), pre_b2);
}

#[test]
fn cdt_revoke_middle_sibling_maintains_lcrs_links() {
    let mut table: CdtTable<8> = CdtTable::new();
    let root = table.mint_root(rights::ALL, 1, 0).expect("root");
    let c1 = table.derive_child(root, rights::READ, 1).expect("c1");
    let c2 = table.derive_child(root, rights::WRITE, 2).expect("c2");
    let c3 = table.derive_child(root, rights::EXEC, 3).expect("c3");

    // LCRS list order at root: c3 -> c2 -> c1
    assert_eq!(table.revoke(c2), Ok(1));

    let n3 = table.get_node(c3).expect("c3 alive");
    let n1 = table.get_node(c1).expect("c1 alive");
    let nr = table.get_node(root).expect("root alive");
    assert_eq!(nr.first_child, Some(c3.index() as usize));
    assert_eq!(n3.next_sibling, Some(c1.index() as usize));
    assert_eq!(n1.prev_sibling, Some(c3.index() as usize));
    assert_eq!(table.revoke(root), Ok(3));
    assert_eq!(table.alive_count(), 0);
}

#[test]
fn cdt_table_full_and_slot_reuse_after_revoke() {
    let mut table: CdtTable<3> = CdtTable::new();
    let h0 = table.mint_root(rights::ALL, 1, 1).expect("h0");
    let h1 = table.mint_root(rights::ALL, 1, 2).expect("h1");
    let h2 = table.mint_root(rights::ALL, 1, 3).expect("h2");

    assert_eq!(
        table.mint_root(rights::READ, 1, 4),
        Err(CapError::TableFull)
    );
    assert_eq!(
        table.derive_child(h0, rights::READ, 4),
        Err(CapError::TableFull)
    );

    assert_eq!(table.revoke(h1), Ok(1));
    let reused = table.mint_root(rights::WRITE, 2, 5).expect("reused slot");
    assert_eq!(reused.index(), h1.index());
    assert_eq!(reused.generation(), h1.generation() + 1);
    assert!(table.is_alive(h0));
    assert!(!table.is_alive(h1));
    assert!(table.is_alive(reused));
    assert!(table.is_alive(h2));
}

#[test]
fn cdt_revoke_errors_invalid_slot_already_empty_and_stale_gen() {
    let mut table: CdtTable<4> = CdtTable::new();
    assert_eq!(table.revoke(Handle::new(4, 1)), Err(CapError::InvalidSlot));
    assert_eq!(table.revoke(Handle::new(0, 1)), Err(CapError::AlreadyEmpty));
    assert_eq!(
        table.revoke(Handle::new(0, 0)),
        Err(CapError::GenerationMismatch)
    );
    assert_eq!(
        table.revoke(Handle::new(0, 2)),
        Err(CapError::GenerationMismatch)
    );
}

#[test]
fn cdt_is_descendant_bounds_and_non_reflexivity() {
    let mut table: CdtTable<4> = CdtTable::new();
    let r = table.mint_root(rights::ALL, 1, 1).expect("root");
    let r_idx = r.index() as usize;
    assert!(!table.is_descendant(r_idx, r_idx));
    assert!(!table.is_descendant(99, r_idx));
    assert!(!table.is_descendant(r_idx, 99));
    assert!(!table.is_descendant(2, r_idx));
}

#[test]
fn cdt_zero_generation_handle_rejected_by_is_alive() {
    let mut table: CdtTable<4> = CdtTable::new();
    let _ = table.mint_root(rights::ALL, 1, 1).expect("root");
    assert!(!table.is_alive(Handle::new(0, 0)));
    assert!(!table.is_alive(Handle::NULL));
}
