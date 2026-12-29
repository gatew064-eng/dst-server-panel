// SPDX-License-Identifier: MIT
//! x86-64 callback gates and argument moves for the 5.1 method compiler.
//! Callee remains in RAX during argument moves. No Lua calls or guards
//! are moved across an argument.
use core::ptr;

/// # Safety
/// moves is a verified run of 1..=6 pairs of byte-sized (dst,src) offsets
/// in Lua slots. The caller has ruled out branch targets and overwriting
/// the live callee. out is a 96-byte non-executable staging buffer.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_callback_args(
    out: *mut u8,
    moves: *const u8,
    n: u32,
    callee: u32,
) -> u32 {
    if !(1..=6).contains(&n) || callee > 255 {
        return 0;
    }
    let mut p = out;
    let mut i = 0;
    // RDX contains the value copied from src to dst on the previous
    // scalar move. Both still name it until another store intervenes.
    let mut previous: Option<(u8, u8)> = None;
    while i < n as usize {
        let pair = moves.add(i * 2);
        let dst = *pair;
        let src = *pair.add(1);
        if dst as u32 <= callee + 1 {
            return 0;
        }
        // Adjacent copies may be issued together only if the first
        // write cannot alter the second read. No wider stack access.
        let wide = i + 1 < n as usize
            && src != 255
            && dst != 255
            && *pair.add(2) == dst + 1
            && *pair.add(3) == src + 1
            && dst != src + 1;
        if wide {
            p = mem(p, 0x0f, 0x10, 0, src);
            p = mem(p, 0x0f, 0x11, 0, dst);
            previous = None;
            i += 2;
        } else {
            if src != dst {
                let reg = if src as u32 == callee {
                    previous = None;
                    0
                } else {
                    if !matches!(previous,Some((a,b)) if src==a || src==b) {
                        p = mem(p, 0x48, 0x8b, 2, src);
                    }
                    previous = Some((src, dst));
                    2
                };
                p = mem(p, 0x48, 0x89, reg, dst);
            }
            i += 1;
        }
    }
    p.offset_from(out) as u32
}

/// Keep the live callee in RAX across mixed immutable constants and
/// slot copies. Constants have exactly the same GC64 encoding as the
/// ordinary compiler, with strings rooted by the calling prototype.
/// This runs at code generation time only. No slot or GC object is cached
/// between Lua invocations. All writes remain visible in bytecode order.
///
/// # Safety
/// pairs has n destination/source pairs, literals has n aligned u64s.
/// Only elements selected by the low n bits of literal_mask are read.
/// out covers 192 writable bytes. Each operation uses at most 17 bytes,
/// so any delegated MOV run still has the full 96 bytes of staging space.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_mixed_args(
    out: *mut u8,
    pairs: *const u8,
    literals: *const u64,
    literal_mask: u32,
    n: u32,
    callee: u32,
) -> u32 {
    if !(1..=6).contains(&n) || callee > 255 || literal_mask >> n != 0 {
        return 0;
    }
    let mut i = 0u32;
    let mut p = out;
    let mut loaded = None;
    while i < n {
        if literal_mask & (1 << i) == 0 {
            let span = (literal_mask >> i).trailing_zeros().min(n - i);
            let len = camp_emit_callback_args(p, pairs.add(i as usize * 2), span, callee);
            if len == 0 {
                return 0;
            }
            p = p.add(len as usize);
            loaded = None;
            i += span;
            continue;
        }
        let dst = *pairs.add(i as usize * 2);
        if dst as u32 <= callee + 1 {
            return 0;
        }
        let bits = *literals.add(i as usize);
        if bits == u64::MAX {
            // Nil is an imm32 sign-extending store. Preserve any other
            // literal in RDX for the next parameter.
            p = mem(p, 0x48, 0xc7, 0, dst);
            ptr::write_unaligned(p.cast::<u32>(), u32::MAX);
            p = p.add(4);
        } else {
            if loaded != Some(bits) {
                if bits == 0 {
                    // Only positive zero. -0.0 has a distinct payload.
                    p.write(0x31);
                    p.add(1).write(0xd2);
                    p = p.add(2);
                } else {
                    p.write(0x48);
                    p.add(1).write(0xba);
                    ptr::write_unaligned(p.add(2).cast::<u64>(), bits);
                    p = p.add(10);
                }
                loaded = Some(bits);
            }
            p = mem(p, 0x48, 0x89, 2, dst);
        }
        i += 1;
    }
    p.offset_from(out) as u32
}

