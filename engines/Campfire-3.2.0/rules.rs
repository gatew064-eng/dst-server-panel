// SPDX-License-Identifier: MIT
//! Synchronous compound tag queries. Compile the *question*, never a
//! target decision. One bounded plan lives on the loader's stack until
//! this FindEntities call returns. No entity pointer survives the call.
use super::{Filter, Item};
use core::ptr;

const LIMIT: usize = 16;
const REJECT: u32 = 1 << 31;
const ANY: u32 = 1 << 30;

#[repr(C)]
pub(super) struct Rules {
    // A bucket holds a one-based entry index. Matching requires the
    // full tag ID. Zero is a valid tag, never an empty sentinel.
    head: [u8; 64],
    next: [u8; LIMIT],
    key: [u32; LIMIT],
    action: [u32; LIMIT],
    needed: u32,
    min: u32,
    denied: u64,
}
const _: () = assert!(core::mem::size_of::<Rules>() == 224 && core::mem::align_of::<Rules>() == 8);

#[inline(always)]
fn bucket(key: u32) -> usize {
    (key.wrapping_mul(0x9e37_79b1) >> 26) as usize
}

/// # Safety
/// Caller supplies 224 aligned writable bytes and three non-overlapping
/// readable input ranges of the declared lengths (null only if empty).
/// No reference to these arrays is kept. If this fails, the caller must
/// select the original game matcher, without reading the output.
#[no_mangle]
pub(super) unsafe extern "C" fn camp_compile_rules(
    out: *mut Rules,
    must: *const u32,
    nm: u32,
    deny: *const u32,
    nd: u32,
    one: *const u32,
    no: u32,
) -> i32 {
    if nm > 4
        || nd > 8
        || no > 4
        || (nm != 0 && must.is_null())
        || (nd != 0 && deny.is_null())
        || (no != 0 && one.is_null())
    {
        return 0;
    }
    let mut plan = Rules {
        head: [0; 64],
        next: [0; LIMIT],
        key: [0; LIMIT],
        action: [0; LIMIT],
        needed: ((1 << nm) - 1) | if no != 0 { ANY } else { 0 },
        min: nm,
        denied: 0,
    };
    let mut used = 0usize;
    let mut include = |key, action| {
        let h = bucket(key);
        if action == REJECT {
            plan.denied |= 1u64 << h;
        }
        let mut link = plan.head[h];
        while link != 0 {
            let i = link as usize - 1;
            if i >= LIMIT {
                return false;
            }
            if plan.key[i] == key {
                // Preserve duplicate must positions, overlaps between lists
                // and deny precedence without rescanning the entire query.
                plan.action[i] |= action;
                return true;
            }
            link = plan.next[i];
        }
        if used >= LIMIT {
            return false;
        }
        plan.key[used] = key;
        plan.action[used] = action;
        plan.next[used] = plan.head[h];
        plan.head[h] = (used + 1) as u8;
        used += 1;
        true
    };
    for i in 0..nm {
        if !include(ptr::read_unaligned(must.add(i as usize)), 1u32 << i) {
            return 0;
        }
    }
    for i in 0..no {
        if !include(ptr::read_unaligned(one.add(i as usize)), ANY) {
            return 0;
        }
    }
    for i in 0..nd {
        if !include(ptr::read_unaligned(deny.add(i as usize)), REJECT) {
            return 0;
        }
    }
    out.write(plan);
    1
}

impl Rules {
    /// FILL only on an exclusively writable snapshot row. A dense or
    /// sparse index may be read-only. Unknown rows still use live tags.
    /// The packed bloom is only a conservative rejection test.
    #[inline]
    pub(super) unsafe fn accept<const FILL: bool>(&self, f: &Filter, item: *const Item) -> bool {
        let bits = (*item).tags | f.added;
        if bits & f.must != f.must || (f.any != 0 && bits & f.any == 0) {
            return false;
        }
        let e = (*item).entity as *const u8;
        if *e.add(0x1f4) != 0 {
            return false;
        }
        let possible_denial = (bits & self.denied) != 0;
        if self.needed == 0 && !possible_denial {
            return true;
        }
        let n = ptr::read_unaligned(e.add(0x160).cast::<u32>());
        // StarveJIT checks the original number of required tags first,
        // even when a mod repeats an ID.
        if n < self.min {
            return false;
        }
        if n == 0 {
            if FILL {
                (*item.cast_mut()).tags = 0;
            }
            return self.needed == 0;
        }
        let tags = ptr::read_unaligned(e.add(0x150).cast::<*const u32>());
        if tags.is_null() {
            return false;
        }
        let fill = FILL && (*item).tags == u64::MAX;
        let mut seen = 0;
        let mut summary = 0;
        for i in 0..n as usize {
            let key = ptr::read_unaligned(tags.add(i));
            let h = bucket(key);
            if fill {
                // Same hash as the ordinary snapshot and tag delta log.
                summary |= super::tag_bits(key);
            }
            let mut link = *self.head.get_unchecked(h);
            while link != 0 {
                let idx = link as usize - 1;
                if *self.key.get_unchecked(idx) == key {
                    seen |= *self.action.get_unchecked(idx);
                    if seen & REJECT != 0 {
                        return false;
                    }
                    if !fill && !possible_denial && seen == self.needed {
                        return true;
                    }
                    break;
                }
                link = *self.next.get_unchecked(idx);
            }
        }
        // Only a complete pass can replace the unknown marker. A denial
        // in the middle of a list must never hide its remaining tags.
        if fill {
            (*item.cast_mut()).tags = summary;
        }
        seen == self.needed
    }
}
