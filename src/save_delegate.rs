use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use crate::subclass::{class_struct, parent_vtable};

/// The future returned by [`SaveDelegateImpl::save`] and
/// [`SaveDelegateExt::save_future`].
pub type SaveFuture = Pin<Box<dyn Future<Output = Result<(), glib::Error>>>>;

type Sender = futures_channel::oneshot::Sender<Result<(), glib::Error>>;

/// The pending save operation handed to handlers of
/// [`SaveDelegate::save`](SaveDelegateExt::connect_save).
///
/// This is the counterpart of the `GTask` used by the C library. Complete it
/// with [`SaveTask::return_result`]. Dropping every handle without completing it
/// fails the save with [`gio::IOErrorEnum::Cancelled`].
#[derive(Clone, glib::Boxed)]
#[boxed_type(name = "PanelRsSaveTask")]
pub struct SaveTask {
    sender: Rc<RefCell<Option<Sender>>>,
    cancellable: Option<gio::Cancellable>,
}

impl SaveTask {
    pub fn cancellable(&self) -> Option<&gio::Cancellable> {
        self.cancellable.as_ref()
    }

    /// Completes the operation. Only the first completion has an effect.
    pub fn return_result(&self, result: Result<(), glib::Error>) {
        if let Some(sender) = self.sender.take() {
            // The receiver is gone if nobody is waiting for the result.
            let _ = sender.send(result);
        }
    }
}

fn io_error(code: gio::IOErrorEnum, message: &str) -> glib::Error {
    glib::Error::new(code, message)
}

mod imp {
    use super::*;
    use glib::subclass::object::DerivedObjectProperties;

    #[repr(C)]
    pub struct SaveDelegateClass {
        pub parent_class: glib::gobject_ffi::GObjectClass,
        pub save_future: fn(&super::SaveDelegate, Option<&gio::Cancellable>) -> SaveFuture,
        pub save: fn(&super::SaveDelegate, &SaveTask) -> bool,
        pub discard: fn(&super::SaveDelegate),
        pub close: fn(&super::SaveDelegate),
    }

    class_struct!(SaveDelegateClass, SaveDelegate, glib::Object);

    /// Default `save_future`: emits "save" and waits for the task to complete.
    fn save_future_default(
        obj: &super::SaveDelegate,
        cancellable: Option<&gio::Cancellable>,
    ) -> SaveFuture {
        let (sender, receiver) = futures_channel::oneshot::channel();
        let task = SaveTask {
            sender: Rc::new(RefCell::new(Some(sender))),
            cancellable: cancellable.cloned(),
        };
        let handled = obj.emit_by_name::<bool>("save", &[&task]);
        if !handled {
            task.return_result(Err(io_error(
                gio::IOErrorEnum::Failed,
                "No handler implemented save",
            )));
        }
        drop(task);
        let obj = obj.clone();
        Box::pin(async move {
            // Keep the delegate alive until the operation completes.
            let _obj = obj;
            receiver.await.unwrap_or_else(|_| {
                Err(io_error(
                    gio::IOErrorEnum::Cancelled,
                    "The save operation was abandoned",
                ))
            })
        })
    }

