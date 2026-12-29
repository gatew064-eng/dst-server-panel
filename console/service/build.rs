use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::PathBuf};

// Only immutable public files are eligible. No compressor on the HTTP path.
fn build_assets() {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for path in [
        "web/index.html",
        "web/icon.svg",
        "web/boot.js",
        "web/panel.css",
        "web/camp.webp",
        "web/master.webp",
        "web/caves.webp",
        "dist/panel.js",
        "dist/panel_bg.wasm",
    ] {
        println!("cargo:rerun-if-changed=../{path}");
        let content = fs::read(format!("../{path}")).expect("build the WebAssembly client first");
        let name = path.rsplit('/').next().unwrap();
        let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        zip.write_all(&content).unwrap();
        fs::write(out.join(format!("{name}.gz")), zip.finish().unwrap()).unwrap();
        let hash = Sha256::digest(&content);
        fs::write(out.join(format!("{name}.etag")), format!("W/\"{hash:x}\"")).unwrap();
    }
}
// Historical ELFs share large code runs even when link addresses move.
// Use a fixed-size build-time index. A collision only costs compression:
// always compare the bytes. Every archive refers directly to a full 3.2
// image embedded in this binary, never an installed file or another patch.
struct Reference {
    image: Vec<u8>,
    offsets: Vec<u32>,
}
impl Reference {
    fn bucket(s: &[u8]) -> usize {
        let word = u64::from_le_bytes(s[..8].try_into().unwrap());
        (word.wrapping_mul(0x9e3779b97f4a7c15) >> 45) as usize
    }
    fn new(name: &str) -> Self {
        let image = fs::read(format!("../../engines/Campfire-3.2.0/{name}")).unwrap();
        let mut offsets = vec![u32::MAX; 1 << 19];
        for i in (0..=image.len() - 8).step_by(4) {
            offsets[Self::bucket(&image[i..])] = i as u32;
        }
        Self { image, offsets }
    }
    fn encode(&self, file: &[u8], kind: u8) -> Vec<u8> {
        let mut stream = b"CFD1".to_vec();
        stream.push(kind);
        let literal = |out: &mut Vec<u8>, data: &[u8]| {
            if !data.is_empty() {
                out.extend_from_slice(&(data.len() as u32).to_le_bytes());
                out.extend_from_slice(data);
            }
        };
        let (mut at, mut start) = (0, 0);
        while at + 16 <= file.len() {
            let off = self.offsets[Self::bucket(&file[at..])];
            let pos = off as usize;
            if off == u32::MAX || self.image.get(pos..pos + 16) != Some(&file[at..at + 16]) {
                at += 1;
                continue;
            }
            let mut n = 16;
            while at + n < file.len() && self.image.get(pos + n) == Some(&file[at + n]) {
                n += 1;
            }
            literal(&mut stream, &file[start..at]);
            stream.extend_from_slice(&(0x8000_0000 | n as u32).to_le_bytes());
            stream.extend_from_slice(&off.to_le_bytes());
            at += n;
            start = at;
        }
        literal(&mut stream, &file[start..]);
        stream
    }
}

fn zip(data: &[u8]) -> Vec<u8> {
    let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    zip.write_all(data).unwrap();
    zip.finish().unwrap()
}

// Retain older opt-in engines without raising the updater's 32 MiB
// executable limit. Only immutable, pinned libraries are eligible.
// They are unpacked on explicit repair or first installation only.
fn build_previous_engines() {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let vm = Reference::new("libstarvejit.so");
    let loader = Reference::new("libstarvejit_dst.so");
    for version in [
        "1.2.12", "2.3.0", "2.6.7", "3.0.0", "3.1.0", "3.1.1", "3.1.2", "3.1.3", "3.1.4",
        "3.1.5", "3.1.6", "3.1.7", "3.1.8", "3.1.9", "3.1.10", "3.1.11", "3.1.12", "3.2.0",
        "3.2.1",
    ] {
        // The three early Campfire VMs use the upstream loader.
        let files: &[&str] = match version {
            "2.3.0" | "2.6.7" | "3.0.0" => &["libstarvejit.so"],
            _ => &["libstarvejit.so", "libstarvejit_dst.so"],
        };
        for file in files {
            let family = if version == "1.2.12" { "StarveJIT" } else { "Campfire" };
            let path = format!("../../engines/{family}-{version}/{file}");
            println!("cargo:rerun-if-changed={path}");
            let bytes = fs::read(path).expect("missing engine");
            let full = zip(&bytes);
            let (base, kind) = if *file == "libstarvejit.so" {
                (&vm, b'V')
            } else {
                (&loader, b'L')
            };
            let payload = if version == "1.2.12" || bytes == base.image {
                full
            } else {
                let diff = zip(&base.encode(&bytes, kind));
                if diff.len() < full.len() {
                    diff
                } else {
                    full
                }
            };
            fs::write(out.join(format!("{version}-{file}.gz")), payload).unwrap();
        }
    }
}
fn main() {
    if std::env::var_os("CARGO_FEATURE_PANEL").is_some() {
        build_assets();
        build_previous_engines();
    }
    // Embed the verified Ubuntu release in the optional desktop connector.
    println!("cargo:rerun-if-env-changed=CAMPFIRE_RELEASE_TGZ");
    println!("cargo:rustc-check-cfg=cfg(with_release)");
    if let Some(path) = std::env::var_os("CAMPFIRE_RELEASE_TGZ") {
        let file = std::path::Path::new(&path)
            .canonicalize()
            .expect("Ubuntu release not found");
        println!("cargo:rerun-if-changed={}", file.display());
        println!("cargo:rustc-env=CAMPFIRE_ARCHIVE={}", file.display());
        println!("cargo:rustc-cfg=with_release");
    }
}
