use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;

use crate::prelude::*;
use crate::save_dialog_row::SaveDialogRow;
use crate::util::gettext;
use crate::SaveDelegate;

type Sender = futures_channel::oneshot::Sender<Result<(), glib::Error>>;

mod imp {
    use super::*;

    /// The state of one call to `run_future`.
    pub struct Run {
        pub sender: Sender,
        pub cancellable: gio::Cancellable,
    }

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(file = "../resources/ui/panel-changes-dialog.ui")]
    #[properties(wrapper_type = super::ChangesDialog)]
    pub struct ChangesDialog {
        #[template_child]
        pub group: TemplateChild<adw::PreferencesGroup>,

        #[property(name = "close-after-save", get, set = Self::set_close_after_save, explicit_notify)]
        pub close_after_save: Cell<bool>,

        pub rows: RefCell<Vec<SaveDialogRow>>,
        pub run: RefCell<Option<Run>>,
        pub discarding: Cell<bool>,
        pub saving: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ChangesDialog {
        const NAME: &'static str = "PanelChangesDialog";
        type Type = super::ChangesDialog;
        type ParentType = adw::AlertDialog;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for ChangesDialog {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.connect_response(None, |obj, response| {
                let imp = obj.imp();
                match response {
                    "cancel" => imp.cancel(),
                    "discard" => imp.discard(),
                    "save" => imp.save(),
                    _ => {}
                }
            });
        }
    }

    impl WidgetImpl for ChangesDialog {}

    impl AdwDialogImpl for ChangesDialog {
        fn close_attempt(&self) {
            let obj = self.obj().clone();
            glib::idle_add_local_full(glib::Priority::HIGH, move || {
                obj.imp().dismiss();
                glib::ControlFlow::Break
            });
        }
    }

    impl AdwAlertDialogImpl for ChangesDialog {}

    impl ChangesDialog {
        fn set_close_after_save(&self, close_after_save: bool) {
            if self.close_after_save.replace(close_after_save) != close_after_save {
                self.obj().notify_close_after_save();
            }
        }

        /// Finishes the current run, if any, and closes the dialog.
        fn complete(&self, run: Option<Run>, result: Result<(), glib::Error>) {
            let Some(run) = run else {
                return;
            };
            self.saving.set(false);
            self.discarding.set(false);
            // The receiver is gone if nobody is waiting for the result.
            let _ = run.sender.send(result);
            self.obj().force_close();
        }

        /// Handles the "cancel" response. Closing the dialog emits it again,
        /// which does nothing once the run has completed.
        fn cancel(&self) {
            let run = self.run.take();
            if let Some(run) = &run {
                run.cancellable.cancel();
            }
            self.complete(
                run,
                Err(glib::Error::new(
                    gio::IOErrorEnum::Cancelled,
                    "Operation was cancelled",
                )),
            );
        }

        /// Handles a request to close the dialog, such as pressing Escape.
        fn dismiss(&self) {
            if self.saving.get() || self.discarding.get() {
                return;
            }
            if self.run.borrow().is_some() {
                self.cancel();
            } else {
                self.obj().force_close();
            }
        }

        fn delegates(&self) -> Vec<(SaveDelegate, bool)> {
            self.rows
                .borrow()
                .iter()
                .map(|row| (row.delegate(), row.selected()))
                .collect()
        }

        fn discard(&self) {
            self.discarding.set(true);
            for (delegate, _) in self.delegates() {
                delegate.discard();
            }
            let run = self.run.take();
            self.complete(run, Ok(()));
        }

        fn save(&self) {
            let obj = self.obj().clone();
            for response in ["save", "discard"] {
                if obj.has_response(response) {
                    obj.set_response_enabled(response, false);
                }
            }
            let Some(cancellable) = self.run.borrow().as_ref().map(|r| r.cancellable.clone())
            else {
                return;
            };
            self.saving.set(true);

            let mut selected = Vec::new();
            for (delegate, save) in self.delegates() {
                if save {
                    selected.push(delegate);
                } else {
                    delegate.discard();
                }
            }

            if selected.is_empty() {
                let run = self.run.take();
                self.complete(run, Ok(()));
                return;
            }

            let close_after_save = self.close_after_save.get();
            let remaining = Rc::new(Cell::new(selected.len()));
            let failed = Rc::new(Cell::new(false));
            for delegate in selected {
                let future = delegate.save_future(Some(&cancellable));
                let obj = obj.clone();
                let remaining = remaining.clone();
                let failed = failed.clone();
                glib::spawn_future_local(async move {
                    let imp = obj.imp();
                    match future.await {
                        Err(error) => {
                            if !failed.replace(true) {
                                let run = imp.run.take();
                                imp.complete(run, Err(error));
                            }
                        }
                        Ok(()) if close_after_save && !failed.get() => delegate.close(),
                        Ok(()) => {}
                    }
                    remaining.set(remaining.get() - 1);
                    if remaining.get() == 0 && !failed.get() {
                        let run = imp.run.take();
                        imp.complete(run, Ok(()));
                    }
                });
            }
        }

        /// Adapts the texts to the number and kind of delegates.
        pub(super) fn update(&self) {
            let obj = self.obj();
            let rows = self.rows.borrow().clone();

            let (heading, body, discard, save) = if let [row] = rows.as_slice() {
                row.set_selection_mode(false);
                let delegate = row.delegate();
                let title = delegate.title().unwrap_or_default();
                self.group.set_visible(false);
                if delegate.is_draft() {
                    (
                        gettext("Save or Discard Draft?"),
                        gettext("The draft “%s” has not been saved. It can be saved or discarded.")
                            .replace("%s", &title),
                        gettext("_Discard"),
                        gettext("_Save As…"),
                    )
                } else {
                    (
                        gettext("Save or Discard Changes?"),
                        gettext(
                            "“%s” contains unsaved changes. Changes can be saved or discarded.",
                        )
                        .replace("%s", &title),
                        gettext("_Discard"),
                        gettext("_Save"),
                    )
                }
            } else {
                let mut has_selected = false;
                for row in &rows {
                    has_selected |= row.selected();
                    row.set_selection_mode(true);
                }
                obj.set_response_enabled("save", has_selected);
                self.group.set_visible(true);
                (
                    gettext("Save or Discard Changes?"),
                    gettext("Open documents contain unsaved changes. Changes can be saved or discarded.")
                        .to_string(),
                    gettext("_Discard All"),
                    gettext("_Save"),
                )
            };

            obj.set_heading(Some(&heading));
            obj.set_body(&body);
            obj.set_response_label("discard", &discard);
            obj.set_response_label("save", &save);
        }
    }
}

