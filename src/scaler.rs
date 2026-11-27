//! A paintable which draws another paintable at a reduced size.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, OnceCell};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Scaler {
        pub paintable: OnceCell<gdk::Paintable>,
        pub factor: Cell<f64>,
        pub handlers: std::cell::RefCell<Vec<glib::SignalHandlerId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Scaler {
        const NAME: &'static str = "PanelScaler";
        type Type = super::Scaler;
        type Interfaces = (gdk::Paintable,);
    }

    impl ObjectImpl for Scaler {
        fn dispose(&self) {
            if let Some(paintable) = self.paintable.get() {
                for handler in self.handlers.take() {
                    paintable.disconnect(handler);
                }
            }
        }
    }

    impl Scaler {
        fn inner(&self) -> &gdk::Paintable {
            self.paintable.get().expect("set by Scaler::new")
        }
    }

    impl PaintableImpl for Scaler {
        fn current_image(&self) -> gdk::Paintable {
            super::Scaler::new(&self.inner().current_image(), self.factor.get()).upcast()
        }

        fn flags(&self) -> gdk::PaintableFlags {
            self.inner().flags()
        }

        fn intrinsic_width(&self) -> i32 {
            (f64::from(self.inner().intrinsic_width()) / self.factor.get()) as i32
        }

        fn intrinsic_height(&self) -> i32 {
            (f64::from(self.inner().intrinsic_height()) / self.factor.get()) as i32
        }

        fn intrinsic_aspect_ratio(&self) -> f64 {
            self.inner().intrinsic_aspect_ratio()
        }

        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else {
                return;
            };
            let factor = self.factor.get();
            snapshot.save();
            snapshot.scale((1.0 / factor) as f32, (1.0 / factor) as f32);
            self.inner()
                .snapshot(snapshot, width * factor, height * factor);
            snapshot.restore();
        }
    }
}

glib::wrapper! {
    pub struct Scaler(ObjectSubclass<imp::Scaler>) @implements gdk::Paintable;
}

impl Scaler {
    /// Wraps `paintable`, dividing its size by `factor`.
    pub(crate) fn new(paintable: &gdk::Paintable, factor: f64) -> Self {
        let this: Self = glib::Object::new();
        let imp = this.imp();
        imp.factor.set(factor);
        imp.paintable
            .set(paintable.clone())
            .expect("paintable set once");

        let flags = paintable.flags();
        if !flags.contains(gdk::PaintableFlags::STATIC_CONTENTS) {
            let weak = this.downgrade();
            let handler = paintable.connect_invalidate_contents(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.invalidate_contents();
                }
            });
            imp.handlers.borrow_mut().push(handler);
        }
        if !flags.contains(gdk::PaintableFlags::STATIC_SIZE) {
            let weak = this.downgrade();
            let handler = paintable.connect_invalidate_size(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.invalidate_size();
                }
            });
            imp.handlers.borrow_mut().push(handler);
        }
        this
    }
}
