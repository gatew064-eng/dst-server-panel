//! The two fixed customization atlases come from the installed DST server.
//! Only the named 64px BC3 mip tiles are sent to an authenticated editor.
//! No user paths, game code, full textures or extracted files are served.
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

const SIDE: usize = 64;
const LIMIT: usize = 512;
const BYTES: usize = SIDE * SIDE; // BC3 is 16 bytes per 4×4 block.

fn file(path: &Path, max: u64) -> Option<File> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    File::open(path).ok()
}

struct Mip {
    width: usize,
    height: usize,
    bytes: Vec<u8>,
}

impl Mip {
    fn read(mut f: File) -> Option<Self> {
        let mut header = [0u8; 8];
        f.read_exact(&mut header).ok()?;
        let flags = u32::from_le_bytes(header[4..].try_into().ok()?);
        let levels = (flags >> 13) & 31;
        if &header[..4] != b"KTEX" || (flags >> 4) & 31 != 2 || !(2..=16).contains(&levels) {
            return None;
        }
        // KTEX stores all mip descriptors before the texture planes.
        let mut d = [0u8; 20];
        f.read_exact(&mut d).ok()?;
        let word = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as usize;
        let size = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as usize;
        let (width, height) = (word(10), word(12));
        if ![width, height]
            .iter()
            .all(|n| (SIDE..=2048).contains(n) && *n % SIDE == 0)
            || word(0) != width * 2
            || word(2) != height * 2
            || word(14) != width * 4
            || size(6) != width * height * 4
            || size(16) != width * height
        {
            return None;
        }
        f.seek(SeekFrom::Start(8 + u64::from(levels) * 10 + size(6) as u64))
            .ok()?;
        let mut bytes = vec![0; width * height];
        f.read_exact(&mut bytes).ok()?;
        Some(Self {
            width,
            height,
            bytes,
        })
    }

    fn tile(&self, row: &str, group: &str, output: &mut Vec<u8>) -> Option<()> {
        let attr = |key: &str| row.split_once(key)?.1.split_once('"').map(|v| v.0);
        let name = attr("name=\"")?.strip_suffix(".tex")?;
        if name.is_empty()
            || name.len() > 90
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        // XML uses a half-texel inset. Round each edge to the mip's pixel grid.
        let coord = |key: &str, extent: usize| {
            let v = attr(key)?.parse::<f64>().ok()?;
            (0.0..=1.0)
                .contains(&v)
                .then(|| (v * extent as f64).round() as usize)
        };
        let x = coord("u1=\"", self.width)?;
        let y = coord("v1=\"", self.height)?;
        if x % 4 != 0
            || y % 4 != 0
            || coord("u2=\"", self.width)? != x + SIDE
            || coord("v2=\"", self.height)? != y + SIDE
        {
            return None;
        }
        // Each record is [u8 name length, ASCII name, 4096 bytes of BC3].
        output.push((group.len() + name.len()) as u8);
        output.extend_from_slice(group.as_bytes());
        output.extend_from_slice(name.as_bytes());
        for j in (y..y + SIDE).step_by(4) {
            let start = j * self.width + x * 4;
            output.extend_from_slice(&self.bytes[start..start + SIDE * 4]);
        }
        Some(())
    }
}

fn sheet(images: &Path, file_stem: &str, group: &str, output: &mut Vec<u8>) -> Option<()> {
    let mut xml = String::new();
    file(&images.join(format!("{file_stem}.xml")), 256 << 10)?
        .take(256 << 10)
        .read_to_string(&mut xml)
        .ok()?;
    let texture = Mip::read(file(&images.join(format!("{file_stem}.tex")), 32 << 20)?)?;
    for item in xml.split("<Element ").skip(1).take(LIMIT / 2) {
        if let Some((row, _)) = item.split_once('>') {
            texture.tile(row, group, output);
        }
    }
    Some(())
}

pub(super) fn pack(game: &Path, gzip: bool) -> Vec<u8> {
    if game.as_os_str().is_empty() {
        return Vec::new();
    }
    let images = game.join("data/images");
    if !images.is_dir() || images.is_symlink() || game.join("data").is_symlink() {
        return Vec::new();
    }
    let mut output = Vec::with_capacity(256 * (BYTES + 32));
    output.extend_from_slice(b"CFI1");
    sheet(&images, "worldgen_customization", "g/", &mut output);
    sheet(&images, "worldsettings_customization", "s/", &mut output);
    if output.len() == 4 {
        return Vec::new();
    }
    if !gzip {
        return output;
    }
    let mut compressed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    if compressed.write_all(&output).is_err() {
        return Vec::new();
    }
    compressed.finish().unwrap_or_default()
}