glib::wrapper! {
    /// Asks the user whether to save or discard unsaved changes.
    pub struct ChangesDialog(ObjectSubclass<imp::ChangesDialog>)
        @extends adw::AlertDialog, adw::Dialog, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::ShortcutManager;
}

impl Default for ChangesDialog {
    fn default() -> Self {
        Self::new()
    }
}

impl ChangesDialog {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn add_delegate(&self, delegate: &impl IsA<SaveDelegate>) {
        let delegate = delegate.upcast_ref::<SaveDelegate>();
        delegate.set_progress(0.0);
        let row = SaveDialogRow::new(delegate);
        let weak = self.downgrade();
        row.connect_notify_local(Some("selected"), move |_, _| {
            if let Some(obj) = weak.upgrade() {
                obj.imp().update();
            }
        });
        self.imp().rows.borrow_mut().push(row.clone());
        self.imp().group.add(&row);
        self.imp().update();
    }

    /// Presents the dialog on `parent` and waits for the outcome.
    ///
    /// Resolves successfully if the changes were saved or discarded, or if
    /// there was nothing to ask about. Cancelling resolves to
    /// [`gio::IOErrorEnum::Cancelled`]. The dialog is presented before this
    /// returns; the future must be awaited on the main context.
    pub fn run_future(
        &self,
        parent: Option<&gtk::Widget>,
    ) -> impl Future<Output = Result<(), glib::Error>> + 'static {
        let imp = self.imp();
        let (sender, receiver) = futures_channel::oneshot::channel();

        if imp.rows.borrow().is_empty() {
            let _ = sender.send(Ok(()));
        } else if imp.run.borrow().is_some() {
            let _ = sender.send(Err(glib::Error::new(
                gio::IOErrorEnum::InvalidArgument,
                "Run has already been called",
            )));
        } else {
            imp.run.replace(Some(imp::Run {
                sender,
                cancellable: gio::Cancellable::new(),
            }));
            self.present(parent);
        }

        let dialog = self.clone();
        async move {
            // Keep the dialog alive until a response has been given.
            let _dialog = dialog;
            receiver.await.unwrap_or_else(|_| {
                Err(glib::Error::new(
                    gio::IOErrorEnum::Cancelled,
                    "The dialog was destroyed",
                ))
            })
        }
    }
}
