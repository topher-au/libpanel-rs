use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::OnceCell;

use crate::util;
use crate::{Frame, Grid, Paned};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct GridColumn {
        pub rows: OnceCell<Paned>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for GridColumn {
        const NAME: &'static str = "PanelGridColumn";
        type Type = super::GridColumn;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("panelgridcolumn");
            class.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for GridColumn {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_hexpand(true);
            let rows = Paned::new();
            rows.set_orientation(gtk::Orientation::Vertical);
            rows.set_parent(&*obj);
            self.rows.set(rows).expect("constructed once");
        }

        fn dispose(&self) {
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for GridColumn {}
}

glib::wrapper! {
    /// A column of [`Frame`]s within a [`Grid`].
    pub struct GridColumn(ObjectSubclass<imp::GridColumn>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for GridColumn {
    fn default() -> Self {
        Self::new()
    }
}

impl GridColumn {
    pub fn new() -> Self {
        glib::Object::new()
    }

    fn rows(&self) -> &Paned {
        self.imp().rows.get().expect("set when constructed")
    }

    /// Whether the column has no rows.
    pub fn is_empty(&self) -> bool {
        self.rows().n_children() == 0
    }

    pub fn most_recent_frame(&self) -> Option<Frame> {
        self.row(0)
    }

    /// The frame at `row`, creating frames as necessary. Returns `None` if
    /// frames need to be created but the column is not within a grid.
    pub fn row(&self, row: u32) -> Option<Frame> {
        while self.rows().n_children() <= row {
            let frame = util::ancestor::<Grid>(self)?.create_frame()?;
            self.rows().append(&frame);
        }
        self.rows().nth_child(row).and_downcast()
    }

    pub fn n_rows(&self) -> u32 {
        self.rows().n_children()
    }

    /// Calls `f` for every frame in the column.
    pub fn foreach_frame(&self, mut f: impl FnMut(&Frame)) {
        for frame in self.frames() {
            f(&frame);
        }
    }

    pub(crate) fn frames(&self) -> Vec<Frame> {
        let rows = self.rows();
        (0..rows.n_children())
            .filter_map(|i| rows.nth_child(i).and_downcast())
            .collect()
    }

    pub(crate) fn prepend_frame(&self) {
        let Some(frame) = util::ancestor::<Grid>(self).and_then(|g| g.create_frame()) else {
            return;
        };
        self.rows().prepend(&frame);
    }
}
