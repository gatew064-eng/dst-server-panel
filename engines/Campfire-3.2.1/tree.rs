// SPDX-License-Identifier: MIT
//! Fuse post-Visit bookkeeping and reuse the same guarded reset code
//! for inactive PriorityNode siblings. A pure subpass may be
//! committed only if every method that it would execute is the stock one.
//! No visitation, decisions, timing, random numbers or event callbacks here.
use super::schedule::{at, object, tag, Field, Raw, FUNC, NIL, TAB};
use core::{mem::MaybeUninit, ptr};

#[path = "active.rs"]
mod active;

const OFF: usize = 0;
const STEP: usize = 1;
const RESET: usize = 2;
const PARALLEL: usize = 3;
const NODES: usize = 192;
const WRITES: usize = 256;
const FALSE: u64 = !(1u64 << 47);
const TRUE: u64 = !(2u64 << 47);
const NUMBER_LIMIT: u64 = (!13u64) << 47;

#[repr(C)]
pub struct Change {
    owner: Raw,
    slot: *const u64,
    value: u64,
}
const _: () = assert!(core::mem::size_of::<Change>() == 24);

#[derive(Copy, Clone)]
struct Log {
    entries: *mut Change,
    saved: usize,
    tail: usize,
}
impl Log {
    // Separate ends allow Step to decline without losing a valid SaveStatus.
    // Only existing slots are eligible. In particular, writing to a missing
    // field might call a Lua setter or change iteration order.
    #[inline(always)]
    unsafe fn stage(&mut self, owner: Raw, slot: *const u64, value: u64, save: bool) -> bool {
        if slot.is_null() || *slot == NIL {
            return false;
        }
        if *slot == value {
            return true;
        }
        if self.saved == self.tail {
            return false;
        }
        let pos = if save {
            let pos = self.saved;
            self.saved += 1;
            pos
        } else {
            self.tail -= 1;
            self.tail
        };
        self.entries.add(pos).write(Change { owner, slot, value });
        true
    }
}
extern "C" {
    fn camp_bt_method(state: Raw, raw: u64) -> i32;
    fn camp_bt_condition(state: Raw, class: Raw, keys: *const u64) -> i32;
}

struct Keys {
    state: Raw,
    names: *const u64,
    isa: Field,
    new_index: Field,
    index: Field,
    status: Field,
    last: Field,
    children: Field,
    save: Field,
    step: Field,
    reset: Field,
    base: Field,
    idx: Field,
    rep: Field,
    triggered: Field,
    ready: u64,
    running: u64,
    success: u64,
}

#[derive(Copy, Clone)]
struct Class {
    address: Raw,
    step: i32,
    reset: i32,
}
const EMPTY: Class = Class {
    address: ptr::null(),
    step: 0,
    reset: 0,
};

impl Keys {
    #[inline(always)]
    unsafe fn method(&self, class: Raw, key: Field) -> i32 {
        let method = key.read(class);
        if tag(method) == FUNC {
            camp_bt_method(self.state, method)
        } else {
            0
        }
    }

    #[inline(always)]
    unsafe fn describe<const FULL: bool>(&self, class: Raw) -> Class {
        // Current DST classes use the class as their own __index. A Lua
        // property accessor, inherited children or custom SaveStatus must run.
        if self.index.read(class) != (((TAB as u64) << 47) | class as u64)
            || (FULL && self.method(class, self.save) != 152)
            || self.children.read(class) != NIL
        {
            return EMPTY;
        }
        let mt = at::<Raw>(class, 32);
        if !mt.is_null() && self.index.read(mt) != NIL {
            return EMPTY;
        }
        let mut step = if FULL {
            self.method(class, self.step)
        } else {
            0
        };
        let mut reset = self.method(class, self.reset);
        if step == 739 || matches!(reset, 314 | 350 | 439 | 489 | 577 | 744) {
            let base = self.base.read(class);
            if tag(base) != TAB || self.method(object(base), self.reset) != 171 {
                reset = 0;
            }
            if step == 739 && (tag(base) != TAB || self.method(object(base), self.step) != 161) {
                step = 0;
            }
        }
        Class {
            address: class,
            step,
            reset,
        }
    }

