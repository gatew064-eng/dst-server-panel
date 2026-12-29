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
// Retain older opt-in engines without raising the updater's 32 MiB
// executable limit. Only immutable, pinned libraries are eligible.
// They are unpacked on explicit repair or first installation only.
fn build_previous_engines() {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for version in ["3.1.0", "3.1.1", "3.1.2", "3.1.3", "3.1.4"] {
        for file in ["libstarvejit.so", "libstarvejit_dst.so"] {
            let path = format!("../../engines/Campfire-{version}/{file}");
            println!("cargo:rerun-if-changed={path}");
            let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            std::io::copy(&mut fs::File::open(path).expect("missing previous engine"), &mut zip)
                .unwrap();
            fs::write(out.join(format!("{version}-{file}.gz")), zip.finish().unwrap()).unwrap();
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
