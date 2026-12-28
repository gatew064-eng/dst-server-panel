//! Native kernels for the Linux x86-64 StarveJIT VM. No runtime, threads,
//! allocations or cached Lua references. Called while the VM owns the heap.
#![no_std]
use core::{arch::x86_64::*, ptr};

/// Directory for compressed Lua string chain heads. A 256 MiB region
/// plus the aligned low address bits restores the whole pointer. Slot
/// zero also represents an empty bucket with or without a secondary flag.
/// Region IDs are never recycled while a VM is alive, including during GC.
///
/// # Safety
/// bases is a zero-initialized 64-word array, private to this VM. base
/// has 28 low zero bits. Only a new string (add = 1) may add a region.
#[no_mangle]
pub unsafe extern "C" fn camp_region(bases: *mut usize, base: usize, add: u32) -> u32 {
    if base == 0 {
        return 0;
    }
    let mut pos = (base >> 28) & 63;
    for _ in 0..63 {
        if pos == 0 {
            pos = 1;
        }
        let slot = bases.add(pos);
        let here = *slot;
        if here == base {
            return pos as u32;
        }
        if here == 0 {
            if add != 0 {
                slot.write(base);
                return pos as u32;
            }
            break;
        }
        pos = (pos + 1) & 63;
    }
    64
}

/// Expand all live heads before admitting a string that does not fit
/// the region directory. Neither the chain nor any string moves.
///
/// # Safety
/// bases has 64 entries, src and dst are disjoint arrays of n entries.
#[no_mangle]
pub unsafe extern "C" fn camp_widen_heads(
    dst: *mut usize,
    src: *const u32,
    n: usize,
    bases: *const usize,
) {
    for i in 0..n {
        let w = *src.add(i) as usize;
        let p = *bases.add(w >> 26) | ((w & 0x03ff_fffe) << 2) | (w & 1);
        dst.add(i).write(p);
    }
}

/// Size the intern index independently of the string objects. A large
/// table grows at 11/8 occupancy and shrinks at 3/8. Small VMs retain
/// the original thresholds. Separate watermarks reduce resize churn.
/// Called at resize only, never on the hit path.
#[no_mangle]
pub extern "C" fn camp_string_plan(slots: u32) -> u64 {
    let (hi, lo) = if slots < 4096 {
        (slots, (slots - 1) / 4)
    } else {
        (slots + 3 * (slots / 8), 3 * (slots / 8))
    };
    ((lo as u64) << 32) | hi as u64
}

/// Build both iteration maps in one tail allocation. The VM reconstructed
/// the ordinary Lua hash, with slot numbers in place of the actual values.
/// Empty nodes contain nil (~0). Never inspect key or chain pointers.
///
/// # Safety
/// nodes is an aligned array of len 24-byte GC64 Nodes; out has len+n bytes.
/// The arrays are disjoint and the caller owns both for this call.
#[no_mangle]
pub unsafe extern "C" fn camp_shape_index(
    out: *mut u8,
    nodes: *const u64,
    len: usize,
    n: usize,
) -> u32 {
    let mut span = 0;
    for i in 0..len {
        let slot = *nodes.add(i * 3) as usize;
        if slot < n {
            *out.add(i) = slot as u8;
            *out.add(len + slot) = i as u8;
            span = (i + 1) as u32;
        } else {
            *out.add(i) = 0xff;
        }
    }
    span
}

