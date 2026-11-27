//! Helpers shared by the tests.

use adw::prelude::*;
use gtk::glib;
use panel::prelude::*;

pub fn page(title: &str) -> panel::Widget {
    let widget = panel::Widget::new();
    widget.set_title(Some(title));
    widget.set_child(Some(&gtk::Label::new(Some(title))));
    widget
}

pub fn document(title: &str) -> panel::Widget {
    let widget = page(title);
    widget.set_kind(panel::WIDGET_KIND_DOCUMENT);
    widget
}

/// Runs pending main loop work.
pub fn flush() {
    let context = glib::MainContext::default();
    while context.iteration(false) {}
}

pub fn present(child: &impl IsA<gtk::Widget>) -> adw::Window {
    let window = adw::Window::new();
    window.set_default_size(640, 480);
    window.set_content(Some(child));
    window.present();
    flush();
    window
}
