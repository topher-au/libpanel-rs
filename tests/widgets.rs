//! Behaviour of the widgets. Needs a display; run with `xvfb-run` if there is
//! none.

mod common;

use adw::prelude::*;
use common::{document, flush, page, present};
use gtk::{gio, glib};
use panel::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[gtk::test]
fn init_is_idempotent_and_registers_resources() {
    panel::init();
    panel::init();
    gio::resources_lookup_data(
        "/org/gnome/libpanel/stylesheet.css",
        gio::ResourceLookupFlags::NONE,
    )
    .expect("stylesheet registered");
    let display = gtk::gdk::Display::default().unwrap();
    assert!(gtk::IconTheme::for_display(&display).has_icon("panel-modified-symbolic"));
}

#[gtk::test]
fn widget_properties() {
    panel::init();
    let widget = panel::Widget::new();
    assert_eq!(widget.kind(), panel::WIDGET_KIND_UNKNOWN);
    assert!(widget.reorderable());
    assert!(!widget.can_maximize());

    widget.set_icon_name(Some("folder-symbolic"));
    let icon = widget.icon().and_downcast::<gio::ThemedIcon>().unwrap();
    assert_eq!(icon.names()[0], "folder-symbolic");

    widget.set_icon(Some(&gio::ThemedIcon::new("document-new-symbolic")));
    assert_eq!(widget.icon_name().as_deref(), Some("document-new-symbolic"));

    let label = gtk::Label::new(None);
    widget.set_child(Some(&label));
    assert_eq!(label.parent().as_ref(), Some(widget.upcast_ref()));
    widget.set_child(gtk::Widget::NONE);
    assert!(label.parent().is_none());

    let changes = Rc::new(Cell::new(0));
    let count = changes.clone();
    widget.connect_busy_notify(move |_| count.set(count.get() + 1));
    widget.mark_busy();
    widget.mark_busy();
    widget.unmark_busy();
    assert!(widget.busy());
    widget.unmark_busy();
    assert!(!widget.busy());
    assert_eq!(changes.get(), 2);
}

#[gtk::test]
fn position_serialization() {
    let position = panel::Position::new();
    assert!(position.is_indeterminate());
    position.set_area(panel::Area::Bottom);
    position.set_column(2);
    position.set_row(0);
    assert!(!position.is_indeterminate());

    let variant = position.to_variant();
    assert_eq!(variant.type_().as_str(), "a{sv}");
    let copy = panel::Position::from_variant(&variant);
    assert!(copy.equal(&position));
    assert!(!copy.depth_set());
}

#[gtk::test]
fn frame_pages() {
    panel::init();
    let frame = panel::Frame::new();
    assert!(frame.empty());

    let (a, b, c) = (page("a"), page("b"), page("c"));
    frame.add(&a);
    frame.add(&c);
    frame.add_before(&b, Some(&c));
    assert!(!frame.empty());
    assert_eq!(frame.n_pages(), 3);
    assert_eq!(frame.page(1).as_ref(), Some(&b));
    assert_eq!(frame.page(3), None);

    frame.set_visible_child(Some(&b));
    assert_eq!(frame.visible_child().as_ref(), Some(&b));

    // Removing another page keeps the visible one.
    frame.remove(&a);
    assert_eq!(frame.visible_child().as_ref(), Some(&b));
    assert_eq!(frame.n_pages(), 2);

    frame.remove(&b);
    frame.remove(&c);
    assert!(frame.empty());
}

#[gtk::test]
fn frame_binds_page_properties() {
    panel::init();
    let frame = panel::Frame::new();
    let widget = page("before");
    frame.add(&widget);
    let tab = frame
        .pages()
        .item(0)
        .and_downcast::<adw::TabPage>()
        .unwrap();

    widget.set_title(Some("after"));
    widget.set_modified(true);
    widget.mark_busy();
    assert_eq!(tab.title(), "after");
    assert!(tab.indicator_icon().is_some());
    assert!(tab.is_loading());
}

