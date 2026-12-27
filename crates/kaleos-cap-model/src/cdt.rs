// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Fixed-capacity, pointerless Capability Derivation Tree (CDT).
//!
//! Uses a Left-Child Right-Sibling (LCRS) representation inside a fixed array so
//! all derivation, ancestry checks, and full-subtree cascading revocations execute
//! in bounded time with zero heap allocation and zero recursion.

use crate::handle::Handle;

/// Canonical capability permission bit flags.
pub mod rights {
    /// No permissions.
    pub const NONE: u16 = 0;
    /// Permission to read from the referenced resource.
    pub const READ: u16 = 1 << 0;
    /// Permission to write to the referenced resource.
    pub const WRITE: u16 = 1 << 1;
    /// Permission to execute the referenced resource.
    pub const EXEC: u16 = 1 << 2;
    /// Permission to grant or transfer derived capabilities.
    pub const GRANT: u16 = 1 << 3;
    /// Union of all canonical permission bits.
    pub const ALL: u16 = READ | WRITE | EXEC | GRANT;
}

/// Deterministic error values returned by [`CdtTable`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapError {
    /// No free slot remains in the fixed-capacity table.
    TableFull,
    /// The referenced slot index is outside `0..N`.
    InvalidSlot,
    /// The referenced slot is not currently alive.
    SlotDead,
    /// The parent handle is out of bounds or carries generation `0`.
    InvalidParent,
    /// Child rights contain at least one bit not held by the parent.
    RightsEscalation,
    /// The handle generation does not match the slot's current generation (ABA guard).
    GenerationMismatch,
    /// Deriving the requested link would create a cycle in the CDT.
    CycleDetected,
    /// The slot targeted for revocation is already empty.
    AlreadyEmpty,
}

/// Returns `true` if every bit set in `child_rights` is also set in `parent_rights`.
#[inline]
#[must_use]
pub const fn is_subset(child_rights: u16, parent_rights: u16) -> bool {
    (child_rights & parent_rights) == child_rights
}

/// Advances a slot generation counter without ever yielding `0`.
#[inline]
#[must_use]
pub const fn next_generation(current: u32) -> u32 {
    let next = current.wrapping_add(1);
    if next == 0 {
        1
    } else {
        next
    }
}

/// Sanitizes a generation counter so `0` is never issued.
#[inline]
const fn non_zero_generation(raw: u32) -> u32 {
    if raw == 0 {
        1
    } else {
        raw
    }
}

/// A single node inside a pointerless LCRS Capability Derivation Tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapNode {
    /// Whether this slot currently holds a live capability.
    pub alive: bool,
    /// Non-zero generation associated with this slot allocation.
    pub generation: u32,
    /// Permission bitmask held by this capability.
    pub rights: u16,
    /// Capability type identifier inherited by all descendants.
    pub cap_type: u32,
    /// Task identifier owning this capability slot.
    pub task_id: u32,
    /// Index of the parent slot, or `None` for root capabilities.
    pub parent: Option<usize>,
    /// Index of the first child slot in the LCRS list.
    pub first_child: Option<usize>,
    /// Index of the next sibling slot in the parent's LCRS list.
    pub next_sibling: Option<usize>,
    /// Index of the previous sibling slot in the parent's LCRS list.
    pub prev_sibling: Option<usize>,
}

impl CapNode {
    /// Returns an inactive, zeroed node template.
    #[inline]
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            alive: false,
            generation: 0,
            rights: rights::NONE,
            cap_type: 0,
            task_id: 0,
            parent: None,
            first_child: None,
            next_sibling: None,
            prev_sibling: None,
        }
    }
}

/// Fixed-capacity Capability Derivation Tree with generation-based ABA protection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdtTable<const N: usize> {
    slots: [CapNode; N],
    slot_generations: [u32; N],
}

impl<const N: usize> Default for CdtTable<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> CdtTable<N> {
    /// Compile-time check ensuring the table has at least one slot and fits in `u32`.
    const VALID_CAPACITY: () = assert!(
        N >= 1 && N <= (u32::MAX as usize),
        "CdtTable capacity N must be in 1..=u32::MAX"
    );

    /// Creates an empty CDT table with every slot initialized to generation `1`.
    #[must_use]
    pub const fn new() -> Self {
        let () = Self::VALID_CAPACITY;
        Self {
            slots: [CapNode::empty(); N],
            slot_generations: [1u32; N],
        }
    }