/// Choose the inline value capacity for a repeated constant record. A Lua
/// hash node costs 24 bytes and a value slot 8. Charge each new prefix a
/// conservative admission cost before placing it in the VM's shared pool.
/// Fingerprints are hints: the VM validates all keys by identity on *every*
/// transition, and executes each original instruction in order.
///
/// # Safety
/// history is null for an observed constructor or points to the VM's exclusive zero-initialized 512-word sketch. ids
/// contains n length/ID pairs for static data, or n live interned key
/// addresses for one fixed constructor. Neither is retained.
#[no_mangle]
pub unsafe extern "C" fn camp_record_layout(
    history: *mut u64,
    ids: *const usize,
    n: u32,
    hbits: u32,
) -> u32 {
    // An explicit one-field constructor has one logical slot, but the
    // ordinary GC64 representation allocates two physical nodes.
    let single = hbits == 0 && n == 1 && !history.is_null();
    if !single && (!(1..=4).contains(&hbits) || !(2..=16).contains(&n)) {
        return 0;
    }
    let nodes = if single { 2 } else { 1u32 << hbits };
    if !single && (n > nodes || n <= nodes / 2) {
        return 0;
    }
    // The VM has 2/4/6/8/12/16-slot classes. Charge the rounded size.
    let cap = if n > 8 { (n + 3) & !3 } else { (n + 1) & !1 };
    let mut h = 0x9e37_79b9_7f4a_7c15u64 ^ n as u64;
    for i in 0..n as usize {
        let key = *ids.add(i);
        for j in 0..i {
            if *ids.add(j) == key {
                return 0;
            }
        }
        h = (h ^ key as u64)
            .rotate_left(21)
            .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    if history.is_null() {
        return cap;
    }
    h ^= h >> 31;
    let cell = history.add((h & 511) as usize);
    let tag = h & !255;
    let old = *cell;
    let freq = if old & !255 == tag {
        (old as u8).saturating_add(1)
    } else {
        1
    };
    *cell = tag | freq as u64;
    if (freq as u32) * (24 * nodes - 8 * cap) >= 224 * n {
        cap
    } else {
        0
    }
}

/// StarveJIT uses (lo + hi) % hmask for nonzero numeric keys. Fold two
/// chunks for 12..31-bit masks instead of a runtime integer divide. After
/// two folds the sum is strictly below twice the modulus for this range.
#[inline(always)]
fn guid_bucket(bits: u64, mask: u32, shift: u32) -> usize {
    let h = (bits as u32).wrapping_add((bits >> 32) as u32);
    if shift >= 12 {
        let a = (h & mask) + h.wrapping_shr(shift);
        let b = (a & mask) + a.wrapping_shr(shift);
        if b >= mask {
            (b - mask) as usize
        } else {
            b as usize
        }
    } else {
        (h % (mask | 1)) as usize
    }
}

/// Batch raw numeric lookups for the engine's entity query bridge. Start
/// independent bucket fetches before chasing collisions. Preserve duplicates,
/// the original request order and nil holes. No table address escapes.
///
/// # Safety
/// The VM provides a stable GC64 source for the duration of this call,
/// hmask = 2^k-1 (4 <= k <= 31), asize live array entries, and hash
/// nodes of three u64 words (value, key, next). dst is a new array of
/// n values. ids has n readable u32 entries. No Lua or GC re-entry.
#[no_mangle]
pub unsafe extern "C" fn camp_gather_entities(
    dst: *mut u64,
    ids: *const u32,
    n: u32,
    array: *const u64,
    asize: u32,
    nodes: *const u64,
    mask: u32,
) {
    let shift = mask.count_ones();
    let mut first = 0usize;
    let mut bucket = [ptr::null::<u64>(); 8];
    let mut keys = [0u64; 8];
    while first < n as usize {
        let count = (n as usize - first).min(8);
        for j in 0..count {
            let id = ids.add(first + j).read();
            // StarveJIT keeps key 0 in the hash even with an array.
            if id != 0 && id < asize {
                dst.add(first + j).write(array.add(id as usize).read());
                bucket[j] = ptr::null();
            } else {
                let bits = (id as f64).to_bits();
                let node = nodes.add(3 * guid_bucket(bits, mask, shift));
                _mm_prefetch(node.cast(), _MM_HINT_T0);
                bucket[j] = node;
                keys[j] = bits;
            }
        }
        for j in 0..count {
            let mut p = bucket[j];
            if p.is_null() {
                continue;
            }
            let k = keys[j];
            let val = loop {
                let raw = p.add(1).read();
                if raw == k || (k == 0 && raw == (1u64 << 63)) {
                    break p.read();
                }
                p = p.add(2).read() as *const u64;
                if p.is_null() {
                    break u64::MAX;
                }
            };
            dst.add(first + j).write(val);
        }
        first += count;
    }
}

/// Decide whether a Lua constructor or a growing record deserves a shared
/// layout at its next real resize. Extend a trained layout only after
/// seeing the particular (parent, field) edge repeatedly. The sketch
/// never owns keys. Even a hash collision cannot alias fields: the VM
/// validates every interned pointer in the descriptor trie.
///
/// # Safety
/// history is a VM-private 4096-word array. ids contains n integers in
/// insertion order (or a parent id and key hash for a continuation).
#[no_mangle]
pub unsafe extern "C" fn camp_growth_plan(history: *mut u64, ids: *const usize, n: u32) -> u32 {
    let (cap, threshold) = match n {
        1 => (2, 64), // empty table, first recurring field
        2 => (1, 4),  // continuation of an existing layout
        3 => (4, 24),
        5 => (6, 14),
        9 => (12, 10),
        17 => (24, 12),
        _ => return 0,
    };
    let mut h = 0x517c_c1b7_2722_0a95u64 ^ n as u64;
    for i in 0..n as usize {
        h = (h ^ (*ids.add(i) as u64))
            .rotate_left(27)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    h ^= h >> 29;
    // A stream of one-off field names must not evict warmed chains.
    let (bank, mask) = match n {
        1 => (0, 511),
        2 => (512, 1023),
        3 => (1536, 511),
        5 => (2048, 1023),
        9 => (3072, 511),
        _ => (3584, 511),
    };
    let cell = history.add(bank + (h as usize & mask));
    let tag = h & !255;
    let old = *cell;
    let freq = if old & !255 == tag {
        (old as u8).saturating_add(1)
    } else {
        1
    };
    // A hot prefix or edge stays readable without dirtying its cache
    // line on every new instance. Hash collisions still replace it.
    if (old & !255) != tag || (old as u8) < threshold {
        *cell = tag | freq as u64;
    }
    if freq >= threshold {
        cap
    } else {
        0
    }
}

/// Before a shared layout grows, a deleted slot forces a dictionary
/// conversion. Compare both halves of each GC64 nil, never just the tag.
/// # Safety
/// slots contains n initialized GC64 TValues. No padding is required.
#[no_mangle]
pub unsafe extern "C" fn camp_has_hole(slots: *const u64, n: u32) -> u32 {
    let mut i = 0;
    let end = n as usize;
    let nil = _mm_set1_epi32(-1);
    while i + 4 <= end {
        let a = _mm_cmpeq_epi32(_mm_loadu_si128(slots.add(i).cast()), nil);
        let b = _mm_cmpeq_epi32(_mm_loadu_si128(slots.add(i + 2).cast()), nil);
        // Two adjacent true i32 lanes correspond to one nil TValue.
        let bits = _mm_movemask_epi8(_mm_packs_epi32(a, b));
        if bits & (bits >> 2) & 0x1111 != 0 {
            return 1;
        }
        i += 4;
    }
    while i < end {
        if *slots.add(i) == u64::MAX {
            return 1;
        }
        i += 1;
    }
    0
}

/// Convert a full Node[] to value-only storage in Lua's rehash order.
/// The new key's value and all spare slots begin as nil. This runs before
/// publication and performs no callbacks or allocations.
///
/// # Safety
/// nodes has old live 24-byte nodes, all with a TValue at offset zero.
/// dst is a separate allocation of cap slots where old < cap.
#[no_mangle]
pub unsafe extern "C" fn camp_pack_growth(dst: *mut u64, nodes: *const u64, old: u32, cap: u32) {
    let n = old as usize;
    for i in 0..n {
        dst.add(i).write(nodes.add(3 * (n - 1 - i)).read());
    }
    ptr::write_bytes(dst.add(n), 0xff, cap as usize - n);
}

/// Select the components whose live table/class still needs an exact
/// field check. A class answer is usable only inside the loader's current
/// scan. Nothing from this function survives a call into Lua.
///
/// # Safety
/// The VM owns n (1..=32) initialized GC64 values at stride 1 or 3 words.
/// Non-null caches are paired arrays of mask+1 entries. states==1 implies
/// the corresponding class pointer was valid for this no-callback scan.
#[no_mangle]
pub unsafe extern "C" fn camp_component_candidates(
    slots: *const u64,
    n: u32,
    stride: usize,
    bit: u32,
    classes: *const usize,
    states: *const u8,
    mask: u32,
) -> u32 {
    const PTR: u64 = (1u64 << 47) - 1;
    const TAB: u64 = !11u64 << 47;
    if n > 32 {
        return u32::MAX;
    }
    let mut check = 0u32;
    let mut tables = [0usize; 32];
    let mut pending = 0u32;
    for i in 0..n as usize {
        let value = *slots.add(i * stride);
        if value == u64::MAX {
            continue;
        }
        if value & !PTR != TAB {
            check |= 1u32 << i; // let the original checker decide the result
            continue;
        }
        let t = (value & PTR) as usize;
        _mm_prefetch(t as *const i8, _MM_HINT_T0);
        tables[i] = t;
        pending |= 1u32 << i;
    }
    while pending != 0 {
        let i = pending.trailing_zeros() as usize;
        pending &= pending - 1;
        let t = tables[i] as *const u8;
        // The verified GCtab offsets refer to live object data only.
        let bloom = t.add(60).cast::<u32>().read();
        if bit & bloom == 0 {
            let mt = t.add(32).cast::<usize>().read();
            if mt == 0 {
                continue;
            }
            if !classes.is_null() && !states.is_null() {
                let k = ((mt >> 4) ^ (mt >> 12)) & mask as usize;
                if *states.add(k) == 1 && *classes.add(k) == mt {
                    continue;
                }
            }
        }
        check |= 1u32 << i;
    }
    check
}

/// Emit a shared lookup scheme for entity/component loads, stores and
/// arithmetic. r11 is already type checked, r8 points to this site's IC.
/// On success r10 is the current slot. rcx and rax are preserved. The
/// slow branch carries no GC references other than the existing operands.
/// The compiler checks all offsets against its native structs.
///
/// # Safety
/// out is a writable 64-byte staging buffer. key is an interned tagged
/// string rooted by the prototype. No executable memory is modified here.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_slot(out: *mut u8, key: u64) -> u32 {
    let mut b = [0u8; 64];
    let mut n = 0usize;
    macro_rules! put {
        ($($x:expr),+ $(,)?) => {{
            let bytes = [$($x),+];
            b[n..n+bytes.len()].copy_from_slice(&bytes);
            n += bytes.len();
        }};
    }
    // Start both independent loads before consuming the layout word.
    put!(0x45, 0x8b, 0x08, 0x45, 0x8b, 0x50, 4); // r9d=mask, r10d=byte offset
    put!(0x45, 0x85, 0xc9, 0x78, 0); // test r9d,r9d; js dense
    let shape = n;
    put!(0x74, 0); // a zero mask is an unpopulated site
    let empty = n;
    put!(0x45, 0x3b, 0x4b, 52, 0x75, 0); // cmp r9d,[r11+hmask]
    let resized = n;
    put!(0x4d, 0x03, 0x53, 40, 0x49, 0xb9); // add r10,[r11+node]; movabs r9,key
    b[n..n + 8].copy_from_slice(&key.to_le_bytes());
    n += 8;
    put!(0x4d, 0x3b, 0x4a, 8, 0x74, 0); // compare real node key; je hit
    let matched = n;
    let miss = n;
    put!(0xe9, 0, 0, 0, 0); // one forward rel32 fixup to the original slow path
    let dense = n;
    // Mask out capacity and colocation, never the sign bit or layout id.
    put!(0x45, 0x33, 0x4b, 56, 0x41, 0xf7, 0xc1, 0xff, 0xff, 0, 0x80, 0x75, 0);
    let changed = n;
    put!(0x4d, 0x03, 0x53, 16); // add r10,[r11+array]
    for (from, to) in [
        (shape, dense),
        (empty, miss),
        (resized, miss),
        (matched, n),
        (changed, miss),
    ] {
        b[from - 1] = (to as i32 - from as i32) as i8 as u8;
    }
    ptr::copy_nonoverlapping(b.as_ptr(), out, n);
    n as u32 | (((miss + 1) as u32) << 8)
}

/// Lower a colon call (entity updates, recursive tree visits and mod
/// callbacks) into the register convention of the shared method cache.
/// The original MOV has already published self in its Lua register. On
/// straight-line entry reuse that exact value. On any jump target reload
/// the live receiver. The prototype keeps the interned key alive; only its
/// immutable hash, never the function or class, is embedded here.
///
/// # Safety
/// out is a 32-byte staging area, not executable memory.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_method(
    out: *mut u8,
    packed: u32,
    key: u32,
    sid: u32,
    forward: u32,
) -> u32 {
    let recv = ((packed >> 8) & 255) as i32 * 8;
    let off = -8 * (1 + (key & 255) as i32);
    let mut p = out;
    macro_rules! put {
        ($s:expr) => {{
            let a = $s;
            ptr::copy_nonoverlapping(a.as_ptr(), p, a.len());
            p = p.add(a.len());
        }};
    }
    if forward != 0 {
        put!([0x48, 0x89, 0xc1]); // mov rcx,rax
    } else if recv < 128 {
        put!([0x48, 0x8b, 0x4b, recv as u8]);
    } else {
        put!([0x48, 0x8b, 0x8b]);
        put!(recv.to_le_bytes());
    }
    // rdx = KBASE[-1-key], eax = sid, edi = bytecode operands.
    if off >= -128 {
        put!([0x48, 0x8b, 0x55, off as u8]);
    } else {
        put!([0x48, 0x8b, 0x95]);
        put!(off.to_le_bytes());
    }
    put!([0xb8]);
    put!(sid.to_le_bytes());
    put!([0xbf]);
    put!(packed.to_le_bytes());
    p.offset_from(out) as u32
}

