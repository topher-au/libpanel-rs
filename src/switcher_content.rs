//! The contents of a switcher button which drops to its icon when the title
//! does not fit.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene, gsk};
use std::cell::{Cell, OnceCell};

/// The space between the icon and the title, matching the theme's.
const SPACING: i32 = 6;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct SwitcherContent {
        pub children: OnceCell<(gtk::Image, gtk::Label)>,
        /// Whether the icon stays beside the title when both fit.
        pub keeps_icon: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SwitcherContent {
        const NAME: &'static str = "PanelSwitcherContent";
        type Type = super::SwitcherContent;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for SwitcherContent {
        fn dispose(&self) {
            crate::util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for SwitcherContent {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let (image, label) = self.children();
            let (image_min, image_nat, ..) = image.measure(orientation, -1);
            let (label_min, label_nat, ..) = label.measure(orientation, -1);
            if orientation == gtk::Orientation::Horizontal {
                (image_min, self.full_width(image_nat, label_nat), -1, -1)
            } else {
                (image_min.max(label_min), image_nat.max(label_nat), -1, -1)
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let (image, label) = self.children();
            let image_width = image.measure(gtk::Orientation::Horizontal, -1).1;
            let label_width = label.measure(gtk::Orientation::Horizontal, -1).1;

            let fits = width >= self.full_width(image_width, label_width);
            let shows_image = !fits || self.keeps_icon.get();
            image.set_child_visible(shows_image);
            label.set_child_visible(fits);

            let image_width = if shows_image {
                image_width.min(width)
            } else {
                0
            };
            let spacing = if shows_image && fits { SPACING } else { 0 };
            let label_width = if fits { label_width } else { 0 };
            let start = (width - image_width - spacing - label_width).max(0) / 2;

            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            let place = |child: &gtk::Widget, x: i32, child_width: i32| {
                let x = if rtl { width - x - child_width } else { x };
                let transform =
                    gsk::Transform::new().translate(&graphene::Point::new(x as f32, 0.0));
                child.allocate(child_width, height, -1, Some(transform));
            };
            if shows_image {
                place(image.upcast_ref(), start, image_width);
            }
            if fits {
                place(
                    label.upcast_ref(),
                    start + image_width + spacing,
                    label_width,
                );
            }
        }
    }

    impl SwitcherContent {
        fn children(&self) -> &(gtk::Image, gtk::Label) {
            self.children.get().expect("set by SwitcherContent::new")
        }

        /// The width needed to show the title.
        fn full_width(&self, image: i32, label: i32) -> i32 {
            if self.keeps_icon.get() {
                image + SPACING + label
            } else {
                label.max(image)
            }
        }
    }
}

glib::wrapper! {
    pub struct SwitcherContent(ObjectSubclass<imp::SwitcherContent>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl SwitcherContent {
    /// Shows `label`, preceded by `image` if `keeps_icon`, or only `image`
    /// when there is not room for that.
    pub(crate) fn new(image: gtk::Image, label: gtk::Label, keeps_icon: bool) -> Self {
        let obj: Self = glib::Object::new();
        image.set_parent(&obj);
        label.set_parent(&obj);
        obj.imp().keeps_icon.set(keeps_icon);
        obj.imp().children.set((image, label)).expect("not yet set");
        obj
    }
}
