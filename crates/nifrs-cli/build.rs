use std::env;
use std::fs;
use std::path::PathBuf;

/// Garante que os ficheiros da Web UI (`site/*`) ficam disponíveis em `$OUT_DIR/site/`
/// tanto em checkouts Git no Windows (sem symlinks) como em pacotes publicados no `crates.io`.
fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap()).join("site");
    fs::create_dir_all(&out_dir).expect("criar diretório OUT_DIR/site");

    let workspace_site = manifest_dir.join("../../site");
    let crate_site = manifest_dir.join("site");

    for file in [
        "index.html",
        "demo-data.js",
        "favicon.svg",
        "dm-sans-latin.woff2",
        "dm-sans-latin-ext.woff2",
    ] {
        let src = if workspace_site.join(file).is_file() {
            workspace_site.join(file)
        } else {
            crate_site.join(file)
        };
        println!("cargo:rerun-if-changed={}", src.display());
        fs::copy(&src, out_dir.join(file))
            .unwrap_or_else(|e| panic!("falha ao copiar {}: {e}", src.display()));
    }
}
