use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};

use crate::action::{self, ActionMuxer};
use crate::prelude::*;
use crate::subclass::{class_struct, parent_vtable};
use crate::util;
use crate::{Area, Dock, DockChild, Frame, Position, SaveDelegate};

/// Matches any kind of widget.
pub const WIDGET_KIND_ANY: &str = "*";
/// The default kind of a widget.
pub const WIDGET_KIND_UNKNOWN: &str = "unknown";
/// A widget containing a document.
pub const WIDGET_KIND_DOCUMENT: &str = "document";
/// A utility panel.
pub const WIDGET_KIND_UTILITY: &str = "utility";

mod imp {
    use super::*;
    use glib::subclass::object::DerivedObjectProperties;

    #[repr(C)]
    pub struct WidgetClass {
        pub parent_class: gtk::ffi::GtkWidgetClass,
        pub default_focus: fn(&super::Widget) -> Option<gtk::Widget>,
        pub presented: fn(&super::Widget),
    }

    class_struct!(WidgetClass, Widget, gtk::Widget);

    #[derive(glib::Properties)]
    #[properties(wrapper_type = super::Widget, ext_trait = PanelWidgetPropertiesExt)]
    pub struct Widget {
        #[property(get = Self::is_busy)]
        pub busy: std::marker::PhantomData<bool>,
        #[property(name = "can-maximize", get, set = Self::set_can_maximize, explicit_notify)]
        pub can_maximize: Cell<bool>,
        pub child: RefCell<Option<gtk::Widget>>,
        pub icon: RefCell<Option<gio::Icon>>,
        #[property(name = "icon-name", get = Self::icon_name, set = Self::set_icon_name, explicit_notify, nullable)]
        pub icon_name: RefCell<Option<String>>,
        #[property(get, set = Self::set_id, explicit_notify, nullable)]
        pub id: RefCell<Option<String>>,
        #[property(get, set = Self::set_kind, explicit_notify, default = "unknown")]
        pub kind: RefCell<String>,
        pub menu_model: RefCell<Option<gio::MenuModel>>,
        #[property(get, set = Self::set_modified, explicit_notify)]
        pub modified: Cell<bool>,
        #[property(name = "needs-attention", get, set = Self::set_needs_attention, explicit_notify)]
        pub needs_attention: Cell<bool>,
        #[property(get, set = Self::set_reorderable, explicit_notify, default = true)]
        pub reorderable: Cell<bool>,
        pub save_delegate: RefCell<Option<SaveDelegate>>,
        #[property(get, set = Self::set_title, explicit_notify, nullable)]
        pub title: RefCell<Option<String>>,
        #[property(get, set = Self::set_tooltip, explicit_notify, nullable)]
        pub tooltip: RefCell<Option<String>>,

        pub(super) busy_count: Cell<u32>,
        pub(super) action_muxer: RefCell<Option<ActionMuxer>>,
        pub(super) draft_handler: RefCell<Option<glib::SignalHandlerId>>,
        pub(super) maximize_frame: glib::WeakRef<Frame>,
        pub(super) maximize_dock_child: glib::WeakRef<DockChild>,
        pub(super) maximized: Cell<bool>,
        pub(super) saving: Cell<bool>,
        pub(super) force_close: Cell<bool>,
    }

