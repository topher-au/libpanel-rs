use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

const ATTRIBUTE_BEFORE: &str = "before";
const ATTRIBUTE_AFTER: &str = "after";
const ATTRIBUTE_MERGE_ID: &str = "libpanel-merge-id";
const ATTRIBUTE_LINK_ID: &str = "ide-link-id";

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct MenuManager {
        pub last_merge_id: Cell<u32>,
        pub models: RefCell<BTreeMap<String, gio::Menu>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MenuManager {
        const NAME: &'static str = "PanelMenuManager";
        type Type = super::MenuManager;
    }

    impl ObjectImpl for MenuManager {}
}

glib::wrapper! {
    /// Merges menus from several sources into menus identified by their id.
    ///
    /// Items may be positioned relative to others with the "before" and
    /// "after" attributes, naming the id or label of another item.
    pub struct MenuManager(ObjectSubclass<imp::MenuManager>);
}

impl Default for MenuManager {
    fn default() -> Self {
        Self::new()
    }
}

/// The id given to `object` in the UI file it was built from.
fn object_id(object: &impl IsA<glib::Object>) -> Option<String> {
    let object = object.upcast_ref::<glib::Object>();
    if let Some(buildable) = object.dynamic_cast_ref::<gtk::Buildable>() {
        return buildable.buildable_id().map(Into::into);
    }
    // SAFETY: GtkBuilder stores the id of non-buildable objects under this key
    // as a nul terminated string owned by the object.
    unsafe {
        let id = object.data::<std::ffi::c_char>("gtk-builder-id")?;
        std::ffi::CStr::from_ptr(id.as_ptr())
            .to_str()
            .ok()
            .map(str::to_owned)
    }
}

fn string_attribute(model: &impl IsA<gio::MenuModel>, index: i32, name: &str) -> Option<String> {
    model
        .item_attribute_value(index, name, Some(glib::VariantTy::STRING))
        .and_then(|v| v.get())
}

fn contains_attribute(model: &gio::Menu, name: &str, value: &str) -> bool {
    (0..model.n_items()).any(|i| string_attribute(model, i, name).as_deref() == Some(value))
}

/// Whether `menu` already has an item equivalent to the described one.
fn menu_contains(menu: &gio::Menu, item: &gio::MenuItem) -> bool {
    let attribute = |name: &str| {
        item.attribute_value(name, Some(glib::VariantTy::STRING))
            .and_then(|v| v.get::<String>())
    };
    if let Some(link_id) = attribute(ATTRIBUTE_LINK_ID) {
        if contains_attribute(menu, ATTRIBUTE_LINK_ID, &link_id) {
            return true;
        }
    }
    if let Some(id) = attribute("id").filter(|id| !id.is_empty()) {
        if !contains_attribute(menu, "id", &id) {
            return false;
        }
    }
    attribute(gio::MENU_ATTRIBUTE_LABEL.as_str())
        .is_some_and(|label| contains_attribute(menu, "label", &label))
}

/// Creates an item with all attributes of the item at `index`.
fn copy_attributes(model: &impl IsA<gio::MenuModel>, index: i32) -> gio::MenuItem {
    let item = gio::MenuItem::new(None, None);
    let attributes = model.iterate_item_attributes(index);
    while let Some((name, value)) = attributes.next() {
        item.set_attribute_value(&name, Some(&value));
    }
    item
}

/// Creates a copy of the item at `index`, including its links.
fn copy_item(menu: &gio::Menu, index: i32) -> gio::MenuItem {
    let item = copy_attributes(menu, index);
    let links = menu.iterate_item_links(index);
    while let Some((name, model)) = links.next() {
        item.set_link(&name, Some(&model));
    }
    item
}

fn move_item(menu: &gio::Menu, from: i32, to: i32) {
    let item = copy_item(menu, from);
    menu.remove(from);
    menu.insert_item(to, &item);
}

/// Whether the item at `index` is the one referred to by `target`.
fn matches_target(menu: &gio::Menu, index: i32, target: &str) -> bool {
    ["id", "label"]
        .iter()
        .any(|name| string_attribute(menu, index, name).as_deref() == Some(target))
}

/// Reorders items to satisfy their "before" and "after" attributes.
fn resolve_constraints(menu: &gio::Menu) {
    let n_items = menu.n_items();
    // Contradicting constraints would move items forever.
    let mut budget = n_items.saturating_mul(n_items).saturating_add(1);

    let mut i = 0;
    while i < n_items {
        if let Some(after) = string_attribute(menu, i, ATTRIBUTE_AFTER) {
            let target = (i + 1..n_items)
                .rev()
                .find(|&j| matches_target(menu, j, &after));
            if let Some(j) = target.filter(|_| budget > 0) {
                move_item(menu, i, j);
                budget -= 1;
                // Another item now occupies this position.
                continue;
            }
        }
        i += 1;
    }

    let mut i = n_items - 1;
    while i >= 0 {
        if let Some(before) = string_attribute(menu, i, ATTRIBUTE_BEFORE) {
            let target = (0..i).find(|&j| matches_target(menu, j, &before));
            if let Some(j) = target.filter(|_| budget > 0) {
                move_item(menu, i, j);
                budget -= 1;
                continue;
            }
        }
        i -= 1;
    }
}

