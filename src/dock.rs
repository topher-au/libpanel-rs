use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, OnceCell, RefCell};

use crate::maximized_controls::MaximizedControls;
use crate::prelude::*;
use crate::resizer::Resizer;
use crate::subclass::{class_struct, parent_vtable};
use crate::util;
use crate::{Area, DockChild, Frame, FrameTabBar, Grid, GridColumn, Paned, Position, Widget};

/// The areas surrounding the center of a dock.
const SIDES: [Area; 4] = [Area::Start, Area::End, Area::Top, Area::Bottom];

/// Where an area is attached in the grid: column, row, width, height, and
/// the orientation of the panels within.
fn grid_position(area: Area) -> (i32, i32, i32, i32, gtk::Orientation) {
    use gtk::Orientation::{Horizontal, Vertical};
    match area {
        Area::Start => (0, 0, 1, 3, Vertical),
        Area::End => (2, 0, 1, 3, Vertical),
        Area::Top => (1, 0, 1, 1, Horizontal),
        Area::Bottom => (1, 2, 1, 1, Horizontal),
        Area::Center => (1, 1, 1, 1, Horizontal),
    }
}

/// Sets the "horizontal" or "vertical" style class and accessible property.
pub(crate) fn update_orientation(widget: &impl IsA<gtk::Widget>, orientation: gtk::Orientation) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let (add, remove) = match orientation {
        gtk::Orientation::Horizontal => ("horizontal", "vertical"),
        _ => ("vertical", "horizontal"),
    };
    widget.remove_css_class(remove);
    widget.add_css_class(add);
    widget.update_property(&[gtk::accessible::Property::Orientation(orientation)]);
}

mod imp {
    use super::*;

    #[repr(C)]
    pub struct DockClass {
        pub parent_class: gtk::ffi::GtkWidgetClass,
        pub panel_drag_begin: fn(&super::Dock, &Widget),
        pub panel_drag_end: fn(&super::Dock, &Widget),
    }

    class_struct!(DockClass, Dock, gtk::Widget);

    /// Defines the accessors for the reveal state and size of one side.
    macro_rules! side {
        ($area:expr, $reveal:ident, $set_reveal:ident, $notify_reveal:ident,
         $can_reveal:ident, $size:ident, $set_size:ident) => {
            fn $reveal(&self) -> bool {
                self.reveal[$area as usize].get()
            }

            fn $set_reveal(&self, reveal: bool) {
                self.reveal[$area as usize].set(reveal);
                if self.set_child_reveal($area, reveal) {
                    self.obj().$notify_reveal();
                }
            }

            fn $can_reveal(&self) -> bool {
                self.can_reveal($area)
            }

            fn $size(&self) -> i32 {
                self.child_for_area($area)
                    .map(|c| c.drag_position())
                    .filter(|&size| size > 0)
                    .unwrap_or_else(|| self.sizes[$area as usize].get())
            }

            fn $set_size(&self, size: i32) {
                self.sizes[$area as usize].set(size);
                if let Some(child) = self.child_for_area($area) {
                    child.set_drag_position(size);
                }
            }
        };
    }

