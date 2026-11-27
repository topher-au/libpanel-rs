use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::OnceCell;

use crate::settings_actions as actions;

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::GSettingsActionGroup)]
    pub struct GSettingsActionGroup {
        #[property(get, set, construct_only)]
        pub settings: OnceCell<gio::Settings>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for GSettingsActionGroup {
        const NAME: &'static str = "PanelGSettingsActionGroup";
        type Type = super::GSettingsActionGroup;
        type Interfaces = (gio::ActionGroup,);
    }

    #[glib::derived_properties]
    impl ObjectImpl for GSettingsActionGroup {}

    impl GSettingsActionGroup {
        fn inner(&self) -> &gio::Settings {
            self.settings.get().expect("construct-only property")
        }

        fn key(&self, name: &str) -> Option<gio::SettingsSchemaKey> {
            let schema = actions::schema_of(self.inner());
            schema.has_key(name).then(|| schema.key(name))
        }
    }

    impl ActionGroupImpl for GSettingsActionGroup {
        fn has_action(&self, name: &str) -> bool {
            self.key(name).is_some()
        }

        fn list_actions(&self) -> Vec<String> {
            actions::keys_of(&actions::schema_of(self.inner()))
        }

        fn action_is_enabled(&self, name: &str) -> bool {
            self.key(name).is_some() && self.inner().is_writable(name)
        }

        fn action_parameter_type(&self, name: &str) -> Option<glib::VariantType> {
            actions::parameter_type(&self.key(name)?)
        }

        fn action_state_type(&self, name: &str) -> Option<glib::VariantType> {
            Some(actions::value_type(&self.key(name)?))
        }

        fn action_state(&self, name: &str) -> Option<glib::Variant> {
            self.key(name).map(|_| self.inner().value(name))
        }

        fn action_state_hint(&self, name: &str) -> Option<glib::Variant> {
            Some(self.key(name)?.range())
        }

        fn change_action_state(&self, name: &str, value: &glib::Variant) {
            let Some(key) = self.key(name) else {
                return;
            };
            if actions::accepts(&key, value) {
                match self.inner().set_value(name, value) {
                    Ok(()) => self.obj().action_state_changed(name, value),
                    Err(error) => glib::g_warning!("Panel", "{}", error),
                }
            }
        }

        fn activate_action(&self, name: &str, parameter: Option<&glib::Variant>) {
            let Some(key) = self.key(name) else {
                return;
            };
            let state = actions::activation_state(&key, parameter, || self.inner().value(name));
            if let Some(state) = state {
                self.change_action_state(name, &state);
            }
        }

        fn query_action(
            &self,
            name: &str,
        ) -> Option<(
            bool,
            Option<glib::VariantType>,
            Option<glib::VariantType>,
            Option<glib::Variant>,
            Option<glib::Variant>,
        )> {
            self.key(name)?;
            Some((
                self.action_is_enabled(name),
                self.action_parameter_type(name),
                self.action_state_type(name),
                self.action_state_hint(name),
                self.action_state(name),
            ))
        }
    }
}

glib::wrapper! {
    /// Exposes every key of a [`gio::Settings`] as a stateful action.
    pub struct GSettingsActionGroup(ObjectSubclass<imp::GSettingsActionGroup>)
        @implements gio::ActionGroup;
}

impl GSettingsActionGroup {
    pub fn new(settings: &gio::Settings) -> Self {
        glib::Object::builder()
            .property("settings", settings)
            .build()
    }
}
