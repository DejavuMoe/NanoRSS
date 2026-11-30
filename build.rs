// rust-embed requires `web/dist` to exist at compile time. Create an empty
// directory when the frontend has not been built yet so `cargo check` works.
fn main() {
    let dist = std::path::Path::new("web/dist");
    if !dist.exists() {
        std::fs::create_dir_all(dist).expect("create web/dist");
    }
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed=migrations");
}
