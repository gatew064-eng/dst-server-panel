// SPDX-License-Identifier: MIT
//! Per-tick dispatch. No retained Lua pointers, snapshots across ticks,
//! or callbacks while a pure batch is being prepared. All object layouts
//! are pinned by static assertions in the VM adapter.
use core::ptr;

pub(super) const NIL: u64 = u64::MAX;
pub(super) const TAB: i64 = -12;
pub(super) const FUNC: i64 = -9;
pub(super) const PTR: u64 = (1u64 << 47) - 1;
const USERDATA: i64 = -13;
const STR: u64 = (!4u64) << 47;
pub(super) type Raw = *const u8;

#[inline(always)]
pub(super) fn tag(v: u64) -> i64 {
    (v as i64) >> 47
}

#[inline(always)]
pub(super) fn object(v: u64) -> Raw {
    (v & PTR) as Raw
}

#[inline(always)]
pub(super) unsafe fn at<T: Copy>(p: Raw, offset: usize) -> T {
    ptr::read_unaligned(p.add(offset).cast::<T>())
}

extern "C" {
    fn lj_tab_getstr(t: Raw, s: Raw) -> *const u64;
    fn camp_is_stock_sleep(state: Raw, value: u64) -> i32;
    fn camp_component_property(
        state: Raw,
        instance: Raw,
        class: Raw,
        accessor: Raw,
        key: Raw,
    ) -> u64;
}

/// Byte-identical string IDs are insufficient to prove a hit. Recheck
/// the interned object even if the home bucket or bloom bit matched.
#[derive(Clone, Copy)]
pub(super) struct Field {
    key: Raw,
    id: u32,
    pub(super) bit: u32,
}

/// Only an index lives across adjacent siblings, never a pointer or Lua
/// value. The first probe targets the normal home slot. For a consistent
/// collision, subsequent rows can skip the chain. Compact and ordinary
/// layouts have independent hints. Every hit rechecks size and identity.
pub(super) struct RowField {
    field: Field,
    bucket: u32,
    compact: u8,
}

impl RowField {
    #[inline(always)]
    pub(super) unsafe fn slot(&mut self, table: Raw) -> *const u64 {
        let mask = at::<u32>(table, 52);
        if mask == 0 {
            if at::<u32>(table, 56) & 0x8000_0000 == 0 {
                return ptr::null();
            }
            // The descriptor belongs to this row, never a prior row.
            let sh = at::<Raw>(table, 40);
            let idx = self.compact as usize;
            let array = at::<Raw>(table, 16);
            if idx < at::<u8>(sh, 96) as usize && at::<Raw>(sh, 120 + idx * 8) == self.field.key {
                return array.add(idx * 8).cast();
            }
            let hit = self.field.slot(table);
            if !hit.is_null() {
                self.compact = ((hit as usize - array as usize) / 8) as u8;
            }
            return hit;
        }
        let base = at::<Raw>(table, 40);
        let probe = self.bucket & mask;
        let candidate = base.add(probe as usize * 24);
        let key = STR | self.field.key as u64;
        if at::<u64>(candidate, 8) == key {
            return candidate.cast();
        }
        if at::<u32>(table, 60) & self.field.bit == 0 {
            return ptr::null();
        }
        let home = self.field.id & mask;
        let mut cursor = if probe == home {
            // The first probe already rejected the head of this chain.
            at::<Raw>(candidate, 16)
        } else {
            base.add(home as usize * 24)
        };
        while !cursor.is_null() {
            if at::<u64>(cursor, 8) == key {
                self.bucket = ((cursor as usize - base as usize) / 24) as u32;
                return cursor.cast();
            }
            cursor = at(cursor, 16);
        }
        ptr::null()
    }

    #[inline(always)]
    unsafe fn read(&mut self, table: Raw) -> u64 {
        let slot = self.slot(table);
        if slot.is_null() {
            NIL
        } else {
            slot.read()
        }
    }
}

impl Field {
    #[inline(always)]
    pub(super) fn rows(self) -> RowField {
        RowField {
            field: self,
            bucket: self.id,
            compact: 0,
        }
    }
    #[inline(always)]
    pub(super) unsafe fn new(key: Raw) -> Self {
        let id: u32 = at(key, 12);
        Self {
            key,
            id,
            bit: 1 << (id & 31),
        }
    }

    #[inline(always)]
    pub(super) unsafe fn read(&self, table: Raw) -> u64 {
        let value = self.slot(table);
        if value.is_null() {
            NIL
        } else {
            value.read()
        }
    }

