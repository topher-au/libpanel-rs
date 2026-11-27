use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::RefCell;

use crate::util;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(file = "../resources/ui/panel-theme-selector.ui")]
    #[properties(wrapper_type = super::ThemeSelector)]
    pub struct ThemeSelector {
        #[template_child]
        pub dark: TemplateChild<gtk::CheckButton>,
        #[template_child]
        pub light: TemplateChild<gtk::CheckButton>,
        #[template_child]
        pub follow: TemplateChild<gtk::CheckButton>,

        #[property(name = "action-name", get, set = Self::set_action_name, explicit_notify, nullable)]
        pub action_name: RefCell<Option<String>>,
        pub handlers: RefCell<Vec<glib::SignalHandlerId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ThemeSelector {
        const NAME: &'static str = "PanelThemeSelector";
        type Type = super::ThemeSelector;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("panelthemeselector");
            class.bind_template();
            class.set_layout_manager_type::<gtk::BinLayout>();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for ThemeSelector {
        fn constructed(&self) {
            self.parent_constructed();
            let style = adw::StyleManager::default();

            let weak = self.obj().downgrade();
            let supports = style.connect_system_supports_color_schemes_notify(move |style| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().update_follow(style);
                }
            });
            let weak = self.obj().downgrade();
            let dark = style.connect_dark_notify(move |style| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().update_dark(style);
                }
            });
            self.handlers.replace(vec![supports, dark]);

            let name = if style.is_dark() { "dark" } else { "light" };
            self.action_name.replace(Some(name.to_owned()));
            self.update_follow(&style);
            self.update_dark(&style);
        }

        fn dispose(&self) {
            let style = adw::StyleManager::default();
            for handler in self.handlers.take() {
                style.disconnect(handler);
            }
            self.dispose_template();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for ThemeSelector {}

    impl ThemeSelector {
        fn update_follow(&self, style: &adw::StyleManager) {
            self.follow
                .set_visible(style.system_supports_color_schemes());
        }

        fn update_dark(&self, style: &adw::StyleManager) {
            if style.is_dark() {
                self.obj().add_css_class("dark");
            } else {
                self.obj().remove_css_class("dark");
            }
        }

        fn set_action_name(&self, action_name: Option<String>) {
            if *self.action_name.borrow() == action_name {
                return;
            }
            for button in [&self.dark, &self.light, &self.follow] {
                button.set_action_name(action_name.as_deref());
            }
            self.action_name.replace(action_name);
            self.obj().notify_action_name();
        }
    }
}

glib::wrapper! {
    /// Lets the user choose between the system, light and dark styles.
    ///
    /// Set `action-name` to a string action accepting "default", "light" and
    /// "dark".
    pub struct ThemeSelector(ObjectSubclass<imp::ThemeSelector>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for ThemeSelector {
    fn default() -> Self {
        Self::new()
    }
}

impl ThemeSelector {
    pub fn new() -> Self {
        glib::Object::new()
    }
}