    impl Default for Widget {
        fn default() -> Self {
            Self {
                busy: Default::default(),
                can_maximize: Default::default(),
                child: Default::default(),
                icon: Default::default(),
                icon_name: Default::default(),
                id: Default::default(),
                kind: RefCell::new(WIDGET_KIND_UNKNOWN.to_owned()),
                menu_model: Default::default(),
                modified: Default::default(),
                needs_attention: Default::default(),
                reorderable: Cell::new(true),
                save_delegate: Default::default(),
                title: Default::default(),
                tooltip: Default::default(),
                busy_count: Default::default(),
                action_muxer: Default::default(),
                draft_handler: Default::default(),
                maximize_frame: Default::default(),
                maximize_dock_child: Default::default(),
                maximized: Default::default(),
                saving: Default::default(),
                force_close: Default::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Widget {
        const NAME: &'static str = "PanelWidget";
        type Type = super::Widget;
        type ParentType = gtk::Widget;
        type Class = WidgetClass;
        type Interfaces = (gtk::Buildable,);

        fn class_init(class: &mut Self::Class) {
            class.default_focus = |_| None;
            class.presented = |_| {};
            class.set_css_name("panelwidget");

            action::install_action(Self::type_(), "maximize", None, |obj, _, _| {
                obj.downcast_ref::<super::Widget>().unwrap().maximize();
            });
            action::install_action(Self::type_(), "save", None, |obj, _, _| {
                obj.downcast_ref::<super::Widget>()
                    .unwrap()
                    .imp()
                    .save_action();
            });
        }
    }

    impl ObjectImpl for Widget {
        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: std::sync::OnceLock<Vec<glib::ParamSpec>> =
                std::sync::OnceLock::new();
            PROPERTIES.get_or_init(|| {
                // The derived properties come first so their ids stay valid.
                let mut properties = Self::derived_properties().to_vec();
                properties.extend([
                    glib::ParamSpecObject::builder::<gtk::Widget>("child")
                        .explicit_notify()
                        .build(),
                    glib::ParamSpecObject::builder::<gio::Icon>("icon")
                        .explicit_notify()
                        .build(),
                    glib::ParamSpecObject::builder::<gio::MenuModel>("menu-model")
                        .explicit_notify()
                        .build(),
                    glib::ParamSpecObject::builder::<SaveDelegate>("save-delegate")
                        .explicit_notify()
                        .build(),
                ]);
                properties
            })
        }

        fn property(&self, id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "child" => self.child().to_value(),
                "icon" => self.icon().to_value(),
                "menu-model" => self.menu_model().to_value(),
                "save-delegate" => self.save_delegate().to_value(),
                _ => self.derived_property(id, pspec),
            }
        }

        fn set_property(&self, id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            match pspec.name() {
                "child" => self.set_child(value.get().expect("type checked by GObject")),
                "icon" => self.set_icon(value.get().expect("type checked by GObject")),
                "menu-model" => self.set_menu_model(value.get().expect("type checked by GObject")),
                "save-delegate" => {
                    self.set_save_delegate(value.get().expect("type checked by GObject"))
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
                    Signal::builder("get-default-focus")
                        .return_type::<Option<gtk::Widget>>()
                        .run_last()
                        .accumulator(|_, _, value| std::ops::ControlFlow::Break(value.clone()))
                        .class_handler(|values| {
                            let obj = values[0].get::<super::Widget>().unwrap();
                            Some((obj.class().as_ref().default_focus)(&obj).to_value())
                        })
                        .build(),
                    Signal::builder("presented")
                        .run_last()
                        .class_handler(|values| {
                            let obj = values[0].get::<super::Widget>().unwrap();
                            (obj.class().as_ref().presented)(&obj);
                            None
                        })
                        .build(),
                ]
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            self.muxer().connect_actions(&*obj);
            self.update_actions();
        }

        fn dispose(&self) {
            if let Some(muxer) = self.action_muxer.take() {
                muxer.remove_all();
            }
            if let Some(child) = self.child.take() {
                child.unparent();
            }
            self.disconnect_save_delegate();
            self.icon.take();
            self.menu_model.take();
        }
    }

    impl WidgetImpl for Widget {
        fn grab_focus(&self) -> bool {
            util::children(&*self.obj()).any(|child| child.grab_focus())
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            match self.child() {
                Some(child) => child.measure(orientation, for_size),
                None => (0, 0, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            if let Some(child) = self.child() {
                child.allocate(width, height, baseline, None);
            }
        }
    }

    impl BuildableImpl for Widget {
        fn add_child(&self, builder: &gtk::Builder, child: &glib::Object, type_: Option<&str>) {
            match child.downcast_ref::<gtk::Widget>() {
                Some(child) => self.set_child(Some(child.clone())),
                None => self.parent_add_child(builder, child, type_),
            }
        }
    }

    impl Widget {
        pub(super) fn muxer(&self) -> ActionMuxer {
            self.action_muxer
                .borrow_mut()
                .get_or_insert_with(ActionMuxer::new)
                .clone()
        }

        pub(super) fn update_actions(&self) {
            let can_maximize = !self.maximized.get() && self.can_maximize.get();
            let can_save = self.obj().can_save();
            let muxer = self.muxer();
            muxer.set_enabled("maximize", can_maximize);
            muxer.set_enabled("save", can_save);
        }

        fn save_action(&self) {
            let Some(delegate) = self.save_delegate.borrow().clone() else {
                return;
            };
            self.saving.set(true);
            let obj = self.obj().clone();
            let future = delegate.save_future(None);
            glib::spawn_future_local(async move {
                let result = future.await;
                obj.imp().saving.set(false);
                if let Err(error) = result {
                    glib::g_warning!("Panel", "Failed to save: {}", error);
                }
                obj.imp().update_actions();
            });
            self.update_actions();
        }

        fn is_busy(&self) -> bool {
            self.busy_count.get() > 0
        }

        fn child(&self) -> Option<gtk::Widget> {
            self.child.borrow().clone()
        }

        pub(super) fn set_child(&self, child: Option<gtk::Widget>) {
            if *self.child.borrow() == child {
                return;
            }
            if let Some(old) = self.child.take() {
                old.unparent();
            }
            if let Some(child) = &child {
                child.set_parent(&*self.obj());
            }
            self.child.replace(child);
            self.obj().notify("child");
        }

        fn icon(&self) -> Option<gio::Icon> {
            if self.icon.borrow().is_none() {
                let icon = self
                    .icon_name
                    .borrow()
                    .as_deref()
                    .map(|name| gio::ThemedIcon::new(name).upcast::<gio::Icon>());
                self.icon.replace(icon);
            }
            self.icon.borrow().clone()
        }

        fn set_icon(&self, icon: Option<gio::Icon>) {
            if *self.icon.borrow() == icon {
                return;
            }
            self.icon.replace(icon);
            if self.icon_name.take().is_some() {
                self.obj().notify_icon_name();
            }
            self.obj().notify("icon");
        }

        fn icon_name(&self) -> Option<String> {
            self.icon_name.borrow().clone().or_else(|| {
                let icon = self.icon.borrow();
                let themed = icon.as_ref()?.downcast_ref::<gio::ThemedIcon>()?;
                themed.names().first().map(ToString::to_string)
            })
        }

        fn set_icon_name(&self, icon_name: Option<String>) {
            if *self.icon_name.borrow() == icon_name {
                return;
            }
            self.icon_name.replace(icon_name);
            self.icon.take();
            self.obj().notify_icon_name();
            self.obj().notify("icon");
        }

        fn set_id(&self, id: Option<String>) {
            if *self.id.borrow() != id {
                self.id.replace(id);
                self.obj().notify_id();
            }
        }

        fn set_kind(&self, kind: String) {
            if *self.kind.borrow() != kind {
                self.kind.replace(kind);
                self.obj().notify_kind();
            }
        }

        fn menu_model(&self) -> Option<gio::MenuModel> {
            self.menu_model.borrow().clone()
        }

        fn set_menu_model(&self, menu_model: Option<gio::MenuModel>) {
            if *self.menu_model.borrow() != menu_model {
                self.menu_model.replace(menu_model);
                self.obj().notify("menu-model");
            }
        }

        fn set_modified(&self, modified: bool) {
            if self.modified.replace(modified) != modified {
                self.obj().notify_modified();
                self.update_actions();
            }
        }

        fn set_needs_attention(&self, needs_attention: bool) {
            if self.needs_attention.replace(needs_attention) != needs_attention {
                self.obj().notify_needs_attention();
            }
        }

        fn set_reorderable(&self, reorderable: bool) {
            if self.reorderable.replace(reorderable) != reorderable {
                self.obj().notify_reorderable();
            }
        }

        fn set_can_maximize(&self, can_maximize: bool) {
            if self.can_maximize.replace(can_maximize) != can_maximize {
                self.update_actions();
                self.obj().notify_can_maximize();
            }
        }

        fn save_delegate(&self) -> Option<SaveDelegate> {
            self.save_delegate.borrow().clone()
        }

        fn disconnect_save_delegate(&self) {
            let handler = self.draft_handler.take();
            let delegate = self.save_delegate.take();
            if let (Some(delegate), Some(handler)) = (delegate, handler) {
                delegate.disconnect(handler);
            }
        }

        fn set_save_delegate(&self, delegate: Option<SaveDelegate>) {
            if *self.save_delegate.borrow() == delegate {
                return;
            }
            self.disconnect_save_delegate();
            if let Some(delegate) = &delegate {
                let weak = self.obj().downgrade();
                let handler = delegate.connect_is_draft_notify(move |_| {
                    if let Some(obj) = weak.upgrade() {
                        obj.imp().update_actions();
                    }
                });
                self.draft_handler.replace(Some(handler));
            }
            self.save_delegate.replace(delegate);
            self.obj().notify("save-delegate");
            self.update_actions();
        }

        fn set_title(&self, title: Option<String>) {
            if *self.title.borrow() != title {
                self.title.replace(title);
                self.obj().notify_title();
            }
        }

        fn set_tooltip(&self, tooltip: Option<String>) {
            if *self.tooltip.borrow() != tooltip {
                self.tooltip.replace(tooltip);
                self.obj().notify_tooltip();
            }
        }
    }
}

pub use imp::PanelWidgetPropertiesExt;

glib::wrapper! {
    /// A panel or document which can be placed within a [`Frame`](crate::Frame).
    pub struct Widget(ObjectSubclass<imp::Widget>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Widget {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn builder() -> glib::object::ObjectBuilder<'static, Self> {
        glib::Object::builder()
    }

    /// Whether closing may silently discard the widget (an untouched draft).
    pub(crate) fn can_discard(&self) -> bool {
        match self.save_delegate() {
            Some(delegate) => !self.modified() && delegate.is_draft(),
            None => false,
        }
    }

    pub(crate) fn can_save(&self) -> bool {
        let imp = self.imp();
        if imp.saving.get() || imp.force_close.get() {
            return false;
        }
        let Some(delegate) = imp.save_delegate.borrow().clone() else {
            return false;
        };
        imp.modified.get() || delegate.is_draft()
    }

    /// Sets whether closing skips saving, returning the previous value.
    pub(crate) fn replace_force_closing(&self, force_close: bool) -> bool {
        self.imp().force_close.replace(force_close)
    }

    pub(crate) fn emit_presented(&self) {
        self.emit_by_name::<()>("presented", &[]);
    }

    pub(crate) fn action_muxer(&self) -> ActionMuxer {
        self.imp().muxer()
    }
}

pub trait PanelWidgetExt: IsA<Widget> {
    /// The "child" property.
    fn child(&self) -> Option<gtk::Widget> {
        self.upcast_ref::<Widget>().property("child")
    }

    fn set_child(&self, child: Option<&impl IsA<gtk::Widget>>) {
        self.upcast_ref::<Widget>()
            .set_property("child", child.map(|v| v.upcast_ref::<gtk::Widget>()));
    }

    fn connect_child_notify<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_notify_local(Some("child"), move |obj, _| f(obj))
    }

    /// The "icon" property.
    fn icon(&self) -> Option<gio::Icon> {
        self.upcast_ref::<Widget>().property("icon")
    }

    fn set_icon(&self, icon: Option<&impl IsA<gio::Icon>>) {
        self.upcast_ref::<Widget>()
            .set_property("icon", icon.map(|v| v.upcast_ref::<gio::Icon>()));
    }

    fn connect_icon_notify<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_notify_local(Some("icon"), move |obj, _| f(obj))
    }

    /// The "menu-model" property.
    fn menu_model(&self) -> Option<gio::MenuModel> {
        self.upcast_ref::<Widget>().property("menu-model")
    }

    fn set_menu_model(&self, menu_model: Option<&impl IsA<gio::MenuModel>>) {
        self.upcast_ref::<Widget>().set_property(
            "menu-model",
            menu_model.map(|v| v.upcast_ref::<gio::MenuModel>()),
        );
    }

    fn connect_menu_model_notify<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_notify_local(Some("menu-model"), move |obj, _| f(obj))
    }

    /// The "save-delegate" property.
    fn save_delegate(&self) -> Option<SaveDelegate> {
        self.upcast_ref::<Widget>().property("save-delegate")
    }

    fn set_save_delegate(&self, save_delegate: Option<&impl IsA<SaveDelegate>>) {
        self.upcast_ref::<Widget>().set_property(
            "save-delegate",
            save_delegate.map(|v| v.upcast_ref::<SaveDelegate>()),
        );
    }

    fn connect_save_delegate_notify<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_notify_local(Some("save-delegate"), move |obj, _| f(obj))
    }

