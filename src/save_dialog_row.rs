//! A row of the save dialogs.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::OnceCell;

use crate::prelude::*;
use crate::progress_icon::ProgressIcon;
use crate::util;
use crate::SaveDelegate;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(file = "../resources/ui/panel-save-dialog-row.ui")]
    #[properties(wrapper_type = super::SaveDialogRow)]
    pub struct SaveDialogRow {
        #[template_child]
        pub check: TemplateChild<gtk::CheckButton>,
        #[template_child]
        pub progress: TemplateChild<ProgressIcon>,

        #[property(get, set, construct_only)]
        pub delegate: OnceCell<SaveDelegate>,
        #[property(get = Self::selected, set = Self::set_selected)]
        pub selected: std::marker::PhantomData<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SaveDialogRow {
        const NAME: &'static str = "PanelSaveDialogRow";
        type Type = super::SaveDialogRow;
        type ParentType = adw::ActionRow;

        fn class_init(class: &mut Self::Class) {
            ProgressIcon::ensure_type();
            class.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for SaveDialogRow {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            let weak = obj.downgrade();
            self.check.connect_active_notify(move |_| {
                if let Some(obj) = weak.upgrade() {
                    obj.notify_selected();
                }
            });

            let Some(delegate) = self.delegate.get() else {
                return;
            };
            delegate
                .bind_property("title", &*obj, "title")
                .transform_to(|binding, title: Option<String>| {
                    let title = glib::markup_escape_text(&title.unwrap_or_default());
                    let draft = binding
                        .source()
                        .and_downcast::<SaveDelegate>()
                        .is_some_and(|d| d.is_draft());
                    Some(if draft {
                        format!(
                            "{title} <span fgalpha='32767'>{}</span>",
                            util::gettext("(new)")
                        )
                    } else {
                        title.to_string()
                    })
                })
                .sync_create()
                .build();
            delegate
                .bind_property("subtitle", &*obj, "subtitle")
                .transform_to(|_, subtitle: Option<String>| {
                    Some(glib::markup_escape_text(&subtitle.unwrap_or_default()).to_string())
                })
                .sync_create()
                .build();
            delegate
                .bind_property("progress", &*self.progress, "progress")
                .sync_create()
                .build();
            delegate
                .bind_property("progress", &*self.progress, "visible")
                .transform_to(|_, progress: f64| Some(progress > 0.0))
                .sync_create()
                .build();
        }
    }

    impl WidgetImpl for SaveDialogRow {}
    impl ListBoxRowImpl for SaveDialogRow {}
    impl PreferencesRowImpl for SaveDialogRow {}
    impl ActionRowImpl for SaveDialogRow {}

    impl SaveDialogRow {
        fn selected(&self) -> bool {
            self.check.is_active()
        }

        fn set_selected(&self, selected: bool) {
            self.check.set_active(selected);
        }
    }
}

glib::wrapper! {
    pub struct SaveDialogRow(ObjectSubclass<imp::SaveDialogRow>)
        @extends adw::ActionRow, adw::PreferencesRow, gtk::ListBoxRow, gtk::Widget,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl SaveDialogRow {
    pub(crate) fn new(delegate: &SaveDelegate) -> Self {
        glib::Object::builder()
            .property("delegate", delegate)
            .build()
    }

    pub(crate) fn set_selection_mode(&self, selection_mode: bool) {
        self.imp().check.set_visible(selection_mode);
    }
}
