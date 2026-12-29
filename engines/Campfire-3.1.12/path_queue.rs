// SPDX-License-Identifier: MIT
//! Linux Pathfinder queue boundary. Stay on the world thread for all API
//! calls. The simulation owns the queue, solver, handles and path results.
//! No polling thread, last-seen status, retained proxy or delayed cancel.
use core::{arch::x86_64::*, ffi::c_void, ptr};

type Status = unsafe extern "C" fn(*mut c_void, isize, *mut u32) -> u8;
type Cancel = unsafe extern "C" fn(*mut c_void, isize);

#[inline(always)]
unsafe fn pathfinder(proxy: *const u8) -> *mut c_void {
    ptr::read_unaligned(proxy.add(8).cast::<*mut c_void>())
}

/// # Safety
/// The registered receiver and callback belong to the active, validated
/// server profile. out has space for one double. The getter is a leaf,
/// with no Lua entry. Negative means a deopt *before* the engine call.
#[no_mangle]
pub unsafe extern "C" fn camp_async_status(
    proxy: *const u8,
    handle: i32,
    out: *mut f64,
    get: Status,
) -> i32 {
    let pf = pathfinder(proxy);
    if pf.is_null() {
        return -1;
    }
    let mut status = 2u32;
    if get(pf, handle as isize, &mut status) == 0 {
        return 0;
    }
    out.write(status as f64);
    1
}

/// # Safety
/// As for camp_async_status. No fallback is allowed after cancel, even
/// when the actor is immediately assigned a fresh handle by a mod.
#[no_mangle]
pub unsafe extern "C" fn camp_async_cancel(proxy: *const u8, handle: i32, kill: Cancel) -> i32 {
    let pf = pathfinder(proxy);
    if pf.is_null() {
        return -1;
    }
    kill(pf, handle as isize);
    0
}

/// Prepare both endpoint vectors in their original x/y/z order. Preserve
/// the two individual engine cell conversions and its path capability
/// resolver. Do not allow a tagged value to enter an FP instruction.
///
/// # Safety
/// p is a live span of six GC64 values, output has six independent
/// floats. The VM verifies its number-tag threshold and single-num mode.
#[no_mangle]
pub unsafe extern "C" fn camp_path_endpoints(p: *const u64, out: *mut f32) -> i32 {
    // GC64 number bits are below the first non-number tag. Taking an
    // unsigned maximum keeps negative numbers, +0 and -0 distinct.
    let a = (*p).max(*p.add(1));
    let b = (*p.add(2)).max(*p.add(3));
    let c = (*p.add(4)).max(*p.add(5));
    if a.max(b).max(c) >= ((!13u64) << 47) {
        return 0;
    }
    let pair = |i: usize| _mm_cvtpd_ps(_mm_loadu_pd(p.add(i).cast::<f64>()));
    let ab = _mm_movelh_ps(pair(0), pair(2));
    let tail = pair(4);
    _mm_storeu_ps(out, ab);
    _mm_storel_epi64(out.add(4).cast(), _mm_castps_si128(tail));
    1
}

/// SubmitSearch passes six coordinates followed by optional pathcaps.
/// This is only the receiver-removal step of a validated Luna call.
/// All tagged arguments, including non-numeric inputs, remain identical
/// for the original method to validate. Never retain or mutate pathcaps.
///
/// # Safety
/// base contains the receiver followed by exactly six or seven arguments.
/// All overlapping loads precede the first store. Nothing calls Lua.
#[no_mangle]
pub unsafe extern "C" fn camp_path_submit_frame(base: *mut u64, count: u32) {
    let a = _mm_loadu_si128(base.add(1).cast());
    let b = _mm_loadu_si128(base.add(3).cast());
    let c = _mm_loadu_si128(base.add(5).cast());
    let caps = if count == 7 { *base.add(7) } else { 0 };
    _mm_storeu_si128(base.cast(), a);
    _mm_storeu_si128(base.add(2).cast(), b);
    _mm_storeu_si128(base.add(4).cast(), c);
    if count == 7 {
        base.add(6).write(caps);
    }
}
