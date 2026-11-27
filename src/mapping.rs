//! Conversion between property values and variants, matching the default
//! mapping of `GSettings`.

use gtk::glib;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;

/// Converts a property value to a variant of type `expected`.
pub(crate) fn to_variant(value: &glib::Value, expected: &glib::VariantTy) -> Option<glib::Variant> {
    let ty = value.type_();
    let sig = expected.as_str();

    if let Some(class) = glib::EnumClass::with_type(ty) {
        // SAFETY: the value holds an enum, as just checked.
        let raw = unsafe { glib::gobject_ffi::g_value_get_enum(value.to_glib_none().0) };
        return (sig == "s")
            .then(|| class.value(raw).map(|v| v.nick().to_variant()))
            .flatten();
    }
    if glib::FlagsClass::with_type(ty).is_some() {
        if sig != "as" {
            return None;
        }
        // SAFETY: the value holds flags, as just checked.
        let raw = unsafe { glib::gobject_ffi::g_value_get_flags(value.to_glib_none().0) };
        let class = glib::FlagsClass::with_type(ty)?;
        let mut remaining = raw;
        let mut nicks = Vec::new();
        for flag in class.values() {
            let bits = flag.value();
            if bits != 0 && remaining & bits == bits {
                nicks.push(flag.nick().to_owned());
                remaining &= !bits;
            }
        }
        return Some(nicks.to_variant());
    }

    if ty == glib::Type::BOOL {
        return (sig == "b")
            .then(|| value.get::<bool>().ok().map(|v| v.to_variant()))
            .flatten();
    }
    if ty == glib::Type::STRING {
        let string = value.get::<Option<String>>().ok()??;
        return match sig {
            "s" => Some(string.to_variant()),
            "o" => glib::variant::ObjectPath::try_from(string)
                .ok()
                .map(|p| p.to_variant()),
            "g" => glib::variant::Signature::try_from(string)
                .ok()
                .map(|s| s.to_variant()),
            _ => None,
        };
    }
    if ty == Vec::<String>::static_type() {
        return (sig == "as")
            .then(|| value.get::<Vec<String>>().ok().map(|v| v.to_variant()))
            .flatten();
    }

    // Numbers convert to any numeric variant type able to hold them.
    let integer: Option<i128> = if ty == glib::Type::I32 {
        value.get::<i32>().ok().map(i128::from)
    } else if ty == glib::Type::U32 {
        value.get::<u32>().ok().map(i128::from)
    } else if ty == glib::Type::I64 {
        value.get::<i64>().ok().map(i128::from)
    } else if ty == glib::Type::U64 {
        value.get::<u64>().ok().map(i128::from)
    } else {
        None
    };
    if let Some(n) = integer {
        return match sig {
            "y" => u8::try_from(n).ok().map(|v| v.to_variant()),
            "n" => i16::try_from(n).ok().map(|v| v.to_variant()),
            "q" => u16::try_from(n).ok().map(|v| v.to_variant()),
            "i" => i32::try_from(n).ok().map(|v| v.to_variant()),
            "u" => u32::try_from(n).ok().map(|v| v.to_variant()),
            "x" => i64::try_from(n).ok().map(|v| v.to_variant()),
            "t" => u64::try_from(n).ok().map(|v| v.to_variant()),
            "h" => i32::try_from(n)
                .ok()
                .map(|v| glib::variant::Handle(v).to_variant()),
            "d" => Some((n as f64).to_variant()),
            _ => None,
        };
    }
    let float = if ty == glib::Type::F64 {
        value.get::<f64>().ok()
    } else if ty == glib::Type::F32 {
        value.get::<f32>().ok().map(f64::from)
    } else {
        None
    };
    float.filter(|_| sig == "d").map(|v| v.to_variant())
}

/// Converts a variant to a value of type `target`.
pub(crate) fn from_variant(variant: &glib::Variant, target: glib::Type) -> Option<glib::Value> {
    if let Some(class) = glib::EnumClass::with_type(target) {
        return variant.str().and_then(|nick| class.to_value_by_nick(nick));
    }
    if let Some(class) = glib::FlagsClass::with_type(target) {
        let nicks = variant.get::<Vec<String>>()?;
        let mut builder = class.builder();
        for nick in &nicks {
            builder = builder.set_by_nick(nick);
        }
        return builder.build();
    }

    if target == glib::Type::BOOL {
        return variant.get::<bool>().map(|v| v.to_value());
    }
    if target == glib::Type::STRING {
        return variant.str().map(|v| v.to_value());
    }
    if target == Vec::<String>::static_type() {
        return variant.get::<Vec<String>>().map(|v| v.to_value());
    }

    let integer: Option<i128> = match variant.type_().as_str() {
        "y" => variant.get::<u8>().map(i128::from),
        "n" => variant.get::<i16>().map(i128::from),
        "q" => variant.get::<u16>().map(i128::from),
        "i" => variant.get::<i32>().map(i128::from),
        "u" => variant.get::<u32>().map(i128::from),
        "x" => variant.get::<i64>().map(i128::from),
        "t" => variant.get::<u64>().map(i128::from),
        "h" => variant
            .get::<glib::variant::Handle>()
            .map(|h| i128::from(h.0)),
        _ => None,
    };
    let float = variant.get::<f64>();

    if target == glib::Type::F64 {
        float.or(integer.map(|n| n as f64)).map(|v| v.to_value())
    } else if target == glib::Type::F32 {
        float
            .or(integer.map(|n| n as f64))
            .map(|v| (v as f32).to_value())
    } else if target == glib::Type::I32 {
        i32::try_from(integer?).ok().map(|v| v.to_value())
    } else if target == glib::Type::U32 {
        u32::try_from(integer?).ok().map(|v| v.to_value())
    } else if target == glib::Type::I64 {
        i64::try_from(integer?).ok().map(|v| v.to_value())
    } else if target == glib::Type::U64 {
        u64::try_from(integer?).ok().map(|v| v.to_value())
    } else {
        None
    }
}