    /// Moves the widget out of its frame to cover the whole dock.
    fn maximize(&self) {
        let this = self.upcast_ref::<Widget>();
        let imp = this.imp();
        if imp.maximized.get() || !this.can_maximize() {
            return;
        }
        let Some(frame) = util::ancestor::<Frame>(this) else {
            return;
        };
        let Some(dock_child) = util::ancestor::<DockChild>(&frame) else {
            return;
        };
        let Some(dock) = util::ancestor::<Dock>(&dock_child) else {
            return;
        };

        imp.maximized.set(true);
        imp.update_actions();

        let this = this.clone();
        imp.maximize_frame.set(Some(&frame));
        imp.maximize_dock_child.set(Some(&dock_child));
        frame.detach(&this);
        dock.set_maximized(Some(&this));
    }

    /// Returns a maximized widget to the frame it came from.
    fn unmaximize(&self) {
        let this = self.upcast_ref::<Widget>().clone();
        let imp = this.imp();
        if !imp.maximized.get() {
            return;
        }
        let Some(dock) = util::ancestor::<Dock>(&this) else {
            return;
        };

        imp.maximized.set(false);
        imp.update_actions();

        dock.set_maximized(None);
        dock.restore_widget(
            imp.maximize_dock_child.upgrade().as_ref(),
            imp.maximize_frame.upgrade().as_ref(),
            &this,
        );
        imp.maximize_frame.set(None);
        imp.maximize_dock_child.set(None);
    }

