// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Kani bounded model-checking harnesses for `kaleos-cap-model`.

use crate::cdt::{is_subset, rights, CapError, CdtTable};
use crate::handle::Handle;
use crate::mixer::{constant_time_eq, CapabilityToken};

/// Harness 1: `derive_child` enforces monotonic rights attenuation, preserves
/// acyclicity, and leaves the table unchanged on rejection.
#[kani::proof]
// 16-byte `memcmp` of `slot_generations` in `table == pre`, plus the exit check.
#[kani::unwind(17)]
fn verify_derive_child_attenuation_and_acyclicity() {
    let mut table: CdtTable<4> = CdtTable::new();

    let parent_rights: u16 = kani::any();
    let cap_type: u32 = kani::any();
    let parent_task: u32 = kani::any();
    let parent = match table.mint_root(parent_rights, cap_type, parent_task) {
        Ok(h) => h,
        Err(_) => return,
    };

    let req_rights: u16 = kani::any();
    let child_task: u32 = kani::any();
    let pre = table.clone();

    match table.derive_child(parent, req_rights, child_task) {
        Ok(child) => {
            kani::assert(
                is_subset(req_rights, parent_rights),
                "derived child rights must be a subset of parent rights",
            );
            kani::assert(
                table.is_alive(parent) && table.is_alive(child),
                "both parent and child must be alive after derive_child",
            );
            let p_idx = parent.index() as usize;
            let c_idx = child.index() as usize;
            kani::assert(
                p_idx != c_idx,
                "child must occupy a distinct slot from parent",
            );
            kani::assert(
                table.is_descendant(c_idx, p_idx),
                "child must be a descendant of parent",
            );
            kani::assert(
                !table.is_descendant(p_idx, c_idx) && !table.is_descendant(c_idx, c_idx),
                "CDT must remain acyclic after derive_child",
            );
            if let Some(child_node) = table.get_node(child) {
                kani::assert(
                    child_node.cap_type == cap_type,
                    "derived child must inherit parent cap_type",
                );
                kani::assert(
                    child_node.rights == req_rights,
                    "derived child must store requested attenuated rights",
                );
            }
        }
        Err(CapError::RightsEscalation) => {
            kani::assert(
                !is_subset(req_rights, parent_rights),
                "RightsEscalation must only fire when child rights exceed parent",
            );
            kani::assert(table == pre, "rejected derive_child must not mutate table");
        }
        Err(_) => {
            kani::assert(table == pre, "rejected derive_child must not mutate table");
        }
    }
}

/// Harness 2: full-subtree cascading revocation leaves zero live zombies.
#[kani::proof]
#[kani::unwind(7)]
fn verify_complete_cascade_revocation_zero_zombies() {
    let mut table: CdtTable<5> = CdtTable::new();

    let r0: u16 = kani::any();
    let root = match table.mint_root(r0, 1, 10) {
        Ok(h) => h,
        Err(_) => return,
    };

    let r1: u16 = r0 & kani::any::<u16>();
    let c1 = match table.derive_child(root, r1, 11) {
        Ok(h) => h,
        Err(_) => return,
    };

    let mut c2_opt: Option<Handle> = None;
    let mut c3_opt: Option<Handle> = None;
    if kani::any::<bool>() {
        let r2: u16 = r1 & kani::any::<u16>();
        if let Ok(c2) = table.derive_child(c1, r2, 12) {
            c2_opt = Some(c2);
            if kani::any::<bool>() {
                let r3: u16 = r2 & kani::any::<u16>();
                if let Ok(c3) = table.derive_child(c2, r3, 13) {
                    c3_opt = Some(c3);
                }
            }
        }
    }

    let r_idx = root.index() as usize;
    let probe: usize = kani::any();
    kani::assume(probe < 5);
    let was_in_subtree = probe == r_idx || table.is_descendant(probe, r_idx);
    let probe_handle = Handle::new(probe as u32, table.current_generation(probe).unwrap_or(1));

    let revoked = table.revoke(root);
    kani::assert(revoked.is_ok(), "revoke on live root must succeed");

    kani::assert(!table.is_alive(root), "root must be dead after revoke");
    kani::assert(
        !table.is_alive(c1),
        "depth-1 child must be dead after revoke",
    );
    if let Some(c2) = c2_opt {
        kani::assert(
            !table.is_alive(c2),
            "depth-2 child must be dead after revoke",
        );
    }
    if let Some(c3) = c3_opt {
        kani::assert(
            !table.is_alive(c3),
            "depth-3 child must be dead after revoke",
        );
    }
    if was_in_subtree {
        kani::assert(
            !table.is_alive(probe_handle),
            "every slot in the revoked subtree must be dead",
        );
        kani::assert(
            !table.is_descendant(probe, r_idx),
            "no slot may remain a descendant of the revoked root",
        );
    }
    kani::assert(
        table.alive_count() == 0,
        "revoking the only root must leave zero live slots",
    );
}

