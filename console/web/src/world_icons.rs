//! Draw the game's own BC3 thumbnails on the client. No image placeholders,
//! public texture URLs, or additional requests when a slider changes.
use super::*;
use std::collections::BTreeMap;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

const SIDE: usize = 64;
const TILE: usize = SIDE * SIDE;
#[derive(Default)]
pub(crate) struct Icons {
    build: Option<(bool, String, String)>,
    tiles: BTreeMap<String, Vec<u8>>,
}

fn unpack(mut bytes: &[u8]) -> Option<BTreeMap<String, Vec<u8>>> {
    bytes = bytes.strip_prefix(b"CFI1")?;
    let mut tiles = BTreeMap::new();
    while let Some((&len, tail)) = bytes.split_first() {
        if !(3..=92).contains(&len) || tiles.len() >= 512 {
            return None;
        }
        let (name, tail) = tail.split_at_checked(len as usize)?;
        let (tile, tail) = tail.split_at_checked(TILE)?;
        tiles.insert(std::str::from_utf8(name).ok()?.to_string(), tile.to_vec());
        bytes = tail;
    }
    Some(tiles)
}

fn rgb565(c: u16) -> [u8; 3] {
    let r = (c >> 11) as u8;
    let g = (c >> 5) as u8 & 63;
    let b = (c & 31) as u8;
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
    ]
}

fn rgba(tile: &[u8]) -> Vec<u8> {
    let mut pixels = vec![0; TILE * 4];
    for (n, b) in tile.chunks_exact(16).enumerate() {
        let mut alpha = [b[0], b[1], 0, 0, 0, 0, 0, 255];
        let denom = if b[0] > b[1] { 7u16 } else { 5 };
        for i in 1..denom {
            alpha[i as usize + 1] = (((denom - i) * b[0] as u16 + i * b[1] as u16) / denom) as u8;
        }
        let mut colours = [
            rgb565(u16::from_le_bytes([b[8], b[9]])),
            rgb565(u16::from_le_bytes([b[10], b[11]])),
            [0; 3],
            [0; 3],
        ];
        for channel in 0..3 {
            let (a, z) = (colours[0][channel] as u16, colours[1][channel] as u16);
            colours[2][channel] = ((2 * a + z) / 3) as u8;
            colours[3][channel] = ((a + 2 * z) / 3) as u8;
        }
        let mut a = u64::from_le_bytes(b[..8].try_into().unwrap()) >> 16;
        let mut c = u32::from_le_bytes(b[12..].try_into().unwrap());
        for p in 0..16 {
            let x = n % (SIDE / 4) * 4 + p % 4;
            // KTEX stores the bottom row first. Canvas uses the top left.
            let y = SIDE - 1 - (n / (SIDE / 4) * 4 + p / 4);
            let i = (y * SIDE + x) * 4;
            pixels[i..i + 3].copy_from_slice(&colours[c as usize & 3]);
            pixels[i + 3] = alpha[a as usize & 7];
            a >>= 3;
            c >>= 2;
        }
    }
    pixels
}

fn draw_tile(canvas: &HtmlCanvasElement, src: &[u8]) -> Option<()> {
    let ctx = canvas
        .get_context("2d")
        .ok()??
        .dyn_into::<CanvasRenderingContext2d>()
        .ok()?;
    let data = rgba(src);
    let image = ImageData::new_with_u8_clamped_array_and_sh(
        wasm_bindgen::Clamped(&data),
        SIDE as u32,
        SIDE as u32,
    )
    .ok()?;
    ctx.put_image_data(&image, 0.0, 0.0).ok()?;
    canvas.remove_attribute("hidden").ok()
}

fn paint(icons: &Icons) {
    if icons.tiles.is_empty() {
        return;
    }
    let Ok(nodes) = doc().query_selector_all("canvas[data-art][hidden]") else {
        return;
    };
    for i in 0..nodes.length() {
        let Some(c) = nodes
            .item(i)
            .and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
        else {
            continue;
        };
        if let Some(src) = c
            .get_attribute("data-art")
            .and_then(|k| icons.tiles.get(&k))
        {
            draw_tile(&c, src);
        }
    }
}

async fn load() -> Option<BTreeMap<String, Vec<u8>>> {
    let res = request("world-icons", None).await.ok()?;
    if res.status() == 204 {
        return Some(BTreeMap::new());
    }
    if res.status() != 200 {
        return None;
    }
    let buffer = JsFuture::from(res.array_buffer().ok()?).await.ok()?;
    let view = js_sys::Uint8Array::new(&buffer);
    if view.length() > 3 * 1024 * 1024 {
        return None;
    }
    unpack(&view.to_vec())
}

pub(crate) fn update() {
    let start = state(|s| {
        if !s.auth || s.route != "world" {
            return None;
        }
        let game = &s.summary.package;
        let build = (game.installed, game.build.clone(), game.version.clone());
        if s.icons.build.as_ref() == Some(&build) {
            paint(&s.icons);
            return None;
        }
        s.icons.tiles.clear();
        s.icons.build = Some(build.clone());
        Some(build)
    });
    if let Some(build) = start {
        spawn_local(async move {
            let result = load().await;
            state(|s| {
                if !s.auth || s.icons.build.as_ref() != Some(&build) {
                    return;
                }
                match result {
                    Some(tiles) => {
                        s.icons.tiles = tiles;
                        if s.route == "world" {
                            paint(&s.icons);
                        }
                    }
                    None => s.icons.build = None,
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bc3_preserves_alpha_and_uses_canvas_orientation() {
        let mut block = [0u8; 16];
        block[0] = 255;
        block[2] = 1 << 3;
        block[8..10].copy_from_slice(&0xf800u16.to_le_bytes());
        block[10..12].copy_from_slice(&0x001fu16.to_le_bytes());
        block[12] = 1 << 4;
        let pixels = rgba(&block);
        let bottom = (SIDE - 1) * SIDE * 4;
        assert_eq!(&pixels[bottom..bottom + 4], &[255, 0, 0, 255]);
        assert_eq!(pixels[bottom + 7], 0);
        assert_eq!(&pixels[bottom + 8..bottom + 12], &[0, 0, 255, 255]);
        assert_eq!(&pixels[..4], &[0; 4]);
        assert!(unpack(b"CFI1\x04g/id").is_none());
    }
}
