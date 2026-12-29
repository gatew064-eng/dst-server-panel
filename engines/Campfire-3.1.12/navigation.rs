// SPDX-License-Identifier: MIT
//! Exact fan order for vanilla position probes. The live Lua callback and
//! engine pathfinder remain the sole authorities on movement and collision.

/// # Safety
/// out is the first of n writable number slots. No fused multiply-add
/// and no trigonometric approximations: preserve original rounding and
/// the odd-count and exact half-turn cases.
#[no_mangle]
pub unsafe extern "C" fn camp_fan_angles(out: *mut f64, n: u32, step: f64, pi: f64, tau: f64) {
    let mut low = 0;
    let mut high = n;
    let mut pos = out;
    while low < high {
        let a = low as f64 * step;
        *pos = if a > pi { a - tau } else { a };
        low += 1;
        if low == high {
            break;
        }
        high -= 1;
        let b = high as f64 * step;
        *pos.add(1) = if b > pi { b - tau } else { b };
        pos = pos.add(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fan_order_and_rounding() {
        for n in 1..=128 {
            let pi = core::f64::consts::PI;
            let tau = 2.0 * pi;
            let step = tau / (n as f64);
            let mut a = [0.; 128];
            unsafe { camp_fan_angles(a.as_mut_ptr(), n, step, pi, tau) };
            for i in 0..n {
                let k = if i % 2 == 0 { i / 2 } else { n - 1 - i / 2 };
                let raw = (k as f64) * step;
                let expected = if raw > pi { raw - tau } else { raw };
                assert_eq!(a[i as usize].to_bits(), expected.to_bits());
            }
        }
    }
}
