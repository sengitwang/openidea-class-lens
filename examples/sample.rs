//! Prints the view ClassLens shows for a class file.
//!
//! ```bash
//! cargo run --example sample -- tests/fixtures/Demo.class
//! ```

use std::path::Path;

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tests/fixtures/Demo.class".to_string());
    let bytes = std::fs::read(Path::new(&path)).expect("read the class file");
    let class =
        openidea_plugin_class_lens::classfile::parse(&bytes).expect("parse the class file");
    let text = openidea_plugin_class_lens::render::render(&class, Default::default());
    print!("{text}");
}