/// A frame holding one page with an icon, and its switcher button.
fn switcher_button() -> (panel::Widget, panel::FrameSwitcher, gtk::ToggleButton) {
    panel::init();
    let frame = panel::Frame::new();
    let page = common::page("Terminal");
    page.set_icon_name(Some("utilities-terminal-symbolic"));
    frame.add(&page);
    let switcher = frame
        .header()
        .and_downcast::<panel::FrameSwitcher>()
        .expect("default header");
    let button = switcher
        .first_child()
        .and_downcast::<gtk::ToggleButton>()
        .expect("button");
    (page, switcher, button)
}

/// The image and label inside a switcher button.
fn parts(button: &gtk::ToggleButton) -> (Option<gtk::Image>, Option<gtk::Label>) {
    let child = button.child().expect("button child");
    let parts = if child.is::<gtk::Image>() || child.is::<gtk::Label>() {
        vec![child]
    } else {
        std::iter::successors(child.first_child(), |w| w.next_sibling()).collect()
    };
    (
        parts.iter().find_map(|w| w.clone().downcast().ok()),
        parts.iter().find_map(|w| w.clone().downcast().ok()),
    )
}

/// Whether there is an image, and the text of the label.
fn contents(button: &gtk::ToggleButton) -> (bool, Option<String>) {
    let (image, label) = parts(button);
    (image.is_some(), label.map(|label| label.label().into()))
}

#[gtk::test]
fn frame_switcher_title_display() {
    use panel::TitleDisplay;

    let (page, switcher, button) = switcher_button();
    let title = || Some("Terminal".to_string());
    assert_eq!(switcher.title_display(), TitleDisplay::Icon);
    assert_eq!(switcher.title_overflow(), panel::TitleOverflow::Full);

    for (display, expected, class) in [
        (TitleDisplay::Title, (false, title()), "text-button"),
        (
            TitleDisplay::IconAndTitle,
            (true, title()),
            "image-text-button",
        ),
        (TitleDisplay::Icon, (true, None), "image-button"),
    ] {
        switcher.set_title_display(display);
        assert_eq!(contents(&button), expected, "{display:?}");
        assert!(button.has_css_class(class), "{display:?}");
    }

    switcher.set_title_display(TitleDisplay::IconAndTitle);
    page.set_title(Some("Shell"));
    assert_eq!(contents(&button), (true, Some("Shell".into())));

    page.set_icon_name(None::<&str>);
    for display in [TitleDisplay::Icon, TitleDisplay::IconAndTitle] {
        switcher.set_title_display(display);
        assert_eq!(contents(&button), (false, Some("Shell".into())));
    }

    page.set_icon_name(Some("utilities-terminal-symbolic"));
    page.set_title(None::<&str>);
    switcher.set_title_display(TitleDisplay::Title);
    assert_eq!(contents(&button), (true, None));
}

#[gtk::test]
fn frame_switcher_title_overflow() {
    use gtk::pango::EllipsizeMode;
    use panel::{TitleDisplay, TitleOverflow};

    let (page, switcher, button) = switcher_button();
    page.set_title(Some("A rather long page title"));
    let min_width = || {
        let child = button.child().expect("button child");
        child.measure(gtk::Orientation::Horizontal, -1).0
    };
    let natural_width = || {
        let child = button.child().expect("button child");
        child.measure(gtk::Orientation::Horizontal, -1).1
    };

    for display in [TitleDisplay::Title, TitleDisplay::IconAndTitle] {
        switcher.set_title_display(display);

        switcher.set_title_overflow(TitleOverflow::Full);
        let (_, label) = parts(&button);
        assert_eq!(label.expect("label").ellipsize(), EllipsizeMode::None);
        assert_eq!(min_width(), natural_width());

        switcher.set_title_overflow(TitleOverflow::Ellipsize);
        let (_, label) = parts(&button);
        assert_eq!(label.expect("label").ellipsize(), EllipsizeMode::End);
        assert!(min_width() < natural_width());

        switcher.set_title_overflow(TitleOverflow::IconOnly);
        let child = button.child().expect("button child");
        let (image, label) = parts(&button);
        let (image, label) = (image.expect("image"), label.expect("label"));
        let (min, natural) = (min_width(), natural_width());
        assert!(min < natural);
        for (width, fits) in [(natural, true), (natural - 1, false), (natural, true)] {
            child.allocate(width, 32, -1, None);
            assert_eq!(label.is_child_visible(), fits, "{display:?} at {width}");
            let keeps_icon = display == TitleDisplay::IconAndTitle;
            assert_eq!(image.is_child_visible(), !fits || keeps_icon);
        }
    }

    // Without an icon to fall back to, the title is ellipsized.
    page.set_icon_name(None::<&str>);
    let (_, label) = parts(&button);
    assert_eq!(label.expect("label").ellipsize(), EllipsizeMode::End);
}