/// Decode the callee once, retaining both the pointer (r9) and the type
/// tag (r11) across every guard up to the direct call. The C, builtin,
/// vararg and __call dispatchers can consume this pair without another
/// stack load. No call, allocation or stack move occurs between them.
///
/// # Safety
/// out is a 32-byte writable staging buffer. slot is a Lua register.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_callee(out: *mut u8, slot: u32, forward: u32) -> u32 {
    let off = (slot & 255) * 8;
    let n = if forward != 0 {
        ptr::copy_nonoverlapping([0x49, 0x89, 0xc1].as_ptr(), out, 3); // mov r9,rax
        3
    } else if off < 128 {
        ptr::copy_nonoverlapping([0x4c, 0x8b, 0x4b, off as u8].as_ptr(), out, 4);
        4
    } else {
        ptr::copy_nonoverlapping([0x4c, 0x8b, 0x8b].as_ptr(), out, 3);
        ptr::copy_nonoverlapping(off.to_le_bytes().as_ptr(), out.add(3), 4);
        7
    };
    let split = [
        0x4d, 0x89, 0xcb, // mov r11,r9
        0x49, 0xc1, 0xe1, 17, // shl r9,17
        0x49, 0xc1, 0xfb, 47, // sar r11,47
        0x49, 0xc1, 0xe9, 17, // shr r9,17
    ];
    ptr::copy_nonoverlapping(split.as_ptr(), out.add(n), split.len());
    (n + split.len()) as u32
}

