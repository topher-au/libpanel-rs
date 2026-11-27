use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::time::Duration;

use crate::util;

mod imp {
    use super::*;
    use glib::subclass::object::DerivedObjectProperties;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::OmniBar, ext_trait = PanelOmniBarPropertiesExt)]
    pub struct OmniBar {
        pub popover: RefCell<Option<gtk::Popover>>,
        #[property(get = Self::progress, set = Self::set_progress, explicit_notify, minimum = 0.0, maximum = 1.0)]
        pub progress: std::marker::PhantomData<f64>,
        #[property(name = "action-tooltip", get = Self::action_tooltip, set = Self::set_action_tooltip, nullable)]
        pub action_tooltip: std::marker::PhantomData<Option<String>>,
        #[property(name = "icon-name", get = Self::icon_name, set = Self::set_icon_name, nullable)]
        pub icon_name: std::marker::PhantomData<Option<String>>,
        #[property(name = "action-name", get = Self::action_name_property, set = Self::set_action_name_property, nullable, override_interface = gtk::Actionable)]
        pub action_name: std::marker::PhantomData<Option<String>>,
        #[property(name = "action-target", get = Self::action_target_property, set = Self::set_action_target_property, nullable, override_interface = gtk::Actionable)]
        pub action_target: std::marker::PhantomData<Option<glib::Variant>>,

        pub top_box: std::cell::OnceCell<gtk::Box>,
        pub button: gtk::Button,
        pub menu_button: gtk::MenuButton,
        pub prefix: gtk::Box,
        pub suffix: gtk::Box,
        pub progress_bar: gtk::ProgressBar,
        pub pulse: RefCell<Option<glib::SourceId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for OmniBar {
        const NAME: &'static str = "PanelOmniBar";
        type Type = super::OmniBar;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Buildable, gtk::Actionable);
    }

    impl ObjectImpl for OmniBar {
        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: std::sync::OnceLock<Vec<glib::ParamSpec>> =
                std::sync::OnceLock::new();
            PROPERTIES.get_or_init(|| {
                // The derived properties come first so their ids stay valid.
                let mut properties = Self::derived_properties().to_vec();
                properties.extend([
                    glib::ParamSpecObject::builder::<gtk::Popover>("popover")
                        .explicit_notify()
                        .build(),
                    glib::ParamSpecObject::builder::<gio::MenuModel>("menu-model")
                        .explicit_notify()
                        .build(),
                ]);
                properties
            })
        }

        fn property(&self, id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "popover" => self.popover().to_value(),
                "menu-model" => self.menu_model().to_value(),
                _ => self.derived_property(id, pspec),
            }
        }

        fn set_property(&self, id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            match pspec.name() {
                "popover" => self.set_popover(value.get().expect("type checked by GObject")),
                "menu-model" => self.set_menu_model(value.get().expect("type checked by GObject")),
                _ => self.derived_set_property(id, value, pspec),
            }
        }

        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.add_css_class("omnibar");

            let top_box: gtk::Box = glib::Object::builder()
                .property("css-name", "splitbutton")
                .property("orientation", gtk::Orientation::Horizontal)
                .build();
            top_box.set_parent(&*obj);

            let inner: gtk::Box = glib::Object::builder()
                .property("css-name", "button")
                .property("orientation", gtk::Orientation::Horizontal)
                .build();
            top_box.append(&inner);
            top_box.append(&self.button);
            top_box.append(&gtk::Separator::new(gtk::Orientation::Vertical));
            top_box.append(&self.menu_button);

            let center = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            center.set_hexpand(true);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            content.append(&self.prefix);
            content.append(&center);
            content.append(&self.suffix);

            let overlay = gtk::Overlay::new();
            overlay.set_child(Some(&content));
            inner.append(&overlay);

            self.progress_bar.set_valign(gtk::Align::End);
            self.progress_bar.set_visible(false);
            self.progress_bar.add_css_class("osd");
            overlay.add_overlay(&self.progress_bar);

            let click = gtk::GestureClick::new();
            let weak = obj.downgrade();
            click.connect_released(move |_, _, _, _| {
                if let Some(popover) = weak.upgrade().and_then(|obj| obj.imp().popover()) {
                    popover.popup();
                }
            });
            inner.add_controller(click);

            self.top_box.set(top_box).expect("constructed once");
        }

        fn dispose(&self) {
            self.stop_pulse();
            util::unparent_children(&*self.obj());
            self.popover.take();
        }
    }

    impl WidgetImpl for OmniBar {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            match self.top_box.get() {
                Some(top_box) => top_box.measure(orientation, for_size),
                None => (0, 0, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(top_box) = self.top_box.get() {
                top_box.allocate(width, height, baseline, None);
            }
            if let Some(popover) = self.popover() {
                popover.present();
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            if let Some(top_box) = self.top_box.get() {
                self.obj().snapshot_child(top_box, snapshot);
            }
        }
    }

    impl BuildableImpl for OmniBar {
        fn add_child(&self, _builder: &gtk::Builder, child: &glib::Object, type_: Option<&str>) {
            let Some(widget) = child.downcast_ref::<gtk::Widget>() else {
                glib::g_critical!(
                    "Panel",
                    "Attempted to add a non-widget to PanelOmniBar, which is not supported"
                );
                return;
            };
            if type_ == Some("suffix") {
                self.obj().add_suffix(0, widget);
            } else {
                self.obj().add_prefix(0, widget);
            }
        }
    }

    impl ActionableImpl for OmniBar {
        fn action_name(&self) -> Option<glib::GString> {
            self.button.action_name()
        }

        fn action_target_value(&self) -> Option<glib::Variant> {
            self.button.action_target_value()
        }

        fn set_action_name(&self, name: Option<&str>) {
            self.button.set_action_name(name);
        }

        fn set_action_target_value(&self, value: Option<&glib::Variant>) {
            self.button.set_action_target_value(value);
        }
    }

    impl OmniBar {
        fn popover(&self) -> Option<gtk::Popover> {
            self.popover.borrow().clone()
        }

        fn set_popover(&self, popover: Option<gtk::Popover>) {
            if *self.popover.borrow() == popover {
                return;
            }
            if let Some(old) = self.popover.take() {
                old.unparent();
            }
            if let Some(popover) = &popover {
                popover.set_parent(&*self.obj());
            }
            self.popover.replace(popover);
            self.obj().notify("popover");
        }

        fn progress(&self) -> f64 {
            self.progress_bar.fraction()
        }

        fn set_progress(&self, progress: f64) {
            let progress = progress.clamp(0.0, 1.0);
            if progress != self.progress() {
                self.progress_bar.set_fraction(progress);
                self.progress_bar.set_visible(progress > 0.0);
                self.obj().notify_progress();
            }
        }

        fn action_tooltip(&self) -> Option<String> {
            self.button.tooltip_text().map(Into::into)
        }

        fn set_action_tooltip(&self, tooltip: Option<String>) {
            self.button.set_tooltip_text(tooltip.as_deref());
        }

        fn icon_name(&self) -> Option<String> {
            self.button.icon_name().map(Into::into)
        }

        fn set_icon_name(&self, icon_name: Option<String>) {
            match icon_name {
                Some(name) => self.button.set_icon_name(&name),
                None => self.button.set_child(gtk::Widget::NONE),
            }
        }

        fn menu_model(&self) -> Option<gio::MenuModel> {
            self.menu_button.menu_model()
        }

        fn set_menu_model(&self, model: Option<gio::MenuModel>) {
            self.menu_button.set_menu_model(model.as_ref());
        }

        fn action_name_property(&self) -> Option<String> {
            self.button.action_name().map(Into::into)
        }

        fn set_action_name_property(&self, name: Option<String>) {
            self.button.set_action_name(name.as_deref());
        }

        fn action_target_property(&self) -> Option<glib::Variant> {
            self.button.action_target_value()
        }

        fn set_action_target_property(&self, target: Option<glib::Variant>) {
            self.button.set_action_target_value(target.as_ref());
        }

        pub(super) fn start_pulse(&self) {
            if self.pulse.borrow().is_some() {
                return;
            }
            self.progress_bar.set_fraction(0.0);
            self.progress_bar.set_pulse_step(0.5);
            let weak = self.progress_bar.downgrade();
            let source = glib::timeout_add_local_full(
                Duration::from_millis(500),
                glib::Priority::LOW,
                move || match weak.upgrade() {
                    Some(bar) => {
                        bar.pulse();
                        bar.queue_draw();
                        glib::ControlFlow::Continue
                    }
                    None => glib::ControlFlow::Break,
                },
            );
            self.pulse.replace(Some(source));
            self.progress_bar.pulse();
        }

        pub(super) fn stop_pulse(&self) {
            if let Some(source) = self.pulse.take() {
                source.remove();
            }
            self.progress_bar.set_fraction(0.0);
        }
    }
}

pub use imp::PanelOmniBarPropertiesExt;

glib::wrapper! {
    /// A compound button showing the status of the application, typically in
    /// the center of a header bar.
    pub struct OmniBar(ObjectSubclass<imp::OmniBar>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for OmniBar {
    fn default() -> Self {
        Self::new()
    }
}

impl OmniBar {
    pub fn new() -> Self {
        glib::Object::new()
    }
}

pub trait PanelOmniBarExt: IsA<OmniBar> {
    /// The "popover" property.
    fn popover(&self) -> Option<gtk::Popover> {
        self.upcast_ref::<OmniBar>().property("popover")
    }

    fn set_popover(&self, popover: Option<&impl IsA<gtk::Popover>>) {
        self.upcast_ref::<OmniBar>()
            .set_property("popover", popover.map(|v| v.upcast_ref::<gtk::Popover>()));
    }

    fn connect_popover_notify<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_notify_local(Some("popover"), move |obj, _| f(obj))
    }

    /// The "menu-model" property.
    fn menu_model(&self) -> Option<gio::MenuModel> {
        self.upcast_ref::<OmniBar>().property("menu-model")
    }

    fn set_menu_model(&self, menu_model: Option<&impl IsA<gio::MenuModel>>) {
        self.upcast_ref::<OmniBar>().set_property(
            "menu-model",
            menu_model.map(|v| v.upcast_ref::<gio::MenuModel>()),
        );
    }

    fn connect_menu_model_notify<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_notify_local(Some("menu-model"), move |obj, _| f(obj))
    }

    /// Adds `widget` to the start, ordered by `priority`.
    fn add_prefix(&self, priority: i32, widget: &impl IsA<gtk::Widget>) {
        let imp = self.upcast_ref::<OmniBar>().imp();
        crate::priority::insert(&imp.prefix, priority, widget.upcast_ref());
    }

    /// Adds `widget` to the end, ordered by `priority`.
    fn add_suffix(&self, priority: i32, widget: &impl IsA<gtk::Widget>) {
        let imp = self.upcast_ref::<OmniBar>().imp();
        crate::priority::insert(&imp.suffix, priority, widget.upcast_ref());
    }

    /// Removes a widget added as a prefix or suffix.
    fn remove(&self, widget: &impl IsA<gtk::Widget>) {
        let imp = self.upcast_ref::<OmniBar>().imp();
        let widget = widget.upcast_ref::<gtk::Widget>();
        for area in [&imp.prefix, &imp.suffix] {
            if widget.parent().as_ref() == Some(area.upcast_ref()) {
                area.remove(widget);
                return;
            }
        }
    }

    /// Shows an indeterminate progress bar.
    fn start_pulsing(&self) {
        let imp = self.upcast_ref::<OmniBar>().imp();
        imp.start_pulse();
        imp.progress_bar.set_visible(true);
    }

    fn stop_pulsing(&self) {
        let imp = self.upcast_ref::<OmniBar>().imp();
        imp.stop_pulse();
        imp.progress_bar.set_visible(false);
    }
}

impl<T: IsA<OmniBar>> PanelOmniBarExt for T {}

/// Marker trait for subclasses of [`OmniBar`].
pub trait PanelOmniBarImpl: WidgetImpl + ObjectSubclass<Type: IsA<OmniBar>> {}

unsafe impl<T: PanelOmniBarImpl> IsSubclassable<T> for OmniBar {}
