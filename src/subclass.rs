//! Support code for the subclassable types.

use gtk::glib;
use std::ops::ControlFlow;

/// Signal accumulator stopping at the first handler which returns `true`.
pub(crate) fn true_handled(
    _hint: &glib::subclass::SignalInvocationHint,
    _accumulated: glib::Value,
    value: &glib::Value,
) -> ControlFlow<glib::Value, glib::Value> {
    if value.get::<bool>().unwrap_or(false) {
        ControlFlow::Break(value.clone())
    } else {
        ControlFlow::Continue(value.clone())
    }
}

/// Implements the boilerplate of a class struct with virtual methods.
///
/// `$name` must be a `#[repr(C)]` struct whose first field is the parent class.
macro_rules! class_struct {
    ($name:ident, $imp:ident, $parent:ty) => {
        unsafe impl gtk::subclass::prelude::ClassStruct for $name {
            type Type = $imp;
        }

        impl std::ops::Deref for $name {
            type Target = gtk::glib::Class<$parent>;

            fn deref(&self) -> &Self::Target {
                // SAFETY: `$name` is repr(C) and starts with the parent class.
                unsafe { &*(self as *const Self as *const Self::Target) }
            }
        }

        impl std::ops::DerefMut for $name {
            fn deref_mut(&mut self) -> &mut Self::Target {
                // SAFETY: as above.
                unsafe { &mut *(self as *mut Self as *mut Self::Target) }
            }
        }
    };
}

/// Returns the parent class struct of the subclass `Self`, viewed as `$class`.
macro_rules! parent_vtable {
    ($class:ty) => {{
        let data = Self::type_data();
        // SAFETY: the parent class of the subclass derives from `$class` and
        // stays alive for the lifetime of the program.
        unsafe { &*(data.as_ref().parent_class() as *const $class) }
    }};
}

pub(crate) use class_struct;
pub(crate) use parent_vtable;
