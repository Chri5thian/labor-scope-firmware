fn main() {
    #[cfg(all(windows, feature = "window"))]
    embed_resource::compile("icon.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("the icon fits in the program");
}