#[inline(always)]
unsafe fn mem(p: *mut u8, prefix: u8, op: u8, reg: u8, slot: u8) -> *mut u8 {
    let short = slot < 16;
    p.write(prefix);
    p.add(1).write(op);
    p.add(2)
        .write((if short { 0x43 } else { 0x83 }) | (reg << 3));
    if short {
        p.add(3).write(slot * 8);
        p.add(4)
    } else {
        ptr::write_unaligned(p.add(3).cast::<u32>(), (slot as u32) * 8);
        p.add(7)
    }
}

/// Reuse a lookup only after the first Lua truth test has succeeded.
/// camp_emit_lookup_result leaves the exact destination slot in EDI.
/// The dynamic helper returns EDI=-1 even if the resulting Lua value
/// looks like an ordinary method. Preserve RAX for argument forwarding.
///
/// # Safety
/// out is a 32-byte staging area. BASE is RBX, RCX is scratch. The
/// compiler checks all incoming edges and patches the final displacement.
/// copy == 256 means the sequence has no implicit self move.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_repeat(out: *mut u8, ra: u32, rb: u32, copy: u32) -> u32 {
    if ra > 255
        || rb > 255
        || ra == rb
        || copy > 256
        || (copy != 256 && (copy != ra + 2 || copy == rb))
    {
        return 0;
    }
    let mut p = out;
    if ra < 128 {
        ptr::copy_nonoverlapping([0x83, 0xff, ra as u8].as_ptr(), p, 3);
        p = p.add(3);
    } else {
        p.write(0x81);
        p.add(1).write(0xff);
        p.add(2).cast::<u32>().write_unaligned(ra);
        p = p.add(6);
    }
    p.write(0x75); // jne: execute original instructions when not pure.
    let slow = p.add(1);
    p = p.add(2);
    if copy != 256 {
        p = mem(p, 0x48, 0x8b, 1, rb as u8);
        p = mem(p, 0x48, 0x89, 1, copy as u8);
    }
    p.write(0xe9);
    p.add(1).cast::<u32>().write_unaligned(0);
    p = p.add(5);
    slow.write(p.offset_from(slow.add(1)) as u8);
    p.offset_from(out) as u32
}

/// Emit a guard for a dynamic membership check that controls a callback.
/// Only a plain table with *no storage* can take the shortcut. No entry,
/// key, iterator, metatable or object address survives the current probe.
/// On success write canonical nil to the observable Lua result slot and
/// jump to the existing falsy successor. Misses enter the original TGETV.
///
/// # Safety
/// GC64, R_BASE=RBX. out is a writable 96-byte staging buffer. The caller
/// patches the trailing rel32, checks layout, and verifies a following
/// IST/ISF without assignment or incoming branches. RCX/RDX are scratch.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_empty_gate(out: *mut u8, rb: u32, ra: u32, forward: u32) -> u32 {
    if rb > 255 || ra > 255 {
        return 0;
    }
    let mut p = out;
    let put = |p: *mut u8, b: &[u8]| {
        ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
        p.add(b.len())
    };
    p = if forward != 0 {
        put(p, &[0x48, 0x89, 0xc1])
    } else {
        mem(p, 0x48, 0x8b, 1, rb as u8)
    };
    p = put(
        p,
        &[
            0x48, 0x89, 0xca, 0x48, 0xc1, 0xfa, 47, // type = rcx >> 47
            0x83, 0xfa, 0xf4, 0x75, 0, // type != LJ_TTAB
        ],
    );
    let bad = p.sub(1);
    p = put(
        p,
        &[
            0x48, 0xc1, 0xe1, 17, 0x48, 0xc1, 0xe9, 17, // untag table
            0x48, 0x8b, 0x51, 48, 0x48, 0x0b, 0x51, 32, // (asize,hmask) | metatable
            0x75, 0,
        ],
    );
    let busy = p.sub(1);
    p = put(p, &[0x80, 0x79, 59, 0, 0x78, 0]); // compact shape flag
    let shape = p.sub(1);
    p = mem(p, 0x48, 0xc7, 0, ra as u8);
    p = put(p, &[255, 255, 255, 255, 0xe9, 0, 0, 0, 0]);
    for branch in [bad, busy, shape] {
        *branch = p.offset_from(branch.add(1)) as u8;
    }
    p.offset_from(out) as u32
}

