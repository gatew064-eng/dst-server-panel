// SPDX-License-Identifier: MIT
//! Exact Lua 5.1 numeric bucket selection for StarveJIT's power-of-two
//! hash areas. Shared by the C VM and the trace emitter. These are
//! immutable arithmetic constants, never Lua keys or table addresses.
//!
//! Let d=(hmask|1), x=(lo+hi) mod 2^32. For d=2^k-1, k>=1,
//! floor( ((x*ceil(2^64/d)) mod 2^64) * d / 2^64 ) = x % d.
//! The absolute rounding error before flooring is less than x*d/2^64,
//! strictly less than one for all u32 inputs, so no correction is needed.
//! For d=1 the wrapped reciprocal is zero and so is the remainder.
//! Zero keys, including -0, bypass this operation in both callers.

const fn reciprocals() -> [u64; 32] {
    let mut result = [0u64; 32];
    let mut i = 0;
    while i < result.len() {
        let divisor = (1u64 << (i + 1)) - 1;
        result[i] = (u64::MAX / divisor).wrapping_add(1);
        i += 1;
    }
    result
}

#[no_mangle]
pub static camp_numeric_multipliers: [u64; 32] = reciprocals();