    #[inline(always)]
    unsafe fn reset_fields(&self, node: Raw, class: Class, log: &mut Log) -> bool {
        let method = class.reset;
        match method {
            171 => true,
            314 | 350 | 439 | 489 | 577 => {
                let idx = self.idx.slot(node);
                // Reset on an existing nil tombstone cannot insert or
                // reorder a field. A new slot or setter still needs Lua.
                if (method == 489 || method == 577) && !idx.is_null() && *idx == NIL {
                    return self.new_index.read(class.address) == NIL;
                }
                if idx.is_null() || *idx >= NUMBER_LIMIT {
                    return false;
                }
                let next = if method == 489 || method == 577 {
                    NIL
                } else {
                    1.0f64.to_bits()
                };
                if !log.stage(node, idx, next, false) {
                    return false;
                }
                if method == 439 {
                    let rep = self.rep.slot(node);
                    return !rep.is_null() && *rep < NUMBER_LIMIT && log.stage(node, rep, 0, false);
                }
                true
            }
            744 => self.clear_trigger(node, log),
            _ => false,
        }
    }

    #[inline(always)]
    unsafe fn clear_trigger(&self, node: Raw, log: &mut Log) -> bool {
        let slot = self.triggered.slot(node);
        !slot.is_null() && (*slot == TRUE || *slot == FALSE) && log.stage(node, slot, FALSE, false)
    }

    // Produces the operation for the children. OFF prunes only the Step
    // pass: SaveStatus still visits the entire tree, including sleeping nodes.
    #[inline(always)]
    unsafe fn advance(
        &self,
        node: Raw,
        status: *const u64,
        mode: usize,
        class: Class,
        log: &mut Log,
    ) -> Option<usize> {
        // ParallelNode resets exactly the successful ConditionNode
        // children. is_a overrides and custom equality must still execute.
        if mode == PARALLEL {
            if *status != self.success {
                return Some(OFF);
            }
            if self.isa.read(node) != NIL {
                return None;
            }
            match camp_bt_condition(self.state, class.address, self.names) {
                0 => return Some(OFF),
                1 => {}
                _ => return None,
            }
        }
        if mode == STEP {
            if self.step.read(node) != NIL {
                return None;
            }
            match class.step {
                161 | 649 => {}
                739 if self.base.read(node) == NIL && self.clear_trigger(node, log) => {}
                _ => return None,
            }
            if *status == self.running {
                return Some(if class.step == 649 { PARALLEL } else { STEP });
            }
        }
        if self.reset.read(node) != NIL
            || (class.reset != 171 && self.base.read(node) != NIL)
            || !self.reset_fields(node, class, log)
        {
            return None;
        }
        if *status == self.ready {
            return Some(OFF);
        }
        if !log.stage(node, status, self.ready, false) {
            return None;
        }
        Some(RESET)
    }
}