    /// Default class handler for "save".
    fn save_default(_obj: &super::SaveDelegate, task: &SaveTask) -> bool {
        let result = match task.cancellable() {
            Some(c) if c.is_cancelled() => Err(io_error(
                gio::IOErrorEnum::Cancelled,
                "Operation was cancelled",
            )),
            _ => Err(io_error(
                gio::IOErrorEnum::NotSupported,
                "Saving is not supported",
            )),
        };
        task.return_result(result);
        true
    }

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::SaveDelegate, ext_trait = SaveDelegatePropertiesExt)]
    pub struct SaveDelegate {
        pub icon: RefCell<Option<gio::Icon>>,
        #[property(name = "icon-name", get = Self::icon_name, set = Self::set_icon_name, explicit_notify, nullable)]
        pub icon_name: RefCell<Option<String>>,
        #[property(name = "is-draft", get, set = Self::set_is_draft, explicit_notify)]
        pub is_draft: Cell<bool>,
        #[property(get, set = Self::set_progress, explicit_notify, minimum = 0.0, maximum = 1.0)]
        pub progress: Cell<f64>,
        #[property(get, set = Self::set_subtitle, explicit_notify, nullable)]
        pub subtitle: RefCell<Option<String>>,
        #[property(get, set = Self::set_title, explicit_notify, nullable)]
        pub title: RefCell<Option<String>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SaveDelegate {
        const NAME: &'static str = "PanelSaveDelegate";
        type Type = super::SaveDelegate;
        type Class = SaveDelegateClass;

        fn class_init(class: &mut Self::Class) {
            class.save_future = save_future_default;
            class.save = save_default;
            class.discard = |_| {};
            class.close = |_| {};
        }
    }

    impl ObjectImpl for SaveDelegate {
        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: std::sync::OnceLock<Vec<glib::ParamSpec>> =
                std::sync::OnceLock::new();
            PROPERTIES.get_or_init(|| {
                // The derived properties come first so their ids stay valid.
                let mut properties = Self::derived_properties().to_vec();
                properties.extend([glib::ParamSpecObject::builder::<gio::Icon>("icon")
                    .explicit_notify()
                    .build()]);
                properties
            })
        }

        fn property(&self, id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "icon" => self.icon().to_value(),
                _ => self.derived_property(id, pspec),
            }
        }

        fn set_property(&self, id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            match pspec.name() {
                "icon" => self.set_icon(value.get().expect("type checked by GObject")),
                _ => self.derived_set_property(id, value, pspec),
            }
        }

        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> =
                std::sync::OnceLock::new();
            SIGNALS.get_or_init(|| {
                use glib::subclass::Signal;
                vec![
                    Signal::builder("save")
                        .param_types([SaveTask::static_type()])
                        .return_type::<bool>()
                        .run_last()
                        .accumulator(crate::subclass::true_handled)
                        .class_handler(|values| {
                            let obj = values[0].get::<super::SaveDelegate>().unwrap();
                            let task = values[1].get::<SaveTask>().unwrap();
                            Some((obj.class().as_ref().save)(&obj, &task).to_value())
                        })
                        .build(),
                    Signal::builder("close")
                        .run_last()
                        .class_handler(|values| {
                            let obj = values[0].get::<super::SaveDelegate>().unwrap();
                            (obj.class().as_ref().close)(&obj);
                            None
                        })
                        .build(),
                    Signal::builder("discard")
                        .run_last()
                        .class_handler(|values| {
                            let obj = values[0].get::<super::SaveDelegate>().unwrap();
                            (obj.class().as_ref().discard)(&obj);
                            None
                        })
                        .build(),
                ]
            })
        }
    }

    impl SaveDelegate {
        fn icon(&self) -> Option<gio::Icon> {
            self.icon.borrow().clone()
        }

        fn set_icon(&self, icon: Option<gio::Icon>) {
            if *self.icon.borrow() != icon {
                self.icon.replace(icon);
                self.icon_name.replace(None);
                self.obj().notify("icon");
                self.obj().notify_icon_name();
            }
        }

        fn icon_name(&self) -> Option<String> {
            self.icon_name.borrow().clone().or_else(|| {
                let icon = self.icon.borrow();
                let themed = icon.as_ref()?.downcast_ref::<gio::ThemedIcon>()?;
                themed.names().first().map(ToString::to_string)
            })
        }

        fn set_icon_name(&self, icon_name: Option<String>) {
            if *self.icon_name.borrow() != icon_name {
                self.icon_name.replace(icon_name);
                if self.icon.take().is_some() {
                    self.obj().notify("icon");
                }
                self.obj().notify_icon_name();
            }
        }

        fn set_is_draft(&self, is_draft: bool) {
            if self.is_draft.replace(is_draft) != is_draft {
                self.obj().notify_is_draft();
            }
        }

        fn set_progress(&self, progress: f64) {
            if self.progress.replace(progress) != progress {
                self.obj().notify_progress();
            }
        }

        fn set_subtitle(&self, subtitle: Option<String>) {
            if *self.subtitle.borrow() != subtitle {
                self.subtitle.replace(subtitle);
                self.obj().notify_subtitle();
            }
        }

        fn set_title(&self, title: Option<String>) {
            if *self.title.borrow() != title {
                self.title.replace(title);
                self.obj().notify_title();
            }
        }
    }
}

pub use imp::SaveDelegatePropertiesExt;

glib::wrapper! {
    /// Knows how to save the contents of a [`Widget`](crate::Widget).
    ///
    /// Either subclass it (see [`SaveDelegateImpl`]) or connect to the "save"
    /// signal with [`SaveDelegateExt::connect_save`].
    pub struct SaveDelegate(ObjectSubclass<imp::SaveDelegate>);
}

