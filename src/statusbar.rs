use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::{Cell, OnceCell, RefCell};

use crate::util;

mod imp {
    use super::*;

    pub struct Item {
        pub widget: gtk::Widget,
        pub priority: i32,
        pub handler: glib::SignalHandlerId,
    }

    #[derive(Default)]
    pub struct Statusbar {
        pub expander: OnceCell<gtk::Label>,
        pub items: RefCell<Vec<Item>>,
        pub disposed: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Statusbar {
        const NAME: &'static str = "PanelStatusbar";
        type Type = super::Statusbar;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Buildable,);

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<gtk::BoxLayout>();
            class.set_css_name("panelstatusbar");
        }
    }

    impl ObjectImpl for Statusbar {
        fn constructed(&self) {
            self.parent_constructed();
            let expander = gtk::Label::new(None);
            expander.set_hexpand(true);
            expander.add_css_class("expander");
            expander.set_parent(&*self.obj());
            self.expander.set(expander).expect("constructed once");
        }

        fn dispose(&self) {
            self.disposed.set(true);
            for item in self.items.take() {
                item.widget.disconnect(item.handler);
            }
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for Statusbar {}

    impl BuildableImpl for Statusbar {
        fn add_child(&self, builder: &gtk::Builder, child: &glib::Object, type_: Option<&str>) {
            match child.downcast_ref::<gtk::Widget>() {
                Some(widget) if type_ == Some("suffix") => self.obj().add_suffix(0, widget),
                Some(widget) => self.obj().add_prefix(0, widget),
                None => self.parent_add_child(builder, child, type_),
            }
        }
    }

    impl Statusbar {
        pub(super) fn priority_of(&self, widget: &gtk::Widget) -> i32 {
            self.items
                .borrow()
                .iter()
                .find(|item| &item.widget == widget)
                .map_or(0, |item| item.priority)
        }

        pub(super) fn is_expander(&self, widget: &gtk::Widget) -> bool {
            self.expander
                .get()
                .is_some_and(|e| e.upcast_ref::<gtk::Widget>() == widget)
        }

        pub(super) fn track(&self, priority: i32, widget: &gtk::Widget) {
            let weak = self.obj().downgrade();
            let handler = widget.connect_visible_notify(move |_| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().update_expander();
                }
            });
            self.items.borrow_mut().push(Item {
                widget: widget.clone(),
                priority,
                handler,
            });
        }

        /// The spacer is only needed if no item expands.
        pub(super) fn update_expander(&self) {
            let Some(expander) = self.expander.get() else {
                return;
            };
            let has_expanding = util::children(&*self.obj())
                .filter(|child| !self.is_expander(child) && child.is_visible())
                .any(|child| child.compute_expand(gtk::Orientation::Horizontal));
            expander.set_visible(!has_expanding);
        }
    }
}

glib::wrapper! {
    /// A bar of widgets, typically at the bottom of a window.
    pub struct Statusbar(ObjectSubclass<imp::Statusbar>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Statusbar {
    fn default() -> Self {
        Self::new()
    }
}

impl Statusbar {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Adds `widget` to the start side, ordered by ascending `priority`.
    pub fn add_prefix(&self, priority: i32, widget: &impl IsA<gtk::Widget>) {
        let imp = self.imp();
        let widget = widget.upcast_ref::<gtk::Widget>();
        let sibling =
            util::children(self).find(|c| priority < imp.priority_of(c) || imp.is_expander(c));
        imp.track(priority, widget);
        widget.insert_before(self, sibling.as_ref());
        imp.update_expander();
    }

    /// Adds `widget` to the end side; higher priorities are further left.
    pub fn add_suffix(&self, priority: i32, widget: &impl IsA<gtk::Widget>) {
        let imp = self.imp();
        let widget = widget.upcast_ref::<gtk::Widget>();
        let sibling = std::iter::successors(self.last_child(), |c| c.prev_sibling())
            .find(|c| priority < imp.priority_of(c) || imp.is_expander(c));
        imp.track(priority, widget);
        widget.insert_after(self, sibling.as_ref());
        imp.update_expander();
    }

    pub fn remove(&self, widget: &impl IsA<gtk::Widget>) {
        let imp = self.imp();
        let widget = widget.upcast_ref::<gtk::Widget>();
        let index = imp.items.borrow().iter().position(|i| &i.widget == widget);
        let Some(index) = index else {
            glib::g_critical!("Panel", "The widget is not a child of this PanelStatusbar");
            return;
        };
        let item = imp.items.borrow_mut().remove(index);
        widget.disconnect(item.handler);
        widget.unparent();
        if !imp.disposed.get() {
            imp.update_expander();
        }
    }
}