/// Harness 3: revoking one subtree never alters a disjoint subtree.
#[kani::proof]
#[kani::unwind(8)]
fn verify_disjoint_subtree_non_interference() {
    let mut table: CdtTable<6> = CdtTable::new();

    let a_rights: u16 = kani::any();
    let b_rights: u16 = kani::any();

    let root_a = match table.mint_root(a_rights, 100, 1) {
        Ok(h) => h,
        Err(_) => return,
    };
    let child_a = match table.derive_child(root_a, a_rights & rights::READ, 2) {
        Ok(h) => h,
        Err(_) => return,
    };

    let root_b = match table.mint_root(b_rights, 200, 3) {
        Ok(h) => h,
        Err(_) => return,
    };
    let child_b = match table.derive_child(root_b, b_rights & rights::WRITE, 4) {
        Ok(h) => h,
        Err(_) => return,
    };

    let rb_idx = root_b.index() as usize;
    let cb_idx = child_b.index() as usize;
    let pre_rb = table.get_node(root_b).copied();
    let pre_cb = table.get_node(child_b).copied();
    let pre_rb_gen = table.current_generation(rb_idx);
    let pre_cb_gen = table.current_generation(cb_idx);

    let revoked = table.revoke(root_a);
    kani::assert(
        revoked == Ok(2),
        "revoking root_a must revoke exactly 2 slots",
    );

    kani::assert(!table.is_alive(root_a), "root_a must be dead");
    kani::assert(!table.is_alive(child_a), "child_a must be dead");
    kani::assert(
        table.get_node(root_b).copied() == pre_rb,
        "disjoint root_b node state must remain identical",
    );
    kani::assert(
        table.get_node(child_b).copied() == pre_cb,
        "disjoint child_b node state must remain identical",
    );
    kani::assert(
        table.current_generation(rb_idx) == pre_rb_gen
            && table.current_generation(cb_idx) == pre_cb_gen,
        "disjoint subtree generations must remain unchanged",
    );
}

/// Harness 4: revoking and reusing a slot bumps generation and blocks ABA replay.
#[kani::proof]
// 32-byte tag loop in `constant_time_eq`, plus the exit check.
#[kani::unwind(34)]
fn verify_aba_generation_guard() {
    let mut table: CdtTable<4> = CdtTable::new();
    let rights_mask: u16 = kani::any();
    let cap_type: u32 = kani::any();
    let task_id: u32 = kani::any();

    let h1 = match table.mint_root(rights_mask, cap_type, task_id) {
        Ok(h) => h,
        Err(_) => return,
    };
    kani::assert(h1.generation() != 0, "minted handle must never use gen 0");
    kani::assert(table.is_alive(h1), "freshly minted handle must be alive");

    kani::assert(table.revoke(h1) == Ok(1), "revoking live root must succeed");
    kani::assert(!table.is_alive(h1), "revoked handle must not be alive");

    let h2 = match table.mint_root(rights_mask, cap_type, task_id) {
        Ok(h) => h,
        Err(_) => return,
    };
    kani::assert(
        h1.index() == h2.index(),
        "first free slot must be reused on re-mint",
    );
    kani::assert(
        h2.generation() != 0 && h1.generation() != h2.generation(),
        "reused slot must carry a distinct non-zero generation",
    );
    kani::assert(!table.is_alive(h1), "stale handle must fail is_alive");
    kani::assert(table.is_alive(h2), "new handle must pass is_alive");
    kani::assert(
        table.derive_child(h1, rights_mask, task_id) == Err(CapError::GenerationMismatch),
        "stale handle must fail derive_child with GenerationMismatch",
    );
    kani::assert(
        table.revoke(h1) == Err(CapError::GenerationMismatch),
        "stale handle must fail revoke with GenerationMismatch",
    );

    let key = [0x5Au8; 32];
    let old_token = CapabilityToken::mint(&key, h1, task_id, cap_type);
    kani::assert(
        !old_token.verify(&key, task_id, h2, cap_type),
        "token signed for stale generation must not verify against new handle",
    );
}

/// Harness 5: any single-bit tamper in a token's 256-bit tag is rejected.
#[kani::proof]
#[kani::unwind(34)]
fn verify_signature_tamper_rejection() {
    let key = [0x3Cu8; 32];
    let handle = Handle::new(7, 3);
    let task_id = 42u32;
    let cap_type = 9u32;

    let valid = CapabilityToken::mint(&key, handle, task_id, cap_type);
    kani::assert(
        valid.verify(&key, task_id, handle, cap_type),
        "authentic token must verify",
    );

    let byte_idx: usize = kani::any();
    let bit_idx: u32 = kani::any();
    kani::assume(byte_idx < 32);
    kani::assume(bit_idx < 8);

    let mut forged = valid;
    forged.tag[byte_idx] ^= 1u8 << bit_idx;
    kani::assert(
        !forged.verify(&key, task_id, handle, cap_type),
        "any single-bit tag flip must be rejected",
    );
}

/// Harness 6: `constant_time_eq` is semantically identical to byte-slice equality.
#[kani::proof]
#[kani::unwind(34)]
fn verify_constant_time_eq_correctness() {
    let a: [u8; 32] = kani::any();
    let b: [u8; 32] = kani::any();
    kani::assert(
        constant_time_eq(&a, &b) == (a == b),
        "constant_time_eq must agree with structural equality on all 32-byte inputs",
    );
}