#[gtk::test]
fn closing_a_clean_page() {
    panel::init();
    let frame = panel::Frame::new();
    let widget = page("page");
    frame.add(&widget);

    let closed = Rc::new(Cell::new(false));
    let flag = closed.clone();
    frame.connect_page_closed(move |_, _| flag.set(true));
    widget.close();
    assert!(closed.get());
    assert!(frame.empty());
}

#[gtk::test]
fn closing_a_modified_page_asks_first() {
    panel::init();
    let frame = panel::Frame::new();
    let widget = page("page");
    widget.set_save_delegate(Some(&panel::SaveDelegate::new()));
    widget.set_modified(true);
    frame.add(&widget);
    let window = present(&frame);

    widget.close();
    flush();
    assert_eq!(frame.n_pages(), 1);

    // Discarding through force_close skips the question.
    widget.force_close();
    assert!(frame.empty());
    window.destroy();
}

#[gtk::test]
fn dock_areas() {
    panel::init();
    let builder = gtk::Builder::new();
    // The UI file of the upstream test suite, without its signal handlers.
    let ui = include_str!("data/test-dock.ui")
        .lines()
        .filter(|line| !line.contains("<signal "))
        .collect::<Vec<_>>()
        .join("\n");
    builder
        .add_from_string(&ui)
        .expect("upstream UI file loads");
    let dock: panel::Dock = builder.object("dock").unwrap();
    let grid: panel::Grid = builder.object("grid").unwrap();

    for area in [
        panel::Area::Start,
        panel::Area::End,
        panel::Area::Top,
        panel::Area::Bottom,
    ] {
        assert!(dock.can_reveal_area(area), "{area:?}");
        assert!(dock.reveals_area(area), "{area:?}");
        assert!(dock.has_css_class(&format!("{}-revealed", area.as_str())));
    }

    let mut titles = Vec::new();
    dock.foreach_frame(|frame| {
        for i in 0..frame.n_pages() {
            titles.push(frame.page(i).unwrap().title().unwrap());
        }
    });
    titles.sort();
    assert_eq!(titles, ["Bottom", "End", "End Two", "Start", "Top"]);

    dock.set_reveal_start(false);
    assert!(!dock.reveal_start());
    assert!(!dock.has_css_class("start-revealed"));
    dock.set_start_width(321);
    assert_eq!(dock.start_width(), 321);

    let document = document("doc");
    grid.add(&document);
    let position = document.position().unwrap();
    assert_eq!(position.area(), panel::Area::Center);
    assert_eq!(
        (position.column(), position.row(), position.depth()),
        (0, 0, 0)
    );
}

#[gtk::test]
fn removing_the_last_page_hides_the_area() {
    panel::init();
    let builder = gtk::Builder::from_string(
        r#"<interface>
             <object class="PanelDock" id="dock">
               <property name="reveal-start">true</property>
               <child type="start">
                 <object class="PanelWidget" id="widget"/>
               </child>
             </object>
           </interface>"#,
    );
    let dock: panel::Dock = builder.object("dock").unwrap();
    let widget: panel::Widget = builder.object("widget").unwrap();
    assert!(dock.can_reveal_start());

    let frame = widget
        .ancestor(panel::Frame::static_type())
        .and_downcast::<panel::Frame>()
        .unwrap();
    frame.remove(&widget);
    assert!(!dock.can_reveal_start());
    assert!(!dock.has_css_class("start-revealed"));
}

#[gtk::test]
fn raise_reveals_the_area() {
    panel::init();
    let builder = gtk::Builder::from_string(
        r#"<interface>
             <object class="PanelDock" id="dock">
               <child type="bottom">
                 <object class="PanelWidget" id="widget"/>
               </child>
             </object>
           </interface>"#,
    );
    let dock: panel::Dock = builder.object("dock").unwrap();
    let widget: panel::Widget = builder.object("widget").unwrap();
    assert!(!dock.has_css_class("bottom-revealed"));
    widget.raise();
    assert!(dock.reveal_bottom());
    assert!(dock.has_css_class("bottom-revealed"));
}

