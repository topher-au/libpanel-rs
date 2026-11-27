# libpanel-rs

A Rust implementation of [libpanel](https://gitlab.gnome.org/GNOME/libpanel),
the dock, panel and document grid widgets for GTK 4. It is ported from upstream
libpanel 1.10.5 and does not link against the C library.

"Pure Rust" refers to libpanel itself: GTK 4 and libadwaita are used through
[gtk4-rs](https://gtk-rs.org/) and libadwaita-rs, so both must be installed.

## AI disclosure

This port was written by an AI model, Anthropic's Claude (Claude Sonnet 5.5,
using Claude Code), at the direction of the repository owner. That includes the
Rust source, the tests, the Rust versions of the examples and this README. It
was translated from the upstream C source, so it is not a clean-room
implementation.

It was checked by the automated tests and by comparing its behaviour with the C
library in a headless X11 session. Those checks cover only part of the code, and
you should not assume that a human has reviewed it. Review it yourself before
relying on it, and report problems here rather than to the upstream libpanel
project.

## Requirements

- Rust 1.92 or later
- GTK 4.14 and libadwaita 1.5, or later
- `glib-compile-resources` (build) and `glib-compile-schemas` (tests)

## Usage

```toml
[dependencies]
panel = { package = "libpanel-rs", path = "../libpanel-rs" }
```

```rust,ignore
use panel::prelude::*;

panel::init(); // after GTK is able to open a display

let workspace = panel::DocumentWorkspace::new();
let document = panel::Widget::new();
document.set_title(Some("Untitled"));
document.set_kind(panel::WIDGET_KIND_DOCUMENT);
document.set_child(Some(&gtk::TextView::new()));
workspace.add_widget(&document, None);
```

`panel::subclass_prelude` has the traits for subclassing.

## Examples

```bash
cargo run --example demo
```

```bash
cargo run --example workspace
```

## Tests

The widget tests open windows. To keep them off your desktop:

```bash
env -u WAYLAND_DISPLAY GDK_BACKEND=x11 xvfb-run -a dbus-run-session -- cargo test
```

## Compatibility with the C library

GType names, CSS node names, properties, signals, UI file syntax (`<child
type="start">`, internal children) and the serialized session format are the
same, so existing `.ui` files and stylesheets work. Because the type names
match, **the C library and this crate cannot be loaded into the same process**.

Translations come from the `libpanel` gettext domain, so they appear when the C
library's message catalogs are installed.

### API names

Names follow the `libpanel` Rust bindings (`panel::Widget`, `panel::Dock`, …),
but this is not a drop-in replacement for them. The main differences:

| C | Here |
|---|---|
| `*_async` / `*_finish` | `*_future` (`save_future`, `agree_to_close_future`), `ChangesDialog::run_future` |
| `GTask` of `PanelSaveDelegate::save` | `panel::SaveTask` |
| `panel_widget_insert_action_group` | `insert_page_action_group` (GTK already has the other name) |
| `panel_widget_class_install_action` | `install_panel_action` |
| `*_action_set_enabled` | `panel_action_set_enabled` |
| `panel_dock_get_reveal_area` | `reveals_area` |
| `PANEL_DEFINE_ACTION_GROUP` | not ported; use `gio::ActionEntry` |
| `panel_settings_new`, `_new_with_path` | `Settings::new_relocatable`, `with_path`, which return errors |
| `panel_get_major_version` and friends | `panel::UPSTREAM_VERSION` |

### Intentional behaviour changes

These address problems found while porting, mostly by reading the upstream
source rather than reproducing them in the C library:

- Maximizing a page with unsaved changes no longer asks to save it.
- Pressing Escape in a save dialog completes the operation as cancelled.
- Two-way `LayeredSettings` bindings keep reading after the first write, and
  `unbind` takes the object as well as the property.
- `Workbench::find_from_widget` returns the workbench it finds.
- Class actions of `Workbench` and `Workspace` subclasses are connected
  (`workbench.*` and `workspace.*`).
- `ToggleButton` connects to the right area whatever order its properties are
  set in.
- Contradicting "before"/"after" menu constraints cannot loop forever.
- Delegate titles containing `&` or `<` display correctly in save dialogs.
- The status bar spacer ignores hidden items, and the header bar's "modified"
  marker reappears after a frame has been empty.

### Known difference

In a headless X11 test on GTK 4.24.1, releasing a dragged panel on one of the
directional drop buttons (left, right, top, bottom) made libpanel 1.10.4 and a
build of current upstream add it to the hovered frame, as if dropped in the
center. This port splits off a new column or row, which is what the upstream
source is written to do. The cause of the difference has not been established.

## License

LGPL-3.0-or-later, like libpanel, of which this is a derivative work. The
stylesheet, UI definitions, icons and example assets are taken from upstream.
Copyright in the original belongs to Christian Hergert and the libpanel
contributors.
