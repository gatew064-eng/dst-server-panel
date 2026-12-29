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

// For an unparented transform the same rows belong to the local and
// world matrices. Patch the translation lanes before the first store.
// This avoids reloading partially overwritten rows from the local copy.
#[inline(always)]
unsafe fn publish<const ROOT: bool>(
    a: &Basis,
    out: *mut f32,
    inv: *mut f32,
    world: *mut f32,
    x: f32,
    z: f32,
    ix: f32,
    iz: f32,
) {
    let row = |p: *const f32, v| _mm_setr_ps(*p, *p.add(1), *p.add(2), v);
    let put = |dst: *mut f32, offset: usize, v| {
        _mm_storeu_ps(dst, v);
        if ROOT {
            _mm_storeu_ps(world.add(offset), v);
        }
    };
    let m = a.local.as_ptr();
    let r = a.inv.as_ptr();
    put(out, 0, row(m, x));
    put(out.add(4), 4, _mm_loadu_ps(m.add(4)));
    put(out.add(8), 8, row(m.add(8), z));
    put(out.add(12), 12, _mm_loadu_ps(m.add(12)));
    put(inv, 16, row(r, ix));
    put(inv.add(4), 20, _mm_loadu_ps(r.add(4)));
    put(inv.add(8), 24, row(r.add(8), iz));
    put(inv.add(12), 28, _mm_loadu_ps(r.add(12)));
}

/// C provides 32 zero-initialized, 16-byte aligned records for one thread.
/// `build` implements the original conversion, sincosf and block inverse.
/// It returns the rounded negative reciprocal determinant, or zero for a
/// degenerate matrix. It has no callbacks into engine or Lua code.
///
/// # Safety
/// pos and scale have three readable floats each. Out and inv are disjoint
/// buffers of 16 floats each, also disjoint from the inputs and the cache.
/// world is either null (parented) or a separate output of 32 floats.
#[no_mangle]
pub unsafe extern "C" fn camp_trs_plan(
    mem: *mut u8,
    pos: *const f32,
    scale: *const f32,
    rot: f32,
    out: *mut f32,
    inv: *mut f32,
    world: *mut f32,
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
    let [sx, sy, sz] = scale.cast::<[u32; 3]>().read();
    let key = [sx, sy, sz, rb];
    // Rotating actors must not evict the common upright unit transform.
    let unit = key == [0x3f800000, 0x3f800000, 0x3f800000, 0] && y.to_bits() << 1 == 0;
    let p = mem.cast::<Basis>().add(id as usize + (unit as usize) * 16);
    let full = || {
        let det = build(pos, scale, rot, out, inv);
        if !world.is_null() {
            ptr::copy_nonoverlapping(out, world, 16);
            ptr::copy_nonoverlapping(inv, world.add(16), 16);
        }
        det
    };
    // No floating point mode assumptions for user plugins. Status flags
    // may vary, masks/rounding/DAZ/FTZ must have their default settings.
    #[allow(deprecated)]
    let normal = (_mm_getcsr() & 0xffc0) == 0x1f80;
    if !normal || !coord(xb) || !coord(zb) {
        full();
        return;
    }
    if (*p).class == class && (*p).key == key && (*p).height == y.to_bits() {
        let a = &*p;
        // A_B = adj(A)*B. Only component 1 still varies. These are
        // the same operations, in the same order as the SSE2 blocks.
        // In particular do not use an FMA, a transpose approximation,
        // or a mathematically equivalent reciprocal on the diagonal.
        let (ix, iz) = if unit {
            // The exact positive-zero rotation and three +1 scales give
            // c=1, s=0, det=1. A nonzero guarded coordinate survives the
            // products with 1 and sums with signed zero unchanged. For an
            // axis at zero, reuse the inverse lane built by the full math:
            // the key proved identical height, signs and zero classes.
            (
                if xb << 1 == 0 { a.inv[3] } else { -x },
                if zb << 1 == 0 { a.inv[11] } else { -z },
            )
        } else {
            let ab1 = a.local[5] * x - a.zy;
            let y1 = a.detb0 - (z * a.ab0 - a.local[10] * ab1);
            let w1 = a.deta * z - (a.local[8] * ab1 + a.ab30);
            (y1 * a.negdet, w1 * a.negdet)
        };
        if world.is_null() {
            publish::<false>(a, out, inv, world, x, z, ix, iz);
        } else {
            publish::<true>(a, out, inv, world, x, z, ix, iz);
        }
        return;
    }
    let negdet = full();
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
