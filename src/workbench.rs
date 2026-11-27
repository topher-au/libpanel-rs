use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::{OnceCell, RefCell};

use crate::action::ActionMuxer;
use crate::subclass::{class_struct, parent_vtable};
use crate::Workspace;

mod imp {
    use super::*;

    #[repr(C)]
    pub struct WorkbenchClass {
        pub parent_class: gtk::ffi::GtkWindowGroupClass,
        pub activate: fn(&super::Workbench),
    }

    class_struct!(WorkbenchClass, Workbench, gtk::WindowGroup);

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::Workbench, ext_trait = PanelWorkbenchPropertiesExt)]
    pub struct Workbench {
        #[property(get, set = Self::set_id, explicit_notify, nullable)]
        pub id: RefCell<Option<String>>,
        pub workspaces: RefCell<Vec<Workspace>>,
        pub muxer: OnceCell<ActionMuxer>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Workbench {
        const NAME: &'static str = "PanelWorkbench";
        type Type = super::Workbench;
        type ParentType = gtk::WindowGroup;
        type Class = WorkbenchClass;

        fn class_init(class: &mut Self::Class) {
            class.activate = |_| {};
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for Workbench {
        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> =
                std::sync::OnceLock::new();
            SIGNALS.get_or_init(|| {
                vec![glib::subclass::Signal::builder("activate")
                    .run_last()
                    .class_handler(|values| {
                        let obj = values[0].get::<super::Workbench>().unwrap();
                        (obj.class().as_ref().activate)(&obj);
                        None
                    })
                    .build()]
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            self.muxer().connect_actions(&*self.obj());
        }

        fn dispose(&self) {
            let workspaces = self.workspaces.borrow().clone();
            for workspace in workspaces {
                self.obj().remove_workspace(&workspace);
            }
        }
    }

    impl WindowGroupImpl for Workbench {}

    impl Workbench {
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

pub use imp::PanelWorkbenchPropertiesExt;

glib::wrapper! {
    /// A group of [`Workspace`] windows which belong together, such as the
    /// windows of one project.
    pub struct Workbench(ObjectSubclass<imp::Workbench>) @extends gtk::WindowGroup;
}

impl Default for Workbench {
    fn default() -> Self {
        Self::new()
    }
}

fn default_application() -> Option<gtk::Application> {
    let application = gio::Application::default().and_downcast::<gtk::Application>();
    if application.is_none() {
        glib::g_critical!("Panel", "There is no default GtkApplication");
    }
    application
}

impl Workbench {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// The workbench of the window containing `widget`, or of the window it is
    /// transient for.
    pub fn find_from_widget(widget: &impl IsA<gtk::Widget>) -> Option<Workbench> {
        let window = widget.as_ref().root().and_downcast::<gtk::Window>()?;
        match window.group().downcast::<Workbench>().ok() {
            Some(workbench) => Some(workbench),
            None => Self::find_from_widget(&window.transient_for()?),
        }
    }
}

pub trait PanelWorkbenchExt: IsA<Workbench> {
    /// Emits the "activate" signal.
    fn activate(&self) {
        self.emit_by_name::<()>("activate", &[]);
    }

    /// Adds a window to the workbench. Its actions become reachable from the
    /// window as `workbench.*`.
    fn add_workspace(&self, workspace: &impl IsA<Workspace>) {
        let this = self.upcast_ref::<Workbench>();
        let workspace = workspace.upcast_ref::<Workspace>();
        let Some(application) = default_application() else {
            return;
        };
        application.add_window(workspace);
        workspace.insert_action_group("workbench", Some(this.imp().muxer()));
        this.imp().workspaces.borrow_mut().push(workspace.clone());
        gtk::prelude::WindowGroupExt::add_window(this, workspace);
    }

    fn remove_workspace(&self, workspace: &impl IsA<Workspace>) {
        let this = self.upcast_ref::<Workbench>();
        let workspace = workspace.upcast_ref::<Workspace>().clone();
        let index = this
            .imp()
            .workspaces
            .borrow()
            .iter()
            .position(|w| *w == workspace);
        let Some(index) = index else {
            return;
        };
        this.imp().workspaces.borrow_mut().remove(index);
        if let Some(application) = default_application() {
            application.remove_window(&workspace);
        }
        workspace.insert_action_group("workbench", gio::ActionGroup::NONE);
        gtk::prelude::WindowGroupExt::remove_window(this, &workspace);
    }

    fn focus_workspace(&self, workspace: &impl IsA<Workspace>) {
        workspace.upcast_ref::<Workspace>().present();
    }

    /// Calls `f` for every workspace.
    fn foreach_workspace(&self, mut f: impl FnMut(&Workspace)) {
        let workspaces = self
            .upcast_ref::<Workbench>()
            .imp()
            .workspaces
            .borrow()
            .clone();
        for workspace in workspaces {
            f(&workspace);
        }
    }

    /// The first workspace of type `T`.
    fn find_workspace_typed<T: IsA<Workspace>>(&self) -> Option<T> {
        let workspaces = self.upcast_ref::<Workbench>().imp().workspaces.borrow();
        workspaces
            .iter()
            .find_map(|w| w.clone().downcast::<T>().ok())
    }

    /// Enables or disables an action installed with
    /// [`PanelWorkbenchClassExt`].
    fn panel_action_set_enabled(&self, action_name: &str, enabled: bool) {
        self.upcast_ref::<Workbench>()
            .imp()
            .muxer()
            .set_enabled(action_name, enabled);
    }

    fn connect_activate<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("activate", false, move |values| {
            f(&values[0].get::<Self>().unwrap());
            None
        })
    }
}

impl<T: IsA<Workbench>> PanelWorkbenchExt for T {}

/// Virtual methods of [`Workbench`].
pub trait PanelWorkbenchImpl: WindowGroupImpl + ObjectSubclass<Type: IsA<Workbench>> {
    /// Class handler of "activate".
    fn activate(&self) {
        self.parent_activate()
    }
}

pub trait PanelWorkbenchImplExt: PanelWorkbenchImpl {
    fn parent_activate(&self) {
        let obj = self.obj();
        (parent_vtable!(imp::WorkbenchClass).activate)(obj.upcast_ref())
    }
}

impl<T: PanelWorkbenchImpl> PanelWorkbenchImplExt for T {}

unsafe impl<T: PanelWorkbenchImpl> IsSubclassable<T> for Workbench {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<T>(class);
        class.as_mut().activate = |obj| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelWorkbenchImpl::activate(obj.imp())
        };
    }
}

crate::action::class_action_trait!(
    /// Class methods of [`Workbench`] subclasses. The actions are reachable
    /// from workspaces as `workbench.*`.
    PanelWorkbenchClassExt,
    PanelWorkbenchImpl
);
