// SPDX-License-Identifier: MIT
//! Read the running fringe after the last Lua callback has returned.
//! SaveStatus visits the entire tree. The sleep calculation follows only
//! RUNNING children, plus the root even when its status is READY.
//! No scheduling state, class entry or deadline survives this call.
use super::{
    at, camp_bt_condition, camp_bt_method, object, tag, Field, Raw, FALSE, FUNC, NIL, NODES,
    NUMBER_LIMIT, TAB,
};
use core::{mem::MaybeUninit, ptr};

extern "C" {
    fn camp_bt_now(state: Raw, names: *const u64, time: *mut f64) -> i32;
}

#[derive(Copy, Clone)]
struct Dispatch {
    class: Raw,
    priority: bool,
    condition: i8,
}
const UNSET: Dispatch = Dispatch {
    class: ptr::null(),
    priority: false,
    condition: -1,
};

struct Access {
    state: Raw,
    names: *const u64,
    index: Field,
    status: Field,
    children: Field,
    isa: Field,
    tree: Field,
    sleep: Field,
    next: Field,
    period: Field,
    last: Field,
}
impl Access {
    #[inline(always)]
    unsafe fn resolve(&self, class: Raw) -> Option<Dispatch> {
        if self.index.read(class) != (((TAB as u64) << 47) | class as u64)
            || self.children.read(class) != NIL
        {
            return None;
        }
        let parent = at::<Raw>(class, 32);
        if !parent.is_null() && self.index.read(parent) != NIL {
            return None;
        }
        let tree = self.tree.read(class);
        let sleep = self.sleep.read(class);
        if tag(tree) != FUNC || tag(sleep) != FUNC || camp_bt_method(self.state, tree) != 117 {
            return None;
        }
        let priority = match camp_bt_method(self.state, sleep) {
            101 => false,
            541 => true,
            _ => return None,
        };
        Some(Dispatch {
            class,
            priority,
            condition: -1,
        })
    }
    #[inline(always)]
    unsafe fn data(&self, f: Field, node: Raw, class: Raw) -> u64 {
        let own = f.read(node);
        if own == NIL {
            f.read(class)
        } else {
            own
        }
    }
}

#[inline(always)]
fn number(v: u64) -> Option<f64> {
    let d = f64::from_bits(v);
    if v < NUMBER_LIMIT && d.is_finite() {
        Some(d)
    } else {
        None
    }
}

#[derive(Default)]
struct Alarm {
    earliest: Option<f64>,
    immediate: bool,
}
impl Alarm {
    #[inline(always)]
    fn add(&mut self, t: f64) -> Option<()> {
        if !t.is_finite() {
            return None;
        }
        if self.earliest.map_or(true, |old| t < old) {
            self.earliest = Some(t);
        }
        Some(())
    }
    // PriorityNode and the default leaf both clamp a deadline minus
    // GetTime() at zero. With a proven constant, finite simulation clock
    // this map is monotonic. A zero does not authorize skipping guards.
    #[inline(always)]
    unsafe fn visit(
        &mut self,
        k: &Access,
        node: Raw,
        entry: &mut Dispatch,
        leaf: bool,
        status: u64,
        ready: u64,
        running: u64,
    ) -> Option<()> {
        if entry.priority {
            if status == running {
                let p = k.data(k.period, node, entry.class);
                if p != NIL && p != FALSE {
                    let last = k.data(k.last, node, entry.class);
                    if last != NIL && last != FALSE {
                        return self.add(number(last)? + number(p)?);
                    }
                }
                self.immediate = true;
            } else if status == ready {
                self.immediate = true;
            }
        } else if leaf && status == running {
            if k.isa.read(node) != NIL {
                return None;
            }
            if entry.condition < 0 {
                let is_condition = camp_bt_condition(k.state, entry.class, k.names);
                if !(0..=1).contains(&is_condition) {
                    return None;
                }
                entry.condition = is_condition as i8;
            }
            if entry.condition == 0 {
                let next = k.data(k.next, node, entry.class);
                if next == NIL || next == FALSE {
                    self.immediate = true;
                } else {
                    return self.add(number(next)?);
                }
            }
        }
        Some(())
    }
}

