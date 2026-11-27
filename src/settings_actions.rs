//! Behaviour shared by the action groups exposing settings keys.

use gtk::prelude::*;
use gtk::{gio, glib};

/// The state type of an action for a key.
pub(crate) fn value_type(key: &gio::SettingsSchemaKey) -> glib::VariantType {
    key.value_type().to_owned()
}

/// Boolean actions toggle and therefore take no parameter.
pub(crate) fn parameter_type(key: &gio::SettingsSchemaKey) -> Option<glib::VariantType> {
    let ty = value_type(key);
    (ty.as_str() != "b").then_some(ty)
}

pub(crate) fn accepts(key: &gio::SettingsSchemaKey, value: &glib::Variant) -> bool {
    value.type_().as_str() == key.value_type().as_str() && key.range_check(value)
}

/// The state to change to when an action is activated, if any.
pub(crate) fn activation_state(
    key: &gio::SettingsSchemaKey,
    parameter: Option<&glib::Variant>,
    current: impl FnOnce() -> glib::Variant,
) -> Option<glib::Variant> {
    if key.value_type().as_str() == "b" {
        match parameter {
            Some(_) => None,
            None => current().get::<bool>().map(|v| (!v).to_variant()),
        }
    } else {
        parameter.cloned()
    }
}

/// Looks up the schema of an existing settings object.
pub(crate) fn schema_of(settings: &gio::Settings) -> gio::SettingsSchema {
    settings
        .settings_schema()
        .expect("a GSettings object always has a schema")
}

pub(crate) fn keys_of(schema: &gio::SettingsSchema) -> Vec<String> {
    schema.list_keys().iter().map(ToString::to_string).collect()
}
