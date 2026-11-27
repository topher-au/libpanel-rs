//! Class-level actions which can be reached from outside the widget which
//! installed them, and the muxer which exposes them as a [`gio::ActionGroup`].
//!
//! GTK widget actions are only visible to the descendants of a widget. A frame
//! header needs to activate actions of the visible [`Widget`](crate::Widget),
//! which is not its ancestor, so those actions are tracked separately.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

type ActivateFn = Box<dyn Fn(&glib::Object, &str, Option<&glib::Variant>)>;

pub(crate) enum ActionKind {
    Callback(ActivateFn),
    Property {
        pspec: glib::ParamSpec,
        state_type: glib::VariantType,
    },
}

pub(crate) struct ClassAction {
    name: String,
    parameter_type: Option<glib::VariantType>,
    kind: ActionKind,
}

thread_local! {
    static REGISTRY: RefCell<HashMap<glib::Type, Vec<Rc<ClassAction>>>> = RefCell::default();
}

fn register(owner: glib::Type, action: ClassAction) {
    REGISTRY.with_borrow_mut(|r| r.entry(owner).or_default().push(Rc::new(action)));
}

pub(crate) fn install_action(
    owner: glib::Type,
    name: &str,
    parameter_type: Option<&str>,
    activate: impl Fn(&glib::Object, &str, Option<&glib::Variant>) + 'static,
) {
    let parameter_type =
        parameter_type.map(|t| glib::VariantType::new(t).expect("invalid parameter type"));
    register(
        owner,
        ClassAction {
            name: name.to_owned(),
            parameter_type,
            kind: ActionKind::Callback(Box::new(activate)),
        },
    );
}

fn state_type_for(pspec: &glib::ParamSpec) -> Option<glib::VariantType> {
    let ty = pspec.value_type();
    let vt = if ty.is_a(glib::Type::ENUM) || ty == glib::Type::STRING {
        glib::VariantTy::STRING
    } else if ty == glib::Type::BOOL {
        glib::VariantTy::BOOLEAN
    } else if ty == glib::Type::I32 {
        glib::VariantTy::INT32
    } else if ty == glib::Type::U32 {
        glib::VariantTy::UINT32
    } else if ty == glib::Type::F64 || ty == glib::Type::F32 {
        glib::VariantTy::DOUBLE
    } else {
        return None;
    };
    Some(vt.to_owned())
}

pub(crate) fn install_property_action(
    owner: glib::Type,
    name: &str,
    pspec: Option<glib::ParamSpec>,
    property_name: &str,
) {
    let Some(pspec) = pspec else {
        glib::g_critical!(
            "Panel",
            "Attempted to use non-existent property '{}:{}' for a property action",
            owner.name(),
            property_name
        );
        return;
    };
    let flags = pspec.flags();
    if !flags.contains(glib::ParamFlags::READWRITE)
        || flags.contains(glib::ParamFlags::CONSTRUCT_ONLY)
    {
        glib::g_critical!(
            "Panel",
            "Property '{}:{}' used for a property action must be readable, writable, and not construct-only",
            owner.name(),
            property_name
        );
        return;
    }
    let Some(state_type) = state_type_for(&pspec) else {
        glib::g_critical!(
            "Panel",
            "Unable to use property '{}:{}' of type '{}' for a property action",
            owner.name(),
            property_name,
            pspec.value_type().name()
        );
        return;
    };
    let parameter_type = (pspec.value_type() != glib::Type::BOOL).then(|| state_type.clone());
    register(
        owner,
        ClassAction {
            name: name.to_owned(),
            parameter_type,
            kind: ActionKind::Property { pspec, state_type },
        },
    );
}

/// Every action installed on `ty` or its ancestors, most derived first.
fn actions_for(ty: glib::Type) -> Vec<Rc<ClassAction>> {
    REGISTRY.with_borrow(|r| {
        let mut out = Vec::new();
        let mut current = Some(ty);
        while let Some(t) = current {
            if let Some(actions) = r.get(&t) {
                out.extend(actions.iter().rev().cloned());
            }
            current = t.parent();
        }
        out
    })
}

/// The class which a subclass is being initialized for.
pub(crate) type SubclassOf<C> = <<C as ClassStruct>::Type as ObjectSubclass>::Type;

/// Installs a callback action for the subclass whose class struct is `C`.
pub(crate) fn install_class_action<C, F>(name: &str, parameter_type: Option<&str>, activate: F)
where
    C: ClassStruct,
    SubclassOf<C>: IsA<glib::Object>,
    F: Fn(&SubclassOf<C>, &str, Option<&glib::Variant>) + 'static,
{
    install_action(
        <C::Type as ObjectSubclassType>::type_(),
        name,
        parameter_type,
        move |obj, name, parameter| {
            if let Some(obj) = obj.downcast_ref::<SubclassOf<C>>() {
                activate(obj, name, parameter)
            }
        },
    );
}

