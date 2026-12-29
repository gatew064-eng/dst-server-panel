//! Standalone synthetic bitmap walk. This does not run the Lua VM.
#[path = "kernel.rs"]
mod kernel;
use std::hint::black_box;
use std::time::Instant;
#[no_mangle]
extern "C" fn camp_discard_pages(_: *mut u8, _: usize) -> i32 {
    -1
}
#[inline(never)]
fn walk<const SIM: bool>(words: &[u32]) -> u64 {
    let mut sum = 0u64;
    let mut w = 0;
    if SIM {
        while words.len() - w >= 32 {
            let mut pending = unsafe { kernel::camp_dirty_mask(words.as_ptr().add(w)) };
            if pending != 0 && pending.count_ones() >= 8 {
                break;
            }
            while pending != 0 {
                let k = w + pending.trailing_zeros() as usize;
                pending &= pending - 1;
                let mut bits = words[k];
                while bits != 0 {
                    sum += (k * 32 + bits.trailing_zeros() as usize) as u64;
                    bits &= bits - 1;
                }
            }
            w += 32;
        }
    }
    sum + scalar(words, w)
}
#[inline(never)]
fn scalar(words: &[u32], mut w: usize) -> u64 {
    let mut sum = 0u64;
    while w < words.len() {
        let mut bits = words[w];
        while bits != 0 {
            sum += (w * 32 + bits.trailing_zeros() as usize) as u64;
            bits &= bits - 1;
        }
        w += 1;
    }
    sum
}
fn main() {
    for touches in [128usize, 4096, 8192] {
        let mut v = vec![0u32; 8192];
        for n in 0..touches {
            v[(n * 3421) % 8192] = 1 << (n % 32);
        }
        assert_eq!(walk::<true>(&v), walk::<false>(&v));
        let mut ts = [0u128; 2];
        for k in [0, 1, 1, 0] {
            let t = Instant::now();
            for _ in 0..1200 {
                black_box(if k == 0 {
                    walk::<false>(black_box(&v))
                } else {
                    walk::<true>(black_box(&v))
                });
            }
            ts[k] += t.elapsed().as_nanos();
        }
        println!(
            "{} dirty words /8192: {:.2}us scalar {:.2}us mask",
            touches,
            ts[0] as f64 / 2400000.,
            ts[1] as f64 / 2400000.
        );
    }
}
