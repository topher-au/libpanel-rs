use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::{OnceCell, RefCell};
use std::future::Future;

use crate::prelude::*;
use crate::subclass::{class_struct, parent_vtable};
use crate::util;
use crate::{Area, ChangesDialog, Dock, Frame, FrameTabBar, GridColumn, Paned, Position, Widget};

mod imp {
    use super::*;

    #[repr(C)]
    pub struct GridClass {
        pub parent_class: gtk::ffi::GtkWidgetClass,
        pub create_frame: fn(&super::Grid) -> Option<Frame>,
    }

    class_struct!(GridClass, Grid, gtk::Widget);

    fn create_frame_default(grid: &super::Grid) -> Option<Frame> {
        if let Some(dock) = util::ancestor::<Dock>(grid) {
            let position = Position::new();
            position.set_area(Area::Center);
            return Some(dock.create_frame(&position));
        }
        let frame = Frame::new();
        frame.set_header(Some(&FrameTabBar::new()));
        Some(frame)
    }

    #[derive(Default)]
    pub struct Grid {
        pub columns: OnceCell<Paned>,
        /// Frames ordered by how recently they held focus.
        pub frame_mru: RefCell<Vec<Frame>>,
        pub focus_handler: RefCell<Option<(gtk::Window, glib::SignalHandlerId)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Grid {
        const NAME: &'static str = "PanelGrid";
        type Type = super::Grid;
        type ParentType = gtk::Widget;
        type Class = GridClass;
        type Interfaces = (gtk::Buildable,);

        fn class_init(class: &mut Self::Class) {
            class.create_frame = create_frame_default;
            class.set_css_name("panelgrid");
            class.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Grid {
        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> =
                std::sync::OnceLock::new();
            SIGNALS.get_or_init(|| {
                vec![glib::subclass::Signal::builder("create-frame")
                    .return_type::<Option<Frame>>()
                    .run_last()
                    .accumulator(|_, _, value| std::ops::ControlFlow::Break(value.clone()))
                    .class_handler(|values| {
                        let obj = values[0].get::<super::Grid>().unwrap();
                        Some((obj.class().as_ref().create_frame)(&obj).to_value())
                    })
                    .build()]
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            let columns = Paned::new();
            columns.set_orientation(gtk::Orientation::Horizontal);
            columns.set_parent(&*obj);
            self.columns.set(columns).expect("constructed once");
            obj.prepend_column();
        }

        fn dispose(&self) {
            self.disconnect_focus();
            self.frame_mru.take();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for Grid {
        fn root(&self) {
            self.parent_root();
            self.disconnect_focus();
            let Some(window) = self.obj().root().and_downcast::<gtk::Window>() else {
                return;
            };
            let weak = self.obj().downgrade();
            let handler = window.connect_focus_widget_notify(move |window| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_set_focus(window);
                }
            });
            self.focus_handler.replace(Some((window, handler)));
        }

        fn unroot(&self) {
            self.disconnect_focus();
            self.parent_unroot();
        }
    }

    impl BuildableImpl for Grid {
        fn add_child(&self, builder: &gtk::Builder, child: &glib::Object, type_: Option<&str>) {
            let obj = self.obj();
            if let Some(column) = child.downcast_ref::<GridColumn>() {
                let columns = obj.columns();
                if columns.n_children() == 1 {
                    let first = columns.nth_child(0).and_downcast::<GridColumn>();
                    if let Some(first) = first.filter(|c| c.is_empty()) {
                        columns.remove(&first);
                    }
                }
                columns.append(column);
                obj.columns_changed();
            } else if let Some(widget) = child.downcast_ref::<Widget>() {
                obj.add(widget);
            } else {
                self.parent_add_child(builder, child, type_);
            }
        }
    }

    impl Grid {
        fn disconnect_focus(&self) {
            if let Some((window, handler)) = self.focus_handler.take() {
                window.disconnect(handler);
            }
        }

        fn on_set_focus(&self, window: &gtk::Window) {
            let obj = self.obj();
            let Some(focus) = gtk::prelude::GtkWindowExt::focus(window) else {
                return;
            };
            let Some(frame) = util::ancestor::<Frame>(&focus) else {
                return;
            };
            if util::ancestor::<super::Grid>(&focus).as_ref() != Some(&*obj) {
                return;
            }
            {
                let mut mru = self.frame_mru.borrow_mut();
                mru.retain(|f| *f != frame);
                mru.insert(0, frame);
            }
            obj.update_focus();
        }
    }
}

glib::wrapper! {
    /// Columns and rows of [`Frame`]s, typically holding documents.
    pub struct Grid(ObjectSubclass<imp::Grid>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Grid {
    fn default() -> Self {
        Self::new()
    }
}

impl Grid {
    pub fn new() -> Self {
        glib::Object::new()
    }

    fn columns(&self) -> &Paned {
        self.imp().columns.get().expect("set when constructed")
    }

    fn existing_columns(&self) -> Vec<GridColumn> {
        let columns = self.columns();
        (0..columns.n_children())
            .filter_map(|i| columns.nth_child(i).and_downcast())
            .collect()
    }

    fn frames(&self) -> Vec<Frame> {
        self.existing_columns()
            .iter()
            .flat_map(|c| c.frames())
            .collect()
    }

    pub(crate) fn create_frame(&self) -> Option<Frame> {
        self.emit_by_name("create-frame", &[])
    }

    /// Highlights the most recently focused frame.
    pub(crate) fn update_focus(&self) {
        let (first, second) = {
            let mru = self.imp().frame_mru.borrow();
            (mru.first().cloned(), mru.get(1).cloned())
        };
        if let Some(second) = second {
            second.remove_css_class("has-focus");
        }
        if let Some(first) = first {
            first.add_css_class("has-focus");
        }
    }

    pub(crate) fn drop_frame_mru(&self, frame: &Frame) {
        self.imp().frame_mru.borrow_mut().retain(|f| f != frame);
        self.update_focus();
    }

    /// The column and row containing `widget`.
    pub(crate) fn frame_position(&self, widget: &impl IsA<gtk::Widget>) -> Option<(u32, u32)> {
        let widget = widget.as_ref();
        self.existing_columns()
            .iter()
            .enumerate()
            .filter(|(_, column)| widget.is_ancestor(*column))
            .find_map(|(i, column)| {
                column
                    .frames()
                    .iter()
                    .position(|frame| {
                        widget == frame.upcast_ref::<gtk::Widget>() || widget.is_ancestor(frame)
                    })
                    .map(|j| (i as u32, j as u32))
            })
    }

    fn columns_changed(&self) {
        for column in self.existing_columns() {
            column.set_hexpand(true);
        }
        self.update_closeable();
    }

    pub(crate) fn prepend_column(&self) {
        self.columns().prepend(&GridColumn::new());
        self.columns_changed();
    }

    /// Moves `widget` into the frame at `column` and `row`.
    pub(crate) fn reposition(&self, widget: &Widget, column: u32, row: u32, force_row: bool) {
        let Some(frame) = util::ancestor::<Frame>(widget) else {
            return;
        };
        let column = self.column(column);
        let row = if force_row {
            row
        } else {
            row.min(column.n_rows().saturating_sub(1))
        };
        let Some(new_frame) = column.row(row) else {
            return;
        };
        if frame != new_frame {
            frame.transfer(widget, &new_frame, None);
        }
    }

    pub(crate) fn remove_column(&self, column: &GridColumn) {
        self.columns().remove(column);
        self.columns_changed();
    }

    /// Removes `column` if it no longer contains pages and is not the last.
    pub(crate) fn collapse(&self, column: &GridColumn) {
        let mut n_columns = self.n_columns();
        let has_pages = column.frames().iter().any(|f| !f.empty());
        if !has_pages && n_columns > 1 {
            self.remove_column(column);
            n_columns -= 1;
        }
        if n_columns < 2 {
            self.remove_css_class("multi-column");
        }
        self.update_closeable();
    }

    /// Frames may be closed unless there is only one.
    pub(crate) fn update_closeable(&self) {
        let columns = self.existing_columns();
        let single = columns.len() == 1 && columns[0].n_rows() == 1;
        for frame in columns.iter().flat_map(|c| c.frames()) {
            frame.set_closeable(!single);
        }
    }
}

pub trait PanelGridExt: IsA<Grid> {
    /// The column holding the most recently focused frame.
    fn most_recent_column(&self) -> GridColumn {
        let this = self.upcast_ref::<Grid>();
        let recent = this.imp().frame_mru.borrow().first().cloned();
        let column = match recent {
            Some(frame) => util::ancestor::<GridColumn>(&frame),
            None => this.columns().nth_child(0).and_downcast(),
        };
        column.unwrap_or_else(|| {
            this.prepend_column();
            this.column(0)
        })
    }

    /// The most recently focused frame.
    fn most_recent_frame(&self) -> Option<Frame> {
        let this = self.upcast_ref::<Grid>();
        let recent = this.imp().frame_mru.borrow().first().cloned();
        recent.or_else(|| this.most_recent_column().most_recent_frame())
    }

    /// Calls `f` for every frame in the grid.
    fn foreach_frame(&self, mut f: impl FnMut(&Frame)) {
        for frame in self.upcast_ref::<Grid>().frames() {
            f(&frame);
        }
    }

    /// Adds `widget` to an empty frame, or else the most recent one.
    fn add(&self, widget: &impl IsA<Widget>) {
        let this = self.upcast_ref::<Grid>();
        let recent = this.most_recent_frame();
        let empty = this.frames().into_iter().find(|f| f.empty());
        match empty.or(recent) {
            Some(frame) => frame.add(widget),
            None => glib::g_critical!("Panel", "PanelGrid has no frame to add the widget to"),
        }
    }

    fn n_columns(&self) -> u32 {
        self.upcast_ref::<Grid>().columns().n_children()
    }

    /// The column at `column`, creating columns as necessary.
    fn column(&self, column: u32) -> GridColumn {
        let this = self.upcast_ref::<Grid>();
        while this.columns().n_children() <= column {
            this.columns().append(&GridColumn::new());
            this.columns_changed();
        }
        if column > 0 {
            this.add_css_class("multi-column");
        }
        this.columns()
            .nth_child(column)
            .and_downcast()
            .expect("columns only contain PanelGridColumn")
    }

    fn insert_column(&self, position: u32) {
        let this = self.upcast_ref::<Grid>();
        let position = i32::try_from(position).unwrap_or(i32::MAX);
        this.columns().insert(position, &GridColumn::new());
        this.columns_changed();
    }

    /// Asks the user what to do with unsaved changes. Resolves successfully
    /// if it is fine to close the grid.
    fn agree_to_close_future(&self) -> impl Future<Output = Result<(), glib::Error>> + 'static {
        let this = self.upcast_ref::<Grid>();
        let dialog = ChangesDialog::new();
        for frame in this.frames() {
            for delegate in (0..frame.n_pages())
                .filter_map(|i| frame.page(i))
                .filter_map(|page| page.save_delegate())
            {
                dialog.add_delegate(&delegate);
            }
        }
        dialog.run_future(Some(this.upcast_ref()))
    }

    /// Connects to "create-frame". The first handler provides the frame.
    fn connect_create_frame<F: Fn(&Self) -> Frame + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("create-frame", false, move |values| {
            Some(f(&values[0].get::<Self>().unwrap()).to_value())
        })
    }
}

impl<T: IsA<Grid>> PanelGridExt for T {}

/// Virtual methods of [`Grid`].
pub trait PanelGridImpl: WidgetImpl + ObjectSubclass<Type: IsA<Grid>> {
    /// Class handler of "create-frame".
    fn create_frame(&self) -> Option<Frame> {
        self.parent_create_frame()
    }
}

pub trait PanelGridImplExt: PanelGridImpl {
    fn parent_create_frame(&self) -> Option<Frame> {
        let obj = self.obj();
        (parent_vtable!(imp::GridClass).create_frame)(obj.upcast_ref())
    }
}

impl<T: PanelGridImpl> PanelGridImplExt for T {}

unsafe impl<T: PanelGridImpl> IsSubclassable<T> for Grid {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<T>(class);
        class.as_mut().create_frame = |obj| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelGridImpl::create_frame(obj.imp())
        };
    }
}
