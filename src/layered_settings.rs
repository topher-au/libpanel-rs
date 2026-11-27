use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::{OnceCell, RefCell};

use crate::settings_actions as actions;

/// Converts a settings value to a property value of the given type.
type GetMapping = Box<dyn Fn(&glib::Variant, glib::Type) -> Option<glib::Value>>;
/// Converts a property value to a settings value of the given type.
type SetMapping = Box<dyn Fn(&glib::Value, &glib::VariantTy) -> Option<glib::Variant>>;

/// The writing half of a binding.
struct Binding {
    object: glib::WeakRef<glib::Object>,
    property: String,
    handler: Option<glib::SignalHandlerId>,
}

fn memory_backend() -> gio::SettingsBackend {
    thread_local! {
        static BACKEND: OnceCell<gio::SettingsBackend> = const { OnceCell::new() };
    }
    BACKEND.with(|backend| {
        backend
            .get_or_init(gio::functions::memory_settings_backend_new)
            .clone()
    })
}

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::LayeredSettings)]
    pub struct LayeredSettings {
        #[property(name = "schema-id", get, set, construct_only)]
        pub schema_id: OnceCell<String>,
        #[property(get, set, construct_only)]
        pub path: OnceCell<String>,
        /// The layers, the first having the highest priority.
        pub settings: RefCell<Vec<(gio::Settings, glib::SignalHandlerId)>>,
        /// Holds the effective values, to bind properties to.
        pub memory: OnceCell<gio::Settings>,
        pub(super) bindings: RefCell<Vec<Binding>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LayeredSettings {
        const NAME: &'static str = "PanelLayeredSettings";
        type Type = super::LayeredSettings;
    }

    #[glib::derived_properties]
    impl ObjectImpl for LayeredSettings {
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

        fn dispose(&self) {
            for (settings, handler) in self.settings.take() {
                settings.disconnect(handler);
            }
        }
    }

    impl LayeredSettings {
        pub(super) fn memory(&self) -> &gio::Settings {
            self.memory.get_or_init(|| {
                let schema_id = self.schema_id.get().expect("construct-only property");
                let schema = gio::SettingsSchemaSource::default()
                    .and_then(|source| source.lookup(schema_id, true))
                    .unwrap_or_else(|| panic!("Failed to locate schema: {schema_id}"));
                gio::Settings::new_full(
                    &schema,
                    Some(&memory_backend()),
                    self.path.get().map(String::as_str),
                )
            })
        }

        pub(super) fn layers(&self) -> Vec<gio::Settings> {
            self.settings
                .borrow()
                .iter()
                .map(|(s, _)| s.clone())
                .collect()
        }

        /// Copies the effective value of `key` into the memory settings.
        pub(super) fn cache_key(&self, key: &str) {
            let layers = self.layers();
            let Some(primary) = layers.first() else {
                return;
            };
            let value = layers
                .iter()
                .find_map(|s| s.user_value(key))
                .unwrap_or_else(|| primary.value(key));
            if let Err(error) = self.memory().set_value(key, &value) {
                glib::g_warning!("Panel", "{}", error);
            }
            self.obj().emit_by_name_with_details::<()>(
                "changed",
                glib::Quark::from_str(key),
                &[&key],
            );
        }
    }
}

glib::wrapper! {
    /// Several [`gio::Settings`] of the same schema layered on each other.
    ///
    /// Reading returns the user value of the first layer having one. Writing
    /// goes to the first layer.
    pub struct LayeredSettings(ObjectSubclass<imp::LayeredSettings>);
}

impl LayeredSettings {
    /// # Panics
    ///
    /// Later operations panic if the schema is not installed.
    pub fn new(schema_id: &str, path: &str) -> Self {
        let this: Self = glib::Object::builder()
            .property("schema-id", schema_id)
            .property("path", path)
            .build();
        this.imp().memory();
        this
    }

    /// The layer which is written to.
    ///
    /// # Panics
    ///
    /// Panics if no settings have been appended.
    fn primary(&self) -> gio::Settings {
        self.imp()
            .settings
            .borrow()
            .first()
            .expect("no settings have been appended to the PanelLayeredSettings")
            .0
            .clone()
    }

    /// Adds a layer with lower priority than the existing ones.
    pub fn append(&self, settings: &gio::Settings) {
        let weak = self.downgrade();
        let handler = settings.connect_changed(None, move |_, key| {
            if let Some(this) = weak.upgrade() {
                this.imp().cache_key(key);
            }
        });
        self.imp()
            .settings
            .borrow_mut()
            .push((settings.clone(), handler));
        for key in self.list_keys() {
            // GSettings only reports changes of keys which have been read.
            let _ = settings.value(&key);
            self.imp().cache_key(&key);
        }
    }

    pub fn list_keys(&self) -> Vec<String> {
        actions::keys_of(&actions::schema_of(self.imp().memory()))
    }

    /// The schema of `key`, if the schema has such a key.
    pub fn key(&self, key: &str) -> Option<gio::SettingsSchemaKey> {
        let schema = actions::schema_of(self.imp().memory());
        schema.has_key(key).then(|| schema.key(key))
    }

    pub fn default_value(&self, key: &str) -> Option<glib::Variant> {
        self.primary().default_value(key)
    }

