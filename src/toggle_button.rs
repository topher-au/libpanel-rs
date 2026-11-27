use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::{Cell, RefCell};

use crate::prelude::*;
use crate::util;
use crate::{Area, Dock};

mod imp {
    use super::*;

    pub struct Connections {
        dock: Dock,
        binding: Option<glib::Binding>,
        handlers: Vec<glib::SignalHandlerId>,
    }

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(file = "../resources/ui/panel-toggle-button.ui")]
    #[properties(wrapper_type = super::ToggleButton)]
    pub struct ToggleButton {
        #[template_child]
        pub button: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub revealer: TemplateChild<gtk::Revealer>,

        #[property(get = Self::dock, set = Self::set_dock, explicit_notify, nullable)]
        pub dock: std::marker::PhantomData<Option<Dock>>,
        #[property(get, set = Self::set_area, explicit_notify, builder(Area::Start))]
        pub area: Cell<Area>,

        pub connections: RefCell<Option<Connections>>,
        pub dock_found_on_root: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ToggleButton {
        const NAME: &'static str = "PanelToggleButton";
        type Type = super::ToggleButton;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.set_layout_manager_type::<gtk::BinLayout>();
            class.set_css_name("paneltogglebutton");
        }

        fn new() -> Self {
            Self {
                area: Cell::new(Area::Start),
                ..Default::default()
            }
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for ToggleButton {
        fn constructed(&self) {
            self.parent_constructed();
            crate::frame_switcher::add_switch_on_hover(&self.button);
            self.revealer.connect_child_revealed_notify(|revealer| {
                if !revealer.is_child_revealed() {
                    revealer.set_visible(false);
                }
            });
            self.update_appearance();
        }

        fn dispose(&self) {
            self.disconnect_dock();
            self.dispose_template();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for ToggleButton {
        fn root(&self) {
            self.parent_root();
            if self.dock().is_none() {
                if let Some(dock) = util::ancestor::<Dock>(&*self.obj()) {
                    self.set_dock(Some(dock));
                    self.dock_found_on_root.set(true);
                }
            }
        }

        fn unroot(&self) {
            self.parent_unroot();
            if self.dock_found_on_root.replace(false) {
                self.set_dock(None);
            }
        }
    }

    impl ToggleButton {
        fn dock(&self) -> Option<Dock> {
            self.connections.borrow().as_ref().map(|c| c.dock.clone())
        }

        fn set_dock(&self, dock: Option<Dock>) {
            if self.dock() == dock {
                return;
            }
            self.disconnect_dock();
            if let Some(dock) = dock {
                self.connect_dock(dock);
            }
            self.obj().notify_dock();
        }

        fn set_area(&self, area: Area) {
            if area == Area::Center {
                glib::g_critical!("Panel", "PanelToggleButton cannot toggle the center area");
                return;
            }
            if self.area.replace(area) == area {
                return;
            }
            // The dock may have been set first, so connect to the new area.
            let dock = self.dock();
            self.disconnect_dock();
            if let Some(dock) = dock {
                self.connect_dock(dock);
            }
            self.update_appearance();
            self.obj().notify_area();
        }

        fn update_appearance(&self) {
            let (icon, label) = match self.area.get() {
                Area::Start => ("panel-left-symbolic", "Toggle visibility of left panel"),
                Area::End => ("panel-right-symbolic", "Toggle visibility of right panel"),
                Area::Top => ("panel-top-symbolic", "Toggle visibility of top panel"),
                Area::Bottom => ("panel-bottom-symbolic", "Toggle visibility of bottom panel"),
                Area::Center => return,
            };
            self.button.set_icon_name(icon);
            self.button
                .update_property(&[gtk::accessible::Property::Label(&util::gettext(label))]);
        }

        fn disconnect_dock(&self) {
            if let Some(connections) = self.connections.take() {
                if let Some(binding) = connections.binding {
                    binding.unbind();
                }
                for handler in connections.handlers {
                    connections.dock.disconnect(handler);
                }
            }
        }

        fn connect_dock(&self, dock: Dock) {
            let area = self.area.get();
            if area == Area::Center {
                return;
            }
            let reveal = format!("reveal-{}", area.as_str());
            let can_reveal = format!("can-reveal-{}", area.as_str());

            self.button.set_active(dock.reveals_area(area));
            self.revealer.set_reveal_child(dock.can_reveal_area(area));
            let binding = dock
                .bind_property(&reveal, &*self.button, "active")
                .bidirectional()
                .build();

            let mut handlers = Vec::new();
            let weak = self.obj().downgrade();
            handlers.push(dock.connect_panel_drag_begin(move |_, _| {
                let Some(obj) = weak.upgrade() else {
                    return;
                };
                let imp = obj.imp();
                obj.add_css_class("drag-active");
                if !imp.revealer.is_visible() {
                    imp.button.set_active(false);
                    imp.revealer.set_visible(true);
                    imp.revealer.set_reveal_child(true);
                }
            }));
            let weak = self.obj().downgrade();
            handlers.push(dock.connect_panel_drag_end(move |dock, _| {
                let Some(obj) = weak.upgrade() else {
                    return;
                };
                let imp = obj.imp();
                obj.remove_css_class("drag-active");
                if !dock.can_reveal_area(imp.area.get()) {
                    imp.revealer.set_reveal_child(false);
                    imp.button.set_active(false);
                }
            }));
            let weak = self.revealer.downgrade();
            handlers.push(
                dock.connect_notify_local(Some(&can_reveal), move |dock, pspec| {
                    let Some(revealer) = weak.upgrade() else {
                        return;
                    };
                    if dock.property::<bool>(pspec.name()) {
                        revealer.set_visible(true);
                        revealer.set_reveal_child(true);
                    } else {
                        revealer.set_reveal_child(false);
                    }
                }),
            );

            self.connections.replace(Some(Connections {
                dock,
                binding: Some(binding),
                handlers,
            }));
        }
    }
}

glib::wrapper! {
    /// A button which reveals or hides one area of a [`Dock`].
    ///
    /// If no dock is set, the nearest ancestor dock is used.
    pub struct ToggleButton(ObjectSubclass<imp::ToggleButton>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ToggleButton {
    pub fn new(dock: Option<&impl IsA<Dock>>, area: Area) -> Self {
        glib::Object::builder()
            .property("area", area)
            .property("dock", dock.map(|d| d.upcast_ref::<Dock>()))
            .build()
    }
}
