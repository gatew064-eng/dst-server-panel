//! Planar transforms for the Linux loader. The cache belongs to the
//! calling thread, contains only arithmetic data, and is never serialized.
//! An entry keyed by the exact rotation, scales, height and x/z sign
//! classes reuses invariant cofactors of the same sparse 4x4 inverse.
//! No position, matrix from another entity or VM reference is returned
//! without first evaluating the current translation.
use core::{arch::x86_64::*, ptr};

type Make = unsafe extern "C" fn(*const f32, *const f32, f32, *mut f32, *mut f32) -> f32;

#[derive(Copy, Clone)]
#[repr(C, align(16))]
struct Basis {
    key: [u32; 4],
    height: u32,
    class: u32,
    negdet: f32,
    zy: f32,
    ab0: f32,
    detb0: f32,
    deta: f32,
    ab30: f32,
    local: [f32; 16],
    inv: [f32; 16],
}
const _: () = assert!(core::mem::size_of::<Basis>() == 176);

#[inline(always)]
fn coord(v: u32) -> bool {
    let mag = v & 0x7fff_ffff;
    mag == 0 || (mag.wrapping_sub(82 << 23) <= ((151 - 82) << 23))
}
#[inline(always)]
fn valid_scale(v: u32) -> bool {
    let mag = v & 0x7fff_ffff;
    mag.wrapping_sub(115 << 23) <= ((137 - 115) << 23)
}

/// C provides 16 zero-initialized, 16-byte aligned records for one thread.
/// `build` implements the original conversion, sincosf and block inverse.
/// It returns the rounded negative reciprocal determinant, or zero for a
/// degenerate matrix. It has no callbacks into engine or Lua code.
///
/// # Safety
/// pos and scale have three readable floats each. Out and inv are disjoint
/// buffers of 16 floats each, also disjoint from the inputs and the cache.
#[no_mangle]
pub unsafe extern "C" fn camp_trs_plan(
    mem: *mut u8,
    pos: *const f32,
    scale: *const f32,
    rot: f32,
    out: *mut f32,
    inv: *mut f32,
    build: Make,
) {
    let [x, y, z] = pos.cast::<[f32; 3]>().read();
    let xb = x.to_bits();
    let zb = z.to_bits();
    let rb = rot.to_bits();
    // When moving across an axis +/-0 products can change sign. Keep
    // different classes for each sign and for exact zero on either axis.
    let class = 16
        | (xb >> 31)
        | ((zb >> 31) << 1)
        | (((xb << 1 == 0) as u32) << 2)
        | (((zb << 1 == 0) as u32) << 3);
    let id = (rb.wrapping_mul(0x9e37_79b1) >> 28) ^ (class & 15);
    let p = mem.cast::<Basis>().add(id as usize);
    let [sx, sy, sz] = scale.cast::<[u32; 3]>().read();
    let key = [sx, sy, sz, rb];
    // No floating point mode assumptions for user plugins. Status flags
    // may vary, masks/rounding/DAZ/FTZ must have their default settings.
    #[allow(deprecated)]
    let normal = (_mm_getcsr() & 0xffc0) == 0x1f80;
    if !normal || !coord(xb) || !coord(zb) {
        build(pos, scale, rot, out, inv);
        return;
    }
    if (*p).class == class && (*p).key == key && (*p).height == y.to_bits() {
        let a = &*p;
        // A_B = adj(A)*B. Only component 1 still varies. These are
        // the same operations, in the same order as the SSE2 blocks.
        // In particular do not use an FMA, a transpose approximation,
        // or a mathematically equivalent reciprocal on the diagonal.
        let ab1 = a.local[5] * x - a.zy;
        let y1 = a.detb0 - (z * a.ab0 - a.local[10] * ab1);
        let w1 = a.deta * z - (a.local[8] * ab1 + a.ab30);
        ptr::copy_nonoverlapping(a.local.as_ptr(), out, 16);
        ptr::copy_nonoverlapping(a.inv.as_ptr(), inv, 16);
        *out.add(3) = x;
        *out.add(11) = z;
        *inv.add(3) = y1 * a.negdet;
        *inv.add(11) = w1 * a.negdet;
        return;
    }
    let negdet = build(pos, scale, rot, out, inv);
    if !valid_scale(sx)
        || !valid_scale(sy)
        || !valid_scale(sz)
        || !coord(y.to_bits())
        || !coord(rb)
        || !negdet.is_normal()
    {
        return;
    }
    let m = &*out.cast::<[f32; 16]>();
    let h = m[5];
    // Multiplication by zero is kept here for signed zero compatibility.
    // With bounded, normal inputs h*x cannot underflow or change sign
    // inside an entry. All other x/z terms outside Y1 and W1 meet a zero.
    p.write(Basis {
        key,
        height: y.to_bits(),
        class,
        negdet,
        zy: 0.0 * y,
        ab0: h * m[2] - 0.0 * 0.0,
        detb0: (m[2] * y - x * 0.0) * 0.0,
        deta: m[0] * h - 0.0 * 0.0,
        ab30: 0.0 * (m[0] * y - 0.0 * x),
        local: *m,
        inv: inv.cast::<[f32; 16]>().read(),
    });
}