#[gtk::test]
fn maximize_and_restore() {
    panel::init();
    let workspace = panel::DocumentWorkspace::new();

    let widget = document("doc");
    widget.set_can_maximize(true);
    workspace.add_widget(&widget, None);
    let frame = widget
        .ancestor(panel::Frame::static_type())
        .and_downcast::<panel::Frame>()
        .unwrap();

    widget.maximize();
    assert!(widget.has_css_class("maximized"));
    assert!(frame.empty());

    widget.unmaximize();
    assert!(!widget.has_css_class("maximized"));
    assert_eq!(frame.visible_child().as_ref(), Some(&widget));
    workspace.destroy();
}

#[gtk::test]
fn maximizing_a_modified_page_does_not_prompt() {
    panel::init();
    let workspace = panel::DocumentWorkspace::new();
    let widget = document("doc");
    widget.set_can_maximize(true);
    widget.set_save_delegate(Some(&panel::SaveDelegate::new()));
    widget.set_modified(true);
    workspace.add_widget(&widget, None);

    widget.maximize();
    assert!(widget.has_css_class("maximized"));
    widget.unmaximize();
    assert!(!widget.has_css_class("maximized"));
    assert!(widget.ancestor(panel::Frame::static_type()).is_some());
    workspace.destroy();
}

#[gtk::test]
fn grid_columns_and_moves() {
    panel::init();
    let workspace = panel::DocumentWorkspace::new();
    let grid = workspace.grid();
    let (a, b) = (document("a"), document("b"));
    grid.add(&a);
    grid.add(&b);
    assert_eq!(grid.n_columns(), 1);

    let frame_of = |w: &panel::Widget| {
        w.ancestor(panel::Frame::static_type())
            .and_downcast::<panel::Frame>()
            .unwrap()
    };
    let first = frame_of(&a);
    assert!(!first.closeable());
    first.set_visible_child(Some(&b));

    // Move right into a new column.
    WidgetExt::activate_action(&first, "page.move-right", None).unwrap();
    assert_eq!(grid.n_columns(), 2);
    assert_eq!(b.position().unwrap().column(), 1);
    assert!(frame_of(&a).closeable());

    // Move down into a new row.
    let second = frame_of(&b);
    grid.column(1).row(0);
    WidgetExt::activate_action(&second, "page.move-down", None).unwrap();
    assert_eq!(b.position().unwrap().row(), 1);
    assert_eq!(grid.column(1).n_rows(), 2);

    // Moving left from the first column prepends one.
    WidgetExt::activate_action(&first, "page.move-left", None).unwrap();
    assert_eq!(grid.n_columns(), 3);
    assert_eq!(a.position().unwrap().column(), 0);
    assert_eq!(b.position().unwrap().column(), 2);
    workspace.destroy();
}

#[gtk::test]
fn document_workspace_positions() {
    panel::init();
    let workspace = panel::DocumentWorkspace::new();

    let position = panel::Position::new();
    position.set_area(panel::Area::End);
    position.set_depth(5);
    let late = page("late");
    assert!(workspace.add_widget(&late, Some(&position)));

    position.set_depth(1);
    let early = page("early");
    assert!(workspace.add_widget(&early, Some(&position)));

    let found = early.position().unwrap();
    assert_eq!(found.area(), panel::Area::End);
    assert_eq!(found.depth(), 0);
    assert_eq!(late.position().unwrap().depth(), 1);
    assert!(workspace.dock().can_reveal_end());

    // Documents go to empty frames first.
    let doc = document("doc");
    assert!(workspace.add_widget(&doc, None));
    assert_eq!(doc.position().unwrap().area(), panel::Area::Center);
    workspace.destroy();
}

#[gtk::test]
fn create_frame_handlers_take_precedence() {
    panel::init();
    let workspace = panel::DocumentWorkspace::new();
    let created = Rc::new(RefCell::new(Vec::new()));
    let log = created.clone();
    workspace.connect_create_frame(move |_, position| {
        log.borrow_mut().push(position.area());
        let frame = panel::Frame::new();
        frame.set_header(Some(&panel::FrameHeaderBar::new()));
        frame
    });
    workspace.add_widget(&document("doc"), None);
    assert_eq!(*created.borrow(), [panel::Area::Center]);
    workspace.destroy();
}

