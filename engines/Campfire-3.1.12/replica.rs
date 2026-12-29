// SPDX-License-Identifier: MIT
//! Short Lua name construction for replica, component and event lookups.
//! No per-entity entries. A weak VM hint selects a possible result but
//! the bytes of both operands must match before this code accepts it.
use super::camp_same_name;
use core::ptr;

/// Validate without first constructing the concatenation. On a miss
/// materialize the two strings directly into the caller's scratch space.
/// No scans for terminators: embedded NULs participate in Lua equality.
///
/// # Safety
/// a and b are rooted immutable strings, na is 1 or 2, nb is positive,
/// na+nb <= 64. cached is null or readable for that many bytes. The
/// caller supplies a disjoint output and owns its lifetime.
#[no_mangle]
pub unsafe extern "C" fn camp_join_key(
    cached: *const u8,
    a: *const u8,
    na: usize,
    b: *const u8,
    nb: usize,
    dst: *mut u8,
) -> u32 {
    if !cached.is_null()
        && *cached == *a
        && (na == 1 || *cached.add(1) == *a.add(1))
        && camp_same_name(cached.add(na), b, nb) != 0
    {
        return 1;
    }
    *dst = *a;
    if na == 2 {
        *dst.add(1) = *a.add(1);
    }
    ptr::copy_nonoverlapping(b, dst.add(na), nb);
    0
}
