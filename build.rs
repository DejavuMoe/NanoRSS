// rust-embed requires `web/dist` to exist at compile time. Create an empty
// directory when the frontend has not been built yet so `cargo check` works.
fn main() {
    let dist = std::path::Path::new("web/dist");
    if !dist.exists() {
        std::fs::create_dir_all(dist).expect("create web/dist");
    }
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed=migrations");

    // `NANORSS_BUILD` (CI sets the commit for untagged builds) becomes semver
    // build metadata, so an `edge` image reports e.g. `0.1.1+1a2b3c4`.
    println!("cargo:rerun-if-env-changed=NANORSS_BUILD");
    let mut version = std::env::var("CARGO_PKG_VERSION").expect("set by cargo");
    if let Ok(build) = std::env::var("NANORSS_BUILD") {
        let build: String = build.chars().filter(char::is_ascii_alphanumeric).take(12).collect();
        if !build.is_empty() {
            version = format!("{version}+{build}");
        }
    }
    println!("cargo:rustc-env=NANORSS_VERSION={version}");
}