#[gtk::test]
fn paned_children() {
    panel::init();
    let paned = panel::Paned::new();
    let labels: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|t| gtk::Label::new(Some(t)))
        .collect();
    paned.append(&labels[1]);
    paned.prepend(&labels[0]);
    paned.append(&labels[3]);
    paned.insert_after(&labels[2], Some(&labels[1]));

    let order = |paned: &panel::Paned| {
        (0..paned.n_children())
            .map(|i| {
                paned
                    .nth_child(i)
                    .and_downcast::<gtk::Label>()
                    .unwrap()
                    .label()
                    .to_string()
            })
            .collect::<String>()
    };
    assert_eq!(order(&paned), "abcd");
    paned.insert(2, &gtk::Label::new(Some("x")));
    assert_eq!(order(&paned), "abxcd");
    paned.remove(&labels[0]);
    assert_eq!(order(&paned), "bxcd");
}

#[gtk::test]
fn statusbar_order() {
    panel::init();
    let bar = panel::Statusbar::new();
    let label = |text: &str| gtk::Label::new(Some(text));
    bar.add_prefix(10, &label("b"));
    bar.add_prefix(0, &label("a"));
    bar.add_suffix(0, &label("z"));
    let y = label("y");
    bar.add_suffix(10, &y);

    let visible = |bar: &panel::Statusbar| {
        let mut out = String::new();
        let mut child = bar.first_child();
        while let Some(widget) = child {
            let text = widget.downcast_ref::<gtk::Label>().unwrap().label();
            if text.is_empty() {
                out.push('|');
            } else {
                out.push_str(&text);
            }
            child = widget.next_sibling();
        }
        out
    };
    assert_eq!(visible(&bar), "ab|yz");

    // The spacer hides while an item expands.
    let spacer = bar
        .first_child()
        .unwrap()
        .next_sibling()
        .unwrap()
        .next_sibling()
        .unwrap();
    assert!(spacer.is_visible());
    let wide = label("w");
    wide.set_hexpand(true);
    bar.add_prefix(20, &wide);
    assert!(!spacer.is_visible());
    wide.set_visible(false);
    assert!(spacer.is_visible());

    bar.remove(&y);
    assert!(y.parent().is_none());
}

#[gtk::test]
fn toggle_button_follows_dock() {
    panel::init();
    let workspace = panel::DocumentWorkspace::new();
    let dock = workspace.dock();
    let button = panel::ToggleButton::new(Some(&dock), panel::Area::Bottom);
    assert_eq!(button.area(), panel::Area::Bottom);
    assert_eq!(button.dock().as_ref(), Some(&dock));

    let position = panel::Position::new();
    position.set_area(panel::Area::Bottom);
    workspace.add_widget(&page("terminal"), Some(&position));

    let inner = button
        .first_child()
        .and_downcast::<gtk::Revealer>()
        .unwrap()
        .child()
        .and_downcast::<gtk::ToggleButton>()
        .unwrap();
    inner.set_active(true);
    assert!(dock.reveal_bottom());
    dock.set_reveal_bottom(false);
    assert!(!inner.is_active());
    workspace.destroy();
}

mod actions {
    use super::*;
    use gtk::subclass::prelude::*;
    use panel::subclass_prelude::*;

    mod imp {
        use super::*;

        #[derive(Default, glib::Properties)]
        #[properties(wrapper_type = super::ActionPage)]
        pub struct ActionPage {
            #[property(get, set)]
            pub wrap: Cell<bool>,
            pub activations: RefCell<Vec<String>>,
        }

        #[glib::object_subclass]
        impl ObjectSubclass for ActionPage {
            const NAME: &'static str = "TestActionPage";
            type Type = super::ActionPage;
            type ParentType = panel::Widget;

            fn class_init(class: &mut Self::Class) {
                class.install_panel_action("greet", Some("s"), |page, _, parameter| {
                    let name = parameter.unwrap().get::<String>().unwrap();
                    page.imp().activations.borrow_mut().push(name);
                });
                class.install_panel_property_action("wrap", "wrap");
            }
        }