// A common priority suffix consists only of ordinary ready siblings.
// The first post-Visit level is frequently a flat list too. Stream these
// in ipairs order without a pending stack, visited hash or per-node
// method resolution. A failed attempt leaves only private scratch writes.
// A repeated leaf is safe here: at this single level all visits have the
// same mode, SaveStatus runs before Step, and resets are idempotent.
#[inline(always)]
unsafe fn flat<const FULL: bool>(k: &Keys, list: Raw, first: usize, mut log: Log) -> Option<u32> {
    if !at::<Raw>(list, 32).is_null()
        || at::<u32>(list, 52) != 0
        || at::<u32>(list, 56) & 0x8000_0000 != 0
    {
        return None;
    }
    let values = at::<*const u64>(list, 16);
    let mut end = at::<u32>(list, 48) as usize;
    if end <= first + 1 || end > 512 || *values != NIL {
        return None;
    }
    while end > first && *values.add(end - 1) == NIL {
        end -= 1;
    }
    if end <= first + 1 || end - first > NODES - FULL as usize {
        return None;
    }
    let mut prior: Raw = ptr::null();
    let mut statuses = k.status.rows();
    let mut results = k.last.rows();
    let guard = if FULL {
        k.save.bit | k.step.bit | k.children.bit | k.reset.bit
    } else {
        k.reset.bit
    };
    for i in first..end {
        let item = *values.add(i);
        if tag(item) != TAB {
            return None;
        }
        let node = object(item);
        let class = at::<Raw>(node, 32);
        if class.is_null() || at::<u8>(node, 15) & 0x48 != 0 {
            return None;
        }
        if class != prior {
            let desc = k.describe::<FULL>(class);
            if desc.reset != 171 || (FULL && desc.step != 161) {
                return None;
            }
            prior = class;
        }
        if at::<u32>(node, 60) & guard != 0
            && (k.reset.read(node) != NIL
                || (FULL
                    && (k.save.read(node) != NIL
                        || k.step.read(node) != NIL
                        || k.children.read(node) != NIL)))
        {
            return None;
        }
        let at = statuses.slot(node);
        if at.is_null() || tag(*at) != -5 {
            return None;
        }
        let state = *at;
        if FULL {
            let last = results.slot(node);
            if last.is_null()
                || tag(*last) != -5
                || (*last != state && !log.stage(node, last, state, true))
            {
                return None;
            }
        }
        if state == k.ready || (FULL && state == k.running) {
            continue;
        }
        // Base Reset skips descendants on READY. Otherwise it must run
        // them, so only a real leaf qualifies for this direct operation.
        if (!FULL && k.children.read(node) != NIL) || !log.stage(node, at, k.ready, false) {
            return None;
        }
    }
    Some((((1 + WRITES - log.tail) as u32) << 16) | (1 + log.saved as u32))
}

// A dense array is traversed in exactly the stock pairs/ipairs order.
// Refuse holes, hash keys, a custom iterator or more nodes than fit.
#[inline(always)]
unsafe fn enqueue(
    list: Raw,
    first: usize,
    mode: usize,
    todo: *mut usize,
    size: &mut usize,
    count: usize,
) -> bool {
    if !at::<Raw>(list, 32).is_null()
        || at::<u32>(list, 52) != 0
        || at::<u32>(list, 56) & 0x8000_0000 != 0
    {
        return false;
    }
    let mut n = at::<u32>(list, 48) as usize;
    if n == 0 {
        return first == 1;
    }
    if n > 512 {
        return false;
    }
    let values = at::<*const u64>(list, 16);
    if *values != NIL {
        return false;
    }
    while n > first && *values.add(n - 1) == NIL {
        n -= 1;
    }
    if first > n || count + *size + n - first > NODES {
        return false;
    }
    // Reverse push gives both pairs and ipairs their original order.
    while n > first {
        n -= 1;
        let child = *values.add(n);
        if tag(child) != TAB {
            return false;
        }
        *todo.add(*size) = (object(child) as usize) | mode;
        *size += 1;
    }
    true
}

/// # Safety
/// Live, exclusively held VM inputs. keys has 32 checked interned strings
/// in the order specified by camp_tree in lib_jit.c. out has WRITES slots.
/// first == 0 selects the full post-Visit pass. Otherwise root is the
/// original ipairs vector and first is a live one-based sibling index.
/// No GC or callbacks may interleave with this pass or its publication.
#[no_mangle]
pub unsafe extern "C" fn camp_tree_plan(
    state: Raw,
    root: Raw,
    keys: *const u64,
    ready: u64,
    running: u64,
    success: u64,
    out: *mut Change,
    first: u32,
) -> u32 {
    if first == 0 {
        plan::<true>(state, root, keys, ready, running, success, out, 0)
    } else if first <= 512 {
        plan::<false>(
            state,
            root,
            keys,
            ready,
            running,
            success,
            out,
            first as usize,
        )
    } else {
        0
    }
}

