use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::{OnceCell, RefCell};

use crate::settings_actions as actions;
use crate::LayeredSettings;

fn invalid(message: String) -> glib::Error {
    glib::Error::new(gio::IOErrorEnum::InvalidArgument, &message)
}

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::Settings)]
    pub struct Settings {
        #[property(get, set, construct_only, nullable)]
        pub path: RefCell<Option<String>>,
        #[property(name = "path-prefix", get, set, construct_only, nullable)]
        pub path_prefix: RefCell<Option<String>>,
        #[property(name = "path-suffix", get, set, construct_only, nullable)]
        pub path_suffix: RefCell<Option<String>>,
        #[property(get, set, construct_only, nullable)]
        pub identifier: RefCell<Option<String>>,
        #[property(name = "schema-id", get, set, construct_only, nullable)]
        pub schema_id: RefCell<Option<String>>,
        #[property(name = "schema-id-prefix", get, set, construct_only, nullable)]
        pub schema_id_prefix: RefCell<Option<String>>,
        pub layered: OnceCell<LayeredSettings>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Settings {
        const NAME: &'static str = "PanelSettings";
        type Type = super::Settings;
        type Interfaces = (gio::ActionGroup,);
    }

    #[glib::derived_properties]
    impl ObjectImpl for Settings {
        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> =
                std::sync::OnceLock::new();
            SIGNALS.get_or_init(|| {
                vec![glib::subclass::Signal::builder("changed")
                    .param_types([String::static_type()])
                    .detailed()
                    .run_last()
                    .build()]
            })
        }
    }

    impl Settings {
        /// Builds the layers from the construction properties.
        pub(super) fn load(&self) -> Result<(), glib::Error> {
            let (Some(schema_id), Some(schema_prefix), Some(path_prefix)) = (
                self.schema_id.borrow().clone(),
                self.schema_id_prefix.borrow().clone(),
                self.path_prefix.borrow().clone(),
            ) else {
                return Err(invalid(
                    "schema-id, schema-id-prefix and path-prefix must be set".to_owned(),
                ));
            };
            let prefix_without_dot = schema_prefix.strip_suffix('.').unwrap_or(&schema_prefix);
            if schema_id != prefix_without_dot && !schema_id.starts_with(&schema_prefix) {
                return Err(invalid(format!(
                    "You must use a schema prefixed with {schema_prefix} ({schema_id})"
                )));
            }

            let suffix = self.path_suffix.borrow().clone();
            let identifier = self.identifier.borrow().clone();
            let resolve = |identifier: Option<&str>| {
                super::Settings::resolve_schema_path(
                    &schema_prefix,
                    &schema_id,
                    identifier,
                    &path_prefix,
                    suffix.as_deref(),
                )
            };

            let given = self.path.borrow().clone();
            let path = match given {
                Some(path) => {
                    if !path.starts_with(&path_prefix) {
                        return Err(invalid(format!(
                            "You must use a path that begins with {path_prefix}"
                        )));
                    }
                    if !path.ends_with('/') {
                        return Err(invalid("Settings paths must end in /".to_owned()));
                    }
                    path
                }
                None => resolve(None)?,
            };
            self.path.replace(Some(path.clone()));

            let schema = gio::SettingsSchemaSource::default()
                .and_then(|source| source.lookup(&schema_id, true))
                .ok_or_else(|| invalid(format!("Failed to locate schema {schema_id}")))?;
            let fixed_path = schema.path();
            if fixed_path.as_deref().is_some_and(|fixed| fixed != path) {
                return Err(invalid(format!(
                    "Schema {schema_id} cannot be used at the path {path}"
                )));
            }
            let open = |path: &str| {
                gio::Settings::new_full(&schema, gio::SettingsBackend::NONE, Some(path))
            };

            let layered = LayeredSettings::new(&schema_id, &path);
            let weak = self.obj().downgrade();
            layered.connect_changed(None, move |layered, key| {
                if let Some(obj) = weak.upgrade() {
                    obj.emit_by_name_with_details::<()>(
                        "changed",
                        glib::Quark::from_str(key),
                        &[&key],
                    );
                    obj.action_state_changed(key, &layered.value(key));
                }
            });
            self.layered
                .set(layered.clone())
                .map_err(|_| invalid("Settings were already loaded".to_owned()))?;

            if fixed_path.is_none() {
                if let Some(identifier) = identifier {
                    layered.append(&open(&resolve(Some(&identifier))?));
                }
            }
            layered.append(&open(&path));
            Ok(())
        }

        pub(super) fn layered(&self) -> &LayeredSettings {
            self.layered
                .get()
                .expect("PanelSettings must be created with its constructor")
        }

        fn key(&self, name: &str) -> Option<gio::SettingsSchemaKey> {
            self.layered.get()?.key(name)
        }
    }

    impl ActionGroupImpl for Settings {
        fn has_action(&self, name: &str) -> bool {
            self.key(name).is_some()
        }

        fn list_actions(&self) -> Vec<String> {
            self.layered
                .get()
                .map(|l| l.list_keys())
                .unwrap_or_default()
        }

        fn action_is_enabled(&self, name: &str) -> bool {
            self.has_action(name)
        }

        fn action_parameter_type(&self, name: &str) -> Option<glib::VariantType> {
            actions::parameter_type(&self.key(name)?)
        }

        fn action_state_type(&self, name: &str) -> Option<glib::VariantType> {
            Some(actions::value_type(&self.key(name)?))
        }

        fn action_state(&self, name: &str) -> Option<glib::Variant> {
            self.key(name).map(|_| self.layered().value(name))
        }

        fn action_state_hint(&self, name: &str) -> Option<glib::Variant> {
            Some(self.key(name)?.range())
        }

        fn change_action_state(&self, name: &str, value: &glib::Variant) {
            let Some(key) = self.key(name) else {
                return;
            };
            if actions::accepts(&key, value) {
                match self.layered().set_value(name, value) {
                    Ok(()) => self.obj().action_state_changed(name, value),
                    Err(error) => glib::g_warning!("Panel", "{}", error),
                }
            }
        }

        fn activate_action(&self, name: &str, parameter: Option<&glib::Variant>) {
            let Some(key) = self.key(name) else {
                return;
            };
            let state = actions::activation_state(&key, parameter, || self.layered().value(name));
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
                true,
                self.action_parameter_type(name),
                self.action_state_type(name),
                self.action_state_hint(name),
                self.action_state(name),
            ))
        }
    }
}

