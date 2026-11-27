use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::{Frame, Widget};

mod imp {
    use super::*;

    #[derive(Clone, Copy)]
    #[repr(C)]
    pub struct FrameHeaderInterface {
        pub parent: glib::gobject_ffi::GTypeInterface,
        pub page_changed: fn(&super::FrameHeader, Option<&Widget>),
        pub can_drop: fn(&super::FrameHeader, &Widget) -> bool,
        pub add_prefix: fn(&super::FrameHeader, i32, &gtk::Widget),
        pub add_suffix: fn(&super::FrameHeader, i32, &gtk::Widget),
    }

    unsafe impl InterfaceStruct for FrameHeaderInterface {
        type Type = FrameHeader;
    }

    pub enum FrameHeader {}

    #[glib::object_interface]
    impl ObjectInterface for FrameHeader {
        const NAME: &'static str = "PanelFrameHeader";
        type Prerequisites = (gtk::Widget,);
        type Interface = FrameHeaderInterface;

        fn interface_init(iface: &mut Self::Interface) {
            iface.page_changed = |_, _| {};
            iface.can_drop = |_, _| false;
            iface.add_prefix = |obj, _, _| unimplemented_method(obj, "add_prefix");
            iface.add_suffix = |obj, _, _| unimplemented_method(obj, "add_suffix");
        }

        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: std::sync::OnceLock<Vec<glib::ParamSpec>> =
                std::sync::OnceLock::new();
            PROPERTIES
                .get_or_init(|| vec![glib::ParamSpecObject::builder::<Frame>("frame").build()])
        }
    }

    fn unimplemented_method(obj: &super::FrameHeader, method: &str) {
        glib::g_critical!(
            "Panel",
            "{} does not implement PanelFrameHeader::{}",
            obj.type_().name(),
            method
        );
    }
}

glib::wrapper! {
    /// The interface implemented by widgets which can act as the header of a
    /// [`Frame`].
    ///
    /// Implementations must override the `frame` property.
    pub struct FrameHeader(ObjectInterface<imp::FrameHeader>) @requires gtk::Widget;
}

pub trait FrameHeaderExt: IsA<FrameHeader> {
    fn frame(&self) -> Option<Frame> {
        self.upcast_ref::<FrameHeader>().property("frame")
    }

    fn set_frame(&self, frame: Option<&Frame>) {
        let this = self.upcast_ref::<FrameHeader>();
        this.add_css_class("frameheader");
        this.set_property("frame", frame);
    }

    /// Whether `widget` may be dropped onto this header's frame.
    fn can_drop(&self, widget: &impl IsA<Widget>) -> bool {
        let this = self.upcast_ref::<FrameHeader>();
        (this.interface().can_drop)(this, widget.upcast_ref())
    }

    /// Notifies the header that the visible page changed.
    fn page_changed(&self, widget: Option<&Widget>) {
        let this = self.upcast_ref::<FrameHeader>();
        (this.interface().page_changed)(this, widget)
    }

    /// Adds `child` before the title, ordered by `priority`.
    fn add_prefix(&self, priority: i32, child: &impl IsA<gtk::Widget>) {
        let this = self.upcast_ref::<FrameHeader>();
        (this.interface().add_prefix)(this, priority, child.upcast_ref())
    }

    /// Adds `child` after the title, ordered by `priority`.
    fn add_suffix(&self, priority: i32, child: &impl IsA<gtk::Widget>) {
        let this = self.upcast_ref::<FrameHeader>();
        (this.interface().add_suffix)(this, priority, child.upcast_ref())
    }
}

impl<T: IsA<FrameHeader>> FrameHeaderExt for T {}

impl FrameHeader {
    fn interface(&self) -> &imp::FrameHeaderInterface {
        // SAFETY: every FrameHeader instance implements the interface, and the
        // vtable lives as long as the instance's class.
        unsafe {
            let instance = self.as_ptr() as *mut glib::gobject_ffi::GTypeInstance;
            let iface = glib::gobject_ffi::g_type_interface_peek(
                (*instance).g_class as *mut _,
                glib::translate::IntoGlib::into_glib(Self::static_type()),
            );
            &*(iface as *const imp::FrameHeaderInterface)
        }
    }
}

/// Virtual methods of [`FrameHeader`].
pub trait FrameHeaderImpl: WidgetImpl + ObjectSubclass<Type: IsA<FrameHeader>> {
    fn page_changed(&self, _widget: Option<&Widget>) {}

    fn can_drop(&self, _widget: &Widget) -> bool {
        false
    }

    fn add_prefix(&self, priority: i32, child: &gtk::Widget);

    fn add_suffix(&self, priority: i32, child: &gtk::Widget);
}

fn imp_of<T: FrameHeaderImpl>(obj: &FrameHeader) -> &T {
    let obj = obj.dynamic_cast_ref::<T::Type>().unwrap();
    obj.imp()
}

unsafe impl<T: FrameHeaderImpl> IsImplementable<T> for FrameHeader {
    fn interface_init(iface: &mut glib::Interface<Self>) {
        let iface = iface.as_mut();
        iface.page_changed = |obj, widget| imp_of::<T>(obj).page_changed(widget);
        iface.can_drop = |obj, widget| imp_of::<T>(obj).can_drop(widget);
        iface.add_prefix = |obj, priority, child| imp_of::<T>(obj).add_prefix(priority, child);
        iface.add_suffix = |obj, priority, child| imp_of::<T>(obj).add_suffix(priority, child);
    }
}
