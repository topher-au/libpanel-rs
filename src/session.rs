use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;

use crate::session_item::vardict;
use crate::SessionItem;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Session {
        pub items: RefCell<Vec<SessionItem>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Session {
        const NAME: &'static str = "PanelSession";
        type Type = super::Session;
    }

    impl ObjectImpl for Session {}
}

glib::wrapper! {
    /// A serializable list of [`SessionItem`]s used to restore a window.
    pub struct Session(ObjectSubclass<imp::Session>);
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn invalid_data(message: &str) -> glib::Error {
    glib::Error::new(gio::IOErrorEnum::InvalidData, message)
}

impl Session {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Deserializes a session written by [`Session::to_variant`], which uses
    /// the same format as the C library.
    pub fn from_variant(variant: &glib::Variant) -> Result<Self, glib::Error> {
        let dict = variant
            .is_type(glib::VariantTy::VARDICT)
            .then(|| glib::VariantDict::new(Some(variant)));
        let version = dict
            .as_ref()
            .and_then(|d| d.lookup::<u32>("version").ok().flatten());
        let (Some(dict), Some(1)) = (dict, version) else {
            return Err(invalid_data("Invalid version number in serialized session"));
        };

        let items = dict
            .lookup_value(
                "items",
                Some(glib::VariantTy::new("av").expect("valid type")),
            )
            .ok_or_else(|| invalid_data("items missing from variant"))?;

        let this = Self::new();
        for item in items.iter() {
            let item = item
                .as_variant()
                .ok_or_else(|| invalid_data("session item is not boxed"))?;
            this.append(&SessionItem::from_variant_dict(&item)?);
        }
        Ok(this)
    }

    /// Serializes the session to an `a{sv}` variant.
    pub fn to_variant(&self) -> glib::Variant {
        let items = glib::Variant::array_from_iter::<glib::Variant>(
            self.imp()
                .items
                .borrow()
                .iter()
                .map(|item| glib::Variant::from_variant(&item.to_variant_dict())),
        );
        vardict([
            ("version".to_owned(), 1u32.to_variant()),
            ("items".to_owned(), items),
        ])
    }

    pub fn n_items(&self) -> u32 {
        self.imp().items.borrow().len() as u32
    }

    pub fn item(&self, position: u32) -> Option<SessionItem> {
        self.imp().items.borrow().get(position as usize).cloned()
    }

    pub fn append(&self, item: &SessionItem) {
        self.imp().items.borrow_mut().push(item.clone());
    }

    pub fn prepend(&self, item: &SessionItem) {
        self.insert(0, item);
    }

    /// Inserts `item` at `position`, or at the end if beyond it.
    pub fn insert(&self, position: u32, item: &SessionItem) {
        let mut items = self.imp().items.borrow_mut();
        let position = (position as usize).min(items.len());
        items.insert(position, item.clone());
    }

    pub fn remove(&self, item: &SessionItem) {
        let position = self.imp().items.borrow().iter().position(|i| i == item);
        if let Some(position) = position {
            self.remove_at(position as u32);
        }
    }

    pub fn remove_at(&self, position: u32) {
        let mut items = self.imp().items.borrow_mut();
        if (position as usize) < items.len() {
            let item = items.remove(position as usize);
            drop(items);
            drop(item);
        }
    }

    pub fn lookup_by_id(&self, id: &str) -> Option<SessionItem> {
        self.imp()
            .items
            .borrow()
            .iter()
            .find(|item| item.id().as_deref() == Some(id))
            .cloned()
    }
}
