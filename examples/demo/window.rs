use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use panel::prelude::*;
use std::cell::Cell;

use crate::page::ExamplePage;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "example-window.ui")]
    pub struct ExampleWindow {
        #[template_child]
        pub dock: TemplateChild<panel::Dock>,
        #[template_child]
        pub grid: TemplateChild<panel::Grid>,
        #[template_child]
        pub page_menu: TemplateChild<gio::MenuModel>,
        #[template_child]
        pub language: TemplateChild<gtk::DropDown>,
        #[template_child]
        pub frame_header_bar: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub primary_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub theme_selector: TemplateChild<panel::ThemeSelector>,
        pub documents: Cell<u32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ExampleWindow {
        const NAME: &'static str = "ExampleWindow";
        type Type = super::ExampleWindow;
        type ParentType = adw::ApplicationWindow;

        fn class_init(class: &mut Self::Class) {
            panel::init();
            class.bind_template();
            class.install_action("document.new", None, |window, _, _| window.add_document());
            class.install_action("project.build", None, |_, _, _| {});
            class.add_binding_action(gdk::Key::n, gdk::ModifierType::CONTROL_MASK, "document.new");
            class.add_binding_action(gdk::Key::F9, gdk::ModifierType::empty(), "win.reveal-start");
            class.add_binding_action(
                gdk::Key::F9,
                gdk::ModifierType::CONTROL_MASK,
                "win.reveal-bottom",
            );
            class.add_binding_action(
                gdk::Key::F9,
                gdk::ModifierType::SHIFT_MASK,
                "win.reveal-end",
            );
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for ExampleWindow {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            let weak = obj.downgrade();
            self.grid.connect_create_frame(move |_| {
                weak.upgrade()
                    .map(|window| window.create_frame())
                    .unwrap_or_default()
            });

            self.add_actions();

            if let Some(popover) = self
                .primary_button
                .popover()
                .and_downcast::<gtk::PopoverMenu>()
            {
                popover.add_child(&*self.theme_selector, "theme");
            }
            let mut child = self.language.first_child();
            while let Some(widget) = child {
                if let Some(popover) = widget.downcast_ref::<gtk::Popover>() {
                    popover.set_position(gtk::PositionType::Top);
                }
                child = widget.next_sibling();
            }

            // Create the first frame.
            self.grid.column(0).row(0);
        }
    }

    impl WidgetImpl for ExampleWindow {}
    impl WindowImpl for ExampleWindow {}
    impl ApplicationWindowImpl for ExampleWindow {}
    impl AdwApplicationWindowImpl for ExampleWindow {}

    impl ExampleWindow {
        fn add_actions(&self) {
            let obj = self.obj();
            let theme = gio::ActionEntry::builder("theme")
                .parameter_type(Some(glib::VariantTy::STRING))
                .state("default".to_variant())
                .activate(|_: &super::ExampleWindow, action, parameter| {
                    let Some(name) = parameter.and_then(|p| p.str()) else {
                        return;
                    };
                    adw::StyleManager::default().set_color_scheme(match name {
                        "light" => adw::ColorScheme::ForceLight,
                        "dark" => adw::ColorScheme::ForceDark,
                        _ => adw::ColorScheme::Default,
                    });
                    action.set_state(&name.to_variant());
                })
                .build();
            let runner = gio::ActionEntry::builder("runner")
                .parameter_type(Some(glib::VariantTy::STRING))
                .state("".to_variant())
                .activate(|_: &super::ExampleWindow, action, parameter| {
                    if let Some(parameter) = parameter {
                        action.set_state(parameter);
                    }
                })
                .build();
            let toggle = |name: &str| {
                gio::ActionEntry::builder(name)
                    .state(false.to_variant())
                    .activate(|_: &super::ExampleWindow, action, _| {
                        let on = action.state().and_then(|s| s.get::<bool>()) == Some(true);
                        action.set_state(&(!on).to_variant());
                    })
                    .build()
            };
            obj.add_action_entries([
                theme,
                runner,
                toggle("high-contrast"),
                toggle("right-to-left"),
            ]);
            for area in ["reveal-start", "reveal-end", "reveal-bottom"] {
                obj.add_action(&gio::PropertyAction::new(area, &*self.dock, area));
            }
        }
    }
}

glib::wrapper! {
    pub struct ExampleWindow(ObjectSubclass<imp::ExampleWindow>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
                    gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl ExampleWindow {
    pub fn new(application: &adw::Application) -> Self {
        glib::Object::builder()
            .property("application", application)
            .build()
    }

    fn add_document(&self) {
        let imp = self.imp();
        let count = imp.documents.get() + 1;
        imp.documents.set(count);
        let title = format!("Untitled Document {count}");
        let page: ExamplePage = glib::Object::builder()
            .property("title", &title)
            .property("tooltip", format!("Draft: {title}"))
            .property("kind", panel::WIDGET_KIND_DOCUMENT)
            .property("icon-name", "text-x-generic-symbolic")
            .property("menu-model", imp.page_menu.get())
            .property("can-maximize", true)
            .property("modified", true)
            .build();
        imp.grid.add(&page);
        page.raise();
        page.focus_default();
    }

    fn create_frame(&self) -> panel::Frame {
        let frame = panel::Frame::new();

        let shortcuts = gtk::Grid::builder()
            .row_spacing(6)
            .column_spacing(32)
            .halign(gtk::Align::Center)
            .build();
        for (row, (name, keys)) in [("New Document", "Ctrl+N"), ("Close Document", "Ctrl+W")]
            .into_iter()
            .enumerate()
        {
            for (column, text) in [name, keys].into_iter().enumerate() {
                let label = gtk::Label::new(Some(text));
                label.set_halign(gtk::Align::Start);
                shortcuts.attach(&label, column as i32, row as i32, 1, 1);
            }
        }
        let status = adw::StatusPage::builder()
            .title("Open a File or Terminal")
            .icon_name("document-new-symbolic")
            .description("Use the page switcher above or use one of the following:")
            .child(&shortcuts)
            .build();
        frame.set_placeholder(Some(&status));

        let header: panel::FrameHeader = if self.imp().frame_header_bar.is_active() {
            let header = panel::FrameHeaderBar::new();
            header.set_show_icon(true);
            header.upcast()
        } else {
            panel::FrameTabBar::new().upcast()
        };
        frame.set_header(Some(&header));

        for (priority, icon) in [(-100, "go-previous-symbolic"), (-50, "go-next-symbolic")] {
            let button = gtk::Button::builder()
                .width_request(40)
                .focus_on_click(false)
                .icon_name(icon)
                .css_classes(["flat"])
                .build();
            header.add_prefix(priority, &button);
        }
        frame
    }
}
