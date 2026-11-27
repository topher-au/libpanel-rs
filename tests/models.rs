//! Sessions, menus and settings. No display is needed.

use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Once;

fn session_fixture() -> panel::Session {
    let session = panel::Session::new();
    let item = panel::SessionItem::new();
    item.set_id(Some("editor-1"));
    item.set_module_name(Some("editor"));
    item.set_type_hint(Some("EditorPage"));
    item.set_workspace(Some("main"));
    let position = panel::Position::new();
    position.set_area(panel::Area::Start);
    position.set_row(3);
    item.set_position(Some(&position));
    item.set_metadata("uri", "file:///tmp/a.txt");
    item.set_metadata("line", 42u32);
    session.append(&item);
    session
}

#[test]
fn session_round_trip() {
    let variant = session_fixture().to_variant();
    assert_eq!(variant.type_().as_str(), "a{sv}");

    // Survives serialization to text, as applications store it.
    let text = variant.print(true);
    let parsed = glib::Variant::parse(Some(variant.type_()), &text).unwrap();
    let session = panel::Session::from_variant(&parsed).unwrap();

    assert_eq!(session.n_items(), 1);
    let item = session.lookup_by_id("editor-1").unwrap();
    assert_eq!(item.module_name().as_deref(), Some("editor"));
    assert_eq!(item.type_hint().as_deref(), Some("EditorPage"));
    assert_eq!(item.workspace().as_deref(), Some("main"));
    let position = item.position().unwrap();
    assert_eq!(position.area(), panel::Area::Start);
    assert_eq!(position.row(), 3);
    assert_eq!(item.metadata::<u32>("line"), Some(42));
    assert!(item.has_metadata_with_type("uri", glib::VariantTy::STRING));
    assert!(!item.has_metadata("missing"));
}

/// `panel_session_to_variant()` of libpanel 1.10 for the same session.
const C_SESSION: &str = "{'version': <uint32 1>, 'items': <[<{'position': <<{'area': <'start'>, 'row': <uint32 3>}>>, 'id': <'editor-1'>, 'module-name': <'editor'>, 'type-hint': <'EditorPage'>, 'workspace': <'main'>, 'metadata': <{'uri': <<'file:///tmp/a.txt'>>, 'line': <<uint32 42>>}>}>]>}";

#[test]
fn session_format_matches_c_library() {
    let theirs = glib::Variant::parse(Some(glib::VariantTy::VARDICT), C_SESSION).unwrap();
    assert_eq!(
        session_fixture().to_variant().print(true),
        theirs.print(true)
    );
    let loaded = panel::Session::from_variant(&theirs).unwrap();
    assert_eq!(loaded.to_variant(), theirs);
}

#[test]
fn session_rejects_bad_input() {
    for text in [
        "@a{sv} {}",
        "{'version': <uint32 2>}",
        "{'version': <uint32 1>}",
    ] {
        let variant = glib::Variant::parse(Some(glib::VariantTy::VARDICT), text).unwrap();
        let error = panel::Session::from_variant(&variant).unwrap_err();
        assert!(error.matches(gio::IOErrorEnum::InvalidData), "{text}");
    }
    assert!(panel::Session::from_variant(&1u32.to_variant()).is_err());
}

#[test]
fn session_editing() {
    let session = panel::Session::new();
    let items: Vec<_> = (0..3).map(|_| panel::SessionItem::new()).collect();
    session.append(&items[1]);
    session.prepend(&items[0]);
    session.insert(99, &items[2]);
    assert_eq!(session.item(0).as_ref(), Some(&items[0]));
    assert_eq!(session.item(2).as_ref(), Some(&items[2]));
    session.remove(&items[1]);
    session.remove_at(0);
    assert_eq!(session.n_items(), 1);
    assert_eq!(session.item(1), None);
}