    pub fn user_value(&self, key: &str) -> Option<glib::Variant> {
        self.imp().layers().iter().find_map(|s| s.user_value(key))
    }

    pub fn value(&self, key: &str) -> glib::Variant {
        self.user_value(key)
            .unwrap_or_else(|| self.primary().value(key))
    }

    pub fn set_value(&self, key: &str, value: &glib::Variant) -> Result<(), glib::BoolError> {
        self.primary().set_value(key, value)?;
        self.imp().cache_key(key);
        Ok(())
    }

    /// Reads a key as a Rust type, `None` if the type does not match.
    pub fn get<T: glib::variant::FromVariant>(&self, key: &str) -> Option<T> {
        self.value(key).get()
    }

    pub fn set(&self, key: &str, value: impl ToVariant) -> Result<(), glib::BoolError> {
        self.set_value(key, &value.to_variant())
    }

    pub fn boolean(&self, key: &str) -> bool {
        self.value(key).get().unwrap_or_default()
    }

    pub fn double(&self, key: &str) -> f64 {
        self.value(key).get().unwrap_or_default()
    }

    pub fn int(&self, key: &str) -> i32 {
        self.value(key).get().unwrap_or_default()
    }

    pub fn uint(&self, key: &str) -> u32 {
        self.value(key).get().unwrap_or_default()
    }

    pub fn string(&self, key: &str) -> String {
        self.value(key).get().unwrap_or_default()
    }

    /// Binds `key` to a property. Without [`gio::SettingsBindFlags::GET`] or
    /// [`gio::SettingsBindFlags::SET`] the binding works in both directions.
    pub fn bind(
        &self,
        key: &str,
        object: &impl IsA<glib::Object>,
        property: &str,
        flags: gio::SettingsBindFlags,
    ) {
        if flags.contains(gio::SettingsBindFlags::INVERT_BOOLEAN) {
            self.bind_internal(
                key,
                object.upcast_ref(),
                property,
                flags - gio::SettingsBindFlags::INVERT_BOOLEAN,
                Some(Box::new(|variant: &glib::Variant, _| {
                    variant.get::<bool>().map(|v| (!v).to_value())
                })),
                Some(Box::new(|value: &glib::Value, _: &glib::VariantTy| {
                    value.get::<bool>().ok().map(|v| (!v).to_variant())
                })),
            );
        } else {
            self.bind_internal(key, object.upcast_ref(), property, flags, None, None);
        }
    }

    /// Like [`LayeredSettings::bind`] with custom conversions.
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
        self.bind_internal(
            key,
            object.upcast_ref(),
            property,
            flags,
            Some(Box::new(get_mapping)),
            Some(Box::new(set_mapping)),
        );
    }

    fn bind_internal(
        &self,
        key: &str,
        object: &glib::Object,
        property: &str,
        flags: gio::SettingsBindFlags,
        get_mapping: Option<GetMapping>,
        set_mapping: Option<SetMapping>,
    ) {
        use gio::SettingsBindFlags as Flags;

        let Some(schema_key) = self.key(key) else {
            glib::g_critical!("Panel", "No settings key named '{}'", key);
            return;
        };
        if object.find_property(property).is_none() {
            glib::g_critical!("Panel", "No property named '{}'", property);
            return;
        }
        let mut flags = flags;
        if !flags.intersects(Flags::GET | Flags::SET) {
            flags |= Flags::GET | Flags::SET;
        }
        self.unbind(object, property);

        // Read from the effective values.
        if flags.contains(Flags::GET) {
            let builder = self
                .imp()
                .memory()
                .bind(key, object, property)
                .flags((flags - Flags::SET) | Flags::GET);
            match get_mapping {
                Some(mapping) => builder.mapping(mapping).build(),
                None => builder.build(),
            }
        }

        // Write to the primary layer. A second GSettings binding for the same
        // property would replace the first, so watch the property instead.
        let handler = flags.contains(Flags::SET).then(|| {
            let weak = self.downgrade();
            let key = key.to_owned();
            let value_type = actions::value_type(&schema_key);
            object.connect_notify_local(Some(property), move |object, pspec| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                let value = object.property_value(pspec.name());
                let variant = match &set_mapping {
                    Some(mapping) => mapping(&value, &value_type),
                    None => crate::mapping::to_variant(&value, &value_type),
                };
                // Do not turn values which were only read into user values.
                if let Some(variant) = variant.filter(|v| *v != this.value(&key)) {
                    if let Err(error) = this.set_value(&key, &variant) {
                        glib::g_warning!("Panel", "{}", error);
                    }
                }
            })
        });

        self.imp().bindings.borrow_mut().push(Binding {
            object: object.downgrade(),
            property: property.to_owned(),
            handler,
        });
    }

    /// Removes the binding of `property` on `object`.
    pub fn unbind(&self, object: &impl IsA<glib::Object>, property: &str) {
        let object = object.upcast_ref::<glib::Object>();
        let removed = {
            let mut bindings = self.imp().bindings.borrow_mut();
            bindings.retain(|b| b.object.upgrade().is_some());
            bindings
                .iter()
                .position(|b| b.property == property && b.object.upgrade().as_ref() == Some(object))
                .map(|i| bindings.remove(i))
        };
        if let Some(binding) = removed {
            gio::Settings::unbind(object, property);
            if let Some(handler) = binding.handler {
                object.disconnect(handler);
            }
        }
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
