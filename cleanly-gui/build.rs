fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    slint_build::compile(std::path::Path::new(&manifest).join("gui.slint")).unwrap();
}
