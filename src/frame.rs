use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};

use crate::drop_controls::DropControls;
use crate::joined_menu::JoinedMenu;
use crate::prelude::*;
use crate::resizer::Resizer;
use crate::subclass::{class_struct, parent_vtable};
use crate::util;
use crate::{
    Area, ChangesDialog, Dock, DockChild, FrameHeader, FrameSwitcher, Grid, GridColumn, Paned,
    Position, Widget,
};

mod imp {
    use super::*;
    use glib::subclass::object::DerivedObjectProperties;

    #[repr(C)]
    pub struct FrameClass {
        pub parent_class: gtk::ffi::GtkWidgetClass,
        pub page_closed: fn(&super::Frame, &Widget),
        pub adopt_widget: fn(&super::Frame, &Widget) -> bool,
    }

    class_struct!(FrameClass, Frame, gtk::Widget);

    /// Default class handler of "adopt-widget": stop if the dock refuses.
    fn adopt_widget_default(frame: &super::Frame, widget: &Widget) -> bool {
        util::ancestor::<Dock>(frame).is_some_and(|dock| !dock.can_adopt(widget))
    }

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(file = "../resources/ui/panel-frame.ui")]
    #[properties(wrapper_type = super::Frame, ext_trait = PanelFramePropertiesExt)]
    pub struct Frame {
        #[template_child]
        pub controls_overlay: TemplateChild<gtk::Overlay>,
        #[template_child]
        pub drop_controls: TemplateChild<DropControls>,
        #[template_child(id = "box")]
        pub vbox: TemplateChild<gtk::Box>,
        #[template_child]
        pub overlay: TemplateChild<gtk::Overlay>,
        #[template_child]
        pub focus_highlight: TemplateChild<gtk::Box>,
        #[template_child]
        pub stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub tab_view: TemplateChild<adw::TabView>,
        #[template_child]
        pub frame_menu: TemplateChild<gio::MenuModel>,

        #[property(get)]
        pub closeable: Cell<bool>,
        #[property(get, default = true)]
        pub empty: Cell<bool>,
        pub placeholder: RefCell<Option<gtk::Widget>>,
        #[property(get = Self::orientation, set = Self::set_orientation, override_interface = gtk::Orientable)]
        pub orientation: std::marker::PhantomData<gtk::Orientation>,

        pub header: RefCell<Option<FrameHeader>>,
        pub joined_menu: JoinedMenu,
        pub dock_handlers: RefCell<Option<(glib::WeakRef<Dock>, [glib::SignalHandlerId; 2])>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Frame {
        const NAME: &'static str = "PanelFrame";
        type Type = super::Frame;
        type ParentType = gtk::Widget;
        type Class = FrameClass;
        type Interfaces = (gtk::Buildable, gtk::Orientable);

        fn class_init(class: &mut Self::Class) {
            class.page_closed = |_, _| {};
            class.adopt_widget = adopt_widget_default;

            DropControls::ensure_type();
            class.bind_template();
            class.set_css_name("panelframe");
            class.set_layout_manager_type::<gtk::BinLayout>();

            class.install_action("page.move-right", None, |frame, _, _| {
                frame.imp().move_page(1, 0)
            });
            class.install_action("page.move-left", None, |frame, _, _| {
                frame.imp().move_page(-1, 0)
            });
            class.install_action("page.move-down", None, |frame, _, _| {
                frame.imp().move_page(0, 1)
            });
            class.install_action("page.move-up", None, |frame, _, _| {
                frame.imp().move_page(0, -1)
            });
            class.install_action("frame.close-page-or-frame", None, |frame, _, _| {
                frame.imp().close_page_or_frame()
            });
            class.install_action("frame.close", None, |frame, _, _| frame.imp().close_frame());
            class.install_action(
                "frame.page",
                Some(glib::VariantTy::INT32),
                |frame, _, param| {
                    if let Some(n) = param.and_then(|p| p.get::<i32>()) {
                        frame.imp().select_page(n)
                    }
                },
            );
            class.install_action("frame.close-all", None, |frame, _, _| {
                frame.imp().close_all()
            });

            let mods = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;
            class.add_binding_action(gdk::Key::braceright, mods, "page.move-right");
            class.add_binding_action(gdk::Key::braceleft, mods, "page.move-left");
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for Frame {
        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: std::sync::OnceLock<Vec<glib::ParamSpec>> =
                std::sync::OnceLock::new();
            PROPERTIES.get_or_init(|| {
                // The derived properties come first so their ids stay valid.
                let mut properties = Self::derived_properties().to_vec();
                properties.extend([
                    glib::ParamSpecObject::builder::<gtk::Widget>("placeholder")
                        .explicit_notify()
                        .build(),
                    glib::ParamSpecObject::builder::<Widget>("visible-child")
                        .explicit_notify()
                        .build(),
                ]);
                properties
            })
        }

        fn property(&self, id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "placeholder" => self.placeholder().to_value(),
                "visible-child" => self.visible_child().to_value(),
                _ => self.derived_property(id, pspec),
            }
        }

        fn set_property(&self, id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            match pspec.name() {
                "placeholder" => {
                    self.set_placeholder(value.get().expect("type checked by GObject"))
                }
                "visible-child" => {
                    self.set_visible_child(value.get().expect("type checked by GObject"))
                }
                _ => self.derived_set_property(id, value, pspec),
            }
        }

        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> =
                std::sync::OnceLock::new();
            SIGNALS.get_or_init(|| {
                use glib::subclass::Signal;
                vec![
                    Signal::builder("adopt-widget")
                        .param_types([Widget::static_type()])
                        .return_type::<bool>()
                        .run_last()
                        .accumulator(crate::subclass::true_handled)
                        .class_handler(|values| {
                            let obj = values[0].get::<super::Frame>().unwrap();
                            let widget = values[1].get::<Widget>().unwrap();
                            Some((obj.class().as_ref().adopt_widget)(&obj, &widget).to_value())
                        })
                        .build(),
                    Signal::builder("page-closed")
                        .param_types([Widget::static_type()])
                        .run_last()
                        .class_handler(|values| {
                            let obj = values[0].get::<super::Frame>().unwrap();
                            let widget = values[1].get::<Widget>().unwrap();
                            (obj.class().as_ref().page_closed)(&obj, &widget);
                            None
                        })
                        .build(),
                ]
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            self.empty.set(true);

            self.tab_view.remove_shortcuts(
                adw::TabViewShortcuts::CONTROL_HOME
                    | adw::TabViewShortcuts::CONTROL_SHIFT_HOME
                    | adw::TabViewShortcuts::CONTROL_END
                    | adw::TabViewShortcuts::CONTROL_SHIFT_END,
            );
            crate::dock::update_orientation(&*obj, self.orientation());

            let weak = obj.downgrade();
            self.tab_view.connect_close_page(move |_, page| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_close_page(page);
                }
                glib::Propagation::Stop
            });
            let weak = obj.downgrade();
            self.tab_view.connect_selected_page_notify(move |_| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_selected_page_changed();
                }
            });
            let weak = obj.downgrade();
            self.tab_view.connect_setup_menu(move |_, page| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_setup_menu(page);
                }
            });

            for stack in
                util::children(&*self.tab_view).filter_map(|w| w.downcast::<gtk::Stack>().ok())
            {
                stack.set_hhomogeneous(false);
                stack.set_vhomogeneous(false);
            }

            self.tab_view.set_menu_model(Some(self.joined_menu.menu()));
            self.joined_menu.append_menu(&*self.frame_menu);

            obj.set_header(Some(&FrameSwitcher::new()));
            self.update_actions();
        }

        fn dispose(&self) {
            self.disconnect_dock();
            self.obj().set_header(None::<&FrameHeader>);
            self.set_placeholder(None);
            self.dispose_template();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for Frame {
        fn grab_focus(&self) -> bool {
            self.visible_child().is_some_and(|child| child.grab_focus())
        }

        fn root(&self) {
            self.parent_root();
            let obj = self.obj();

            self.disconnect_dock();
            if let Some(dock) = util::ancestor::<Dock>(&*obj) {
                let weak = obj.downgrade();
                let begin = dock.connect_panel_drag_begin(move |_, widget| {
                    if let Some(frame) = weak.upgrade() {
                        frame.imp().on_panel_drag_begin(widget);
                    }
                });
                let weak = obj.downgrade();
                let end = dock.connect_panel_drag_end(move |_, _| {
                    if let Some(frame) = weak.upgrade() {
                        frame.imp().drop_controls.set_visible(false);
                    }
                });
                self.dock_handlers
                    .replace(Some((dock.downgrade(), [begin, end])));
            }

            self.update_actions();
            self.update_drop();
        }

        fn unroot(&self) {
            self.disconnect_dock();
            let obj = self.obj();
            if let Some(grid) = util::ancestor::<Grid>(&*obj) {
                grid.drop_frame_mru(&obj);
            }
            self.parent_unroot();
            self.update_actions();
            self.update_drop();
        }

        fn compute_expand(&self, hexpand: &mut bool, vexpand: &mut bool) {
            let horizontal = self.orientation() == gtk::Orientation::Horizontal;
            *hexpand = horizontal;
            *vexpand = !horizontal;
        }
    }

    impl BuildableImpl for Frame {
        fn add_child(&self, builder: &gtk::Builder, child: &glib::Object, type_: Option<&str>) {
            match child.downcast_ref::<Widget>() {
                Some(widget) => self.obj().add(widget),
                None => self.parent_add_child(builder, child, type_),
            }
        }
    }

    impl OrientableImpl for Frame {}

    impl Frame {
        pub(super) fn visible_child(&self) -> Option<Widget> {
            self.tab_view
                .selected_page()
                .and_then(|page| page.child().downcast().ok())
        }

        fn set_visible_child(&self, widget: Option<Widget>) {
            if let Some(page) = widget.and_then(|w| self.page_for(&w)) {
                self.tab_view.set_selected_page(&page);
            }
        }

        pub(super) fn page_for(&self, widget: &Widget) -> Option<adw::TabPage> {
            (0..self.tab_view.n_pages())
                .map(|i| self.tab_view.nth_page(i))
                .find(|page| page.child() == *widget.upcast_ref::<gtk::Widget>())
        }

        fn placeholder(&self) -> Option<gtk::Widget> {
            self.placeholder.borrow().clone()
        }

        fn set_placeholder(&self, placeholder: Option<gtk::Widget>) {
            if *self.placeholder.borrow() == placeholder {
                return;
            }
            if let Some(old) = self.placeholder.take() {
                self.stack.remove(&old);
            }
            if let Some(new) = &placeholder {
                self.stack.add_named(new, Some("placeholder"));
            }
            self.placeholder.replace(placeholder);
            self.update_stack();
            self.obj().notify("placeholder");
        }

        fn update_stack(&self) {
            // The template is gone while disposing.
            let Some(tab_view) = self.tab_view.try_get() else {
                return;
            };
            match self.placeholder() {
                Some(placeholder) if self.visible_child().is_none() => {
                    self.stack.set_visible_child(&placeholder)
                }
                _ => self.stack.set_visible_child(&tab_view),
            }
        }

        pub(super) fn orientation(&self) -> gtk::Orientation {
            self.vbox.orientation()
        }

        fn set_orientation(&self, orientation: gtk::Orientation) {
            self.vbox.set_orientation(orientation);
            if let Some(header) = self.header.borrow().clone() {
                set_header_orientation(&header, orientation);
            }
            if orientation == gtk::Orientation::Horizontal {
                self.focus_highlight.set_size_request(-1, 2);
                self.focus_highlight.set_halign(gtk::Align::Fill);
                self.focus_highlight.set_valign(gtk::Align::Start);
            } else {
                self.focus_highlight.set_size_request(2, -1);
                self.focus_highlight.set_halign(gtk::Align::Start);
                self.focus_highlight.set_valign(gtk::Align::Fill);
            }
            crate::dock::update_orientation(&*self.obj(), orientation);
            self.obj().queue_resize();
        }

        pub(super) fn update_actions(&self) {
            if self.tab_view.try_get().is_none() {
                return;
            }
            let obj = self.obj();
            let in_grid = util::ancestor::<Grid>(&*obj).is_some();
            let visible = self.visible_child();
            let pinned = visible
                .as_ref()
                .and_then(|w| self.page_for(w))
                .is_some_and(|page| page.is_pinned());
            let muxer = visible.as_ref().map(|w| w.action_muxer());

            obj.insert_action_group("page", muxer.as_ref());

            let can_move = in_grid && visible.is_some() && !pinned;
            for name in [
                "page.move-right",
                "page.move-left",
                "page.move-down",
                "page.move-up",
            ] {
                obj.action_set_enabled(name, can_move);
            }
            let closeable = self.closeable.get();
            obj.action_set_enabled(
                "frame.close-page-or-frame",
                in_grid && (visible.is_some() || closeable),
            );
            obj.action_set_enabled("frame.close", in_grid && closeable);
        }

        fn update_drop(&self) {
            let Some(drop_controls) = self.drop_controls.try_get() else {
                return;
            };
            let obj = self.obj();
            let area = if util::ancestor::<Grid>(&*obj).is_some() {
                Area::Center
            } else {
                util::ancestor::<DockChild>(&*obj).map_or(Area::Center, |c| c.area())
            };
            drop_controls.set_area(area);
        }

        fn disconnect_dock(&self) {
            if let Some((dock, handlers)) = self.dock_handlers.take() {
                if let Some(dock) = dock.upgrade() {
                    for handler in handlers {
                        dock.disconnect(handler);
                    }
                }
            }
        }

        fn on_panel_drag_begin(&self, widget: &Widget) {
            let obj = self.obj();
            let header = self.header.borrow().clone();
            if obj.can_adopt(widget) && header.is_some_and(|h| h.can_drop(widget)) {
                self.drop_controls.set_visible(true);
            }
        }

        fn on_selected_page_changed(&self) {
            let obj = self.obj();
            let empty = self.tab_view.selected_page().is_none();
            if self.empty.replace(empty) != empty {
                obj.notify_empty();
            }

            let visible = self.visible_child();
            self.update_actions();
            let header = self.header.borrow().clone();
            if let Some(header) = header {
                header.page_changed(visible.as_ref());
            }
            self.update_stack();
            if let Some(visible) = &visible {
                visible.emit_presented();
            }
            obj.notify("visible-child");
        }

        /// Removes the page without asking to save, as the closing path does.
        fn finish_close(&self, page: &adw::TabPage, widget: &Widget) {
            let obj = self.obj();
            self.tab_view.close_page_finish(page, true);
            obj.emit_by_name::<()>("page-closed", &[widget]);
            if let Some(bin) = widget.parent().and_downcast::<adw::Bin>() {
                bin.set_child(gtk::Widget::NONE);
            }
        }

        fn on_close_page(&self, page: &adw::TabPage) {
            let Ok(widget) = page.child().downcast::<Widget>() else {
                self.tab_view.close_page_finish(page, true);
                return;
            };

            if self.visible_child().as_ref() != Some(&widget) {
                self.tab_view.set_selected_page(page);
            }

            let delegate = widget.save_delegate();
            let delegate = match delegate {
                Some(delegate) if widget.can_save() && !widget.can_discard() => delegate,
                _ => {
                    self.finish_close(page, &widget);
                    return;
                }
            };

            let obj = self.obj().clone();
            let dialog = ChangesDialog::new();
            dialog.set_close_after_save(true);
            dialog.add_delegate(&delegate);
            let root = obj
                .root()
                .and_then(|r| r.dynamic_cast::<gtk::Widget>().ok());
            let future = dialog.run_future(root.as_ref());
            self.tab_view.close_page_finish(page, false);
            glib::spawn_future_local(async move {
                let _obj = obj;
                report_dialog_error(future.await);
            });
        }

        fn on_setup_menu(&self, page: Option<&adw::TabPage>) {
            let joined = &self.joined_menu;
            while joined.n_joined() > 1 {
                joined.remove_index(0);
            }
            let menu = page
                .and_then(|page| page.child().downcast::<Widget>().ok())
                .and_then(|widget| widget.menu_model());
            if let Some(menu) = menu {
                joined.prepend_menu(&menu);
            }
        }

        fn close_page_or_frame(&self) {
            let obj = self.obj();
            let Some(grid) = util::ancestor::<Grid>(&*obj) else {
                return;
            };
            if let Some(visible) = self.visible_child() {
                obj.request_close(&visible);
            } else if self.closeable.get() {
                if let Some(dock) = util::ancestor::<Dock>(&grid) {
                    dock.remove_frame(&obj);
                }
            }
        }

        /// Collects the delegates of every page needing to be saved.
        fn changes_dialog(&self) -> (ChangesDialog, Vec<Widget>) {
            let obj = self.obj();
            let dialog = ChangesDialog::new();
            dialog.set_close_after_save(true);
            let mut clean = Vec::new();
            for page in (0..obj.n_pages()).filter_map(|i| obj.page(i)) {
                match page.save_delegate() {
                    Some(delegate) if page.can_save() => dialog.add_delegate(&delegate),
                    _ => clean.push(page),
                }
            }
            (dialog, clean)
        }

        fn close_frame(&self) {
            if !self.closeable.get() {
                return;
            }
            let obj = self.obj().clone();
            let window = util::ancestor::<gtk::Window>(&obj);
            let (dialog, _) = self.changes_dialog();
            let future = dialog.run_future(window.as_ref().map(|w| w.upcast_ref()));
            glib::spawn_future_local(async move {
                if !report_dialog_error(future.await) {
                    return;
                }
                if let Some(dock) =
                    util::ancestor::<Grid>(&obj).and_then(|g| util::ancestor::<Dock>(&g))
                {
                    dock.remove_frame(&obj);
                }
            });
        }

        fn close_all(&self) {
            if self.obj().n_pages() == 0 {
                return;
            }
            let obj = self.obj().clone();
            let window = util::ancestor::<gtk::Window>(&obj);
            let (dialog, clean) = self.changes_dialog();
            for widget in clean {
                widget.close();
            }
            let future = dialog.run_future(window.as_ref().map(|w| w.upcast_ref()));
            glib::spawn_future_local(async move {
                let _obj = obj;
                report_dialog_error(future.await);
            });
        }

        fn select_page(&self, n: i32) {
            match n {
                -1 => {
                    self.tab_view.select_previous_page();
                }
                0 => {
                    self.tab_view.select_next_page();
                }
                n if n > 0 && n <= self.tab_view.n_pages() => {
                    let page = self.tab_view.nth_page(n - 1);
                    self.tab_view.set_selected_page(&page);
                }
                _ => {}
            }
        }

        /// Moves the visible page by one column or row within the grid,
        /// creating a new column or row at the start if necessary.
        fn move_page(&self, dx: i32, dy: i32) {
            let obj = self.obj().clone();
            let Some(visible) = self.visible_child() else {
                return;
            };
            let Some(grid) = util::ancestor::<Grid>(&obj) else {
                return;
            };
            let Some((mut column, mut row)) = grid.frame_position(&obj) else {
                return;
            };

            if dx < 0 && column == 0 {
                grid.prepend_column();
                column = 1;
            }
            if dy < 0 && row == 0 {
                let Some(grid_column) = util::ancestor::<GridColumn>(&obj) else {
                    return;
                };
                grid_column.prepend_frame();
                row = 1;
            }

            grid.reposition(
                &visible,
                column.saturating_add_signed(dx),
                row.saturating_add_signed(dy),
                dy != 0,
            );
            visible.raise();
            visible.grab_focus();
        }
    }

    pub(super) fn set_header_orientation(header: &FrameHeader, frame: gtk::Orientation) {
        if let Some(orientable) = header.dynamic_cast_ref::<gtk::Orientable>() {
            orientable.set_orientation(match frame {
                gtk::Orientation::Horizontal => gtk::Orientation::Vertical,
                _ => gtk::Orientation::Horizontal,
            });
        }
    }

    /// Logs unexpected dialog errors. Returns whether the dialog succeeded.
    fn report_dialog_error(result: Result<(), glib::Error>) -> bool {
        match result {
            Ok(()) => true,
            Err(error) => {
                if !error.matches(gio::IOErrorEnum::Cancelled) {
                    glib::g_warning!("Panel", "{}", error);
                }
                false
            }
        }
    }
}