unsafe fn plan<const FULL: bool>(
    state: Raw,
    root: Raw,
    keys: *const u64,
    ready: u64,
    running: u64,
    success: u64,
    out: *mut Change,
    first: usize,
) -> u32 {
    let field = |i: usize| Field::new(object(*keys.add(i)));
    let k = Keys {
        state,
        names: keys,
        isa: field(17),
        new_index: field(31),
        index: field(5),
        status: field(6),
        last: field(7),
        children: field(8),
        save: field(9),
        step: field(10),
        reset: field(11),
        base: field(12),
        idx: field(13),
        rep: field(14),
        triggered: field(15),
        ready,
        running,
        success,
    };
    let mut log = Log {
        entries: out,
        saved: 0,
        tail: WRITES,
    };
    if !FULL {
        if let Some(code) = flat::<false>(&k, root, first, log) {
            return code;
        }
    }
    let mut todo = [MaybeUninit::<usize>::uninit(); NODES];
    let todo = todo.as_mut_ptr().cast::<usize>();
    let mut seen = [MaybeUninit::<usize>::uninit(); 256];
    let mut occupied = [0u64; 4];
    let mut classes = [EMPTY; 16];
    let mut size = 1usize;
    let mut count = 0usize;
    let mut step_ok = true;
    // GC64 tables are 8-byte aligned. Only the private traversal stack uses
    // the two low bits. No tagged address is ever stored in a Lua object.
    if FULL {
        *todo = (root as usize) | STEP;
    } else {
        size = 0;
        if !enqueue(root, first, RESET, todo, &mut size, 0) || size < 2 {
            return 0;
        }
    }
    while size != 0 {
        size -= 1;
        let task = *todo.add(size);
        let node = (task & !3usize) as Raw;
        let mode = task & 3;
        let mut bucket = ((node as usize) >> 5) & 255;
        loop {
            let word = &mut occupied[bucket >> 6];
            let bit = 1u64 << (bucket & 63);
            if *word & bit == 0 {
                *word |= bit;
                seen[bucket].write(node as usize);
                break;
            }
            if seen[bucket].assume_init() == node as usize {
                return 0;
            }
            bucket = (bucket + 1) & 255;
        }
        count += 1;
        if at::<u8>(node, 15) & 0x48 != 0 || (FULL && k.save.read(node) != NIL) {
            return 0;
        }
        let class = at::<Raw>(node, 32);
        if class.is_null() {
            return 0;
        }
        let addr = class as usize;
        let home = ((addr >> 5) ^ (addr >> 13)) & 15;
        let alt = home ^ 1;
        let j = if !classes[home].address.is_null()
            && classes[home].address != class
            && (classes[alt].address == class || classes[alt].address.is_null())
        {
            alt
        } else {
            home
        };
        let entry = &mut classes[j];
        if entry.address != class {
            *entry = k.describe::<FULL>(class);
            if entry.address.is_null() {
                return 0;
            }
        }
        let status = k.status.slot(node);
        if status.is_null() || tag(*status) != -5 {
            return 0;
        }
        if FULL {
            let last = k.last.slot(node);
            if last.is_null() || tag(*last) != -5 || !log.stage(node, last, *status, true) {
                return 0;
            }
        }
        let mut next = OFF;
        if step_ok && mode != OFF {
            if let Some(m) = k.advance(node, status, mode, *entry, &mut log) {
                next = m;
            } else {
                if !FULL {
                    return 0;
                }
                step_ok = false;
                log.tail = WRITES;
            }
        }
        if !FULL && next == OFF {
            continue;
        }
        let children = k.children.read(node);
        if children == NIL {
            continue;
        }
        if tag(children) != TAB {
            return 0;
        }
        let list = object(children);
        if FULL && count == 1 && step_ok && next == STEP {
            if let Some(code) = flat::<true>(&k, list, 1, log) {
                return code;
            }
        }
        if !enqueue(list, 1, next, todo, &mut size, count) {
            return 0;
        }
    }
    let steps = if step_ok { 1 + WRITES - log.tail } else { 0 };
    ((steps as u32) << 16) | (1 + log.saved as u32)
}