// MJIT uses a shared ITERN stub, independent of the Lua source or mod.
// This relocation-free fragment runs after the VM has proved KEYINDEX,
// exhausted the array part and excluded shapes. Load the two adjacent
// TValues of the first live Node, swap (value,key) into Lua's (key,value)
// order, and publish exactly the original continuation index. No pointer
// survives this step. A callback can resize or delete before the next one.
// Clobbers RAX, EDX, XMM0 and flags, all scratch in the original array path.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
core::arch::global_asm!(
    r#"
.pushsection .rodata.camp_hash_step,"a",@progbits
.p2align 4
.globl camp_hash_step_begin
.hidden camp_hash_step_begin
.globl camp_hash_step_end
.hidden camp_hash_step_end
camp_hash_step_begin:
    cmp edx, r10d
    ja .Lch_done
    imul eax, edx, 24
    add rax, r11
    cmp qword ptr [rax], -1
    je .Lch_gap
.Lch_emit:
    movupd xmm0, xmmword ptr [rax]
    shufpd xmm0, xmm0, 1
    movupd xmmword ptr [rbx+rsi*8], xmm0
    lea edx, [rdx+r8+1]
    mov dword ptr [rbx+rsi*8-8], edx
    mov eax, 1
    ret
.Lch_gap:
    // Two independent displacements, each guarded by the inclusive
    // limit. Avoid a branch back to the loop for every deleted entry.
    cmp edx, r10d
    jae .Lch_done
    inc edx
    cmp qword ptr [rax+24], -1
    jne .Lch_one
    cmp edx, r10d
    jae .Lch_done
    inc edx
    add rax, 48
    cmp qword ptr [rax], -1
    je .Lch_gap
    jmp .Lch_emit
.Lch_one:
    add rax, 24
    jmp .Lch_emit
.Lch_done:
    xor eax, eax
    ret
camp_hash_step_end:
.popsection
"#
);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_gate_misses_all_target_the_original_stub() {
        let mut code = [0u8; 96];
        for (rb, ra, forward, first) in [(1, 5, 1, 3), (3, 7, 0, 4), (254, 252, 0, 7)] {
            let n = unsafe { camp_emit_empty_gate(code.as_mut_ptr(), rb, ra, forward) } as usize;
            for offset in [first + 11, first + 29, first + 35] {
                assert_eq!(offset + 1 + code[offset] as usize, n);
            }
            assert_eq!(&code[n - 5..n], &[0xe9, 0, 0, 0, 0]);
        }
    }
    #[test]
    fn callback_moves_keep_overlap_and_wide_slots() {
        let mut out = [0u8; 96];
        unsafe {
            let pairs = [8, 3, 9, 4, 10, 5, 11, 6];
            assert_eq!(
                camp_emit_callback_args(out.as_mut_ptr(), pairs.as_ptr(), 4, 2),
                16
            );
            assert_eq!(out[..8], [15, 16, 67, 24, 15, 17, 67, 64]);
            let pairs = [5, 4, 6, 5];
            assert_eq!(
                camp_emit_callback_args(out.as_mut_ptr(), pairs.as_ptr(), 2, 1),
                12
            );
            assert_eq!(
                &out[..12],
                &[0x48, 0x8b, 0x53, 32, 0x48, 0x89, 0x53, 40, 0x48, 0x89, 0x53, 48]
            );
            let pairs = [17, 1, 254, 252];
            assert_eq!(
                camp_emit_callback_args(out.as_mut_ptr(), pairs.as_ptr(), 2, 1),
                21
            );
            assert_eq!(out[..7], [0x48, 0x89, 0x83, 136, 0, 0, 0]);
            assert_eq!(
                camp_emit_callback_args(out.as_mut_ptr(), pairs.as_ptr(), 2, 17),
                0
            );
        }
    }
}
