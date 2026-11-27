use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::RefCell;

use crate::Position;

mod imp {
    use super::*;

    /// Defines setters which notify only on change.
    macro_rules! setter {
        ($set:ident, $field:ident, $ty:ty, $notify:ident) => {
            fn $set(&self, value: $ty) {
                if *self.$field.borrow() != value {
                    self.$field.replace(value);
                    self.obj().$notify();
                }
            }
        };
    }

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::SessionItem)]
    pub struct SessionItem {
        #[property(get, set = Self::set_id, explicit_notify, nullable)]
        pub id: RefCell<Option<String>>,
        #[property(name = "module-name", get, set = Self::set_module_name, explicit_notify, nullable)]
        pub module_name: RefCell<Option<String>>,
        #[property(get, set = Self::set_position, explicit_notify, nullable)]
        pub position: RefCell<Option<Position>>,
        #[property(name = "type-hint", get, set = Self::set_type_hint, explicit_notify, nullable)]
        pub type_hint: RefCell<Option<String>>,
        #[property(get, set = Self::set_workspace, explicit_notify, nullable)]
        pub workspace: RefCell<Option<String>>,
        /// Metadata in insertion order.
        pub metadata: RefCell<Vec<(String, glib::Variant)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SessionItem {
        const NAME: &'static str = "PanelSessionItem";
        type Type = super::SessionItem;
    }

    #[glib::derived_properties]
    impl ObjectImpl for SessionItem {}

    impl SessionItem {
        setter!(set_id, id, Option<String>, notify_id);
        setter!(
            set_module_name,
            module_name,
            Option<String>,
            notify_module_name
        );
        setter!(set_position, position, Option<Position>, notify_position);
        setter!(set_type_hint, type_hint, Option<String>, notify_type_hint);
        setter!(set_workspace, workspace, Option<String>, notify_workspace);
    }
}

glib::wrapper! {
    /// The saved state of one widget of a [`Session`](crate::Session).
    pub struct SessionItem(ObjectSubclass<imp::SessionItem>);
}

impl Default for SessionItem {
    fn default() -> Self {
        Self::new()
    }
}

/// An `a{sv}` variant preserving the order of `entries`.
pub(crate) fn vardict(entries: impl IntoIterator<Item = (String, glib::Variant)>) -> glib::Variant {
    glib::Variant::array_from_iter::<glib::variant::DictEntry<String, glib::Variant>>(
        entries
            .into_iter()
            .map(|(key, value)| glib::variant::DictEntry::new(key, value).to_variant()),
    )
}

/// The entries of an `a{sv}` variant, with the values unboxed once.
fn entries(dict: &glib::Variant) -> impl Iterator<Item = (String, glib::Variant)> + '_ {
    dict.iter().filter_map(|entry| {
        let key = entry.child_value(0).get::<String>()?;
        let value = entry.child_value(1).as_variant()?;
        Some((key, value))
    })
}

impl SessionItem {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Sets (or with `None`, removes) a metadata value.
    pub fn set_metadata_value(&self, key: &str, value: Option<&glib::Variant>) {
        let mut metadata = self.imp().metadata.borrow_mut();
        let index = metadata.iter().position(|(k, _)| k == key);
        match (index, value) {
            (Some(i), Some(value)) => metadata[i].1 = value.clone(),
            (Some(i), None) => {
                metadata.remove(i);
            }
            (None, Some(value)) => metadata.push((key.to_owned(), value.clone())),
            (None, None) => {}
        }
    }

    /// The metadata value for `key`, if it matches `expected_type`.
    pub fn metadata_value(
        &self,
        key: &str,
        expected_type: Option<&glib::VariantTy>,
    ) -> Option<glib::Variant> {
        self.imp()
            .metadata
            .borrow()
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .filter(|v| expected_type.is_none_or(|t| v.is_type(t)))
    }

    /// Typed version of [`SessionItem::set_metadata_value`].
    pub fn set_metadata(&self, key: &str, value: impl ToVariant) {
        self.set_metadata_value(key, Some(&value.to_variant()));
    }

    /// Typed version of [`SessionItem::metadata_value`].
    pub fn metadata<T: glib::variant::FromVariant>(&self, key: &str) -> Option<T> {
        self.metadata_value(key, None)?.get()
    }

    /// The type of the metadata value for `key`, if present.
    pub fn metadata_type(&self, key: &str) -> Option<glib::VariantType> {
        self.metadata_value(key, None).map(|v| v.type_().to_owned())
    }

    pub fn has_metadata(&self, key: &str) -> bool {
        self.metadata_value(key, None).is_some()
    }

    pub fn has_metadata_with_type(&self, key: &str, expected_type: &glib::VariantTy) -> bool {
        self.metadata_type(key)
            .is_some_and(|t| t.as_str() == expected_type.as_str())
    }

    pub(crate) fn to_variant_dict(&self) -> glib::Variant {
        let mut dict = Vec::new();
        // Nested values are boxed twice, as the C library writes them.
        if let Some(position) = self.position() {
            let position = glib::Variant::from_variant(&position.to_variant());
            dict.push(("position".to_owned(), position));
        }
        for (key, value) in [
            ("id", self.id()),
            ("module-name", self.module_name()),
            ("type-hint", self.type_hint()),
            ("workspace", self.workspace()),
        ] {
            if let Some(value) = value {
                dict.push((key.to_owned(), value.to_variant()));
            }
        }
        let metadata = self.imp().metadata.borrow();
        if !metadata.is_empty() {
            let metadata = vardict(
                metadata
                    .iter()
                    .map(|(k, v)| (k.clone(), glib::Variant::from_variant(v))),
            );
            dict.push(("metadata".to_owned(), metadata));
        }
        vardict(dict)
    }

    pub(crate) fn from_variant_dict(variant: &glib::Variant) -> Result<Self, glib::Error> {
        if !variant.is_type(glib::VariantTy::VARDICT) {
            return Err(crate::session::invalid_data(
                "session item is not a dictionary",
            ));
        }
        let this = Self::new();
        for (key, value) in entries(variant) {
            let string = || value.get::<String>();
            match key.as_str() {
                "id" => this.set_id(string()),
                "module-name" => this.set_module_name(string()),
                "type-hint" => this.set_type_hint(string()),
                "workspace" => this.set_workspace(string()),
                "position" => {
                    let dict = value.as_variant().unwrap_or_else(|| value.clone());
                    if dict.is_type(glib::VariantTy::VARDICT) {
                        this.set_position(Some(Position::from_variant(&dict)));
                    }
                }
                "metadata" if value.is_type(glib::VariantTy::VARDICT) => {
                    for (key, value) in entries(&value) {
                        let value = value.as_variant().unwrap_or(value);
                        this.set_metadata_value(&key, Some(&value));
                    }
                }
                _ => {}
            }
        }
        Ok(this)
    }
}