    /// Increments the busy counter.
    fn mark_busy(&self) {
        let this = self.upcast_ref::<Widget>();
        let count = this.imp().busy_count.get() + 1;
        this.imp().busy_count.set(count);
        if count == 1 {
            this.notify_busy();
        }
    }

    /// Decrements the busy counter.
    fn unmark_busy(&self) {
        let this = self.upcast_ref::<Widget>();
        let Some(count) = this.imp().busy_count.get().checked_sub(1) else {
            glib::g_critical!("Panel", "unmark_busy() called without mark_busy()");
            return;
        };
        this.imp().busy_count.set(count);
        if count == 0 {
            this.notify_busy();
        }
    }

    /// Makes the widget visible, revealing the dock area containing it.
    fn raise(&self) {
        let this = self.upcast_ref::<Widget>();
        let Some(frame) = util::ancestor::<Frame>(this) else {
            return;
        };
        frame.set_visible_child(Some(this));
        let Some(dock_child) = util::ancestor::<DockChild>(&frame) else {
            return;
        };
        let Some(dock) = util::ancestor::<Dock>(&dock_child) else {
            return;
        };
        let area = dock_child.area();
        if area != Area::Center {
            dock.set_reveal_area(area, true);
        }
    }

    /// The widget which should receive focus when this widget is presented.
    fn default_focus(&self) -> Option<gtk::Widget> {
        let this = self.upcast_ref::<Widget>();
        let focus = this.emit_by_name::<Option<gtk::Widget>>("get-default-focus", &[])?;
        if &focus == this.upcast_ref::<gtk::Widget>() || focus.is_ancestor(this) {
            Some(focus)
        } else {
            glib::g_critical!(
                "Panel",
                "The default focus must be a descendant of the widget"
            );
            None
        }
    }