        #[glib::derived_properties]
        impl ObjectImpl for ActionPage {}
        impl WidgetImpl for ActionPage {}
        impl PanelWidgetImpl for ActionPage {}
    }

    glib::wrapper! {
        pub struct ActionPage(ObjectSubclass<imp::ActionPage>)
            @extends panel::Widget, gtk::Widget,
            @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
    }

    #[gtk::test]
    fn frame_reaches_page_actions() {
        panel::init();
        let frame = panel::Frame::new();
        let widget: ActionPage = glib::Object::new();
        let group = gio::SimpleActionGroup::new();
        let hits = Rc::new(Cell::new(0));
        let action = gio::SimpleAction::new("extra", None);
        let count = hits.clone();
        action.connect_activate(move |_, _| count.set(count.get() + 1));
        group.add_action(&action);

        frame.add(&widget);
        // Inserted after the page is already visible.
        widget.insert_page_action_group("custom", Some(&group));

        let activate = |name: &str, parameter: Option<&glib::Variant>| {
            WidgetExt::activate_action(&frame, name, parameter)
        };
        activate("page.greet", Some(&"world".to_variant())).unwrap();
        assert_eq!(*widget.imp().activations.borrow(), ["world"]);

        activate("page.wrap", None).unwrap();
        assert!(widget.wrap());

        activate("page.custom.extra", None).unwrap();
        assert_eq!(hits.get(), 1);

        // Enabled state reaches actionable widgets in the header.
        let header = panel::FrameHeaderBar::new();
        let button = gtk::Button::new();
        button.set_action_name(Some("page.greet"));
        button.set_action_target_value(Some(&"button".to_variant()));
        header.add_suffix(0, &button);
        frame.set_header(Some(&header));
        let window = present(&frame);
        assert!(button.is_sensitive());
        widget.panel_action_set_enabled("greet", false);
        assert!(!button.is_sensitive());
        widget.panel_action_set_enabled("greet", true);
        button.emit_clicked();
        flush();
        assert_eq!(widget.imp().activations.borrow().len(), 2);
        window.destroy();
    }
}

#[gtk::test]
fn save_delegate_signals() {
    let context = glib::MainContext::default();
    let delegate = panel::SaveDelegate::new();

    let error = context
        .block_on(delegate.save_future(None))
        .expect_err("saving is not supported by default");
    assert!(error.matches(gio::IOErrorEnum::NotSupported));

    delegate.connect_save(|delegate, task| {
        delegate.set_progress(1.0);
        task.return_result(Ok(()));
        true
    });
    delegate.set_progress(0.5);
    context.block_on(delegate.save_future(None)).unwrap();
    assert_eq!(delegate.progress(), 1.0);
}

/// Clicks the button of a dialog, as a user would.
fn respond(dialog: &panel::ChangesDialog, label: &str) {
    fn find(widget: &gtk::Widget, label: &str) -> Option<gtk::Button> {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.label().as_deref() == Some(label)
                || button
                    .child()
                    .and_downcast::<gtk::Label>()
                    .is_some_and(|l| l.label() == label)
            {
                return Some(button.clone());
            }
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            if let Some(button) = find(&current, label) {
                return Some(button);
            }
            child = current.next_sibling();
        }
        None
    }
    flush();
    find(dialog.upcast_ref(), label)
        .unwrap_or_else(|| panic!("no button labelled {label}"))
        .emit_clicked();
}

