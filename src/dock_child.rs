//! The revealable container of one area of a dock.

use adw::prelude::*;
use gtk::glib;
use gtk::subclass::prelude::*;
use std::cell::{Cell, OnceCell, RefCell};

use crate::prelude::*;
use crate::resizer::Resizer;
use crate::util;
use crate::{Area, Frame, Grid, Paned};

const MIN_SIZE_DURING_DRAG: i32 = 32;

mod imp {
    use super::*;

    /// Defines the accessors of one of the edge widgets.
    macro_rules! edge {
        ($field:ident, $set:ident, $notify:ident) => {
            fn $field(&self) -> Option<gtk::Widget> {
                self.$field.borrow().clone()
            }

            fn $set(&self, child: Option<gtk::Widget>) {
                if *self.$field.borrow() == child {
                    return;
                }
                if let Some(old) = self.$field.take() {
                    old.unparent();
                }
                if let Some(child) = &child {
                    child.set_parent(&*self.obj());
                }
                self.$field.replace(child);
                self.obj().$notify();
                self.obj().queue_resize();
            }
        };
    }

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::DockChild)]
    pub struct DockChild {
        #[property(get = Self::child, set = Self::set_child, explicit_notify, nullable)]
        pub child: std::marker::PhantomData<Option<gtk::Widget>>,
        #[property(get = Self::is_empty)]
        pub empty: std::marker::PhantomData<bool>,
        #[property(get, builder(Area::Start))]
        pub area: Cell<Area>,
        #[property(name = "reveal-child", get = Self::reveals_child, set = Self::set_reveal_child, explicit_notify)]
        pub reveal_child: std::marker::PhantomData<bool>,
        #[property(name = "top-edge", get = Self::top_edge, set = Self::set_top_edge, explicit_notify, nullable)]
        pub top_edge: RefCell<Option<gtk::Widget>>,
        #[property(name = "bottom-edge", get = Self::bottom_edge, set = Self::set_bottom_edge, explicit_notify, nullable)]
        pub bottom_edge: RefCell<Option<gtk::Widget>>,
        #[property(name = "left-edge", get = Self::left_edge, set = Self::set_left_edge, explicit_notify, nullable)]
        pub left_edge: RefCell<Option<gtk::Widget>>,
        #[property(name = "right-edge", get = Self::right_edge, set = Self::set_right_edge, explicit_notify, nullable)]
        pub right_edge: RefCell<Option<gtk::Widget>>,

        pub revealer: OnceCell<gtk::Revealer>,
        pub resizer: OnceCell<Resizer>,
        pub frame_handler: RefCell<Option<(Frame, glib::SignalHandlerId)>>,
        pub dragging: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DockChild {
        const NAME: &'static str = "PanelDockChild";
        type Type = super::DockChild;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("paneldockchild");
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for DockChild {
        fn dispose(&self) {
            self.disconnect_frame();
            self.top_edge.take();
            self.bottom_edge.take();
            self.left_edge.take();
            self.right_edge.take();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for DockChild {
        fn grab_focus(&self) -> bool {
            self.resizer.get().is_some_and(|r| r.grab_focus())
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let vertical = orientation == gtk::Orientation::Vertical;
            let (mut minimum, mut natural) = (0, 0);
            let revealer = self
                .revealer
                .get()
                .map(|r| r.clone().upcast::<gtk::Widget>());

            // The revealer and the edges along `orientation` add up, the
            // perpendicular edges only need to fit.
            let parts = [
                (revealer, true),
                (self.left_edge(), !vertical),
                (self.right_edge(), !vertical),
                (self.top_edge(), vertical),
                (self.bottom_edge(), vertical),
            ];
            for (widget, stacked) in parts {
                let Some(widget) = widget else {
                    continue;
                };
                let (min, nat, _, _) = widget.measure(orientation, for_size);
                if stacked {
                    minimum += min;
                    natural += nat;
                } else {
                    minimum = minimum.max(min);
                    natural = natural.max(nat);
                }
            }

            (minimum, natural, -1, -1)
        }

        fn size_allocate(&self, mut width: i32, mut height: i32, _baseline: i32) {
            let (mut x, mut y) = (0, 0);
            let allocate = |widget: &gtk::Widget, x, y, w, h| {
                widget.size_allocate(&gtk::Allocation::new(x, y, w, h), -1)
            };

            if let Some(edge) = self.top_edge() {
                let min = edge.preferred_size().0.height();
                allocate(&edge, 0, 0, width, min);
                y += min;
                height -= min;
            }
            if let Some(edge) = self.bottom_edge() {
                let min = edge.preferred_size().0.height();
                allocate(&edge, 0, y + height - min, width, min);
                height -= min;
            }
            if let Some(edge) = self.left_edge() {
                let min = edge.preferred_size().0.width();
                allocate(&edge, 0, y, min, height);
                x += min;
                width -= min;
            }
            if let Some(edge) = self.right_edge() {
                let min = edge.preferred_size().0.width();
                allocate(&edge, x + width - min, y, min, height);
                width -= min;
            }
            if let Some(revealer) = self.revealer.get() {
                allocate(revealer.upcast_ref(), x, y, width, height);
            }
        }
    }

    impl DockChild {
        edge!(top_edge, set_top_edge, notify_top_edge);
        edge!(bottom_edge, set_bottom_edge, notify_bottom_edge);
        edge!(left_edge, set_left_edge, notify_left_edge);
        edge!(right_edge, set_right_edge, notify_right_edge);

        /// Creates the revealer and resizer for `area`.
        pub(super) fn setup(&self, area: Area) {
            let obj = self.obj();
            self.area.set(area);

            let revealer = gtk::Revealer::new();
            revealer.set_reveal_child(true);
            revealer.set_parent(&*obj);
            let resizer = Resizer::new(area);
            revealer.set_child(Some(&resizer));

            use gtk::RevealerTransitionType as Transition;
            let (hexpand, vexpand, transition) = match area {
                Area::Top => (true, false, Transition::SlideDown),
                Area::Bottom => (true, false, Transition::SlideUp),
                Area::Start => (false, true, Transition::SlideRight),
                Area::End => (false, true, Transition::SlideLeft),
                Area::Center => (true, true, Transition::None),
            };
            obj.set_hexpand(hexpand);
            obj.set_vexpand(vexpand);
            revealer.set_transition_type(transition);
            obj.add_css_class(area.as_str());

            self.revealer.set(revealer).expect("setup once");
            self.resizer.set(resizer).expect("setup once");
        }

        fn child(&self) -> Option<gtk::Widget> {
            self.resizer.get().and_then(|r| r.child())
        }

        fn disconnect_frame(&self) {
            if let Some((frame, handler)) = self.frame_handler.take() {
                frame.disconnect(handler);
            }
        }

        fn set_child(&self, child: Option<gtk::Widget>) {
            if self.child() == child {
                return;
            }
            let Some(resizer) = self.resizer.get() else {
                return;
            };
            self.disconnect_frame();
            if let Some(frame) = child.as_ref().and_then(|c| c.downcast_ref::<Frame>()) {
                let weak = self.obj().downgrade();
                let handler = frame.connect_empty_notify(move |_| {
                    if let Some(obj) = weak.upgrade() {
                        obj.notify_empty();
                    }
                });
                self.frame_handler.replace(Some((frame.clone(), handler)));
            }
            resizer.set_child(child);
            self.obj().notify_child();
            self.obj().notify_empty();
        }

        fn reveals_child(&self) -> bool {
            self.revealer.get().is_some_and(|r| r.reveals_child())
        }

        fn set_reveal_child(&self, reveal: bool) {
            let Some(revealer) = self.revealer.get() else {
                return;
            };
            if revealer.reveals_child() != reveal {
                revealer.set_reveal_child(reveal);
                self.obj().notify_reveal_child();
            }
        }

        /// Whether there is nothing but at most one empty frame.
        fn is_empty(&self) -> bool {
            let Some(mut child) = self.child() else {
                return true;
            };
            if let Some(view) = child.downcast_ref::<adw::ToolbarView>() {
                let Some(content) = view.content() else {
                    return true;
                };
                child = content;
            }
            if let Some(paned) = child.downcast_ref::<Paned>() {
                if paned.n_children() > 1 {
                    return false;
                }
                let Some(first) = paned.nth_child(0) else {
                    return true;
                };
                child = first;
            }
            child.downcast_ref::<Frame>().is_some_and(|f| f.empty())
        }
    }
}

glib::wrapper! {
    pub struct DockChild(ObjectSubclass<imp::DockChild>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl DockChild {
    pub(crate) fn new(area: Area) -> Self {
        let this: Self = glib::Object::new();
        this.imp().setup(area);
        this
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.empty()
    }

    pub(crate) fn reveals_child(&self) -> bool {
        self.reveal_child()
    }

    pub(crate) fn dragging(&self) -> bool {
        self.imp().dragging.get()
    }

    pub(crate) fn set_dragging(&self, dragging: bool) {
        self.imp().dragging.set(dragging);
        let Some(paned) = self.child().and_downcast::<Paned>() else {
            return;
        };
        if !dragging {
            paned.set_size_request(-1, -1);
        } else if paned.orientation() == gtk::Orientation::Horizontal {
            paned.set_size_request(-1, MIN_SIZE_DURING_DRAG);
        } else {
            paned.set_size_request(MIN_SIZE_DURING_DRAG, -1);
        }
    }

    pub(crate) fn frames(&self) -> Vec<Frame> {
        let Some(child) = self.child() else {
            return Vec::new();
        };
        if let Some(paned) = child.downcast_ref::<Paned>() {
            (0..paned.n_children())
                .filter_map(|i| paned.nth_child(i).and_downcast())
                .collect()
        } else if let Some(grid) = child.downcast_ref::<Grid>() {
            let mut frames = Vec::new();
            grid.foreach_frame(|f| frames.push(f.clone()));
            frames
        } else {
            Vec::new()
        }
    }

    pub(crate) fn drag_position(&self) -> i32 {
        self.imp().resizer.get().map_or(-1, |r| r.drag_position())
    }

    pub(crate) fn set_drag_position(&self, position: i32) {
        if let Some(resizer) = self.imp().resizer.get() {
            resizer.set_drag_position(position);
        }
    }
}
