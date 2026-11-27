//! Keeps the prefix and suffix areas of headers ordered by priority.

use gtk::glib;
use gtk::prelude::*;

use crate::util;

fn quark() -> glib::Quark {
    static QUARK: std::sync::OnceLock<glib::Quark> = std::sync::OnceLock::new();
    *QUARK.get_or_init(|| glib::Quark::from_str("panel-rs-priority"))
}

fn priority_of(widget: &gtk::Widget) -> i32 {
    // SAFETY: this quark only ever stores an i32, and only `insert` sets it.
    unsafe { widget.qdata::<i32>(quark()).map_or(0, |p| *p.as_ref()) }
}

/// Inserts `child` into `area` after every child of lower or equal priority.
pub(crate) fn insert(area: &gtk::Box, priority: i32, child: &gtk::Widget) {
    // SAFETY: see `priority_of`.
    unsafe { child.set_qdata(quark(), priority) };
    let sibling = util::children(area)
        .take_while(|c| priority >= priority_of(c))
        .last();
    area.insert_child_after(child, sibling.as_ref());
}