    // Pointers are valid only while there are no allocations, writes or
    // Lua calls. The VM publishes the prepared value before returning.
    #[inline(always)]
    pub(super) unsafe fn slot(&self, table: Raw) -> *const u64 {
        if at::<u32>(table, 60) & self.bit == 0 {
            return ptr::null();
        }
        let mask = at::<u32>(table, 52);
        if mask == 0 {
            // Includes compact, private and inherited record layouts.
            return lj_tab_getstr(table, self.key);
        }
        let mut node = at::<Raw>(table, 40).add((self.id & mask) as usize * 24);
        let key = STR | self.key as u64;
        loop {
            if at::<u64>(node, 8) == key {
                return node.cast();
            }
            node = at(node, 16);
            if node.is_null() {
                return ptr::null();
            }
        }
    }
}

type Getter = unsafe extern "C" fn(Raw) -> i32;
#[repr(C)]
pub struct BrainView {
    state: Raw,
    entity_mt: Raw,
    entity_tag: Raw,
    valid: Getter,
    awake: Getter,
    instance: Raw,
    entity: Raw,
    asleep: Raw,
    index: Raw,
}
const _: () = assert!(core::mem::size_of::<BrainView>() == 72);

/// Read-only equivalent of the eligibility phase of the stock brain loop.
/// The order in a normal hash-only GCtab is increasing physical node index.
/// A class check is reusable for just this pass because the two verified
/// native getters cannot enter Lua. A raw per-instance override always
/// aborts the batch. Failures cannot publish even the first output slot.
///
/// # Safety
/// nodes covers n verified GC64 nodes. view is a live immutable descriptor
/// with two read-only, non-allocating Entity methods. scratch holds cap
/// independent writable slots and remains private until the VM commits.
#[no_mangle]
pub unsafe extern "C" fn camp_collect_brains(
    view: *const BrainView,
    nodes: *const u64,
    n: u32,
    scratch: *mut u64,
    cap: u32,
) -> i32 {
    let v = &*view;
    let mut instance = Field::new(v.instance).rows();
    let mut entity = Field::new(v.entity).rows();
    let asleep = Field::new(v.asleep);
    let index = Field::new(v.index);
    let mut checked_class: Raw = ptr::null();
    let mut count = 0usize;
    for i in 0..n as usize {
        let node = nodes.add(3 * i);
        if *node == NIL {
            continue;
        }
        let brain = *node.add(1);
        if tag(brain) != TAB {
            return -1;
        }
        let inst_value = instance.read(object(brain));
        if tag(inst_value) != TAB {
            return -1;
        }
        let inst = object(inst_value);
        let ent_value = entity.read(inst);
        if tag(ent_value) != USERDATA {
            return -1;
        }
        let ud = object(ent_value);
        if at::<Raw>(ud, 32) != v.entity_mt
            || at::<u32>(ud, 24) < 24
            || at::<Raw>(ud, 56) != v.entity_tag
        {
            return -1;
        }
        let proxy = at::<Raw>(ud, 48);
        if proxy.is_null() {
            return -1;
        }
        match (v.valid)(proxy) {
            0 => continue,
            1 => {}
            _ => return -1,
        }
        if asleep.read(inst) != NIL {
            return -1;
        }
        let class = at::<Raw>(inst, 32);
        if class.is_null() {
            return -1;
        }
        if class != checked_class {
            let methods = index.read(class);
            if tag(methods) != TAB {
                return -1;
            }
            let getter = asleep.read(object(methods));
            if tag(getter) != FUNC || camp_is_stock_sleep(v.state, getter) == 0 {
                return -1;
            }
            checked_class = class;
        }
        match (v.awake)(proxy) {
            0 => continue,
            1 if count < cap as usize => {
                scratch.add(count).write(brain);
                count += 1;
            }
            _ => return -1,
        }
    }
    count as i32
}

// LuaJIT x64 hashgcref uses both halves of the *tagged* key. A wakeup
// may insert into updaters but never into instances on the fast path.
#[inline(always)]
pub(super) unsafe fn table_key(table: Raw, key: u64) -> *const u64 {
    let mask = at::<u32>(table, 52);
    if mask == 0 {
        return ptr::null();
    }
    let hi = (key >> 32) as u32;
    let lo = ((key as u32) ^ hi).wrapping_sub(hi.rotate_left(14));
    let hash = (hi.rotate_left(19) ^ lo).wrapping_sub(lo.rotate_left(13));
    let mut node = at::<Raw>(table, 40).add(((hash & mask) as usize) * 24);
    loop {
        if at::<u64>(node, 8) == key {
            return node.cast();
        }
        node = at(node, 16);
        if node.is_null() {
            return ptr::null();
        }
    }
}