impl MenuManager {
    pub fn new() -> Self {
        glib::Object::new()
    }

    fn next_merge_id(&self) -> u32 {
        let id = self.imp().last_merge_id.get() + 1;
        self.imp().last_merge_id.set(id);
        id
    }

    fn merge_model(&self, menu: &gio::Menu, model: &gio::MenuModel, merge_id: u32) {
        for i in 0..model.n_items() {
            let item = copy_attributes(model, i);
            item.set_attribute_value(ATTRIBUTE_MERGE_ID, Some(&merge_id.to_variant()));

            let links = model.iterate_item_links(i);
            while let Some((name, link)) = links.next() {
                let Some(link_id) = object_id(&link) else {
                    glib::g_warning!(
                        "Panel",
                        "Link of type \"{}\" missing \"id=\". Merging will not be possible.",
                        name
                    );
                    continue;
                };
                let internal = self.imp().models.borrow().get(&link_id).cloned();
                let Some(internal) = internal else {
                    glib::g_warning!("Panel", "linked menu {} has not been created", link_id);
                    continue;
                };
                item.set_attribute_value(ATTRIBUTE_LINK_ID, Some(&link_id.to_variant()));
                item.set_link(&name, Some(&internal));
            }

            if menu_contains(menu, &item) {
                continue;
            }
            menu.append_item(&item);
            resolve_constraints(menu);
            resolve_constraints(menu);
        }
    }

    fn merge_builder(&self, builder: &gtk::Builder) -> u32 {
        let merge_id = self.next_merge_id();
        let menus: Vec<(String, gio::MenuModel)> = builder
            .objects()
            .into_iter()
            .filter_map(|object| object.downcast::<gio::MenuModel>().ok())
            .filter_map(|menu| match object_id(&menu) {
                Some(id) => Some((id, menu)),
                None => {
                    glib::g_warning!("Panel", "menu without identifier, implausible");
                    None
                }
            })
            .collect();

        // Create every menu first so that links between them can be resolved.
        for (id, _) in &menus {
            self.menu_by_id(id);
        }
        for (id, model) in &menus {
            let menu = self.menu_by_id(id);
            self.merge_model(&menu, model, merge_id);
        }
        merge_id
    }

    /// Merges the menus of a UI file. Returns an id for
    /// [`MenuManager::remove`].
    pub fn add_filename(&self, filename: impl AsRef<std::path::Path>) -> Result<u32, glib::Error> {
        let builder = gtk::Builder::new();
        builder.add_from_file(filename)?;
        Ok(self.merge_builder(&builder))
    }

    /// Like [`MenuManager::add_filename`] for a GResource path or
    /// `resource://` URI.
    pub fn add_resource(&self, resource: &str) -> Result<u32, glib::Error> {
        let path = resource.strip_prefix("resource://").unwrap_or(resource);
        let builder = gtk::Builder::new();
        builder.add_from_resource(path)?;
        Ok(self.merge_builder(&builder))
    }

    /// Merges the items of `menu_model` into the menu `menu_id`.
    pub fn merge(&self, menu_id: &str, menu_model: &impl IsA<gio::MenuModel>) -> u32 {
        let merge_id = self.next_merge_id();
        let menu = self.menu_by_id(menu_id);
        self.merge_model(&menu, menu_model.upcast_ref(), merge_id);
        merge_id
    }

    /// Removes the items added by one merge.
    pub fn remove(&self, merge_id: u32) {
        let menus: Vec<_> = self.imp().models.borrow().values().cloned().collect();
        for menu in menus {
            for i in (0..menu.n_items()).rev() {
                let id = menu
                    .item_attribute_value(i, ATTRIBUTE_MERGE_ID, Some(glib::VariantTy::UINT32))
                    .and_then(|v| v.get::<u32>());
                if id == Some(merge_id) {
                    menu.remove(i);
                }
            }
        }
    }

    /// The menu with the given id, created empty if necessary.
    pub fn menu_by_id(&self, menu_id: &str) -> gio::Menu {
        self.imp()
            .models
            .borrow_mut()
            .entry(menu_id.to_owned())
            .or_default()
            .clone()
    }

    /// The ids of all menus, sorted.
    pub fn menu_ids(&self) -> Vec<String> {
        self.imp().models.borrow().keys().cloned().collect()
    }

    /// Changes one string attribute of the item at `position`.
    pub fn set_attribute_string(
        &self,
        menu: &gio::Menu,
        position: u32,
        attribute: &str,
        value: &str,
    ) {
        let Some(position) = i32::try_from(position).ok().filter(|&p| p < menu.n_items()) else {
            glib::g_critical!("Panel", "Menu position out of range");
            return;
        };
        let item = copy_item(menu, position);
        item.set_attribute_value(attribute, Some(&value.to_variant()));
        menu.remove(position);
        menu.insert_item(position, &item);
    }

    /// The menu and position of the item with the given id.
    pub fn find_item_by_id(&self, id: &str) -> Option<(gio::Menu, u32)> {
        self.imp().models.borrow().values().find_map(|menu| {
            (0..menu.n_items())
                .find(|&i| string_attribute(menu, i, "id").as_deref() == Some(id))
                .map(|i| (menu.clone(), i as u32))
        })
    }
}
