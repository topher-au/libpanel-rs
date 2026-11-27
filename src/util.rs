//! Small helpers shared by the widgets.

use gtk::glib;
use gtk::prelude::*;

/// Translates `msgid` using the `libpanel` text domain, so that the
/// translations shipped with the C library are picked up when installed.
pub(crate) fn gettext(msgid: &str) -> glib::GString {
    glib::dgettext(Some("libpanel"), msgid)
}

/// Removes every direct child of `widget` from it.
pub(crate) fn unparent_children(widget: &impl IsA<gtk::Widget>) {
    while let Some(child) = widget.as_ref().first_child() {
        child.unparent();
    }
}

/// Iterates over the direct children of `widget`.
///
/// The next sibling is resolved before an item is yielded, so the yielded
/// child may be removed while iterating.
pub(crate) fn children(widget: &impl IsA<gtk::Widget>) -> impl Iterator<Item = gtk::Widget> {
    let mut next = widget.as_ref().first_child();
    std::iter::from_fn(move || {
        let current = next.take()?;
        next = current.next_sibling();
        Some(current)
    })
}

/// Returns the closest ancestor of `widget` (or `widget` itself) of type `T`.
pub(crate) fn ancestor<T: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>) -> Option<T> {
    widget
        .as_ref()
        .ancestor(T::static_type())
        .and_then(|w| w.downcast::<T>().ok())
}