/// Emit a fixed-argument native Lua call with no requested results. The
/// return BASE may have moved during the call. Restore it directly from
/// the live callee BASE, not from a saved address. Both transitions publish
/// L->base before code may observe the new frame.
///
/// # Safety
/// out has 32 writable bytes. The caller has already checked the closure,
/// hooks, entry tier and frame type and written the real caller PC.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_void_call(
    out: *mut u8,
    delta: u32,
    nargs: u32,
    base_offset: u32,
) -> u32 {
    if delta > 127 || base_offset > 127 {
        return 0;
    }
    let d = delta as u8;
    let b = base_offset as u8;
    let a = nargs.to_le_bytes();
    let bytes = [
        0x48, 0x83, 0xc3, d, // add rbx,delta
        0x49, 0x89, 0x5f, b, // mov [r15+base],rbx
        0xba, a[0], a[1], a[2], a[3], 0xff, 0xd0, // call rax
        0x48, 0x83, 0xeb, d, // sub rbx,delta
        0x49, 0x89, 0x5f, b,
    ];
    ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
    bytes.len() as u32
}

/// Emit the guarded numeric part of an in-place update in the VM's SysV
/// x64 register convention. RBX = BASE, RBP = KBASE, R10 = live Node*.
/// The VM has already checked the receiver, key, types and all store guards.
/// Emit short displacements where possible. Preserve the result in its Lua
/// register (it may still be read) as well as in the object's value slot.
///
/// # Safety
/// out is a writable, non-executable 40-byte compiler staging buffer.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_update(
    out: *mut u8,
    kind: u32,
    dst: u32,
    receiver: u32,
    rhs: u32,
    reread: u32,
) -> u32 {
    if (dst | receiver | rhs) > 255 || dst == receiver || kind >= 6 || (kind >= 3 && dst == rhs) {
        return 0;
    }
    let op = match kind % 3 {
        0 => 0x58,
        1 => 0x5c,
        _ => 0x59,
    };
    let mut p = out;
    macro_rules! bytes {
        ($($b:expr),+) => {{ $(p.write($b); p = p.add(1);)+ }};
    }
    // The type guard retained the exact original double in rax. No
    // second dependent load from the entity slot. movq xmm0,rax
    bytes!(0x66, 0x48, 0x0f, 0x6e, 0xc0);
    // addsd/subsd/mulsd xmm0,[rbp|rbx+rhs*8]
    let base = if kind < 3 { 5 } else { 3 };
    bytes!(0xf2, 0x0f, op);
    if rhs < 16 {
        bytes!(0x40 | base, (rhs * 8) as u8);
    } else {
        bytes!(0x80 | base, (rhs * 8) as u8, (rhs >> 5) as u8, 0, 0);
    }
    // movsd [rbx+dst*8],xmm0
    bytes!(0xf2, 0x0f, 0x11);
    if dst < 16 {
        bytes!(0x43, (dst * 8) as u8);
    } else {
        bytes!(0x83, (dst * 8) as u8, (dst >> 5) as u8, 0, 0);
    }
    // A following unbranched load sees exactly this double. On the cold
    // path the VM instead repeats the actual read (including __index).
    if reread < 256 && reread != dst {
        bytes!(0xf2, 0x0f, 0x11);
        if reread < 16 {
            bytes!(0x43, (reread * 8) as u8);
        } else {
            bytes!(0x83, (reread * 8) as u8, (reread >> 5) as u8, 0, 0);
        }
    }
    // movsd [r10],xmm0
    bytes!(0xf2, 0x41, 0x0f, 0x11, 0x02);
    p.offset_from(out) as u32
}

