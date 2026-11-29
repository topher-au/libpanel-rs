//! Library initialization.

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::RefCell;

/// The version of the C library this crate was ported from.
pub const UPSTREAM_VERSION: (u32, u32, u32) = (1, 10, 5);

thread_local! {
    static CSS_PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

fn resources() -> gio::Resource {
    thread_local! {
        static RESOURCE: std::cell::OnceCell<gio::Resource> = const { std::cell::OnceCell::new() };
    }
    let load = || {
        let bytes =
            glib::Bytes::from_static(include_bytes!(concat!(env!("OUT_DIR"), "/panel.gresource")));
        gio::Resource::from_data(&bytes).expect("resources compiled by the build script")
    };
    RESOURCE.with(|resource| resource.get_or_init(load).clone())
}

/// Initializes the library: libadwaita, icons, the stylesheet and the widget
/// types used in UI files. Call it on the main thread before using any widget.
/// Calling it again does nothing.
///
/// # Panics
///
/// Panics if there is no display.
pub fn init() {
    if CSS_PROVIDER.with_borrow(Option::is_some) {
        return;
    }

    adw::init().expect("failed to initialize libadwaita");
    let display = gdk::Display::default().expect("no display");

    gio::resources_register(&resources());
    gtk::IconTheme::for_display(&display).add_resource_path("/org/gnome/libpanel/icons");

    crate::ActionMuxer::ensure_type();
    crate::Area::ensure_type();
    crate::Dock::ensure_type();
    crate::DockChild::ensure_type();
    crate::DocumentWorkspace::ensure_type();
    crate::Frame::ensure_type();
    crate::FrameHeader::ensure_type();
    crate::FrameHeaderBar::ensure_type();
    crate::FrameSwitcher::ensure_type();
    crate::FrameTabBar::ensure_type();
    crate::Grid::ensure_type();
    crate::GridColumn::ensure_type();
    crate::OmniBar::ensure_type();
    crate::Paned::ensure_type();
    crate::Position::ensure_type();
    crate::SaveDelegate::ensure_type();
    crate::Session::ensure_type();
    crate::SessionItem::ensure_type();
    crate::Statusbar::ensure_type();
    crate::ThemeSelector::ensure_type();
    crate::TitleDisplay::ensure_type();
    crate::TitleOverflow::ensure_type();
    crate::ToggleButton::ensure_type();
    crate::Widget::ensure_type();
    crate::Workspace::ensure_type();

    let provider = gtk::CssProvider::new();
    provider.load_from_resource("/org/gnome/libpanel/stylesheet.css");
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION - 2,
    );
    CSS_PROVIDER.set(Some(provider));
}

/// Removes the stylesheet and resources added by [`init`].
pub fn finalize() {
    let Some(provider) = CSS_PROVIDER.take() else {
        return;
    };
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_remove_provider_for_display(&display, &provider);
    }
    gio::resources_unregister(&resources());
}
