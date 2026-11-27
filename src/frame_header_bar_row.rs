//! A row of the "Open Pages" popover of the frame header bar.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::RefCell;

use crate::util;
use crate::Frame;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(file = "../resources/ui/panel-frame-header-bar-row.ui")]
    #[properties(wrapper_type = super::FrameHeaderBarRow)]
    pub struct FrameHeaderBarRow {
        #[template_child(id = "box")]
        pub hbox: TemplateChild<gtk::Box>,
        #[template_child]
        pub label: TemplateChild<gtk::Label>,
        #[template_child]
        pub image: TemplateChild<gtk::Image>,

        #[property(get = Self::page, set = Self::set_page, explicit_notify, nullable)]
        pub page: RefCell<Option<adw::TabPage>>,
        #[property(name = "show-icon", get = Self::shows_icon, set = Self::set_shows_icon)]
        pub show_icon: std::marker::PhantomData<bool>,

        pub handler: RefCell<Option<glib::SignalHandlerId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FrameHeaderBarRow {
        const NAME: &'static str = "PanelFrameHeaderBarRow";
        type Type = super::FrameHeaderBarRow;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.set_layout_manager_type::<gtk::BinLayout>();
            class.install_action("page.close", None, |row, _, _| {
                if let (Some(page), Some(frame)) = (row.page(), util::ancestor::<Frame>(row)) {
                    frame.tab_view().close_page(&page);
                }
            });
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for FrameHeaderBarRow {
        fn dispose(&self) {
            self.disconnect_page();
            self.dispose_template();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for FrameHeaderBarRow {}

    impl FrameHeaderBarRow {
        fn page(&self) -> Option<adw::TabPage> {
            self.page.borrow().clone()
        }

        fn disconnect_page(&self) {
            let handler = self.handler.take();
            if let (Some(page), Some(handler)) = (self.page.take(), handler) {
                page.disconnect(handler);
            }
        }

        fn set_page(&self, page: Option<adw::TabPage>) {
            if *self.page.borrow() == page {
                return;
            }
            self.disconnect_page();
            if let Some(page) = &page {
                let weak = self.obj().downgrade();
                let handler = page.connect_notify_local(None, move |page, _| {
                    if let Some(obj) = weak.upgrade() {
                        obj.imp().sync(page);
                    }
                });
                self.handler.replace(Some(handler));
                self.sync(page);
            }
            self.page.replace(page);
            self.obj().notify_page();
        }

        fn sync(&self, page: &adw::TabPage) {
            match page.icon() {
                Some(icon) => self.image.set_from_gicon(&icon),
                None => self.image.clear(),
            }
            self.label.set_label(&page.title());
            if page.needs_attention() {
                self.obj().add_css_class("needs-attention");
            } else {
                self.obj().remove_css_class("needs-attention");
            }
        }

        fn shows_icon(&self) -> bool {
            self.image.is_visible()
        }

        fn set_shows_icon(&self, show: bool) {
            self.image.set_visible(show);
        }
    }
}

glib::wrapper! {
    pub struct FrameHeaderBarRow(ObjectSubclass<imp::FrameHeaderBarRow>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl FrameHeaderBarRow {
    pub(crate) fn new() -> Self {
        glib::Object::new()
    }
}
