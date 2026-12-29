// SPDX-License-Identifier: MIT
//! Tag additions never change membership, row order or position. Catch a
//! hot cell up to the tag journal without fetching another entity payload.
//! A positive mask is a necessary condition only. Removals remain visible
//! because the final predicate always reads the current positive tags.
use super::{tag_bits, Item};
use core::ptr;

/// Tag-set identity as an integer only. Never turn it back into a pointer.
/// Zero means we don't know which entity changed.
#[repr(C)]
pub struct Change {
    owner: usize,
    key: u32,
    reserved: u32,
}

const HISTORY: usize = 32;
const _: () = assert!(core::mem::size_of::<Change>() == 16);

#[inline(always)]
fn lane(addr: usize) -> usize {
    ((addr >> 5) ^ (addr >> 14)) & 31
}

#[inline(never)]
unsafe fn forget(rows: *mut Item, n: usize) -> u32 {
    for i in 0..n {
        (*rows.add(i)).tags = u64::MAX;
    }
    u32::MAX
}

const SHORT: usize = 32;
#[cfg(camp_dense_index)]
const CAP: usize = 128;
#[cfg(not(camp_dense_index))]
const CAP: usize = SHORT;

/// Exact C layout of SjFeTagIndex. Only inspect fields of occupied lists
/// and the initialized prefix (or initialized words in a dense mask).
#[repr(C)]
pub struct Index {
    first: u32,
    second: u32,
    count: u16,
    positions: [u16; CAP],
}
const _: () = assert!(core::mem::offset_of!(Index, positions) == 10);
const _: () = assert!(core::mem::size_of::<Index>() == 12 + 2 * CAP);

/// Add one possible match, without re-reading any other entity. A stale
/// removal or duplicate event can never create a duplicate row. Leaving
/// a full-scan sentinel unchanged is always safe. Changing representation
/// is deferred to the next query so old, removed positives can drop out.
#[inline(always)]
unsafe fn insert(entry: *mut Index, row: usize, n: usize) -> bool {
    let len = (*entry).count as usize;
    let ids = ptr::addr_of_mut!((*entry).positions).cast::<u16>();
    if len == SHORT + 1 {
        return true;
    }
    #[cfg(camp_dense_index)]
    if len & 0x8000 != 0 {
        // The mask is stored as little-endian 64-bit words but its C
        // address need only be u16 aligned. Update a single halfword.
        let dst = ids.add(row >> 4);
        let bit = 1u16 << (row & 15);
        if *dst & bit == 0 {
            if (len & 0x7fff) >= n / 2 {
                return false;
            }
            *dst |= bit;
            (*entry).count += 1;
        }
        return true;
    }
    #[cfg(not(camp_dense_index))]
    let _ = n;
    if len > SHORT {
        return false;
    }
    let mut at = len;
    while at > 0 && *ids.add(at - 1) > row as u16 {
        at -= 1;
    }
    if at > 0 && *ids.add(at - 1) == row as u16 {
        return true;
    }
    if len == SHORT {
        return false;
    }
    if at != len {
        ptr::copy(ids.add(at), ids.add(at + 1), len - at);
    }
    *ids.add(at) = row as u16;
    (*entry).count += 1;
    true
}

struct Pending {
    lists: *mut Index,
    used: u32,
    proven: *mut u64,
    n: usize,
}

impl Pending {
    #[inline(always)]
    unsafe fn update(&mut self, i: usize, row: *mut Item, key: u32) {
        (*row).tags |= tag_bits(key);
        if self.n <= 64 {
            // Only this row can have lost a previous exclusion proof.
            *self.proven &= !(1u64 << i);
        }
        let mut j = 0;
        while j < self.used {
            let list = self.lists.add(j as usize);
            if ((*list).first == key || (*list).second == key) && !insert(list, i, self.n) {
                // Drop just this index. A moved list may need this key too.
                self.used -= 1;
                if j != self.used {
                    ptr::copy_nonoverlapping(self.lists.add(self.used as usize), list, 1);
                }
            } else {
                j += 1;
            }
        }
    }
}

/// Return the number of current candidate lists, or UINT32_MAX when
/// history is incomplete. On overrun, forget the row summaries. The
/// caller can retain indexes for keys whose last addition predates the
/// old cell version. Positions and ordering are independent of tags.
///
/// # Safety
/// Caller exclusively owns n (1..=2048) current rows, up to eight indexes
/// and a disjoint, initialized exclusion word. The ring is immutable
/// until return. Never dereference an owner identity from the journal.
/// No callbacks, allocation or writes into the host entities.
#[no_mangle]
pub unsafe extern "C" fn camp_retag_rows(
    rows: *mut Item,
    n: usize,
    log: *const Change,
    previous: u64,
    current: u64,
    lists: *mut Index,
    used: u32,
    proven: *mut u64,
) -> u32 {
    let span = current.wrapping_sub(previous);
    if span == 0 {
        return used;
    }
    if span > HISTORY as u64 {
        return forget(rows, n);
    }
    let mut pending = Pending {
        lists,
        used,
        proven,
        n,
    };
    let change = |j: u64| &*log.add((previous.wrapping_add(j) as usize) & (HISTORY - 1));
    if span == 1 {
        let ch = change(0);
        if ch.owner == 0 {
            return forget(rows, n);
        }
        for i in 0..n {
            let row = rows.add(i);
            if (*row).entity == ch.owner {
                pending.update(i, row, ch.key);
            }
        }
        return pending.used;
    }
    // Index the changes, not the actors. Hash collisions only introduce
    // extra comparisons, never a membership decision.
    let mut owners = [0u32; HISTORY];
    for j in 0..span {
        let ch = change(j);
        if ch.owner == 0 {
            return forget(rows, n);
        }
        owners[lane(ch.owner)] |= 1u32 << j;
    }
    for i in 0..n {
        let row = rows.add(i);
        let addr = (*row).entity;
        let mut todo = owners[lane(addr)];
        while todo != 0 {
            let ch = change(todo.trailing_zeros() as u64);
            todo &= todo - 1;
            if addr == ch.owner {
                pending.update(i, row, ch.key);
            }
        }
    }
    pending.used
}