/// Installs a property action for the subclass whose class struct is `C`.
pub(crate) fn install_class_property_action<C>(class: &mut C, name: &str, property_name: &str)
where
    C: ClassStruct,
    C::Type: ObjectImpl,
{
    let pspec = <C::Type as ObjectImpl>::properties()
        .iter()
        .find(|p| p.name() == property_name)
        .cloned()
        .or_else(|| {
            // SAFETY: a class struct of a GObject subclass starts with a
            // GObjectClass.
            let class = unsafe { &*(class as *mut C as *const glib::Class<glib::Object>) };
            class.find_property(property_name)
        });
    install_property_action(
        <C::Type as ObjectSubclassType>::type_(),
        name,
        pspec,
        property_name,
    );
}

/// Defines the class extension trait installing actions for a base type.
macro_rules! class_action_trait {
    ($(#[$doc:meta])* $name:ident, $bound:ident) => {
        $(#[$doc])*
        pub trait $name: gtk::subclass::prelude::ClassStruct
        where
            Self::Type: $bound,
        {
            /// Installs an action. Call this from `class_init`.
            fn install_panel_action<F>(
                &mut self,
                name: &str,
                parameter_type: Option<&str>,
                activate: F,
            ) where
                F: Fn(
                        &crate::action::SubclassOf<Self>,
                        &str,
                        Option<&gtk::glib::Variant>,
                    ) + 'static,
                crate::action::SubclassOf<Self>: gtk::prelude::IsA<gtk::glib::Object>,
            {
                crate::action::install_class_action::<Self, F>(name, parameter_type, activate);
            }

            /// Installs a stateful action reflecting a property of the
            /// subclass. Call this from `class_init`.
            fn install_panel_property_action(&mut self, name: &str, property_name: &str) {
                crate::action::install_class_property_action(self, name, property_name);
            }
        }

        impl<C: gtk::subclass::prelude::ClassStruct> $name for C where C::Type: $bound {}
    };
}

pub(crate) use class_action_trait;

fn property_state(
    object: &glib::Object,
    pspec: &glib::ParamSpec,
    state_type: &glib::VariantTy,
) -> Option<glib::Variant> {
    let value = object.property_value(pspec.name());
    // An unset string property has the empty string as its state.
    if pspec.value_type() == glib::Type::STRING
        && value.get::<Option<&str>>().ok().flatten().is_none()
    {
        return Some("".to_variant());
    }
    crate::mapping::to_variant(&value, state_type)
}

fn set_property_from_state(object: &glib::Object, pspec: &glib::ParamSpec, state: &glib::Variant) {
    match crate::mapping::from_variant(state, pspec.value_type()) {
        Some(value) => object.set_property_from_value(pspec.name(), &value),
        None => glib::g_warning!(
            "Panel",
            "Invalid state for property action '{}'",
            pspec.name()
        ),
    }
}

struct PrefixedGroup {
    /// The prefix including the trailing dot.
    prefix: String,
    group: gio::ActionGroup,
    handlers: Vec<glib::SignalHandlerId>,
}

impl Drop for PrefixedGroup {
    fn drop(&mut self) {
        for handler in self.handlers.drain(..) {
            self.group.disconnect(handler);
        }
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ActionMuxer {
        pub(super) groups: RefCell<Vec<PrefixedGroup>>,
        pub(super) actions: RefCell<Vec<Rc<ClassAction>>>,
        pub(super) disabled: RefCell<HashSet<String>>,
        pub(super) instance: glib::WeakRef<glib::Object>,
        pub(super) notify_handler: RefCell<Option<glib::SignalHandlerId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ActionMuxer {
        const NAME: &'static str = "PanelRsActionMuxer";
        type Type = super::ActionMuxer;
        type Interfaces = (gio::ActionGroup,);
    }

    impl ObjectImpl for ActionMuxer {
        fn dispose(&self) {
            if let Some(handler) = self.notify_handler.take() {
                if let Some(instance) = self.instance.upgrade() {
                    instance.disconnect(handler);
                }
            }
            self.instance.set(None);
            let groups = self.groups.take();
            drop(groups);
            self.actions.take();
        }
    }

    impl ActionMuxer {
        fn action(&self, name: &str) -> Option<Rc<ClassAction>> {
            self.actions
                .borrow()
                .iter()
                .find(|a| a.name == name)
                .cloned()
        }

        /// Finds the inserted group providing `name`, with the unprefixed name.
        fn delegate(&self, name: &str) -> Option<(gio::ActionGroup, String)> {
            let candidates: Vec<_> = self
                .groups
                .borrow()
                .iter()
                .filter_map(|g| {
                    name.strip_prefix(&g.prefix)
                        .map(|short| (g.group.clone(), short.to_owned()))
                })
                .collect();
            candidates
                .into_iter()
                .find(|(group, short)| group.has_action(short))
        }
    }

    impl ActionGroupImpl for ActionMuxer {
        fn has_action(&self, name: &str) -> bool {
            self.action(name).is_some() || self.delegate(name).is_some()
        }

        fn list_actions(&self) -> Vec<String> {
            let mut names: Vec<String> = self
                .actions
                .borrow()
                .iter()
                .map(|a| a.name.clone())
                .collect();
            let groups: Vec<_> = self
                .groups
                .borrow()
                .iter()
                .map(|g| (g.prefix.clone(), g.group.clone()))
                .collect();
            for (prefix, group) in groups {
                names.extend(
                    group
                        .list_actions()
                        .iter()
                        .map(|name| format!("{prefix}{name}")),
                );
            }
            names
        }

        fn action_parameter_type(&self, name: &str) -> Option<glib::VariantType> {
            if let Some(action) = self.action(name) {
                return action.parameter_type.clone();
            }
            let (group, short) = self.delegate(name)?;
            group.action_parameter_type(&short)
        }

        fn action_is_enabled(&self, name: &str) -> bool {
            if self.action(name).is_some() {
                return !self.disabled.borrow().contains(name);
            }
            self.delegate(name)
                .is_some_and(|(group, short)| group.is_action_enabled(&short))
        }

        fn action_state(&self, name: &str) -> Option<glib::Variant> {
            if let Some(action) = self.action(name) {
                return match &action.kind {
                    ActionKind::Property { pspec, state_type } => {
                        property_state(&self.instance.upgrade()?, pspec, state_type)
                    }
                    ActionKind::Callback(_) => None,
                };
            }
            let (group, short) = self.delegate(name)?;
            group.action_state(&short)
        }

        fn action_state_hint(&self, name: &str) -> Option<glib::Variant> {
            if let Some(action) = self.action(name) {
                let ActionKind::Property { pspec, .. } = &action.kind else {
                    return None;
                };
                if let Some(p) = pspec.downcast_ref::<glib::ParamSpecInt>() {
                    return Some((p.minimum(), p.maximum()).to_variant());
                }
                if let Some(p) = pspec.downcast_ref::<glib::ParamSpecUInt>() {
                    return Some((p.minimum(), p.maximum()).to_variant());
                }
                if let Some(p) = pspec.downcast_ref::<glib::ParamSpecFloat>() {
                    return Some((f64::from(p.minimum()), f64::from(p.maximum())).to_variant());
                }
                if let Some(p) = pspec.downcast_ref::<glib::ParamSpecDouble>() {
                    return Some((p.minimum(), p.maximum()).to_variant());
                }
                return None;
            }
            let (group, short) = self.delegate(name)?;
            group.action_state_hint(&short)
        }

        fn action_state_type(&self, name: &str) -> Option<glib::VariantType> {
            if let Some(action) = self.action(name) {
                return match &action.kind {
                    ActionKind::Property { state_type, .. } => Some(state_type.clone()),
                    ActionKind::Callback(_) => None,
                };
            }
            let (group, short) = self.delegate(name)?;
            group.action_state_type(&short)
        }

        fn change_action_state(&self, name: &str, value: &glib::Variant) {
            if let Some(action) = self.action(name) {
                if let (ActionKind::Property { pspec, .. }, Some(instance)) =
                    (&action.kind, self.instance.upgrade())
                {
                    set_property_from_state(&instance, pspec, value);
                }
                return;
            }
            if let Some((group, short)) = self.delegate(name) {
                group.change_action_state(&short, value);
            }
        }

        fn activate_action(&self, name: &str, parameter: Option<&glib::Variant>) {
            if let Some(action) = self.action(name) {
                let Some(instance) = self.instance.upgrade() else {
                    return;
                };
                match &action.kind {
                    ActionKind::Callback(activate) => activate(&instance, &action.name, parameter),
                    ActionKind::Property { pspec, .. } => {
                        if pspec.value_type() == glib::Type::BOOL {
                            let value = instance.property::<bool>(pspec.name());
                            instance.set_property(pspec.name(), !value);
                        } else if let Some(parameter) = parameter {
                            set_property_from_state(&instance, pspec, parameter);
                        }
                    }
                }
                return;
            }
            if let Some((group, short)) = self.delegate(name) {
                group.activate_action(&short, parameter);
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
            if !self.has_action(name) {
                return None;
            }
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

impl Default for ActionMuxer {
    fn default() -> Self {
        Self::new()
    }
}

glib::wrapper! {
    /// A [`gio::ActionGroup`] combining several action groups, each under its
    /// own prefix.
    pub struct ActionMuxer(ObjectSubclass<imp::ActionMuxer>) @implements gio::ActionGroup;
}

impl ActionMuxer {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// The prefixes of the inserted groups.
    pub fn list_groups(&self) -> Vec<String> {
        self.imp()
            .groups
            .borrow()
            .iter()
            .map(|g| g.prefix.trim_end_matches('.').to_owned())
            .collect()
    }

    /// The group inserted with `prefix`.
    pub fn action_group(&self, prefix: &str) -> Option<gio::ActionGroup> {
        self.imp()
            .groups
            .borrow()
            .iter()
            .find(|g| g.prefix.strip_suffix('.') == Some(prefix))
            .map(|g| g.group.clone())
    }

    pub fn remove_action_group(&self, prefix: &str) {
        self.insert_action_group(prefix, None);
    }

    /// Inserts (or with `None`, removes) the group reachable as `prefix.*`.
    pub fn insert_action_group(&self, prefix: &str, group: Option<&gio::ActionGroup>) {
        let imp = self.imp();
        let prefix = format!("{prefix}.");

        let existing = {
            let mut groups = imp.groups.borrow_mut();
            groups
                .iter()
                .position(|g| g.prefix == prefix)
                .map(|i| groups.swap_remove(i))
        };
        if let Some(existing) = existing {
            let names = existing.group.list_actions();
            drop(existing);
            for name in names {
                self.action_removed(&format!("{prefix}{name}"));
            }
        }

        let Some(group) = group else {
            return;
        };

        let mut handlers = Vec::with_capacity(4);
        macro_rules! forward {
            ($connect:ident, |$muxer:ident, $full:ident $(, $arg:ident)*| $body:expr) => {{
                let weak = self.downgrade();
                let prefix = prefix.clone();
                handlers.push(group.$connect(None, move |_, name $(, $arg)*| {
                    if let Some($muxer) = weak.upgrade() {
                        let $full = format!("{prefix}{name}");
                        $body
                    }
                }));
            }};
        }
        forward!(connect_action_added, |m, full| m.action_added(&full));
        forward!(connect_action_removed, |m, full| m.action_removed(&full));
        forward!(connect_action_enabled_changed, |m, full, enabled| m
            .action_enabled_changed(&full, enabled));
        forward!(connect_action_state_changed, |m, full, state| m
            .action_state_changed(&full, state));

        let names = group.list_actions();
        imp.groups.borrow_mut().push(PrefixedGroup {
            prefix: prefix.clone(),
            group: group.clone(),
            handlers,
        });
        for name in names {
            self.action_added(&format!("{prefix}{name}"));
        }
    }

    /// Removes every inserted action group.
    pub(crate) fn remove_all(&self) {
        for prefix in self.list_groups() {
            self.insert_action_group(&prefix, None);
        }
    }

    pub(crate) fn set_enabled(&self, name: &str, enabled: bool) {
        let changed = {
            let mut disabled = self.imp().disabled.borrow_mut();
            if enabled {
                disabled.remove(name)
            } else {
                disabled.insert(name.to_owned())
            }
        };
        if changed && self.imp().actions.borrow().iter().any(|a| a.name == name) {
            self.action_enabled_changed(name, enabled);
        }
    }

    /// Exposes the class actions of `instance` through this muxer.
    pub(crate) fn connect_actions(&self, instance: &impl IsA<glib::Object>) {
        let instance = instance.upcast_ref::<glib::Object>();
        let actions = actions_for(instance.type_());
        if actions.is_empty() {
            return;
        }

        let imp = self.imp();
        imp.instance.set(Some(instance));
        imp.actions.replace(actions.clone());

        let weak = self.downgrade();
        let handler = instance.connect_notify_local(None, move |instance, pspec| {
            let Some(muxer) = weak.upgrade() else {
                return;
            };
            let changed: Vec<_> = muxer
                .imp()
                .actions
                .borrow()
                .iter()
                .filter(|a| {
                    matches!(&a.kind, ActionKind::Property { pspec: p, .. } if p.name() == pspec.name())
                })
                .cloned()
                .collect();
            for action in changed {
                if let ActionKind::Property { pspec, state_type } = &action.kind {
                    if let Some(state) = property_state(instance, pspec, state_type) {
                        muxer.action_state_changed(&action.name, &state);
                    }
                }
            }
        });
        imp.notify_handler.replace(Some(handler));

        for action in actions {
            self.action_added(&action.name);
        }
    }
}