    #[derive(glib::Properties)]
    #[properties(wrapper_type = super::Dock, ext_trait = PanelDockPropertiesExt)]
    pub struct Dock {
        #[property(name = "reveal-start", get = Self::reveal_start, set = Self::set_reveal_start, explicit_notify)]
        pub reveal_start: std::marker::PhantomData<bool>,
        #[property(name = "reveal-end", get = Self::reveal_end, set = Self::set_reveal_end, explicit_notify)]
        pub reveal_end: std::marker::PhantomData<bool>,
        #[property(name = "reveal-top", get = Self::reveal_top, set = Self::set_reveal_top, explicit_notify)]
        pub reveal_top: std::marker::PhantomData<bool>,
        #[property(name = "reveal-bottom", get = Self::reveal_bottom, set = Self::set_reveal_bottom, explicit_notify)]
        pub reveal_bottom: std::marker::PhantomData<bool>,
        #[property(name = "can-reveal-start", get = Self::can_reveal_start)]
        pub can_reveal_start: std::marker::PhantomData<bool>,
        #[property(name = "can-reveal-end", get = Self::can_reveal_end)]
        pub can_reveal_end: std::marker::PhantomData<bool>,
        #[property(name = "can-reveal-top", get = Self::can_reveal_top)]
        pub can_reveal_top: std::marker::PhantomData<bool>,
        #[property(name = "can-reveal-bottom", get = Self::can_reveal_bottom)]
        pub can_reveal_bottom: std::marker::PhantomData<bool>,
        #[property(name = "start-width", get = Self::start_width, set = Self::set_start_width, minimum = -1, default = -1)]
        pub start_width: std::marker::PhantomData<i32>,
        #[property(name = "end-width", get = Self::end_width, set = Self::set_end_width, minimum = -1, default = -1)]
        pub end_width: std::marker::PhantomData<i32>,
        #[property(name = "top-height", get = Self::top_height, set = Self::set_top_height, minimum = -1, default = -1)]
        pub top_height: std::marker::PhantomData<i32>,
        #[property(name = "bottom-height", get = Self::bottom_height, set = Self::set_bottom_height, minimum = -1, default = -1)]
        pub bottom_height: std::marker::PhantomData<i32>,

        /// Requested reveal state, indexed by [`Area`].
        pub reveal: [Cell<bool>; 4],
        /// Requested sizes, indexed by [`Area`].
        pub sizes: [Cell<i32>; 4],
        pub overlay: OnceCell<gtk::Overlay>,
        pub grid: OnceCell<gtk::Grid>,
        pub controls: OnceCell<MaximizedControls>,
        pub maximized: RefCell<Option<Widget>>,
    }

