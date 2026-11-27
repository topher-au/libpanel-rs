//! The example application of libpanel, using its UI file unchanged apart
//! from signal connections.

mod page;
mod window;

use gtk::prelude::*;
use gtk::{gdk, glib};

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id("org.gnome.libpanel.RustExample")
        .build();

    app.connect_startup(|_| {
        panel::init();
        let display = gdk::Display::default().expect("no display");
        gtk::IconTheme::for_display(&display)
            .add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/demo/icons"));
        let provider = gtk::CssProvider::new();
        provider.load_from_string(include_str!("style.css"));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
    app.connect_activate(|app| window::ExampleWindow::new(app).present());

    app.run()
}