fn menu(ids: &[(&str, Option<(&str, &str)>)]) -> gio::Menu {
    let menu = gio::Menu::new();
    for (id, constraint) in ids {
        let item = gio::MenuItem::new(Some(id), None);
        item.set_attribute_value("id", Some(&id.to_variant()));
        if let Some((name, target)) = constraint {
            item.set_attribute_value(name, Some(&target.to_variant()));
        }
        menu.append_item(&item);
    }
    menu
}

fn labels(menu: &gio::Menu) -> Vec<String> {
    (0..menu.n_items())
        .map(|i| {
            menu.item_attribute_value(i, "label", None)
                .unwrap()
                .get()
                .unwrap()
        })
        .collect()
}

#[test]
fn menu_merging_and_ordering() {
    let manager = panel::MenuManager::new();
    let first = manager.merge("file", &menu(&[("open", None), ("quit", None)]));
    let second = manager.merge(
        "file",
        &menu(&[
            ("save", Some(("before", "quit"))),
            ("new", Some(("before", "open"))),
            ("recent", Some(("after", "open"))),
            // Already present.
            ("quit", None),
        ]),
    );
    assert_ne!(first, second);
    let file = manager.menu_by_id("file");
    // The order produced by the C library for the same input: constraints
    // only ensure relative order, not adjacency.
    assert_eq!(labels(&file), ["new", "open", "save", "quit", "recent"]);

    let (found, position) = manager.find_item_by_id("recent").unwrap();
    assert_eq!((found, position), (file.clone(), 4));
    manager.set_attribute_string(&file, 4, "label", "Recent");
    assert_eq!(labels(&file)[4], "Recent");

    manager.remove(second);
    assert_eq!(labels(&file), ["open", "quit"]);
    assert_eq!(manager.menu_ids(), ["file"]);
}

#[test]
fn contradicting_menu_constraints_terminate() {
    let manager = panel::MenuManager::new();
    manager.merge(
        "loop",
        &menu(&[("a", Some(("after", "b"))), ("b", Some(("after", "a")))]),
    );
    assert_eq!(manager.menu_by_id("loop").n_items(), 2);
}

/// Compiles the test schema and points GSettings at it.
fn init_settings() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("schemas");
        std::fs::create_dir_all(&target).unwrap();
        let status = std::process::Command::new("glib-compile-schemas")
            .arg("--strict")
            .arg("--targetdir")
            .arg(&target)
            .arg(&source)
            .status()
            .expect("glib-compile-schemas is required");
        assert!(status.success());
        // Set before any test touches GSettings; every test using it calls
        // this function first and `Once` blocks concurrent callers.
        std::env::set_var("GSETTINGS_SCHEMA_DIR", &target);
        std::env::set_var("GSETTINGS_BACKEND", "memory");
    });
}

const SCHEMA: &str = "org.gnome.libpanel.test.editor";
const PREFIX: &str = "org.gnome.libpanel.test.";
const ROOT: &str = "/org/gnome/libpanel/test/";

fn new_settings(identifier: &str) -> panel::Settings {
    init_settings();
    panel::Settings::new_relocatable(Some(identifier), SCHEMA, PREFIX, ROOT, None).unwrap()
}

#[test]
fn schema_paths() {
    init_settings();
    let resolve = |identifier, suffix| {
        panel::Settings::resolve_schema_path(PREFIX, SCHEMA, identifier, ROOT, suffix).unwrap()
    };
    assert_eq!(resolve(None, None), "/org/gnome/libpanel/test/editor/");
    assert_eq!(
        resolve(Some("project"), Some("extra")),
        "/org/gnome/libpanel/test/project/editor/extra/"
    );
    assert!(panel::Settings::new_relocatable(None, SCHEMA, "com.other.", ROOT, None).is_err());
}