    impl Default for Dock {
        fn default() -> Self {
            Self {
                reveal_start: Default::default(),
                reveal_end: Default::default(),
                reveal_top: Default::default(),
                reveal_bottom: Default::default(),
                can_reveal_start: Default::default(),
                can_reveal_end: Default::default(),
                can_reveal_top: Default::default(),
                can_reveal_bottom: Default::default(),
                start_width: Default::default(),
                end_width: Default::default(),
                top_height: Default::default(),
                bottom_height: Default::default(),
                reveal: Default::default(),
                sizes: std::array::from_fn(|_| Cell::new(-1)),
                overlay: Default::default(),
                grid: Default::default(),
                controls: Default::default(),
                maximized: Default::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Dock {
        const NAME: &'static str = "PanelDock";
        type Type = super::Dock;
        type ParentType = gtk::Widget;
        type Class = DockClass;
        type Interfaces = (gtk::Buildable,);

        fn class_init(class: &mut Self::Class) {
            class.panel_drag_begin = |_, _| {};
            class.panel_drag_end = |_, _| {};

            class.install_action("page.unmaximize", None, |dock, _, _| {
                let maximized = dock.imp().maximized.borrow().clone();
                if let Some(page) = maximized {
                    page.unmaximize();
                    page.raise();
                    page.focus_default();
                }
            });
            class.add_binding_action(
                gdk::Key::F11,
                gdk::ModifierType::SHIFT_MASK,
                "page.unmaximize",
            );
            class.set_css_name("paneldock");
            class.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for Dock {
        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> =
                std::sync::OnceLock::new();
            SIGNALS.get_or_init(|| {
                use glib::subclass::Signal;
                vec![
                    Signal::builder("panel-drag-begin")
                        .param_types([Widget::static_type()])
                        .run_last()
                        .class_handler(|values| {
                            let obj = values[0].get::<super::Dock>().unwrap();
                            let widget = values[1].get::<Widget>().unwrap();
                            (obj.class().as_ref().panel_drag_begin)(&obj, &widget);
                            None
                        })
                        .build(),
                    Signal::builder("panel-drag-end")
                        .param_types([Widget::static_type()])
                        .run_last()
                        .class_handler(|values| {
                            let obj = values[0].get::<super::Dock>().unwrap();
                            let widget = values[1].get::<Widget>().unwrap();
                            (obj.class().as_ref().panel_drag_end)(&obj, &widget);
                            None
                        })
                        .build(),
                    Signal::builder("create-frame")
                        .param_types([Position::static_type()])
                        .return_type::<Option<Frame>>()
                        .run_last()
                        .accumulator(|_, _, value| std::ops::ControlFlow::Break(value.clone()))
                        .class_handler(|values| {
                            let position = values[1].get::<Position>().unwrap();
                            let frame = Frame::new();
                            if position.area() == Area::Center {
                                frame.set_header(Some(&FrameTabBar::new()));
                            }
                            Some(Some(frame).to_value())
                        })
                        .build(),
                    Signal::builder("adopt-widget")
                        .param_types([Widget::static_type()])
                        .return_type::<bool>()
                        .run_last()
                        .accumulator(crate::subclass::true_handled)
                        .class_handler(|_| Some(false.to_value()))
                        .build(),
                ]
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            let overlay = gtk::Overlay::new();
            let weak = obj.downgrade();
            overlay.connect_get_child_position(move |_, child| {
                // The maximized panel covers the whole dock.
                if child.is::<MaximizedControls>() {
                    return None;
                }
                let obj = weak.upgrade()?;
                let _ = child.preferred_size();
                Some(gdk::Rectangle::new(0, 0, obj.width(), obj.height()))
            });
            overlay.set_parent(&*obj);

            let grid = gtk::Grid::new();
            overlay.set_child(Some(&grid));

            let controls = MaximizedControls::new();
            controls.set_halign(gtk::Align::End);
            controls.set_valign(gtk::Align::Start);
            controls.set_visible(false);
            overlay.add_overlay(&controls);

            self.overlay.set(overlay).expect("constructed once");
            self.grid.set(grid).expect("constructed once");
            self.controls.set(controls).expect("constructed once");
        }

        fn dispose(&self) {
            self.obj().set_maximized(None);
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for Dock {}

    impl BuildableImpl for Dock {
        fn add_child(&self, _builder: &gtk::Builder, child: &glib::Object, type_: Option<&str>) {
            let Some(widget) = child.downcast_ref::<gtk::Widget>() else {
                return;
            };
            let area = match type_ {
                Some("start") => Area::Start,
                Some("end") => Area::End,
                Some("top") => Area::Top,
                Some("bottom") => Area::Bottom,
                _ => Area::Center,
            };
            let obj = self.obj();
            let (reveal, size) = match area {
                Area::Center => (true, -1),
                _ => (
                    self.reveal[area as usize].get(),
                    self.sizes[area as usize].get(),
                ),
            };

            if let Some(dock_child) = widget.downcast_ref::<DockChild>() {
                if size != -1 {
                    dock_child.set_drag_position(size);
                }
                let (left, top, width, height, _) = grid_position(area);
                self.attach(dock_child, left, top, width, height);
            } else {
                let dock_child = self.get_or_create_child(area);
                dock_child.set_drag_position(size);
                match widget.downcast_ref::<Widget>() {
                    Some(panel) if area != Area::Center => {
                        self.frame_for(&dock_child).add(panel);
                    }
                    _ => dock_child.set_child(Some(widget)),
                }
            }

            obj.notify_can_reveal(area);
            self.set_child_reveal(area, reveal);
        }

        fn internal_child(&self, builder: &gtk::Builder, name: &str) -> Option<glib::Object> {
            let area = match name {
                "start" => Area::Start,
                "end" => Area::End,
                "top" => Area::Top,
                "bottom" => Area::Bottom,
                "center" => Area::Center,
                _ => return self.parent_internal_child(builder, name),
            };
            Some(self.get_or_create_child(area).upcast())
        }
    }

    impl Dock {
        side!(
            Area::Start,
            reveal_start,
            set_reveal_start,
            notify_reveal_start,
            can_reveal_start,
            start_width,
            set_start_width
        );
        side!(
            Area::End,
            reveal_end,
            set_reveal_end,
            notify_reveal_end,
            can_reveal_end,
            end_width,
            set_end_width
        );
        side!(
            Area::Top,
            reveal_top,
            set_reveal_top,
            notify_reveal_top,
            can_reveal_top,
            top_height,
            set_top_height
        );
        side!(
            Area::Bottom,
            reveal_bottom,
            set_reveal_bottom,
            notify_reveal_bottom,
            can_reveal_bottom,
            bottom_height,
            set_bottom_height
        );

        pub(super) fn children(&self) -> Vec<DockChild> {
            match self.grid.get() {
                Some(grid) => util::children(grid)
                    .filter_map(|w| w.downcast().ok())
                    .collect(),
                None => Vec::new(),
            }
        }

        pub(super) fn child_for_area(&self, area: Area) -> Option<DockChild> {
            self.children().into_iter().find(|c| c.area() == area)
        }

        pub(super) fn can_reveal(&self, area: Area) -> bool {
            self.child_for_area(area).is_some_and(|c| !c.is_empty())
        }

        /// Reveals or hides the children of `area`. Returns whether anything
        /// changed.
        fn set_child_reveal(&self, area: Area, reveal: bool) -> bool {
            let child = self
                .children()
                .into_iter()
                .find(|c| c.area() == area && c.reveals_child() != reveal);
            let Some(child) = child else {
                return false;
            };
            child.set_reveal_child(reveal);
            if reveal {
                child.grab_focus();
            }
            true
        }

        fn on_child_empty(&self, child: &DockChild) {
            let area = child.area();
            if area == Area::Center {
                return;
            }
            if child.is_empty() {
                child.set_reveal_child(false);
            }
            self.obj().notify_can_reveal(area);
        }

        fn on_child_reveal(&self, child: &DockChild) {
            let area = child.area();
            if area == Area::Center {
                return;
            }
            let class = format!("{}-revealed", area.as_str());
            if child.reveals_child() {
                self.obj().add_css_class(&class);
            } else {
                self.obj().remove_css_class(&class);
            }
        }

        fn attach(&self, child: &DockChild, left: i32, top: i32, width: i32, height: i32) {
            let weak = self.obj().downgrade();
            child.connect_empty_notify(move |child| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_child_empty(child);
                }
            });
            let weak = self.obj().downgrade();
            child.connect_reveal_child_notify(move |child| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_child_reveal(child);
                }
            });
            if let Some(grid) = self.grid.get() {
                grid.attach(child, left, top, width, height);
            }
            self.on_child_empty(child);
            self.on_child_reveal(child);
        }

        pub(super) fn get_or_create_child(&self, area: Area) -> DockChild {
            if let Some(child) = self.child_for_area(area) {
                return child;
            }
            let child = DockChild::new(area);
            child.set_reveal_child(area == Area::Center);
            let (left, top, width, height, _) = grid_position(area);
            self.attach(&child, left, top, width, height);
            child
        }

        /// The first frame of a dock child, creating the paned and frame if
        /// necessary.
        pub(super) fn frame_for(&self, dock_child: &DockChild) -> Frame {
            if let Some(frame) = dock_child.child().and_then(|c| find_first_frame(&c)) {
                return frame;
            }
            let area = dock_child.area();
            let orientation = grid_position(area).4;
            let paned = match dock_child.child().and_downcast::<Paned>() {
                Some(paned) => paned,
                None => {
                    let paned = Paned::new();
                    paned.set_orientation(orientation);
                    dock_child.set_child(Some(paned.upcast_ref::<gtk::Widget>()));
                    paned
                }
            };
            let position = Position::new();
            position.set_area(area);
            let frame = self.obj().create_frame(&position);
            frame.set_orientation(orientation);
            paned.append(&frame);
            frame
        }

        pub(super) fn prepare_for_drag(&self, area: Area) {
            let child = match self.child_for_area(area) {
                Some(child) => child,
                None => {
                    let child = self.get_or_create_child(area);
                    self.frame_for(&child);
                    child
                }
            };
            child.set_dragging(true);
        }
    }

    fn find_first_frame(parent: &gtk::Widget) -> Option<Frame> {
        if let Some(frame) = parent.downcast_ref::<Frame>() {
            return Some(frame.clone());
        }
        util::children(parent).find_map(|child| match child.downcast::<Frame>() {
            Ok(frame) => Some(frame),
            Err(child) => child
                .downcast::<Resizer>()
                .ok()
                .and_then(|r| r.child())
                .and_downcast(),
        })
    }
}

pub use imp::PanelDockPropertiesExt;

glib::wrapper! {
    /// Panels along the start, end, top and bottom of a central area.
    pub struct Dock(ObjectSubclass<imp::Dock>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Dock {
    fn default() -> Self {
        Self::new()
    }
}

impl Dock {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn builder() -> glib::object::ObjectBuilder<'static, Self> {
        glib::Object::builder()
    }

    pub(crate) fn notify_can_reveal(&self, area: Area) {
        match area {
            Area::Start => self.notify_can_reveal_start(),
            Area::End => self.notify_can_reveal_end(),
            Area::Top => self.notify_can_reveal_top(),
            Area::Bottom => self.notify_can_reveal_bottom(),
            Area::Center => {}
        }
    }

    pub(crate) fn create_frame(&self, position: &Position) -> Frame {
        self.emit_by_name::<Option<Frame>>("create-frame", &[position])
            .unwrap_or_default()
    }

    pub(crate) fn can_adopt(&self, widget: &Widget) -> bool {
        !self.emit_by_name::<bool>("adopt-widget", &[widget])
    }

    pub(crate) fn set_maximized(&self, widget: Option<&Widget>) {
        let imp = self.imp();
        if imp.maximized.borrow().as_ref() == widget {
            return;
        }
        let (Some(overlay), Some(controls)) = (imp.overlay.get(), imp.controls.get()) else {
            return;
        };
        if let Some(old) = imp.maximized.take() {
            old.remove_css_class("maximized");
            overlay.remove_overlay(&old);
            controls.set_visible(false);
        }
        imp.maximized.replace(widget.cloned());
        self.action_set_enabled("page.unmaximize", widget.is_some());
        if let Some(widget) = widget {
            widget.add_css_class("maximized");
            overlay.add_overlay(widget);
            // Re-add the controls so they stay on top.
            overlay.remove_overlay(controls);
            overlay.add_overlay(controls);
            controls.set_visible(true);
            widget.focus_default();
        }
    }

    /// Returns an unmaximized widget to the dock.
    pub(crate) fn restore_widget(
        &self,
        dock_child: Option<&DockChild>,
        frame: Option<&Frame>,
        widget: &Widget,
    ) {
        let imp = self.imp();
        let (dock_child, frame) = match dock_child {
            Some(child) => (child.clone(), frame.cloned()),
            None => (imp.get_or_create_child(Area::Start), None),
        };
        let frame = frame
            .filter(|f| f.is_ancestor(&dock_child))
            .unwrap_or_else(|| imp.frame_for(&dock_child));
        frame.add(widget);
        frame.set_visible_child(Some(widget));
        let area = dock_child.area();
        self.notify_can_reveal(area);
        if area != Area::Center {
            self.set_reveal_area(area, true);
        }
        dock_child.set_reveal_child(true);
    }

    pub(crate) fn remove_frame(&self, frame: &Frame) {
        let Some(paned) = util::ancestor::<Paned>(frame) else {
            glib::g_warning!("Panel", "Attempt to remove frame not in a PanelPaned");
            return;
        };
        let grid_column = util::ancestor::<GridColumn>(&paned);
        let grid = grid_column.as_ref().and_then(util::ancestor::<Grid>);
        paned.remove(frame);
        if let (Some(grid), Some(column)) = (grid, grid_column) {
            grid.collapse(&column);
        }
    }

    pub(crate) fn begin_drag(&self, widget: &Widget) {
        for area in SIDES {
            self.imp().prepare_for_drag(area);
        }
        self.emit_by_name::<()>("panel-drag-begin", &[widget]);
    }

    pub(crate) fn end_drag(&self, widget: &Widget) {
        self.emit_by_name::<()>("panel-drag-end", &[widget]);
        for area in SIDES {
            if let Some(child) = self.imp().child_for_area(area) {
                child.set_dragging(false);
            }
        }
        self.notify_reveal_top();
        self.notify_reveal_bottom();
        self.notify_reveal_start();
        self.notify_reveal_end();
    }
}

pub trait PanelDockExt: IsA<Dock> {
    /// Whether the area is requested to be revealed.
    fn reveals_area(&self, area: Area) -> bool {
        match area {
            Area::Start => self.reveal_start(),
            Area::End => self.reveal_end(),
            Area::Top => self.reveal_top(),
            Area::Bottom => self.reveal_bottom(),
            Area::Center => false,
        }
    }

    fn set_reveal_area(&self, area: Area, reveal: bool) {
        match area {
            Area::Start => self.set_reveal_start(reveal),
            Area::End => self.set_reveal_end(reveal),
            Area::Top => self.set_reveal_top(reveal),
            Area::Bottom => self.set_reveal_bottom(reveal),
            Area::Center => {}
        }
    }

    /// Whether the area contains anything which could be revealed.
    fn can_reveal_area(&self, area: Area) -> bool {
        self.upcast_ref::<Dock>().imp().can_reveal(area)
    }

    /// Calls `f` for every frame in the dock.
    fn foreach_frame(&self, mut f: impl FnMut(&Frame)) {
        for child in self.upcast_ref::<Dock>().imp().children() {
            for frame in child.frames() {
                f(&frame);
            }
        }
    }

    /// Removes the area containing `widget` from the dock.
    fn remove(&self, widget: &impl IsA<gtk::Widget>) {
        let widget = widget.upcast_ref::<gtk::Widget>();
        let dock_child = widget
            .downcast_ref::<DockChild>()
            .cloned()
            .or_else(|| util::ancestor::<DockChild>(widget));
        let grid = self.upcast_ref::<Dock>().imp().grid.get();
        if let (Some(dock_child), Some(grid)) = (dock_child, grid) {
            grid.remove(&dock_child);
        }
    }

    /// Connects to "panel-drag-begin".
    fn connect_panel_drag_begin<F: Fn(&Self, &Widget) + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local("panel-drag-begin", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            f(&obj, &values[1].get::<Widget>().unwrap());
            None
        })
    }

    /// Connects to "panel-drag-end".
    fn connect_panel_drag_end<F: Fn(&Self, &Widget) + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local("panel-drag-end", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            f(&obj, &values[1].get::<Widget>().unwrap());
            None
        })
    }

