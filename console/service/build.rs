// Embed the exact verified Ubuntu release when building the optional desktop connector.
fn main() {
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
