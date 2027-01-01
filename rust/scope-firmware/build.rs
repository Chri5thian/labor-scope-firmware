use std::env;

fn main() {
    let layout = if env::var_os("CARGO_FEATURE_RAM").is_some() { "ram" } else { "flash" };
    println!("cargo:rustc-link-search={}/{layout}", env!("CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-changed={layout}/memory.x");
}
