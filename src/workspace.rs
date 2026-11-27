use adw::subclass::prelude::*;
use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::{OnceCell, RefCell};

use crate::action::ActionMuxer;
use crate::prelude::*;
use crate::{Inhibitor, Workbench};

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::Workspace, ext_trait = PanelWorkspacePropertiesExt)]
    pub struct Workspace {
        #[property(get, set = Self::set_id, explicit_notify, nullable)]
        pub id: RefCell<Option<String>>,
        pub muxer: OnceCell<ActionMuxer>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Workspace {
        const NAME: &'static str = "PanelWorkspace";
        type Type = super::Workspace;
        type ParentType = adw::ApplicationWindow;
    }

    #[glib::derived_properties]
    impl ObjectImpl for Workspace {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            self.muxer().connect_actions(&*obj);
            obj.insert_action_group("workspace", Some(self.muxer()));
        }

        fn dispose(&self) {
            let obj = self.obj();
            if let Some(workbench) = obj.workbench() {
                workbench.remove_workspace(&*obj);
            }
        }
    }

    impl WidgetImpl for Workspace {}
    impl WindowImpl for Workspace {}
    impl ApplicationWindowImpl for Workspace {}
    impl AdwApplicationWindowImpl for Workspace {}

    impl Workspace {
        pub(super) fn muxer(&self) -> &ActionMuxer {
            self.muxer.get_or_init(ActionMuxer::new)
        }

        fn set_id(&self, id: Option<String>) {
            if *self.id.borrow() != id {
                self.id.replace(id);
                self.obj().notify_id();
            }
        }
    }
}

pub use imp::PanelWorkspacePropertiesExt;

glib::wrapper! {
    /// A toplevel window belonging to a [`Workbench`].
    pub struct Workspace(ObjectSubclass<imp::Workspace>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
                    gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl Workspace {
    /// The workspace containing `widget`, following transient parents.
    pub fn find_from_widget(widget: &impl IsA<gtk::Widget>) -> Option<Workspace> {
        let window = widget.as_ref().root().and_downcast::<gtk::Window>()?;
        match window.downcast::<Workspace>() {
            Ok(workspace) => Some(workspace),
            Err(window) => Self::find_from_widget(&window.transient_for()?),
        }
    }
}

pub trait PanelWorkspaceExt: IsA<Workspace> {
    fn workbench(&self) -> Option<Workbench> {
        self.upcast_ref::<Workspace>().group().downcast().ok()
    }

    /// Inhibits the session while the returned [`Inhibitor`] is alive.
    fn inhibit(
        &self,
        flags: gtk::ApplicationInhibitFlags,
        reason: Option<&str>,
    ) -> Option<Inhibitor> {
        let application = gio::Application::default().and_downcast::<gtk::Application>()?;
        let cookie = application.inhibit(Some(self.upcast_ref::<Workspace>()), flags, reason);
        (cookie != 0).then(|| Inhibitor::new(&application, cookie))
    }

    /// Enables or disables an action installed with
    /// [`PanelWorkspaceClassExt`].
    fn panel_action_set_enabled(&self, action_name: &str, enabled: bool) {
        self.upcast_ref::<Workspace>()
            .imp()
            .muxer()
            .set_enabled(action_name, enabled);
    }
}

impl<T: IsA<Workspace>> PanelWorkspaceExt for T {}

/// Implemented by subclasses of [`Workspace`].
pub trait PanelWorkspaceImpl:
    AdwApplicationWindowImpl + ObjectSubclass<Type: IsA<Workspace>>
{
}

unsafe impl<T: PanelWorkspaceImpl> IsSubclassable<T> for Workspace {}

crate::action::class_action_trait!(
    /// Class methods of [`Workspace`] subclasses. The actions are reachable
    /// within the window as `workspace.*`.
    PanelWorkspaceClassExt,
    PanelWorkspaceImpl
);
