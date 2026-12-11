//! Makes every translation document of `locales/` part of the library, so that a language
//! is added with a file: writes the table of the documents that `src/i18n.rs` includes.

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("set by Cargo");
    let locales = Path::new(&manifest).join("locales");
    println!("cargo:rerun-if-changed={}", locales.display());

    let documents = fs::read_dir(&locales).expect("the directory `locales` can be read");
    let mut documents: Vec<PathBuf> = documents
        .map(|entry| entry.expect("an entry of `locales` can be read").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    documents.sort();

    let mut table = String::from("&[\n");
    for document in documents {
        let language = document.file_stem().expect("a document has a name");
        let language = language.to_str().expect("the name of a document is text");
        let path = document.to_str().expect("the path of a document is text");
        table.push_str(&format!("    ({language:?}, include_str!({path:?})),\n"));
    }
    table.push_str("]\n");
    let out = env::var("OUT_DIR").expect("set by Cargo");
    fs::write(Path::new(&out).join("locales.rs"), table).expect("the table can be written");
}