/// Order only detached reserve blocks for batched Linux page release.
/// Pointer identity survives the sort. No block or VM data is read here.
///
/// # Safety
/// The caller supplies n distinct pointers in an exclusive stack buffer
/// (at most 192). The blocks have already been unlinked from their bins.
#[no_mangle]
pub unsafe extern "C" fn camp_sort_blocks(blocks: *mut *mut u8, n: u32) {
    let len = n as usize;
    // Small fixed scratch, no allocator or standard-library sort in GC.
    let mut gap = 1;
    while gap * 3 + 1 < len {
        gap = gap * 3 + 1;
    }
    while gap > 0 {
        for i in gap..len {
            let p = *blocks.add(i);
            let mut j = i;
            while j >= gap && (*blocks.add(j - gap) as usize) > p as usize {
                *blocks.add(j) = *blocks.add(j - gap);
                j -= gap;
            }
            *blocks.add(j) = p;
        }
        gap /= 3;
    }
}

/// Plan method-JIT lookup hints in the compiler's existing PC scratch.
/// Entries are either -1, (receiver << 8) | key, or 0x10000 | global.
/// Only the hint is shared. Generated code always rechecks live values.
///
/// # Safety
/// The VM owns len initialized 32-bit entries (at most 4096). Negative
/// outputs stay invalid branch targets until replaced by code offsets.
#[no_mangle]
pub unsafe extern "C" fn camp_ic_plan(plan: *mut i32, len: u32) -> u32 {
    let mut recent = [[0u32; 2]; 128];
    let mut counts = 0u32;
    for i in 1..len as usize {
        let pc = plan.add(i);
        let id = *pc as u32;
        if id > 0x1ffff {
            continue;
        }
        let pair = &mut recent[(id.wrapping_mul(0x9e3779b1) >> 25) as usize];
        let tag = id << 15;
        let slot = if pair[0] >> 15 == id && pair[0] != 0 {
            pair[0] & 0x7fff
        } else {
            let slot = if pair[1] >> 15 == id && pair[1] != 0 {
                pair[1] & 0x7fff
            } else {
                // Low half counts field hints, high half counts globals.
                let shift = (id >> 16) * 16;
                counts += 1 << shift;
                (counts >> shift) & 0xffff
            };
            pair[1] = pair[0];
            pair[0] = tag | slot;
            slot
        };
        *pc = -1 - slot as i32;
    }
    counts
}

#[repr(C)]
pub struct Range {
    start: usize,
    end: usize,
    chunk: *mut u8,
    seen: u32,
    bump: u8,
    empty: u8,
    reserve: u8,
    parked: u8,
}
const _: () = assert!(core::mem::size_of::<Range>() == 32);