impl Default for SaveDelegate {
    fn default() -> Self {
        Self::new()
    }
}

impl SaveDelegate {
    pub fn new() -> Self {
        glib::Object::new()
    }
}

pub trait SaveDelegateExt: IsA<SaveDelegate> {
    /// The "icon" property.
    fn icon(&self) -> Option<gio::Icon> {
        self.upcast_ref::<SaveDelegate>().property("icon")
    }

    fn set_icon(&self, icon: Option<&impl IsA<gio::Icon>>) {
        self.upcast_ref::<SaveDelegate>()
            .set_property("icon", icon.map(|v| v.upcast_ref::<gio::Icon>()));
    }

    fn connect_icon_notify<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_notify_local(Some("icon"), move |obj, _| f(obj))
    }

    /// Saves the contents. Progress is reset to zero first.
    ///
    /// The returned future must be awaited on the main context.
    fn save_future(&self, cancellable: Option<&gio::Cancellable>) -> SaveFuture {
        let this = self.upcast_ref::<SaveDelegate>();
        this.set_progress(0.0);
        (this.class().as_ref().save_future)(this, cancellable)
    }

    /// Saves the contents, calling `callback` on the main loop once done.
    fn save_async(
        &self,
        cancellable: Option<&gio::Cancellable>,
        callback: impl FnOnce(Result<(), glib::Error>) + 'static,
    ) {
        let future = self.save_future(cancellable);
        glib::spawn_future_local(async move { callback(future.await) });
    }

    /// Emits the "close" signal.
    fn close(&self) {
        self.emit_by_name::<()>("close", &[]);
    }

    /// Emits the "discard" signal.
    fn discard(&self) {
        self.emit_by_name::<()>("discard", &[]);
    }

    /// Connects to "save". Return `true` if the handler takes care of
    /// completing the task.
    fn connect_save<F: Fn(&Self, &SaveTask) -> bool + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local("save", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let task = values[1].get::<SaveTask>().unwrap();
            Some(f(&obj, &task).to_value())
        })
    }

    fn connect_close<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("close", false, move |values| {
            f(&values[0].get::<Self>().unwrap());
            None
        })
    }

    fn connect_discard<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("discard", false, move |values| {
            f(&values[0].get::<Self>().unwrap());
            None
        })
    }
}

impl<T: IsA<SaveDelegate>> SaveDelegateExt for T {}

/// Virtual methods of [`SaveDelegate`].
pub trait SaveDelegateImpl: ObjectImpl + ObjectSubclass<Type: IsA<SaveDelegate>> {
    /// Performs the save. The default emits the "save" signal.
    fn save_future(&self, cancellable: Option<&gio::Cancellable>) -> SaveFuture {
        self.parent_save_future(cancellable)
    }

    /// Class handler of the "save" signal.
    fn save(&self, task: &SaveTask) -> bool {
        self.parent_save(task)
    }

    fn discard(&self) {
        self.parent_discard()
    }

    fn close(&self) {
        self.parent_close()
    }
}

pub trait SaveDelegateImplExt: SaveDelegateImpl {
    fn parent_save_future(&self, cancellable: Option<&gio::Cancellable>) -> SaveFuture {
        let obj = self.obj();
        (parent_vtable!(imp::SaveDelegateClass).save_future)(obj.upcast_ref(), cancellable)
    }

    fn parent_save(&self, task: &SaveTask) -> bool {
        let obj = self.obj();
        (parent_vtable!(imp::SaveDelegateClass).save)(obj.upcast_ref(), task)
    }

    fn parent_discard(&self) {
        let obj = self.obj();
        (parent_vtable!(imp::SaveDelegateClass).discard)(obj.upcast_ref())
    }

    fn parent_close(&self) {
        let obj = self.obj();
        (parent_vtable!(imp::SaveDelegateClass).close)(obj.upcast_ref())
    }
}

impl<T: SaveDelegateImpl> SaveDelegateImplExt for T {}

unsafe impl<T: SaveDelegateImpl> IsSubclassable<T> for SaveDelegate {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<T>(class);
        let class = class.as_mut();
        class.save_future = |obj, cancellable| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            SaveDelegateImpl::save_future(obj.imp(), cancellable)
        };
        class.save = |obj, task| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            SaveDelegateImpl::save(obj.imp(), task)
        };
        class.discard = |obj| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            SaveDelegateImpl::discard(obj.imp())
        };
        class.close = |obj| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            SaveDelegateImpl::close(obj.imp())
        };
    }
}
