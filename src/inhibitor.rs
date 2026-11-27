use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::RefCell;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Inhibitor {
        pub inhibition: RefCell<Option<(gtk::Application, u32)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Inhibitor {
        const NAME: &'static str = "PanelInhibitor";
        type Type = super::Inhibitor;
    }

    impl ObjectImpl for Inhibitor {
        fn dispose(&self) {
            self.obj().uninhibit();
        }
    }
}

glib::wrapper! {
    /// Holds an application inhibition until dropped or
    /// [`Inhibitor::uninhibit`] is called.
    pub struct Inhibitor(ObjectSubclass<imp::Inhibitor>);
}

impl Inhibitor {
    pub(crate) fn new(application: &gtk::Application, cookie: u32) -> Self {
        let this: Self = glib::Object::new();
        this.imp()
            .inhibition
            .replace(Some((application.clone(), cookie)));
        this
    }

    pub fn uninhibit(&self) {
        if let Some((application, cookie)) = self.imp().inhibition.take() {
            application.uninhibit(cookie);
        }
    }
}