glib::wrapper! {
    /// Application settings with an optional more specific layer, such as per
    /// project settings. Every key is also an action.
    pub struct Settings(ObjectSubclass<imp::Settings>) @implements gio::ActionGroup;
}

impl Settings {
    /// Creates settings for `schema_id`.
    ///
    /// Paths are derived from `path_prefix`, the part of the schema id after
    /// `schema_id_prefix`, and `path_suffix`. With an `identifier`, relocatable
    /// schemas get an additional layer at a path including it.
    pub fn new_relocatable(
        identifier: Option<&str>,
        schema_id: &str,
        schema_id_prefix: &str,
        path_prefix: &str,
        path_suffix: Option<&str>,
    ) -> Result<Self, glib::Error> {
        Self::with_path(
            identifier,
            schema_id,
            schema_id_prefix,
            path_prefix,
            path_suffix,
            None,
        )
    }

    /// Like [`Settings::new_relocatable`] with an explicit path for the
    /// application layer, which must start with `path_prefix`.
    pub fn with_path(
        identifier: Option<&str>,
        schema_id: &str,
        schema_id_prefix: &str,
        path_prefix: &str,
        path_suffix: Option<&str>,
        path: Option<&str>,
    ) -> Result<Self, glib::Error> {
        let this: Self = glib::Object::builder()
            .property("identifier", identifier)
            .property("schema-id", schema_id)
            .property("schema-id-prefix", schema_id_prefix)
            .property("path-prefix", path_prefix)
            .property("path-suffix", path_suffix)
            .property("path", path)
            .build();
        this.imp().load()?;
        Ok(this)
    }