#[gtk::test]
fn changes_dialog_saves_selected() {
    panel::init();
    let context = glib::MainContext::default();

    // Nothing to ask about.
    let dialog = panel::ChangesDialog::new();
    context.block_on(dialog.run_future(None)).unwrap();

    let delegate = panel::SaveDelegate::new();
    delegate.set_title(Some("A & B"));
    let saved = Rc::new(Cell::new(false));
    let flag = saved.clone();
    delegate.connect_save(move |_, task| {
        flag.set(true);
        task.return_result(Ok(()));
        true
    });
    let closed = Rc::new(Cell::new(false));
    let flag = closed.clone();
    delegate.connect_close(move |_| flag.set(true));

    let window = present(&gtk::Label::new(None));
    let dialog = panel::ChangesDialog::new();
    dialog.set_close_after_save(true);
    dialog.add_delegate(&delegate);
    assert_eq!(
        dialog.heading().as_deref(),
        Some("Save or Discard Changes?")
    );
    let future = dialog.run_future(Some(window.upcast_ref()));
    respond(&dialog, "_Save");
    context.block_on(future).unwrap();
    assert!(saved.get());
    assert!(closed.get());

    // Cancelling reports an error.
    let dialog = panel::ChangesDialog::new();
    dialog.add_delegate(&delegate);
    let future = dialog.run_future(Some(window.upcast_ref()));
    respond(&dialog, "_Cancel");
    let error = context.block_on(future).unwrap_err();
    assert!(error.matches(gio::IOErrorEnum::Cancelled));
    window.destroy();
}

#[gtk::test]
fn dismissing_a_dialog_cancels() {
    panel::init();
    let context = glib::MainContext::default();
    let window = present(&gtk::Label::new(None));
    let delegate = panel::SaveDelegate::new();
    delegate.set_title(Some("draft"));
    delegate.set_is_draft(true);

    let dialog = panel::ChangesDialog::new();
    dialog.add_delegate(&delegate);
    assert_eq!(dialog.heading().as_deref(), Some("Save or Discard Draft?"));
    let future = dialog.run_future(Some(window.upcast_ref()));
    // What pressing Escape does.
    dialog.close();
    let error = context.block_on(future).unwrap_err();
    assert!(error.matches(gio::IOErrorEnum::Cancelled));
    window.destroy();
}

#[gtk::test]
fn failed_saves_are_reported() {
    panel::init();
    let context = glib::MainContext::default();
    let window = present(&gtk::Label::new(None));
    let delegate = panel::SaveDelegate::new();
    delegate.set_title(Some("file"));

    let dialog = panel::ChangesDialog::new();
    dialog.add_delegate(&delegate);
    let future = dialog.run_future(Some(window.upcast_ref()));
    respond(&dialog, "_Save");
    let error = context.block_on(future).unwrap_err();
    assert!(error.matches(gio::IOErrorEnum::NotSupported));
    window.destroy();
}

#[gtk::test]
fn saving_on_close_closes_the_page() {
    panel::init();
    let workspace = panel::DocumentWorkspace::new();
    workspace.present();
    let widget = document("doc");
    let delegate = panel::SaveDelegate::new();
    delegate.set_title(Some("doc"));
    delegate.connect_save(|_, task| {
        task.return_result(Ok(()));
        true
    });
    let weak = widget.downgrade();
    delegate.connect_close(move |_| {
        if let Some(widget) = weak.upgrade() {
            widget.force_close();
        }
    });
    widget.set_save_delegate(Some(&delegate));
    widget.set_modified(true);
    workspace.add_widget(&widget, None);
    flush();

    widget.close();
    flush();
    let dialog = workspace
        .visible_dialog()
        .and_downcast::<panel::ChangesDialog>()
        .expect("a dialog asks about the changes");
    respond(&dialog, "_Save");
    flush();
    assert!(widget.parent().is_none() || widget.position().is_none());
    workspace.destroy();
}

#[gtk::test]
fn workbench_actions_and_lookup() {
    panel::init();
    let app = gtk::Application::builder()
        .application_id("org.gnome.libpanel.RustTest")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.set_default();
    app.register(gio::Cancellable::NONE).unwrap();

    let workbench = panel::Workbench::new();
    let workspace = panel::DocumentWorkspace::new();
    workspace.set_id(Some("main"));
    workbench.add_workspace(&workspace);
    assert_eq!(workspace.workbench().as_ref(), Some(&workbench));
    let statusbar = workspace.statusbar();
    assert_eq!(
        panel::Workbench::find_from_widget(&statusbar).as_ref(),
        Some(&workbench)
    );
    assert_eq!(
        panel::Workspace::find_from_widget(&statusbar).as_ref(),
        Some(workspace.upcast_ref())
    );
    assert!(workbench
        .find_workspace_typed::<panel::DocumentWorkspace>()
        .is_some());

    workbench.remove_workspace(&workspace);
    assert!(workspace.workbench().is_none());
    workspace.destroy();
}