#[repr(C)]
pub struct Wake {
    key: u64,
    instance: *const u64,
}

/// Prepare one due bucket from the brain or state graph scheduler. Keep
/// Lua's physical hash traversal order, including after hash collisions.
/// No future ticks are read, and the Lua scheduler owns bucket removal.
///
/// # Safety
/// source spans n nodes with no array keys. instances, when present, is
/// distinct from the destination and is not resized during publication.
/// out holds cap records, and no Lua callback can run before commit.
#[no_mangle]
pub unsafe extern "C" fn camp_plan_wake(
    source: *const u64,
    n: u32,
    instances: Raw,
    out: *mut Wake,
    cap: u32,
) -> i32 {
    let mut count = 0usize;
    for i in 0..n as usize {
        let node = source.add(i * 3);
        if *node == NIL {
            continue;
        }
        let key = *node.add(1);
        if tag(key) != TAB || count == cap as usize {
            return -1;
        }
        let instance = if instances.is_null() {
            ptr::null()
        } else {
            let slot = table_key(instances, key);
            if slot.is_null() || *slot == NIL {
                return -1;
            }
            slot
        };
        out.add(count).write(Wake { key, instance });
        count += 1;
    }
    count as i32
}

/// A guarded component call reads the method twice with a stop-set
/// membership test between the reads. This is equivalent to one read
/// only on a completely non-calling path. No method, global or stop set
/// is reused for the next component, even within a single tick.
///
/// # Safety
/// receiver is a live TValue. The environment and the three key objects
/// are anchored by the current frame, its prototype and the VM. Return
/// zero without writes if the original instruction sequence must run.
#[no_mangle]
pub unsafe extern "C" fn camp_component_call(
    receiver: u64,
    env: Raw,
    key: Raw,
    stop: Raw,
    index: Raw,
    state: Raw,
) -> u64 {
    if tag(receiver) != TAB {
        return 0;
    }
    let obj = object(receiver);
    let field = Field::new(key);
    let mut f = field.read(obj);
    if f == NIL {
        let mt = at::<Raw>(obj, 32);
        if mt.is_null() {
            return 0;
        }
        let proto = Field::new(index).read(mt);
        f = match tag(proto) {
            TAB => field.read(object(proto)),
            FUNC if at::<u8>(mt, 10) & 0x40 != 0 => {
                camp_component_property(state, obj, mt, object(proto), key)
            }
            _ => return 0,
        };
    }
    if tag(f) != FUNC {
        return 0;
    }
    let blocked = Field::new(stop).read(env);
    if tag(blocked) != TAB {
        return 0;
    }
    let set = object(blocked);
    if !at::<Raw>(set, 32).is_null() {
        return 0;
    }
    let slot = table_key(set, receiver);
    if !slot.is_null() && *slot != NIL && *slot != !(1u64 << 47) {
        return 0;
    }
    f
}

/// Revalidate a possible registry slot by name, never by a saved GC
/// address. Dead keys are unreadable after collection, so first prove
/// the value is still a live table. Rehash and replacement are misses.
///
/// # Safety
/// registry is the current GCtab, name is a registered class label of
/// len valid bytes. No allocation can interleave with this lookup.
#[no_mangle]
pub unsafe extern "C" fn camp_class_slot(
    registry: Raw,
    name: Raw,
    len: u32,
    hint: u32,
) -> *const u64 {
    let mask = at::<u32>(registry, 52);
    if mask == 0 || hint > mask || len == 0 || name.is_null() {
        return ptr::null();
    }
    let slot = at::<Raw>(registry, 40).add((hint as usize) * 24);
    if tag(at::<u64>(slot, 0)) != TAB {
        return ptr::null();
    }
    let key = at::<u64>(slot, 8);
    if tag(key) != -5 {
        return ptr::null();
    }
    let label = object(key);
    if at::<u32>(label, 20) != len {
        return ptr::null();
    }
    let n = len as usize;
    if core::slice::from_raw_parts(name, n) != core::slice::from_raw_parts(label.add(24), n) {
        return ptr::null();
    }
    slot.cast()
}
