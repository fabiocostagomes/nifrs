use std::env;
use std::fmt::Write;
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

    let source = |file: &str| {
        let src = if workspace_site.join(file).is_file() {
            workspace_site.join(file)
        } else {
            crate_site.join(file)
        };
        println!("cargo:rerun-if-changed={}", src.display());
        src
    };
    let read = |file: &str| {
        fs::read_to_string(source(file)).unwrap_or_else(|e| panic!("falha ao ler {file}: {e}"))
    };

    // O Pages carrega ficheiros separados. Em /ui mantemos o CSS e os scripts
    // na página, pela ordem do HTML, sem novas rotas nem pedidos ao servidor.
    let mut html = String::new();
    for line in read("index.html").lines() {
        let tag = line.trim();
        if tag == r#"<link rel="stylesheet" href="style.css">"# {
            writeln!(html, "<style>\n{}</style>", read("style.css")).unwrap();
        } else if let Some(script) = tag
            .strip_prefix(r#"<script src=""#)
            .and_then(|s| s.strip_suffix(r#""></script>"#))
            .filter(|s| s.starts_with("js/"))
        {
            writeln!(html, "<script>\n{}</script>", read(script)).unwrap();
        } else {
            writeln!(html, "{line}").unwrap();
        }
    }
    fs::write(out_dir.join("index.html"), html).expect("gravar a interface Web");

    for file in [
        "demo-data.js",
        "favicon.svg",
        "dm-sans-latin.woff2",
        "dm-sans-latin-ext.woff2",
    ] {
        let src = source(file);
        fs::copy(&src, out_dir.join(file))
            .unwrap_or_else(|e| panic!("falha ao copiar {}: {e}", src.display()));
    }
}
