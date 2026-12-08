fn main() {
    // generate_context! embeds the icons (the macOS dev Dock icon too), but cargo does not track them: rebuild on change.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build();
}
