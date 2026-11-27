//! Bundles the stylesheet and icons into a GResource.

use std::fmt::Write;
use std::path::Path;

fn main() {
    let out_dir = std::env::var("OUT_DIR").expect("set by cargo");
    let icons = Path::new("resources/icons/hicolor/scalable/actions");

    let mut names: Vec<String> = std::fs::read_dir(icons)
        .expect("icon directory")
        .map(|entry| entry.expect("icon entry").file_name())
        .map(|name| name.into_string().expect("UTF-8 file name"))
        .filter(|name| name.ends_with(".svg"))
        .collect();
    names.sort();

    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gresources>\n  \
         <gresource prefix=\"/org/gnome/libpanel\">\n    \
         <file compressed=\"true\">stylesheet.css</file>\n",
    );
    for name in &names {
        writeln!(
            xml,
            "    <file alias=\"icons/scalable/actions/{name}\">icons/hicolor/scalable/actions/{name}</file>"
        )
        .expect("write to string");
    }
    xml.push_str("  </gresource>\n</gresources>\n");

    let manifest = Path::new(&out_dir).join("panel.gresource.xml");
    std::fs::write(&manifest, xml).expect("write resource manifest");

    println!("cargo:rerun-if-changed=resources");
    glib_build_tools::compile_resources(
        &["resources"],
        manifest.to_str().expect("UTF-8 path"),
        "panel.gresource",
    );
}