// A disjoint run of entirely free slots. This header occupies the first
// slot, outside the released pages. The VM reuses the span by bumping.
#[repr(C)]
pub struct Run {
    next: *mut Run,
    end: *mut u8,
}
const _: () = assert!(core::mem::size_of::<Run>() == 16);

extern "C" {
    fn camp_discard_pages(start: *mut u8, len: usize) -> i32;
}

// Find the longest contiguous free run in a chunk, skipping zero words
// and joining one-runs across word boundaries. The last word is padded
// with zeros. No access to slot contents or to adjacent chunks.
#[inline]
unsafe fn longest_run(bitmap: *const u64, stride: usize) -> (usize, usize) {
    let (mut best, mut len, mut carry) = (0, 0, 0);
    for i in 0..stride {
        let mut word = *bitmap.add(i);
        let mut off = 0;
        if word & 1 == 0 {
            carry = 0;
        }
        while word != 0 {
            let zeros = word.trailing_zeros() as usize;
            off += zeros;
            word >>= zeros;
            let ones = word.trailing_ones() as usize;
            let count = carry + ones;
            off += ones;
            if count > len {
                best = i * 64 + off - count;
                len = count;
            }
            if off == 64 {
                carry = count;
                break;
            }
            carry = 0;
            word >>= ones;
        }
    }
    (best, len)
}

// Bit range [start, end) clipped to word j, including unaligned edges.
#[inline(always)]
fn span_mask(start: usize, end: usize, j: usize) -> u64 {
    let lo = start.saturating_sub(j * 64);
    let hi = ((j + 1) * 64).saturating_sub(end);
    (u64::MAX << lo) & (u64::MAX >> hi)
}

// Protect every live slot, both boundary pages and the intrusive header.
// Only dedicated, page-aligned Linux reserve chunks are eligible.
#[inline]
unsafe fn park(
    r: &Range,
    bits: *mut u64,
    slot: usize,
    step: usize,
    runs: *mut *mut Run,
    count: usize,
) -> usize {
    if count * step < 8192 {
        return 0;
    }
    let offset = r.start - r.chunk as usize + slot * step;
    let end = offset + count * step;
    let lo = (offset + core::mem::size_of::<Run>() + 4095) & !4095;
    let hi = end & !4095;
    if lo + 8192 > hi || hi > 65536 {
        return 0;
    }
    // No failure exits from camp_relink after the first page is dropped.
    // Rebuild solely from scratch bits, never from the old intrusive links.
    if camp_discard_pages(r.chunk.add(lo), hi - lo) != 0 {
        return 0;
    }
    let run = r.chunk.add(offset).cast::<Run>();
    ptr::write(
        run,
        Run {
            next: *runs,
            end: r.chunk.add(end),
        },
    );
    *runs = run;
    for j in (slot >> 6)..=((slot + count - 1) >> 6) {
        *bits.add(j) &= !span_mask(slot, slot + count, j);
    }
    count
}