unsafe fn plan(
    state: Raw,
    root: Raw,
    names: *const u64,
    ready: u64,
    running: u64,
) -> Option<Alarm> {
    let field = |i: usize| Field::new(object(*names.add(i)));
    let k = Access {
        state,
        names,
        index: field(5),
        status: field(6),
        children: field(8),
        isa: field(17),
        tree: field(22),
        sleep: field(23),
        next: field(24),
        period: field(25),
        last: field(26),
    };
    let mut classes = [UNSET; 8];
    let mut pending = [MaybeUninit::<Raw>::uninit(); NODES];
    let tasks = pending.as_mut_ptr().cast::<Raw>();
    *tasks = root;
    let mut size = 1usize;
    let mut budget = NODES;
    let mut reads = 512usize;
    let mut alarm = Alarm::default();
    while size != 0 {
        size -= 1;
        if budget == 0 {
            return None;
        }
        budget -= 1;
        let node = *tasks.add(size);
        if k.tree.read(node) != NIL || k.sleep.read(node) != NIL {
            return None;
        }
        let class = at::<Raw>(node, 32);
        if class.is_null() {
            return None;
        }
        let raw = class as usize;
        let entry = &mut classes[((raw >> 5) ^ (raw >> 13)) & 7];
        if entry.class != class {
            *entry = k.resolve(class)?;
        }
        let status = if node == root {
            k.status.read(node)
        } else {
            running
        };
        if tag(status) != -5 {
            return None;
        }
        let children = k.children.read(node);
        alarm.visit(&k, node, entry, children == NIL, status, ready, running)?;
        if children == NIL {
            continue;
        }
        if tag(children) != TAB {
            return None;
        }
        let list = object(children);
        if !at::<Raw>(list, 32).is_null()
            || at::<u32>(list, 52) != 0
            || at::<u32>(list, 56) & 0x8000_0000 != 0
        {
            return None;
        }
        let values = at::<*const u64>(list, 16);
        let len = at::<u32>(list, 48) as usize;
        // ipairs stops at the first nil. Inactive children need only
        // their own non-nil status. No descendant methods are consulted.
        let mut statuses = k.status.rows();
        for i in 1..len {
            let child = *values.add(i);
            if child == NIL {
                break;
            }
            if reads == 0 || tag(child) != TAB {
                return None;
            }
            reads -= 1;
            let child = object(child);
            let slot = statuses.slot(child);
            if slot.is_null() {
                return None;
            }
            let s = *slot;
            if tag(s) != -5 {
                return None;
            }
            if s == running {
                if size >= budget {
                    return None;
                }
                *tasks.add(size) = child;
                size += 1;
            }
        }
    }
    Some(alarm)
}

/// # Safety
/// Same rooted inputs and synchronous access as camp_tree_plan. The
/// output is independent of the tree. 0 asks Lua to start normally, 1
/// means nil (hibernate), 2 supplies a numeric wait, possibly zero.
#[no_mangle]
pub unsafe extern "C" fn camp_active_sleep(
    state: Raw,
    root: Raw,
    names: *const u64,
    ready: u64,
    running: u64,
    out: *mut f64,
) -> u32 {
    let Some(alarm) = plan(state, root, names, ready, running) else {
        return 0;
    };
    let mut wait = 0.0;
    if let Some(at) = alarm.earliest {
        let mut now = 0.0;
        if camp_bt_now(state, names, &mut now) == 0 || !now.is_finite() {
            return 0;
        }
        let t = at - now;
        if !t.is_finite() {
            return 0;
        }
        if !alarm.immediate && t >= 0.0 {
            wait = t;
        }
    } else if !alarm.immediate {
        return 1;
    }
    out.write(wait);
    2
}