/// One test, since the memory backend is shared between all settings.
#[test]
fn layered_settings() {
    let context = glib::MainContext::new();
    context
        .with_thread_default(|| {
            let flush = || while context.iteration(false) {};
            let settings = new_settings("layered");
            assert_eq!(settings.int("width"), 80);
            assert_eq!(settings.user_value("width"), None);

            let changed = Rc::new(RefCell::new(Vec::new()));
            let log = changed.clone();
            settings.connect_changed(None, move |_, key| log.borrow_mut().push(key.to_owned()));

            // The application layer applies until the project layer is set.
            let app = gio::Settings::with_path(SCHEMA, "/org/gnome/libpanel/test/editor/");
            app.set_int("width", 100).unwrap();
            flush();
            assert_eq!(settings.int("width"), 100);
            assert!(changed.borrow().iter().any(|k| k == "width"));

            settings.set("width", 120).unwrap();
            assert_eq!(settings.int("width"), 120);
            assert_eq!(app.int("width"), 100);

            // Actions.
            assert!(settings.has_action("wrap"));
            assert_eq!(settings.action_parameter_type("wrap"), None);
            settings.activate_action("wrap", None);
            assert!(settings.boolean("wrap"));
            settings.activate_action("width", Some(&90i32.to_variant()));
            assert_eq!(settings.int("width"), 90);
            // Out of range.
            settings.change_action_state("width", &9999i32.to_variant());
            assert_eq!(settings.int("width"), 90);

            // Bindings work in both directions.
            let probe: probe::Probe = glib::Object::new();
            settings.bind("width", &probe, "limit", gio::SettingsBindFlags::DEFAULT);
            flush();
            assert_eq!(probe.limit(), 90);
            probe.set_limit(110);
            flush();
            assert_eq!(settings.int("width"), 110);
            settings.set("width", 130).unwrap();
            flush();
            assert_eq!(probe.limit(), 130);

            settings.unbind(&probe, "limit");
            probe.set_limit(40);
            flush();
            assert_eq!(settings.int("width"), 130);

            // Plain GSettings as actions.
            let group = panel::GSettingsActionGroup::new(&app);
            assert!(group.list_actions().iter().any(|a| a == "theme"));
            group.activate_action("theme", Some(&"dark".to_variant()));
            assert_eq!(app.string("theme"), "dark");
            group.activate_action("wrap", None);
            assert!(app.boolean("wrap"));
        })
        .unwrap();
}

mod probe {
    use gtk::glib;
    use gtk::glib::prelude::*;
    use gtk::subclass::prelude::*;
    use std::cell::Cell;

    mod imp {
        use super::*;

        #[derive(Default, glib::Properties)]
        #[properties(wrapper_type = super::Probe)]
        pub struct Probe {
            #[property(get, set)]
            pub limit: Cell<i32>,
        }

        #[glib::object_subclass]
        impl ObjectSubclass for Probe {
            const NAME: &'static str = "TestProbe";
            type Type = super::Probe;
        }

        #[glib::derived_properties]
        impl ObjectImpl for Probe {}
    }

    glib::wrapper! {
        pub struct Probe(ObjectSubclass<imp::Probe>);
    }
}

#[test]
fn action_muxer_prefixes_groups() {
    let muxer = panel::ActionMuxer::new();
    let group = gio::SimpleActionGroup::new();
    group.add_action(&gio::SimpleAction::new("run", None));

    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    muxer.connect_action_added(None, move |_, name| {
        log.borrow_mut().push(format!("+{name}"))
    });
    let log = events.clone();
    muxer.connect_action_removed(None, move |_, name| {
        log.borrow_mut().push(format!("-{name}"))
    });

    muxer.insert_action_group("app", Some(group.upcast_ref()));
    group.add_action(&gio::SimpleAction::new("stop", None));
    assert!(muxer.has_action("app.run"));
    assert!(muxer.has_action("app.stop"));
    assert_eq!(muxer.list_groups(), ["app"]);
    assert!(muxer.action_group("app").is_some());

    muxer.remove_action_group("app");
    assert!(!muxer.has_action("app.run"));
    group.add_action(&gio::SimpleAction::new("later", None));
    let mut seen = events.borrow().clone();
    seen.sort();
    assert_eq!(seen, ["+app.run", "+app.stop", "-app.run", "-app.stop"]);
}
