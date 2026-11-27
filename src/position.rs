use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::Cell;

use crate::Area;

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::Position)]
    pub struct Position {
        #[property(get, set = Self::set_area, explicit_notify, builder(Area::Center))]
        pub area: Cell<Area>,
        #[property(name = "area-set", get, set = Self::set_area_set, explicit_notify)]
        pub area_set: Cell<bool>,
        #[property(get, set = Self::set_column, explicit_notify)]
        pub column: Cell<u32>,
        #[property(name = "column-set", get, set = Self::set_column_set, explicit_notify)]
        pub column_set: Cell<bool>,
        #[property(get, set = Self::set_depth, explicit_notify)]
        pub depth: Cell<u32>,
        #[property(name = "depth-set", get, set = Self::set_depth_set, explicit_notify)]
        pub depth_set: Cell<bool>,
        #[property(get, set = Self::set_row, explicit_notify)]
        pub row: Cell<u32>,
        #[property(name = "row-set", get, set = Self::set_row_set, explicit_notify)]
        pub row_set: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Position {
        const NAME: &'static str = "PanelPosition";
        type Type = super::Position;
    }

    #[glib::derived_properties]
    impl ObjectImpl for Position {}

    /// Defines the setter for a value and the setter for its "is set" flag.
    macro_rules! member {
        ($ty:ty, $member:ident, $flag:ident, $set:ident, $set_flag:ident, $notify:ident, $notify_flag:ident) => {
            fn $set(&self, value: $ty) {
                let notify_flag = !self.$flag.replace(true);
                let notify = self.$member.replace(value) != value;
                if notify {
                    self.obj().$notify();
                }
                if notify_flag {
                    self.obj().$notify_flag();
                }
            }

            fn $set_flag(&self, value: bool) {
                if self.$flag.replace(value) != value {
                    self.obj().$notify_flag();
                }
            }
        };
    }

    impl Position {
        member!(
            Area,
            area,
            area_set,
            set_area,
            set_area_set,
            notify_area,
            notify_area_set
        );
        member!(
            u32,
            column,
            column_set,
            set_column,
            set_column_set,
            notify_column,
            notify_column_set
        );
        member!(
            u32,
            depth,
            depth_set,
            set_depth,
            set_depth_set,
            notify_depth,
            notify_depth_set
        );
        member!(
            u32,
            row,
            row_set,
            set_row,
            set_row_set,
            notify_row,
            notify_row_set
        );
    }
}

glib::wrapper! {
    /// Describes where a widget lives (or should live) within a dock and grid.
    pub struct Position(ObjectSubclass<imp::Position>);
}

impl Default for Position {
    fn default() -> Self {
        Self::new()
    }
}

impl Position {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Deserializes a position previously created with [`Position::to_variant`].
    pub fn from_variant(variant: &glib::Variant) -> Self {
        let this = Self::new();
        let dict = glib::VariantDict::new(Some(variant));
        let imp = this.imp();

        if let Ok(Some(area)) = dict.lookup::<String>("area") {
            match area.bytes().next() {
                Some(b't') => imp.area.set(Area::Top),
                Some(b'e') => imp.area.set(Area::End),
                Some(b'b') => imp.area.set(Area::Bottom),
                Some(b's') => imp.area.set(Area::Start),
                Some(b'c') => imp.area.set(Area::Center),
                _ => {}
            }
            imp.area_set.set(true);
        }

        for (key, value, flag) in [
            ("column", &imp.column, &imp.column_set),
            ("depth", &imp.depth, &imp.depth_set),
            ("row", &imp.row, &imp.row_set),
        ] {
            if let Ok(Some(v)) = dict.lookup::<u32>(key) {
                value.set(v);
                flag.set(true);
            }
        }

        this
    }

    /// Serializes the members which have been set into an `a{sv}` variant.
    pub fn to_variant(&self) -> glib::Variant {
        let dict = glib::VariantDict::new(None);
        if self.area_set() {
            dict.insert("area", self.area().as_str());
        }
        if self.column_set() {
            dict.insert("column", self.column());
        }
        if self.depth_set() {
            dict.insert("depth", self.depth());
        }
        if self.row_set() {
            dict.insert("row", self.row());
        }
        dict.end()
    }

    /// Whether the area, column or row is still unknown.
    pub fn is_indeterminate(&self) -> bool {
        !self.area_set() || !self.column_set() || !self.row_set()
    }

    /// Structural equality of the members which have been set.
    pub fn equal(&self, other: &Position) -> bool {
        self.area_set() == other.area_set()
            && self.column_set() == other.column_set()
            && self.row_set() == other.row_set()
            && self.depth_set() == other.depth_set()
            && (!self.area_set() || self.area() == other.area())
            && (!self.column_set() || self.column() == other.column())
            && (!self.row_set() || self.row() == other.row())
            && (!self.depth_set() || self.depth() == other.depth())
    }
}
