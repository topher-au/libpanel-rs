//! A menu made of the items of other menu models, updated as they change.

use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::rc::Rc;

type Models = Rc<RefCell<Vec<(gio::MenuModel, glib::SignalHandlerId)>>>;

/// Concatenates the items of several menu models.
///
/// The C library implements its own `GMenuModel`. This keeps a [`gio::Menu`]
/// holding copies of the items, which presents the same structure.
#[derive(Default)]
pub struct JoinedMenu {
    menu: gio::Menu,
    models: Models,
}

fn rebuild(menu: &gio::Menu, models: &Models) {
    let sources: Vec<_> = models.borrow().iter().map(|(m, _)| m.clone()).collect();
    menu.remove_all();
    for source in sources {
        for i in 0..source.n_items() {
            menu.append_item(&gio::MenuItem::from_model(&source, i));
        }
    }
}

impl JoinedMenu {
    pub(crate) fn menu(&self) -> &gio::Menu {
        &self.menu
    }

    pub(crate) fn n_joined(&self) -> usize {
        self.models.borrow().len()
    }

    fn insert(&self, index: usize, model: &gio::MenuModel) {
        let menu = self.menu.downgrade();
        let models = Rc::downgrade(&self.models);
        let handler = model.connect_items_changed(move |_, _, _, _| {
            if let (Some(menu), Some(models)) = (menu.upgrade(), models.upgrade()) {
                rebuild(&menu, &models);
            }
        });
        self.models
            .borrow_mut()
            .insert(index, (model.clone(), handler));
        rebuild(&self.menu, &self.models);
    }

    pub(crate) fn append_menu(&self, model: &impl IsA<gio::MenuModel>) {
        self.insert(self.n_joined(), model.upcast_ref());
    }

    pub(crate) fn prepend_menu(&self, model: &impl IsA<gio::MenuModel>) {
        self.insert(0, model.upcast_ref());
    }

    pub(crate) fn remove_index(&self, index: usize) {
        if index < self.n_joined() {
            let (model, handler) = self.models.borrow_mut().remove(index);
            model.disconnect(handler);
            rebuild(&self.menu, &self.models);
        }
    }
}

impl Drop for JoinedMenu {
    fn drop(&mut self) {
        for (model, handler) in self.models.take() {
            model.disconnect(handler);
        }
    }
}
