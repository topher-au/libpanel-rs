//! The button shown over a maximized panel to restore it.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::util;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct MaximizedControls;

    #[glib::object_subclass]
    impl ObjectSubclass for MaximizedControls {
        const NAME: &'static str = "PanelMaximizedControls";
        type Type = super::MaximizedControls;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("panelmaximizedcontrols");
            class.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for MaximizedControls {
        fn constructed(&self) {
            self.parent_constructed();
            let hbox = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            hbox.set_parent(&*self.obj());

            let close = gtk::Button::from_icon_name("view-restore-symbolic");
            close.set_action_name(Some("page.unmaximize"));
            close.set_tooltip_text(Some(&util::gettext("Restore panel to previous location")));
            close.set_can_focus(true);
            close.set_margin_end(12);
            close.set_margin_top(12);
            close.add_css_class("circular");
            close.add_css_class("close");
            hbox.append(&close);
        }

        fn dispose(&self) {
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for MaximizedControls {}
}

glib::wrapper! {
    pub struct MaximizedControls(ObjectSubclass<imp::MaximizedControls>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl MaximizedControls {
    pub(crate) fn new() -> Self {
        glib::Object::new()
    }
}