    /// Focuses [`PanelWidgetExt::default_focus`].
    fn focus_default(&self) -> bool {
        self.default_focus().is_some_and(|w| w.grab_focus())
    }

    /// The location of the widget, if it is within a frame.
    fn position(&self) -> Option<Position> {
        let this = self.upcast_ref::<Widget>();
        let frame = util::ancestor::<Frame>(this)?;
        let position = frame.position();
        if let Some(depth) = (0..frame.n_pages()).find(|&i| frame.page(i).as_ref() == Some(this)) {
            position.set_depth(depth);
        }
        Some(position)
    }

    /// Asks the containing frame to close the widget.
    fn close(&self) {
        let this = self.upcast_ref::<Widget>();
        if let Some(frame) = util::ancestor::<Frame>(this) {
            frame.request_close(this);
        }
    }

    /// Closes the widget without asking to save it.
    fn force_close(&self) {
        let this = self.upcast_ref::<Widget>();
        this.imp().force_close.set(true);
        this.close();
    }

    /// Inserts an action group reachable by the frame header as `prefix.*`.
    ///
    /// This is `panel_widget_insert_action_group()`; it is named differently to
    /// avoid clashing with [`gtk::prelude::WidgetExt::insert_action_group`].
    fn insert_page_action_group(&self, prefix: &str, group: Option<&impl IsA<gio::ActionGroup>>) {
        self.upcast_ref::<Widget>()
            .action_muxer()
            .insert_action_group(prefix, group.map(|g| g.upcast_ref()));
    }