    /// Returns the fixed capacity `N` of the table.
    #[inline]
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Counts the number of currently live capability slots.
    #[must_use]
    pub fn alive_count(&self) -> usize {
        let mut count = 0usize;
        let mut i = 0usize;
        while i < N {
            if self.slots[i].alive {
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// Returns the current generation counter stored for `index`.
    #[inline]
    #[must_use]
    pub fn current_generation(&self, index: usize) -> Option<u32> {
        self.slot_generations
            .get(index)
            .copied()
            .map(non_zero_generation)
    }

    /// Returns `true` if `handle` refers to a live capability with a matching non-zero generation.
    #[inline]
    #[must_use]
    pub fn is_alive(&self, handle: Handle) -> bool {
        let gen = handle.generation();
        if gen == 0 {
            return false;
        }
        let idx = handle.index() as usize;
        let Some(node) = self.slots.get(idx) else {
            return false;
        };
        let Some(&slot_gen) = self.slot_generations.get(idx) else {
            return false;
        };
        node.alive && slot_gen == gen && node.generation == gen
    }

    /// Returns a reference to the [`CapNode`] for `handle` if it is alive and generation-valid.
    #[inline]
    #[must_use]
    pub fn get_node(&self, handle: Handle) -> Option<&CapNode> {
        if !self.is_alive(handle) {
            return None;
        }
        self.slots.get(handle.index() as usize)
    }

    /// Returns the rights mask of `handle` if it is alive and generation-valid.
    #[inline]
    #[must_use]
    pub fn rights_of(&self, handle: Handle) -> Option<u16> {
        self.get_node(handle).map(|node| node.rights)
    }

    /// Finds the first inactive slot index.
    fn find_free_slot(&self) -> Option<usize> {
        let mut i = 0usize;
        while i < N {
            if !self.slots[i].alive {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    /// Allocates a new root capability in the first free slot.
    ///
    /// Every reuse of a previously revoked slot carries an incremented non-zero
    /// generation counter so stale handles cannot match the newly minted capability.
    pub fn mint_root(
        &mut self,
        rights: u16,
        cap_type: u32,
        task_id: u32,
    ) -> Result<Handle, CapError> {
        let idx = self.find_free_slot().ok_or(CapError::TableFull)?;
        let idx_u32 = u32::try_from(idx).map_err(|_| CapError::InvalidSlot)?;
        let gen = non_zero_generation(self.slot_generations[idx]);
        self.slot_generations[idx] = gen;
        self.slots[idx] = CapNode {
            alive: true,
            generation: gen,
            rights,
            cap_type,
            task_id,
            parent: None,
            first_child: None,
            next_sibling: None,
            prev_sibling: None,
        };
        Ok(Handle::new(idx_u32, gen))
    }

    /// Returns `true` if `node_idx` is a strict descendant of `ancestor_idx`.
    ///
    /// The walk is iterative and bounded by `N` hops, guaranteeing termination
    /// with zero stack growth even if inspected on arbitrary slot states.
    #[must_use]
    pub fn is_descendant(&self, node_idx: usize, ancestor_idx: usize) -> bool {
        if ancestor_idx >= N {
            return false;
        }
        let Some(start) = self.slots.get(node_idx) else {
            return false;
        };
        if !start.alive {
            return false;
        }

        let mut curr_parent = start.parent;
        let mut hops = 0usize;
        while hops < N {
            match curr_parent {
                Some(p_idx) => {
                    if p_idx == ancestor_idx {
                        return true;
                    }
                    match self.slots.get(p_idx) {
                        Some(p_node) if p_node.alive => {
                            curr_parent = p_node.parent;
                        }
                        _ => return false,
                    }
                }
                None => return false,
            }
            hops += 1;
        }
        false
    }

    /// Derives a child capability from `parent` with attenuated `child_rights`.
    ///
    /// Enforces parent bounds, non-zero generation match, parent liveness,
    /// `child_rights` subset attenuation, and acyclicity. On error, the table
    /// is left completely unmodified.
    pub fn derive_child(
        &mut self,
        parent: Handle,
        child_rights: u16,
        child_task_id: u32,
    ) -> Result<Handle, CapError> {
        let parent_gen = parent.generation();
        if parent_gen == 0 {
            return Err(CapError::InvalidParent);
        }
        let parent_idx = parent.index() as usize;
        if parent_idx >= N {
            return Err(CapError::InvalidParent);
        }

        let current_parent_gen = non_zero_generation(self.slot_generations[parent_idx]);
        if current_parent_gen != parent_gen {
            return Err(CapError::GenerationMismatch);
        }

        let parent_snapshot = self.slots[parent_idx];
        if !parent_snapshot.alive || parent_snapshot.generation != parent_gen {
            return Err(CapError::SlotDead);
        }

        if !is_subset(child_rights, parent_snapshot.rights) {
            return Err(CapError::RightsEscalation);
        }

        let child_idx = self.find_free_slot().ok_or(CapError::TableFull)?;
        if child_idx == parent_idx || self.is_descendant(parent_idx, child_idx) {
            return Err(CapError::CycleDetected);
        }

        let child_idx_u32 = u32::try_from(child_idx).map_err(|_| CapError::InvalidSlot)?;
        let child_gen = non_zero_generation(self.slot_generations[child_idx]);
        self.slot_generations[child_idx] = child_gen;

        let old_first_child = parent_snapshot.first_child;
        if let Some(old_fc_idx) = old_first_child {
            if let Some(old_fc) = self.slots.get_mut(old_fc_idx) {
                if old_fc.alive && old_fc.parent == Some(parent_idx) {
                    old_fc.prev_sibling = Some(child_idx);
                }
            }
        }

        self.slots[parent_idx].first_child = Some(child_idx);
        self.slots[child_idx] = CapNode {
            alive: true,
            generation: child_gen,
            rights: child_rights,
            cap_type: parent_snapshot.cap_type,
            task_id: child_task_id,
            parent: Some(parent_idx),
            first_child: None,
            next_sibling: old_first_child,
            prev_sibling: None,
        };

        Ok(Handle::new(child_idx_u32, child_gen))
    }

    /// Revokes `root` and its entire descendant subtree iteratively.
    ///
    /// Returns the total number of revoked slots (including `root`). Every
    /// revoked slot is cleared to [`CapNode::empty`] and its generation counter
    /// is incremented so all previously issued handles for those slots are
    /// immediately rejected by [`Self::is_alive`], [`Self::derive_child`], and
    /// [`Self::revoke`]. Disjoint subtrees remain completely untouched.
    pub fn revoke(&mut self, root: Handle) -> Result<usize, CapError> {
        let root_gen = root.generation();
        let root_idx = root.index() as usize;
        if root_idx >= N {
            return Err(CapError::InvalidSlot);
        }
        let current_gen = non_zero_generation(self.slot_generations[root_idx]);
        if root_gen == 0 || current_gen != root_gen {
            return Err(CapError::GenerationMismatch);
        }

        let root_snapshot = self.slots[root_idx];
        if !root_snapshot.alive || root_snapshot.generation != root_gen {
            return Err(CapError::AlreadyEmpty);
        }

        // Phase 1: mark the transitive closure {root} U Descendants(root)
        // before mutating any tree links.
        let mut revoke_mask = [false; N];
        let mut idx = 0usize;
        while idx < N {
            if idx == root_idx || self.is_descendant(idx, root_idx) {
                revoke_mask[idx] = true;
            }
            idx += 1;
        }

        // Phase 2: detach root from its parent/sibling doubly-linked list so
        // surviving ancestors and siblings have no dangling pointers.
        if let Some(prev_idx) = root_snapshot.prev_sibling {
            if prev_idx < N && !revoke_mask[prev_idx] && self.slots[prev_idx].alive {
                self.slots[prev_idx].next_sibling = root_snapshot.next_sibling;
            }
        } else if let Some(parent_idx) = root_snapshot.parent {
            if parent_idx < N
                && !revoke_mask[parent_idx]
                && self.slots[parent_idx].alive
                && self.slots[parent_idx].first_child == Some(root_idx)
            {
                self.slots[parent_idx].first_child = root_snapshot.next_sibling;
            }
        }
        if let Some(next_idx) = root_snapshot.next_sibling {
            if next_idx < N && !revoke_mask[next_idx] && self.slots[next_idx].alive {
                self.slots[next_idx].prev_sibling = root_snapshot.prev_sibling;
            }
        }

        // Phase 3: clear every marked slot and advance its generation counter.
        let mut revoked_count = 0usize;
        let mut clean_idx = 0usize;
        while clean_idx < N {
            if revoke_mask[clean_idx] {
                self.slots[clean_idx] = CapNode::empty();
                let next_gen = next_generation(self.slot_generations[clean_idx]);
                self.slot_generations[clean_idx] = next_gen;
                revoked_count += 1;
            }
            clean_idx += 1;
        }

        Ok(revoked_count)
    }
}
