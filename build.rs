//! Bundles the stylesheet and icons into a GResource.

fn main() {
    glib_build_tools::compile_resources(
        &["resources"],
        "resources/panel.gresource.xml",
        "panel.gresource",
    );
}
