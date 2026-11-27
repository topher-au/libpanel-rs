//! Wraps a widget with a handle to resize it by dragging.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::{Cell, RefCell};

use crate::handle::Handle;
use crate::util;
use crate::{Area, DockChild};

const HANDLE_SIZE: f64 = 8.0;

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::Resizer)]
    pub struct Resizer {
        #[property(get = Self::child, set = Self::set_child, explicit_notify, nullable)]
        pub child: RefCell<Option<gtk::Widget>>,
        #[property(name = "drag-position", get = Self::drag_position)]
        pub drag_position: std::marker::PhantomData<i32>,

        pub handle: RefCell<Option<Handle>>,
        pub size: Cell<Option<f64>>,
        pub orig_size: Cell<f64>,
        pub area: Cell<Area>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Resizer {
        const NAME: &'static str = "PanelResizer";
        type Type = super::Resizer;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("panelresizer");
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for Resizer {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            let gesture = gtk::GestureDrag::new();
            gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
            let weak = obj.downgrade();
            gesture.connect_drag_begin(move |gesture, x, y| {
                if let Some(obj) = weak.upgrade() {
                    if !obj.imp().begin_drag(x, y) {
                        gesture.set_state(gtk::EventSequenceState::Denied);
                    }
                }
            });
            let weak = obj.downgrade();
            gesture.connect_drag_update(move |_, x, y| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().update_drag(x, y);
                }
            });
            obj.add_controller(gesture);
        }

        fn dispose(&self) {
            self.handle.take();
            self.child.take();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for Resizer {
        fn compute_expand(&self, hexpand: &mut bool, vexpand: &mut bool) {
            let child = self.child();
            *hexpand = child
                .as_ref()
                .is_some_and(|c| c.compute_expand(gtk::Orientation::Horizontal));
            *vexpand = child
                .as_ref()
                .is_some_and(|c| c.compute_expand(gtk::Orientation::Vertical));
        }

        fn grab_focus(&self) -> bool {
            self.child().is_some_and(|c| c.grab_focus())
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let (mut minimum, mut natural) = match self.child() {
                Some(child) => {
                    let (min, nat, _, _) = child.measure(orientation, for_size);
                    (min, nat)
                }
                None => (0, 0),
            };

            if resize_orientation(self.area.get()) == Some(orientation) {
                if let Some(size) = self.size.get() {
                    if size > f64::from(minimum) {
                        natural = size as i32;
                    } else if size < f64::from(minimum) {
                        natural = minimum;
                    }
                }
                if let Some(handle) = self.handle().filter(|h| h.is_visible()) {
                    let (min, nat, _, _) = handle.measure(orientation, for_size);
                    minimum += min;
                    natural += nat;
                }
            }

            (minimum, natural, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let area = self.area.get();
            let orientation = resize_orientation(area).unwrap_or(gtk::Orientation::Vertical);
            let handle = self.handle();
            let handle_size = handle
                .as_ref()
                .filter(|h| h.is_visible())
                .map_or(0, |h| h.measure(orientation, -1).0);

            let rect = |x, y, w, h| gtk::Allocation::new(x, y, w, h);
            let (handle_alloc, child_alloc) = match area {
                Area::Start => (
                    rect(width - handle_size, 0, handle_size, height),
                    rect(0, 0, width - handle_size, height),
                ),
                Area::End => (
                    rect(0, 0, handle_size, height),
                    rect(handle_size, 0, width - handle_size, height),
                ),
                Area::Top => (
                    rect(0, height - handle_size, width, handle_size),
                    rect(0, 0, width, height - handle_size),
                ),
                Area::Bottom => (
                    rect(0, 0, width, handle_size),
                    rect(0, handle_size, width, height - handle_size),
                ),
                Area::Center => (rect(0, 0, 0, 0), rect(0, 0, width, height)),
            };

            if let Some(handle) = handle.filter(|h| h.is_mapped()) {
                handle.size_allocate(&handle_alloc, -1);
            }
            if let Some(child) = self.child().filter(|c| c.is_mapped()) {
                child.size_allocate(&child_alloc, -1);
            }
        }
    }

    impl Resizer {
        fn child(&self) -> Option<gtk::Widget> {
            self.child.borrow().clone()
        }

        pub(super) fn handle(&self) -> Option<Handle> {
            self.handle.borrow().clone()
        }

        fn drag_position(&self) -> i32 {
            self.size.get().map_or(-1, |s| s as i32)
        }

        fn set_child(&self, child: Option<gtk::Widget>) {
            if *self.child.borrow() == child {
                return;
            }
            if let Some(old) = self.child.take() {
                old.unparent();
            }
            self.child.replace(child.clone());
            if let Some(child) = child {
                child.insert_before(&*self.obj(), self.handle().as_ref());
            }
            self.obj().notify_child();
        }

        /// Starts resizing if the drag began on the edge holding the handle.
        fn begin_drag(&self, x: f64, y: f64) -> bool {
            let obj = self.obj();
            let (Some(child), Some(handle)) = (self.child(), self.handle()) else {
                return false;
            };
            if util::ancestor::<DockChild>(&*obj).is_some_and(|c| c.dragging()) {
                return false;
            }
            let area = self.area.get();
            let on_edge = match area {
                Area::Start => x > f64::from(obj.width()) - HANDLE_SIZE,
                Area::End => x <= HANDLE_SIZE,
                Area::Top => y > f64::from(obj.height()) - HANDLE_SIZE,
                Area::Bottom => y <= HANDLE_SIZE,
                Area::Center => false,
            };
            if !on_edge {
                return false;
            }

            let size = if matches!(area, Area::Start | Area::End) {
                child.set_hexpand(false);
                child.width() + handle.width()
            } else {
                child.set_vexpand(false);
                child.height() + handle.height()
            };
            self.orig_size.set(f64::from(size));
            self.size.set(Some(f64::from(size)));
            obj.queue_resize();
            true
        }

        fn update_drag(&self, offset_x: f64, offset_y: f64) {
            let obj = self.obj();
            if self.size.get().is_none() {
                return;
            }
            let size = match self.area.get() {
                Area::Start => self.orig_size.get() + offset_x,
                Area::End => f64::from(obj.width()) - offset_x,
                Area::Top => self.orig_size.get() + offset_y,
                Area::Bottom => f64::from(obj.height()) - offset_y,
                Area::Center => return,
            };
            self.size.set(Some(size.max(0.0)));
            obj.notify_drag_position();
            obj.queue_resize();
        }
    }

    /// The orientation along which a resizer of `area` changes size.
    fn resize_orientation(area: Area) -> Option<gtk::Orientation> {
        match area {
            Area::Start | Area::End => Some(gtk::Orientation::Horizontal),
            Area::Top | Area::Bottom => Some(gtk::Orientation::Vertical),
            Area::Center => None,
        }
    }
}

glib::wrapper! {
    pub struct Resizer(ObjectSubclass<imp::Resizer>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Resizer {
    pub(crate) fn new(area: Area) -> Self {
        let this: Self = glib::Object::new();
        let imp = this.imp();
        imp.area.set(area);
        let handle = Handle::new(area);
        handle.set_parent(&this);
        if area == Area::Center {
            handle.set_visible(false);
        }
        imp.handle.replace(Some(handle));
        this
    }

    pub(crate) fn set_area(&self, area: Area) {
        let imp = self.imp();
        if imp.area.replace(area) != area {
            if let Some(handle) = imp.handle() {
                handle.set_area(area);
            }
            self.queue_resize();
        }
    }

    pub(crate) fn handle(&self) -> Option<Handle> {
        self.imp().handle()
    }

    /// Sets the requested size in pixels; negative values unset it.
    pub(crate) fn set_drag_position(&self, position: i32) {
        self.imp()
            .size
            .set((position >= 0).then_some(f64::from(position)));
        self.notify_drag_position();
        self.queue_resize();
    }
}