// One bit per free slot. Verify every range and the entire free list
// before writing a single link. The caller can always use upstream trim
// when scratch is unavailable or a list is only partially indexed.
#[inline(always)]
unsafe fn owner(ranges: *mut Range, n: usize, cached: usize, addr: usize) -> usize {
    let prev = &*ranges.add(cached);
    if addr >= prev.start && addr < prev.end {
        return cached;
    }
    // The previous collection normally left the surviving tail sorted.
    if addr >= prev.end && cached + 1 < n {
        let next = &*ranges.add(cached + 1);
        if addr >= next.start && addr < next.end {
            return cached + 1;
        }
    }
    let (mut lo, mut hi) = if addr < prev.start {
        (0, cached)
    } else {
        (cached + 1, n)
    };
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if (*ranges.add(mid)).start <= addr {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo > 0 && addr < (*ranges.add(lo - 1)).end {
        lo - 1
    } else {
        n
    }
}

/// # Safety
/// C supplies all sorted, non-overlapping chunks of one size class, an
/// exclusively owned, disjoint hot and cold lists and n*stride writable
/// u64 words. The VM is stopped at a collection point while they change.
/// On failure, only temporary scratch is modified.
#[no_mangle]
pub unsafe extern "C" fn camp_relink(
    ranges: *mut Range,
    count: u32,
    size: u32,
    bits: *mut u64,
    words: usize,
    head: *mut *mut u8,
    free: *mut u32,
    runs: *mut *mut Run,
    parked_slots: *mut u32,
    allowance: *mut u32,
) -> i32 {
    let n = count as usize;
    let step = size as usize;
    if n < 2 || !(16..=1600).contains(&step) || step % 8 != 0 || bits.is_null() {
        return 0;
    }
    let stride = (65536 / step + 63) / 64;
    if words < n * stride {
        return 0;
    }
    let mut end = 0;
    for i in 0..n {
        let r = &mut *ranges.add(i);
        if r.start < end
            || r.start != r.chunk as usize + 16
            || r.start & 7 != 0
            || r.end <= r.start
            || r.end - r.start > 65536
            || (r.end - r.start) % step != 0
        {
            return 0;
        }
        r.parked = 0;
        r.seen = 0;
        end = r.end;
    }
    ptr::write_bytes(bits, 0, n * stride);
    let mut p = *head;
    let mut hint = 0;
    let mut previous = 0usize;
    let mut sorted = true;
    for _ in 0..*free {
        if p.is_null() {
            return 0;
        }
        let addr = p as usize;
        hint = owner(ranges, n, hint, addr);
        if hint == n {
            return 0;
        }
        let dist = addr - (*ranges.add(hint)).start;
        if dist % step != 0 {
            return 0;
        }
        let slot = dist / step;
        let word = bits.add(hint * stride + (slot >> 6));
        let mask = 1u64 << (slot & 63);
        if *word & mask != 0 {
            return 0;
        }
        *word |= mask;
        (*ranges.add(hint)).seen += 1;
        sorted &= addr > previous;
        previous = addr;
        p = ptr::read(p.cast::<*mut u8>());
    }
    if !p.is_null() {
        return 0;
    }

    // Include parked intervals temporarily to catch overlaps with both
    // hot slots and other parked intervals without reading returned pages.
    let mut cold = *runs;
    let mut checked = 0usize;
    while !cold.is_null() {
        let start = cold as usize;
        let i = owner(ranges, n, 0, start);
        if i == n {
            return 0;
        }
        let r = &mut *ranges.add(i);
        if r.parked >= 4 || r.reserve == 0 || (start - r.start) % step != 0 {
            return 0;
        }
        let end = (*cold).end as usize;
        if end <= start || end > r.end || (end - start) % step != 0 {
            return 0;
        }
        let first = (start - r.start) / step;
        let amount = (end - start) / step;
        for j in (first >> 6)..=((first + amount - 1) >> 6) {
            let word = bits.add(i * stride + j);
            let mask = span_mask(first, first + amount, j);
            if *word & mask != 0 {
                return 0;
            }
            *word |= mask;
        }
        r.parked += 1;
        r.seen += amount as u32;
        checked += amount;
        cold = (*cold).next;
    }
    if checked != *parked_slots as usize {
        return 0;
    }

    // Same warm-chunk rule as upstream. No marking bits, object payload,
    // partially occupied regions or unallocated bump slots are changed.
    let mut empty_count = 0;
    let mut largest = 0;
    let mut keep = 0;
    for i in 0..n {
        let r = &mut *ranges.add(i);
        let total = r.seen;
        r.empty = u8::from(r.bump == 0 && total as usize * step == r.end - r.start);
        if r.empty != 0 {
            empty_count += 1;
            if total >= largest {
                largest = total;
                keep = i;
            }
        }
    }
    if empty_count == n {
        (*ranges.add(keep)).empty = 0;
        empty_count -= 1;
    }
    // An ordered hot list with no reclaimable chunk and no remaining
    // page allowance is already the desired output.
    if sorted && empty_count == 0 && (*allowance == 0 || (*free as usize) * step < 131072 + 8192) {
        return 1;
    }

    // Unlink descriptors before the VM relinquishes an entire chunk.
    let mut link = runs;
    while !(*link).is_null() {
        let item = *link;
        let i = owner(ranges, n, 0, item as usize);
        if (*ranges.add(i)).empty != 0 {
            *link = (*item).next;
            *parked_slots -= (((*item).end as usize - item as usize) / step) as u32;
        } else {
            let r = &mut *ranges.add(i);
            let first = (item as usize - r.start) / step;
            let last = ((*item).end as usize - r.start) / step;
            r.seen -= (last - first) as u32;
            for j in (first >> 6)..=((last - 1) >> 6) {
                *bits.add(i * stride + j) &= !span_mask(first, last, j);
            }
            link = ptr::addr_of_mut!((*item).next);
        }
    }

    // Preserve a hot runway per size class. Small bursts should reuse
    // prefaulted slots before touching a returned page.
    let mut available = 0usize;
    for i in 0..n {
        let r = &*ranges.add(i);
        if r.empty == 0 {
            available += r.seen as usize;
        }
    }
    let mut spare = available.saturating_sub((131072 + step - 1) / step);
    // Spend the existing syscall quota on useful pages, not on whichever
    // small holes happen to be at the highest addresses. Consider one
    // interval per chunk per pass. Additional spans use leftover budget.
    let mut budget = (*allowance).min(16) as usize;
    let mut changed = empty_count != 0;
    #[derive(Copy, Clone, Default)]
    struct Candidate {
        pages: usize,
        chunk: usize,
        start: usize,
        count: usize,
    }
    for _ in 0..4 {
        if !(1..=16).contains(&budget) || spare * step < 8192 {
            break;
        }
        let mut selected = [Candidate::default(); 16];
        // Cap the insertion cursor locally. This object is linked without
        // Rust's panic runtime, even for bounds checks.
        let last = (budget - 1).min(selected.len() - 1);
        let mut used = 0;
        for i in (0..n).rev() {
            let r = &*ranges.add(i);
            if r.empty != 0
                || r.parked >= 4
                || r.bump != 0
                || r.reserve == 0
                || r.chunk as usize & 4095 != 0
                || r.seen as usize * step < 8192
            {
                continue;
            }
            let (start, count) = longest_run(bits.add(i * stride), stride);
            let count = count.min(spare);
            let offset = r.start - r.chunk as usize + start * step;
            let first = (offset + core::mem::size_of::<Run>() + 4095) / 4096;
            let pages = ((offset + count * step) / 4096).saturating_sub(first);
            if pages < 2 || (used == budget && selected[last].pages >= pages) {
                continue;
            }
            let mut j = used.min(last);
            while j > 0 && selected[j - 1].pages < pages {
                selected[j] = selected[j - 1];
                j -= 1;
            }
            selected[j] = Candidate {
                pages,
                chunk: i,
                start,
                count,
            };
            used = (used + 1).min(budget);
            if used == budget && selected[last].pages == 15 {
                break;
            }
        }
        if used == 0 {
            break;
        }
        for choice in selected.iter().take(used) {
            if spare * step < 8192 {
                break;
            }
            let r = &mut *ranges.add(choice.chunk);
            let amount = park(
                r,
                bits.add(choice.chunk * stride),
                choice.start,
                step,
                runs,
                spare.min(choice.count),
            );
            budget -= 1;
            *allowance -= 1;
            if amount == 0 {
                continue;
            }
            changed = true;
            *parked_slots += amount as u32;
            r.seen -= amount as u32;
            r.parked += 1;
            spare -= amount;
        }
    }
    if sorted && !changed {
        return 1;
    }
    // Only hot slots need links. Keep their exact address order.
    let mut out = ptr::null_mut::<u8>();
    let mut remain = 0u32;
    for i in (0..n).rev() {
        let r = &*ranges.add(i);
        if r.empty != 0 || r.seen == 0 {
            continue;
        }
        remain += r.seen;
        for j in (0..stride).rev() {
            let mut mask = *bits.add(i * stride + j);
            while mask != 0 {
                let b = 63 - mask.leading_zeros() as usize;
                mask ^= 1u64 << b;
                let address = r.start + (j * 64 + b) * step;
                // Derive each pointer from its owning allocation.
                let slot = r.chunk.add(address - r.chunk as usize);
                ptr::write(slot.cast::<*mut u8>(), out);
                out = slot;
            }
        }
    }
    *head = out;
    *free = remain;
    1
}

// In StarveJIT GC64 a collectable TValue has a signed tag in [-13,-5].
// Inspect the high dwords only. A hit means "use normal traversal here",
// including every white-object check, weak reference rule and GC barrier.
#[inline(always)]
unsafe fn has_reference(values: *const u64) -> __m128i {
    let a = _mm_loadu_si128(values.cast());
    let b = _mm_loadu_si128(values.add(2).cast());
    let hi = _mm_castps_si128(_mm_shuffle_ps::<0xdd>(
        _mm_castsi128_ps(a),
        _mm_castsi128_ps(b),
    ));
    let tags = _mm_srai_epi32::<15>(hi);
    _mm_and_si128(
        _mm_cmpgt_epi32(tags, _mm_set1_epi32(-14)),
        _mm_cmpgt_epi32(_mm_set1_epi32(-4), tags),
    )
}

/// # Safety
/// The VM supplies at least n initialized, consecutive GC64 TValues.
/// No read crosses the logical end of an array. SSE2 is baseline on x86-64.
#[no_mangle]
pub unsafe extern "C" fn camp_plain_prefix(values: *const u64, n: u32) -> u32 {
    let mut i = 0;
    while n - i >= 8 {
        let a = values.add(i as usize);
        let hits = _mm_or_si128(has_reference(a), has_reference(a.add(4)));
        if _mm_movemask_epi8(hits) != 0 {
            break;
        }
        i += 8;
    }
    i
}

/// Return the possible references in a mixed 32-slot block in index order.
/// The C side alone dereferences GC pointers and applies the mark barrier.
///
/// # Safety
/// The VM owns 32 consecutive initialized GC64 TValues until return.
#[no_mangle]
pub unsafe extern "C" fn camp_reference_bits(values: *const u64) -> u32 {
    let mut mask = 0u32;
    for block in 0..8 {
        let lanes = has_reference(values.add(block * 4));
        let hits = _mm_movemask_ps(_mm_castsi128_ps(lanes)) as u32;
        mask |= hits << (block * 4);
    }
    mask
}

#[inline(always)]
unsafe fn nonzero16(p: *const u32) -> u32 {
    let load = |i| _mm_loadu_si128(p.add(i).cast());
    // Signed saturation preserves the distinction between zero and
    // any nonzero value, including a word with only bit 31 set.
    let lo = _mm_packs_epi32(load(0), load(4));
    let hi = _mm_packs_epi32(load(8), load(12));
    let zero = _mm_cmpeq_epi8(_mm_packs_epi16(lo, hi), _mm_setzero_si128());
    (!_mm_movemask_epi8(zero) as u32) & 0xffff
}

/// # Safety
/// The VM supplies 32 initialized dirty words, held stable until the
/// current minor sweep finishes. One result bit per nonempty word.
#[no_mangle]
pub unsafe extern "C" fn camp_dirty_mask(words: *const u32) -> u32 {
    nonzero16(words) | (nonzero16(words.add(16)) << 16)
}