pub use imp::PanelFramePropertiesExt;

glib::wrapper! {
    /// A stack of [`Widget`]s with a header used to switch between them.
    pub struct Frame(ObjectSubclass<imp::Frame>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Default for Frame {
    fn default() -> Self {
        Self::new()
    }
}

impl Frame {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn builder() -> glib::object::ObjectBuilder<'static, Self> {
        glib::Object::builder()
    }

    pub(crate) fn tab_view(&self) -> adw::TabView {
        self.imp().tab_view.get()
    }

    /// Moves `widget` into `new_frame` at `position`, or at the end.
    pub(crate) fn transfer(&self, widget: &Widget, new_frame: &Frame, position: Option<i32>) {
        let imp = self.imp();
        if let Some(window) = util::ancestor::<gtk::Window>(self) {
            gtk::prelude::GtkWindowExt::set_focus(&window, gtk::Widget::NONE);
        }
        let Some(page) = imp.page_for(widget) else {
            return;
        };
        let new_view = new_frame.tab_view();
        let position = position.unwrap_or_else(|| new_view.n_pages());
        let grid = util::ancestor::<Grid>(self);

        imp.tab_view.transfer_page(&page, &new_view, position);

        if let Some(grid) = &grid {
            grid.update_closeable();
        }
        imp.update_actions();
        widget.raise();
        widget.focus_default();
        if let Some(grid) = grid {
            grid.update_focus();
        }
    }

    pub(crate) fn can_adopt(&self, widget: &Widget) -> bool {
        !self.emit_by_name::<bool>("adopt-widget", &[widget])
    }

    pub(crate) fn tab_menu(&self) -> Option<gio::MenuModel> {
        let tab_view = self.tab_view();
        let page = tab_view.selected_page();
        tab_view.emit_by_name::<()>("setup-menu", &[&page]);
        tab_view.menu_model()
    }

    pub(crate) fn set_closeable(&self, closeable: bool) {
        if self.imp().closeable.replace(closeable) != closeable {
            self.imp().update_actions();
            self.notify_closeable();
        }
    }

    pub(crate) fn set_drop_before(&self, widget: Option<&Widget>) {
        if let Some(switcher) = self.header().and_downcast::<FrameSwitcher>() {
            switcher.set_drop_before(widget);
        }
    }

    pub(crate) fn in_drop(&self) -> bool {
        self.imp().drop_controls.in_drop()
    }

    pub(crate) fn request_close(&self, widget: &Widget) {
        if let Some(page) = self.imp().page_for(widget) {
            self.tab_view().close_page(&page);
        }
    }

    /// Removes `widget` without prompting to save, so it can be re-homed.
    pub(crate) fn detach(&self, widget: &Widget) {
        let was_forced = widget.replace_force_closing(true);
        self.remove(widget);
        widget.replace_force_closing(was_forced);
    }
}

pub trait PanelFrameExt: IsA<Frame> {
    /// The "placeholder" property.
    fn placeholder(&self) -> Option<gtk::Widget> {
        self.upcast_ref::<Frame>().property("placeholder")
    }

    fn set_placeholder(&self, placeholder: Option<&impl IsA<gtk::Widget>>) {
        self.upcast_ref::<Frame>().set_property(
            "placeholder",
            placeholder.map(|v| v.upcast_ref::<gtk::Widget>()),
        );
    }

    fn connect_placeholder_notify<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_notify_local(Some("placeholder"), move |obj, _| f(obj))
    }

    /// The "visible-child" property.
    fn visible_child(&self) -> Option<Widget> {
        self.upcast_ref::<Frame>().property("visible-child")
    }

    fn set_visible_child(&self, visible_child: Option<&impl IsA<Widget>>) {
        self.upcast_ref::<Frame>().set_property(
            "visible-child",
            visible_child.map(|v| v.upcast_ref::<Widget>()),
        );
    }

    fn connect_visible_child_notify<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_notify_local(Some("visible-child"), move |obj, _| f(obj))
    }

    /// Appends `panel` to the frame.
    fn add(&self, panel: &impl IsA<Widget>) {
        self.add_before(panel, None::<&Widget>);
    }

    /// Inserts `panel` before `sibling`, or at the end.
    fn add_before(&self, panel: &impl IsA<Widget>, sibling: Option<&impl IsA<Widget>>) {
        let this = self.upcast_ref::<Frame>();
        let imp = this.imp();
        let panel = panel.upcast_ref::<Widget>();
        let tab_view = this.tab_view();

        let position = sibling
            .and_then(|s| imp.page_for(s.upcast_ref()))
            .map_or_else(|| tab_view.n_pages(), |page| tab_view.page_position(&page));

        let dock_child = util::ancestor::<DockChild>(this);
        let dock = util::ancestor::<Dock>(this);

        let page = tab_view.insert(panel, position);
        for (source, target) in [("title", "title"), ("tooltip", "tooltip")] {
            panel
                .bind_property(source, &page, target)
                .transform_to(|_, value: Option<String>| Some(value.unwrap_or_default()))
                .sync_create()
                .build();
        }
        for (source, target) in [
            ("icon", "icon"),
            ("needs-attention", "needs-attention"),
            ("busy", "loading"),
        ] {
            panel
                .bind_property(source, &page, target)
                .sync_create()
                .build();
        }
        panel
            .bind_property("modified", &page, "indicator-icon")
            .transform_to(|_, modified: bool| {
                Some(
                    modified.then(|| {
                        gio::ThemedIcon::new("panel-modified-symbolic").upcast::<gio::Icon>()
                    }),
                )
            })
            .sync_create()
            .build();

        if let Some(grid) = util::ancestor::<Grid>(this) {
            grid.update_closeable();
        }
        imp.update_actions();

        if let (Some(dock_child), Some(dock)) = (dock_child, dock) {
            dock.notify_can_reveal(dock_child.area());
        }
    }

    /// Removes `panel`, prompting to save it first if it has changes.
    fn remove(&self, panel: &impl IsA<Widget>) {
        let this = self.upcast_ref::<Frame>().clone();
        let imp = this.imp();
        let panel = panel.upcast_ref::<Widget>();
        let old_visible = imp.visible_child().filter(|w| w != panel);

        let Some(page) = imp.page_for(panel) else {
            return;
        };
        imp.tab_view.close_page(&page);

        if this.empty() {
            this.notify_empty();
            if let Some(dock_child) = util::ancestor::<DockChild>(&this) {
                if dock_child.first_child() == dock_child.last_child() {
                    dock_child.notify("empty");
                }
            }
        }
        if let Some(old_visible) = old_visible {
            this.set_visible_child(Some(&old_visible));
        }
        if let Some(grid) = util::ancestor::<Grid>(&this) {
            grid.update_closeable();
        }
        imp.update_actions();
    }

    fn header(&self) -> Option<FrameHeader> {
        self.upcast_ref::<Frame>().imp().header.borrow().clone()
    }

    fn set_header(&self, header: Option<&impl IsA<FrameHeader>>) {
        let this = self.upcast_ref::<Frame>();
        let imp = this.imp();
        let header = header.map(|h| h.upcast_ref::<FrameHeader>().clone());
        if *imp.header.borrow() == header {
            return;
        }
        if let Some(old) = imp.header.take() {
            old.page_changed(None);
            old.set_frame(None);
            if let Some(overlay) = imp.overlay.try_get() {
                overlay.set_child(gtk::Widget::NONE);
            }
        }
        imp.header.replace(header.clone());
        if let Some(header) = header {
            let visible = imp.visible_child();
            imp::set_header_orientation(&header, imp.orientation());
            imp.overlay.set_child(Some(&header));
            header.set_frame(Some(this));
            if let Some(visible) = visible {
                header.page_changed(Some(&visible));
            }
            header.add_css_class("header");
        }
    }

    /// Pins or unpins the page of `child`.
    fn set_child_pinned(&self, child: &impl IsA<Widget>, pinned: bool) {
        let this = self.upcast_ref::<Frame>();
        if let Some(page) = this.imp().page_for(child.upcast_ref()) {
            this.tab_view().set_page_pinned(&page, pinned);
            this.imp().update_actions();
        }
    }

    /// A selection model of the [`adw::TabPage`]s within the frame.
    fn pages(&self) -> gtk::SelectionModel {
        self.upcast_ref::<Frame>().tab_view().pages()
    }

    fn n_pages(&self) -> u32 {
        self.upcast_ref::<Frame>().tab_view().n_pages().max(0) as u32
    }

    /// The `n`th widget of the frame.
    fn page(&self, n: u32) -> Option<Widget> {
        if n >= self.n_pages() {
            return None;
        }
        let tab_view = self.upcast_ref::<Frame>().tab_view();
        tab_view.nth_page(n as i32).child().downcast().ok()
    }

    /// The location of the frame within the dock and grid.
    fn position(&self) -> Position {
        let position = Position::new();
        let mut last_resizer: Option<gtk::Widget> = None;
        let mut parent = self.upcast_ref::<Frame>().parent();

        while let Some(widget) = parent {
            if let Some(dock_child) = widget.downcast_ref::<DockChild>() {
                position.set_area(dock_child.area());
                break;
            }
            if widget.is::<Resizer>() {
                last_resizer = Some(widget.clone());
            } else if let Some(paned) = widget.downcast_ref::<Paned>() {
                let index = std::iter::successors(
                    last_resizer.as_ref().and_then(|r| r.prev_sibling()),
                    |s| s.prev_sibling(),
                )
                .count() as u32;
                match paned.orientation() {
                    gtk::Orientation::Horizontal => position.set_column(index),
                    _ => position.set_row(index),
                }
            }
            parent = widget.parent();
        }

        position
    }

    /// The size requested by dragging the frame's resize handle, or -1.
    fn requested_size(&self) -> i32 {
        util::ancestor::<Resizer>(self.upcast_ref::<Frame>()).map_or(-1, |r| r.drag_position())
    }

    fn set_requested_size(&self, requested_size: i32) {
        match util::ancestor::<Resizer>(self.upcast_ref::<Frame>()) {
            Some(resizer) => resizer.set_drag_position(requested_size),
            None => glib::g_warning!("Panel", "Attempt to set requested size for unrooted frame"),
        }
    }

    /// Connects to "page-closed".
    fn connect_page_closed<F: Fn(&Self, &Widget) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("page-closed", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let widget = values[1].get::<Widget>().unwrap();
            f(&obj, &widget);
            None
        })
    }

    /// Connects to "adopt-widget". Return [`glib::Propagation::Stop`] to refuse
    /// a widget being dropped on the frame.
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

