// SPDX-License-Identifier: MIT
//! One current AI or state graph timer. Keep due ticks separate between
//! managers: brains disregard a past tick, state graphs add a full tick.
//! There is deliberately no per-object cache or second scheduler here.
use super::schedule::{at, object, table_key, tag, Raw, TAB};
const TRUE: u64 = !(2u64 << 47);

/// -1 defers every operation to Lua, 0 is a skipped brain request, and
/// a positive integer denotes the exact index of the stock waiter table.
#[no_mangle]
pub extern "C" fn camp_due_tick(wait: f64, step: f64, now: f64, state_graph: u32) -> i32 {
    if !(wait >= 0.0 && step > 0.0 && now >= 0.0)
        || !wait.is_finite()
        || !step.is_finite()
        || !now.is_finite()
    {
        return -1;
    }
    let delta = wait / step;
    // Do not replace this division with a reciprocal multiplication.
    // The result is rounded by Lua's floor only after adding GetTick().
    let when = now + if delta == 0.0 { 1.0 } else { delta };
    if !(when < 2147483647.0) {
        return -1;
    }
    let tick = when as i32;
    if state_graph != 0 {
        tick + 1
    } else if tick as f64 > now {
        tick
    } else {
        0
    }
}

#[repr(C)]
pub struct Transfer {
    old: *const u64,
    current: *const u64,
}
const _: () = assert!(core::mem::size_of::<Transfer>() == 16);

#[inline(always)]
unsafe fn plain(t: Raw) -> bool {
    at::<Raw>(t, 32).is_null() && at::<u32>(t, 56) & 0x8000_0000 == 0 && at::<u8>(t, 15) & 0x48 == 0
}

/// # Safety
/// All five tables are held by the live Lua call. The adapter has proven
/// the unmodified SendToList implementation. Output is separate from the
/// tables. A match only stages two existing fields; the VM owns all
/// writes, barriers and the potentially allocating destination insertion.
#[no_mangle]
pub unsafe extern "C" fn camp_timer_transfer(
    manager: Raw,
    instances: Raw,
    buckets: Raw,
    dest: Raw,
    key: u64,
    out: *mut Transfer,
) -> u32 {
    if tag(key) != TAB
        || manager == instances
        || manager == buckets
        || manager == dest
        || instances == buckets
        || instances == dest
        || buckets == dest
        || !plain(instances)
        || !plain(dest)
    {
        return 0;
    }
    let current = table_key(instances, key);
    if current.is_null() || tag(*current) != TAB {
        return 0;
    }
    let old = object(*current);
    let actor = object(key);
    if old == manager
        || old == instances
        || old == dest
        || old == buckets
        || actor == manager
        || actor == instances
        || actor == buckets
        || actor == old
        || actor == dest
        || !plain(old)
    {
        return 0;
    }
    let slot = table_key(old, key);
    if slot.is_null() || *slot != TRUE {
        return 0;
    }
    out.write(Transfer { old: slot, current });
    1
}
