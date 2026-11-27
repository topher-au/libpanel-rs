//! The separator which can be dragged to resize a panel.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene};
use std::cell::{Cell, OnceCell};

use crate::util;
use crate::{Area, DockChild};

const EXTRA_SIZE: f32 = 8.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Handle {
        pub separator: OnceCell<gtk::Separator>,
        pub area: Cell<Area>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Handle {
        const NAME: &'static str = "PanelHandle";
        type Type = super::Handle;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Handle {
        fn constructed(&self) {
            self.parent_constructed();
            let separator = gtk::Separator::new(gtk::Orientation::Horizontal);
            separator.set_parent(&*self.obj());
            self.separator.set(separator).expect("constructed once");
        }

        fn dispose(&self) {
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for Handle {
        /// Extends the grabbable region beyond the thin separator.
        fn contains(&self, x: f64, y: f64) -> bool {
            let obj = self.obj();
            if util::ancestor::<DockChild>(&*obj).is_some_and(|c| c.dragging()) {
                return false;
            }
            let Some(bounds) = self.separator.get().and_then(|s| s.compute_bounds(&*obj)) else {
                return false;
            };
            let (mut left, mut top) = (bounds.x(), bounds.y());
            let (mut width, mut height) = (bounds.width(), bounds.height());
            match self.area.get() {
                Area::Start => {
                    left -= EXTRA_SIZE;
                    width = EXTRA_SIZE;
                }
                Area::End => width = EXTRA_SIZE,
                Area::Top => {
                    top -= EXTRA_SIZE;
                    height = EXTRA_SIZE;
                }
                Area::Bottom => height = EXTRA_SIZE,
                Area::Center => {}
            }
            graphene::Rect::new(left, top, width, height)
                .contains_point(&graphene::Point::new(x as f32, y as f32))
        }
    }
}

glib::wrapper! {
    pub struct Handle(ObjectSubclass<imp::Handle>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Handle {
    pub(crate) fn new(area: Area) -> Self {
        let this: Self = glib::Object::new();
        this.set_area(area);
        this
    }

    pub(crate) fn set_area(&self, area: Area) {
        let imp = self.imp();
        imp.area.set(area);
        let (cursor, orientation) = match area {
            Area::Start | Area::End => ("col-resize", Some(gtk::Orientation::Vertical)),
            Area::Top | Area::Bottom => ("row-resize", Some(gtk::Orientation::Horizontal)),
            Area::Center => ("arrow", None),
        };
        self.set_cursor_from_name(Some(cursor));
        if let (Some(separator), Some(orientation)) = (imp.separator.get(), orientation) {
            separator.set_orientation(orientation);
        }
    }
}
