use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::Cell;

use crate::resizer::Resizer;
use crate::util;
use crate::{Area, DockChild};

mod imp {
    use super::*;

    #[derive(glib::Properties)]
    #[properties(wrapper_type = super::Paned)]
    pub struct Paned {
        #[property(get, set = Self::set_orientation, override_interface = gtk::Orientable)]
        pub orientation: Cell<gtk::Orientation>,
    }

    impl Default for Paned {
        fn default() -> Self {
            Self {
                orientation: Cell::new(gtk::Orientation::Horizontal),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Paned {
        const NAME: &'static str = "PanelPaned";
        type Type = super::Paned;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Buildable, gtk::Orientable);

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("panelpaned");
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for Paned {
        fn constructed(&self) {
            self.parent_constructed();
            crate::dock::update_orientation(&*self.obj(), self.orientation.get());
        }

        fn dispose(&self) {
            util::unparent_children(&*self.obj());
        }
    }

    #[derive(Default, Clone, Copy)]
    struct ChildAllocation {
        natural: (i32, i32),
        width: i32,
        height: i32,
        expand: bool,
    }

    impl WidgetImpl for Paned {
        fn grab_focus(&self) -> bool {
            util::children(&*self.obj()).any(|child| child.grab_focus())
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let (mut minimum, mut natural) = (0, 0);
            for child in util::children(&*self.obj()) {
                let (min, nat, _, _) = child.measure(orientation, for_size);
                if orientation == self.orientation.get() {
                    minimum += min;
                    natural += nat;
                } else {
                    minimum = minimum.max(min);
                    natural = natural.max(nat);
                }
            }
            (minimum, natural, -1, -1)
        }

        /// Gives every child its minimum, then distributes the remaining
        /// space up to the natural sizes, then among the expanding children.
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            let children: Vec<_> = util::children(&*self.obj()).collect();

            if let [child] = children.as_slice() {
                if child.is_visible() {
                    child.size_allocate(&gtk::Allocation::new(0, 0, width, height), -1);
                    return;
                }
            }

            let orientation = self.orientation.get();
            let horizontal = orientation == gtk::Orientation::Horizontal;
            let mut extra = if horizontal { width } else { height };
            let mut allocations = vec![ChildAllocation::default(); children.len()];

            for (child, alloc) in children.iter().zip(&mut allocations) {
                if !child.is_visible() {
                    continue;
                }
                let (min_w, nat_w, _, _) = child.measure(gtk::Orientation::Horizontal, height);
                let (min_h, nat_h, _, _) = child.measure(gtk::Orientation::Vertical, width);
                alloc.natural = (nat_w, nat_h);
                alloc.expand = child.compute_expand(orientation);
                if horizontal {
                    alloc.width = min_w;
                    alloc.height = height;
                    extra -= min_w;
                } else {
                    alloc.width = width;
                    alloc.height = min_h;
                    extra -= min_h;
                }
            }

            fn main_size(alloc: &mut ChildAllocation, horizontal: bool) -> &mut i32 {
                if horizontal {
                    &mut alloc.width
                } else {
                    &mut alloc.height
                }
            }

            let mut last_visible = None;
            for (i, child) in children.iter().enumerate() {
                if !child.is_visible() {
                    continue;
                }
                let alloc = &mut allocations[i];
                let natural = if horizontal {
                    alloc.natural.0
                } else {
                    alloc.natural.1
                };
                let size = main_size(alloc, horizontal);
                let taken = extra.min(natural - *size);
                if taken > 0 {
                    *size += taken;
                    extra -= taken;
                }
                last_visible = Some(i);
            }

            let n_expand = allocations.iter().filter(|a| a.expand).count() as i32;
            let share = if n_expand > 0 { extra / n_expand } else { 0 };
            for alloc in allocations.iter_mut().filter(|a| a.expand) {
                *main_size(alloc, horizontal) += share;
                extra -= share;
            }

            if let Some(i) = last_visible {
                *main_size(&mut allocations[i], horizontal) += extra;
            }

            let mut offset = 0;
            for (child, alloc) in children.iter().zip(&mut allocations) {
                let (x, y) = if horizontal { (offset, 0) } else { (0, offset) };
                offset += *main_size(alloc, horizontal);
                child.size_allocate(&gtk::Allocation::new(x, y, alloc.width, alloc.height), -1);
            }
        }
    }

    impl BuildableImpl for Paned {
        fn add_child(&self, _builder: &gtk::Builder, child: &glib::Object, _type_: Option<&str>) {
            match child.downcast_ref::<gtk::Widget>() {
                Some(widget) => self.obj().append(widget),
                None => glib::g_warning!(
                    "Panel",
                    "Cannot add child of type {} to PanelPaned",
                    child.type_().name()
                ),
            }
        }
    }

    impl OrientableImpl for Paned {}

    impl Paned {
        fn set_orientation(&self, orientation: gtk::Orientation) {
            if self.orientation.replace(orientation) == orientation {
                return;
            }
            let obj = self.obj();
            let area = obj.resizer_area();
            for resizer in obj.resizers() {
                resizer.set_area(area);
            }
            crate::dock::update_orientation(&*obj, orientation);
            obj.queue_resize();
        }
    }
}

glib::wrapper! {
    /// A container of any number of children separated by resize handles.
    pub struct Paned(ObjectSubclass<imp::Paned>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Default for Paned {
    fn default() -> Self {
        Self::new()
    }
}

impl Paned {
    pub fn new() -> Self {
        glib::Object::new()
    }

    fn resizer_area(&self) -> Area {
        match self.orientation() {
            gtk::Orientation::Horizontal => Area::Start,
            _ => Area::Top,
        }
    }

    fn resizers(&self) -> impl Iterator<Item = Resizer> {
        util::children(self).filter_map(|w| w.downcast().ok())
    }

    /// Hides the handle of the last child and shows all others.
    fn update_handles(&self) {
        let resizers: Vec<_> = self.resizers().collect();
        for (i, resizer) in resizers.iter().enumerate() {
            if let Some(handle) = resizer.handle() {
                handle.set_visible(i + 1 < resizers.len());
            }
        }
    }

    /// Inserts `child` at `position`; a negative position appends.
    pub fn insert(&self, position: i32, child: &impl IsA<gtk::Widget>) {
        let resizer = Resizer::new(self.resizer_area());
        resizer.set_child(Some(child.as_ref()));

        let sibling = match usize::try_from(position) {
            Ok(position) => util::children(self).nth(position),
            Err(_) => None,
        };
        resizer.insert_before(self, sibling.as_ref());

        self.update_handles();
        self.queue_resize();
    }

    pub fn append(&self, child: &impl IsA<gtk::Widget>) {
        self.insert(-1, child);
    }

    pub fn prepend(&self, child: &impl IsA<gtk::Widget>) {
        self.insert(0, child);
    }

    /// Inserts `child` after `sibling`, or first if `sibling` is `None`.
    pub fn insert_after(
        &self,
        child: &impl IsA<gtk::Widget>,
        sibling: Option<&impl IsA<gtk::Widget>>,
    ) {
        let Some(sibling) = sibling.map(|s| s.as_ref()) else {
            self.prepend(child);
            return;
        };
        let mut position = 0;
        for ancestor in util::children(self) {
            position += 1;
            if sibling == &ancestor || sibling.is_ancestor(&ancestor) {
                break;
            }
        }
        self.insert(position, child);
    }

    /// Removes `child` from the paned.
    pub fn remove(&self, child: &impl IsA<gtk::Widget>) {
        // Find the direct resizer: `child` may contain other paneds.
        let Some(resizer) = self.resizers().find(|r| {
            let child = child.as_ref();
            child == r.upcast_ref::<gtk::Widget>() || child.is_ancestor(r)
        }) else {
            glib::g_critical!("Panel", "The widget is not a child of this PanelPaned");
            return;
        };
        resizer.unparent();
        self.update_handles();
        self.queue_resize();

        if self.first_child() == self.last_child() {
            if let Some(dock_child) = util::ancestor::<DockChild>(self) {
                dock_child.notify("empty");
            }
        }
    }

    pub fn n_children(&self) -> u32 {
        util::children(self).count() as u32
    }

    pub fn nth_child(&self, nth: u32) -> Option<gtk::Widget> {
        self.resizers().nth(nth as usize).and_then(|r| r.child())
    }
}