    /// The path at which settings of `schema_id` are stored.
    pub fn resolve_schema_path(
        schema_id_prefix: &str,
        schema_id: &str,
        identifier: Option<&str>,
        path_prefix: &str,
        path_suffix: Option<&str>,
    ) -> Result<String, glib::Error> {
        let schema = gio::SettingsSchemaSource::default()
            .and_then(|source| source.lookup(schema_id, true))
            .ok_or_else(|| invalid(format!("Failed to locate schema {schema_id}")))?;

        if let Some(path) = schema.path() {
            if let Some(identifier) = identifier {
                glib::g_critical!(
                    "Panel",
                    "Attempt to resolve non-relocatable schema {} with identifier {}",
                    schema_id,
                    identifier
                );
            }
            return Ok(path.into());
        }

        let suffix = schema_id.strip_prefix(schema_id_prefix).ok_or_else(|| {
            invalid(format!(
                "Schema {schema_id} does not start with {schema_id_prefix}"
            ))
        })?;
        let escaped = suffix.replace('.', "/");
        let mut path_suffix = path_suffix.unwrap_or_default().to_owned();
        if !path_suffix.is_empty() && !path_suffix.ends_with('/') {
            path_suffix.push('/');
        }
        Ok(match identifier {
            Some(identifier) => format!("{path_prefix}{identifier}/{escaped}/{path_suffix}"),
            None => format!("{path_prefix}{escaped}/{path_suffix}"),
        })
    }

    pub fn default_value(&self, key: &str) -> Option<glib::Variant> {
        self.imp().layered().default_value(key)
    }

    pub fn user_value(&self, key: &str) -> Option<glib::Variant> {
        self.imp().layered().user_value(key)
    }

    pub fn value(&self, key: &str) -> glib::Variant {
        self.imp().layered().value(key)
    }

    pub fn set_value(&self, key: &str, value: &glib::Variant) -> Result<(), glib::BoolError> {
        self.imp().layered().set_value(key, value)
    }

    /// Reads a key as a Rust type, `None` if the type does not match.
    pub fn get<T: glib::variant::FromVariant>(&self, key: &str) -> Option<T> {
        self.imp().layered().get(key)
    }

    pub fn set(&self, key: &str, value: impl ToVariant) -> Result<(), glib::BoolError> {
        self.imp().layered().set(key, value)
    }

    pub fn boolean(&self, key: &str) -> bool {
        self.imp().layered().boolean(key)
    }

    pub fn double(&self, key: &str) -> f64 {
        self.imp().layered().double(key)
    }

    pub fn int(&self, key: &str) -> i32 {
        self.imp().layered().int(key)
    }

    pub fn uint(&self, key: &str) -> u32 {
        self.imp().layered().uint(key)
    }

    pub fn string(&self, key: &str) -> String {
        self.imp().layered().string(key)
    }

    /// See [`LayeredSettings::bind`].
    pub fn bind(
        &self,
        key: &str,
        object: &impl IsA<glib::Object>,
        property: &str,
        flags: gio::SettingsBindFlags,
    ) {
        self.imp().layered().bind(key, object, property, flags)
    }

    /// See [`LayeredSettings::bind_with_mapping`].
    pub fn bind_with_mapping<G, S>(
        &self,
        key: &str,
        object: &impl IsA<glib::Object>,
        property: &str,
        flags: gio::SettingsBindFlags,
        get_mapping: G,
        set_mapping: S,
    ) where
        G: Fn(&glib::Variant, glib::Type) -> Option<glib::Value> + 'static,
        S: Fn(&glib::Value, &glib::VariantTy) -> Option<glib::Variant> + 'static,
    {
        self.imp().layered().bind_with_mapping(
            key,
            object,
            property,
            flags,
            get_mapping,
            set_mapping,
        )
    }

    pub fn unbind(&self, object: &impl IsA<glib::Object>, property: &str) {
        self.imp().layered().unbind(object, property)
    }

    /// Connects to changes of the effective value of `key`, or of any key.
    pub fn connect_changed<F: Fn(&Self, &str) + 'static>(
        &self,
        key: Option<&str>,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local_id(
            glib::subclass::signal::SignalId::lookup("changed", Self::static_type())
                .expect("signal exists"),
            key.map(glib::Quark::from_str),
            false,
            move |values| {
                let this = values[0].get::<Self>().unwrap();
                f(&this, values[1].get::<&str>().unwrap());
                None
            },
        )
    }
}