    /// Enables or disables an action installed with [`PanelWidgetClassExt`].
    fn panel_action_set_enabled(&self, action_name: &str, enabled: bool) {
        self.upcast_ref::<Widget>()
            .action_muxer()
            .set_enabled(action_name, enabled);
    }

    fn connect_get_default_focus<F: Fn(&Self) -> Option<gtk::Widget> + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local("get-default-focus", false, move |values| {
            Some(f(&values[0].get::<Self>().unwrap()).to_value())
        })
    }

    fn connect_presented<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("presented", false, move |values| {
            f(&values[0].get::<Self>().unwrap());
            None
        })
    }
}

impl<T: IsA<Widget>> PanelWidgetExt for T {}

/// Virtual methods of [`Widget`].
pub trait PanelWidgetImpl: WidgetImpl + ObjectSubclass<Type: IsA<Widget>> {
    /// The widget which should receive focus by default.
    fn default_focus(&self) -> Option<gtk::Widget> {
        self.parent_default_focus()
    }

    /// The widget has been presented to the user.
    fn presented(&self) {
        self.parent_presented()
    }
}

pub trait PanelWidgetImplExt: PanelWidgetImpl {
    fn parent_default_focus(&self) -> Option<gtk::Widget> {
        let obj = self.obj();
        (parent_vtable!(imp::WidgetClass).default_focus)(obj.upcast_ref())
    }

    fn parent_presented(&self) {
        let obj = self.obj();
        (parent_vtable!(imp::WidgetClass).presented)(obj.upcast_ref())
    }
}

impl<T: PanelWidgetImpl> PanelWidgetImplExt for T {}

unsafe impl<T: PanelWidgetImpl> IsSubclassable<T> for Widget {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<T>(class);
        let class = class.as_mut();
        class.default_focus = |obj| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelWidgetImpl::default_focus(obj.imp())
        };
        class.presented = |obj| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelWidgetImpl::presented(obj.imp())
        };
    }
}

crate::action::class_action_trait!(
    /// Class methods of [`Widget`] subclasses, usable from `class_init`.
    ///
    /// These actions are reachable by the frame header as `page.*`.
    PanelWidgetClassExt,
    PanelWidgetImpl
);