impl<T: IsA<Frame>> PanelFrameExt for T {}

/// Virtual methods of [`Frame`].
pub trait PanelFrameImpl: WidgetImpl + ObjectSubclass<Type: IsA<Frame>> {
    /// Class handler of "page-closed".
    fn page_closed(&self, widget: &Widget) {
        self.parent_page_closed(widget)
    }

    /// Class handler of "adopt-widget". Return `true` to refuse the widget.
    fn adopt_widget(&self, widget: &Widget) -> bool {
        self.parent_adopt_widget(widget)
    }
}

pub trait PanelFrameImplExt: PanelFrameImpl {
    fn parent_page_closed(&self, widget: &Widget) {
        let obj = self.obj();
        (parent_vtable!(imp::FrameClass).page_closed)(obj.upcast_ref(), widget)
    }

    fn parent_adopt_widget(&self, widget: &Widget) -> bool {
        let obj = self.obj();
        (parent_vtable!(imp::FrameClass).adopt_widget)(obj.upcast_ref(), widget)
    }
}

impl<T: PanelFrameImpl> PanelFrameImplExt for T {}

unsafe impl<T: PanelFrameImpl> IsSubclassable<T> for Frame {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<T>(class);
        let class = class.as_mut();
        class.page_closed = |obj, widget| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelFrameImpl::page_closed(obj.imp(), widget)
        };
        class.adopt_widget = |obj, widget| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelFrameImpl::adopt_widget(obj.imp(), widget)
        };
    }
}
