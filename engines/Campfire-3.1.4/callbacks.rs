// SPDX-License-Identifier: MIT
//! x86-64 callback argument moves for the 5.1 method compiler.
//! Callee remains in RAX. Only RDX, XMM0 and the original destinations
//! may change. No Lua calls or guards are moved across an argument.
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
            i += 2;
        } else {
            if src != dst {
                let reg = if src as u32 == callee {
                    0
                } else {
                    p = mem(p, 0x48, 0x8b, 2, src);
                    2
                };
                p = mem(p, 0x48, 0x89, reg, dst);
            }
            i += 1;
        }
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

#[cfg(test)]
mod tests {
    use super::*;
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
                16
            );
            assert_eq!(out[0], 0x48);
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
