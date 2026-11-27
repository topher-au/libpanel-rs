//! The libpanel demo: a document workspace within a workbench.

use adw::subclass::prelude::*;
use gtk::prelude::*;
use gtk::{gio, glib};
use panel::prelude::*;
use panel::subclass_prelude::*;

mod page {
    use super::*;

    mod imp {
        use super::*;

        #[derive(Default, gtk::CompositeTemplate)]
        #[template(file = "demo-page.ui")]
        pub struct DemoPage {}

        #[glib::object_subclass]
        impl ObjectSubclass for DemoPage {
            const NAME: &'static str = "DemoPage";
            type Type = super::DemoPage;
            type ParentType = panel::Widget;

            fn class_init(class: &mut Self::Class) {
                class.bind_template();
            }

            fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
                obj.init_template();
            }
        }

        impl ObjectImpl for DemoPage {}
        impl WidgetImpl for DemoPage {}
        impl PanelWidgetImpl for DemoPage {}
    }

    glib::wrapper! {
        pub struct DemoPage(ObjectSubclass<imp::DemoPage>)
            @extends panel::Widget, gtk::Widget,
            @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
    }
}

mod workspace {
    use super::*;

    mod imp {
        use super::*;

        #[derive(Default, gtk::CompositeTemplate)]
        #[template(file = "demo-workspace.ui")]
        pub struct DemoWorkspace {}

        #[glib::object_subclass]
        impl ObjectSubclass for DemoWorkspace {
            const NAME: &'static str = "DemoWorkspace";
            type Type = super::DemoWorkspace;
            type ParentType = panel::DocumentWorkspace;

            fn class_init(class: &mut Self::Class) {
                class.bind_template();
                class.install_action("workspace.add-page", None, |workspace, _, _| {
                    let page: crate::page::DemoPage = glib::Object::new();
                    workspace.add_widget(&page, None);
                });
            }

            fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
                obj.init_template();
            }
        }

        impl ObjectImpl for DemoWorkspace {}
        impl WidgetImpl for DemoWorkspace {}
        impl WindowImpl for DemoWorkspace {}
        impl ApplicationWindowImpl for DemoWorkspace {}
        impl AdwApplicationWindowImpl for DemoWorkspace {}
        impl PanelWorkspaceImpl for DemoWorkspace {}
        impl PanelDocumentWorkspaceImpl for DemoWorkspace {}
    }

    glib::wrapper! {
        pub struct DemoWorkspace(ObjectSubclass<imp::DemoWorkspace>)
            @extends panel::DocumentWorkspace, panel::Workspace, adw::ApplicationWindow,
                     gtk::ApplicationWindow, gtk::Window, gtk::Widget,
            @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
                        gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
    }
}

fn main() -> glib::ExitCode {
    let app = panel::Application::new(
        Some("org.gnome.libpanel.RustWorkspaceDemo"),
        gio::ApplicationFlags::default(),
    );
    app.connect_activate(|_| {
        let workbench = panel::Workbench::new();
        let workspace: workspace::DemoWorkspace = glib::Object::new();
        workbench.add_workspace(&workspace);
        workbench.focus_workspace(&workspace);
    });
    app.run()
}