    /// Connects to "create-frame". The first handler provides the frame.
    fn connect_create_frame<F: Fn(&Self, &Position) -> Frame + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local("create-frame", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let position = values[1].get::<Position>().unwrap();
            Some(f(&obj, &position).to_value())
        })
    }

    /// Connects to "adopt-widget". Return [`glib::Propagation::Stop`] to
    /// refuse a widget being dropped on the dock.
    fn connect_adopt_widget<F: Fn(&Self, &Widget) -> glib::Propagation + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local("adopt-widget", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let widget = values[1].get::<Widget>().unwrap();
            Some((f(&obj, &widget) == glib::Propagation::Stop).to_value())
        })
    }
}

impl<T: IsA<Dock>> PanelDockExt for T {}

/// Virtual methods of [`Dock`].
pub trait PanelDockImpl: WidgetImpl + ObjectSubclass<Type: IsA<Dock>> {
    fn panel_drag_begin(&self, widget: &Widget) {
        self.parent_panel_drag_begin(widget)
    }

    fn panel_drag_end(&self, widget: &Widget) {
        self.parent_panel_drag_end(widget)
    }
}

pub trait PanelDockImplExt: PanelDockImpl {
    fn parent_panel_drag_begin(&self, widget: &Widget) {
        let obj = self.obj();
        (parent_vtable!(imp::DockClass).panel_drag_begin)(obj.upcast_ref(), widget)
    }

    fn parent_panel_drag_end(&self, widget: &Widget) {
        let obj = self.obj();
        (parent_vtable!(imp::DockClass).panel_drag_end)(obj.upcast_ref(), widget)
    }
}

impl<T: PanelDockImpl> PanelDockImplExt for T {}

unsafe impl<T: PanelDockImpl> IsSubclassable<T> for Dock {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<T>(class);
        let class = class.as_mut();
        class.panel_drag_begin = |obj, widget| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelDockImpl::panel_drag_begin(obj.imp(), widget)
        };
        class.panel_drag_end = |obj, widget| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelDockImpl::panel_drag_end(obj.imp(), widget)
        };
    }
}
