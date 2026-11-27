use gtk::glib;
use gtk::subclass::prelude::*;
use panel::prelude::*;
use panel::subclass_prelude::*;
use std::time::Duration;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ExamplePage {
        pub text_view: gtk::TextView,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ExamplePage {
        const NAME: &'static str = "ExamplePage";
        type Type = super::ExamplePage;
        type ParentType = panel::Widget;
    }

    impl ObjectImpl for ExamplePage {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            self.text_view.set_monospace(true);
            self.text_view.set_left_margin(6);
            self.text_view.set_top_margin(6);
            let scroller = gtk::ScrolledWindow::new();
            scroller.set_child(Some(&self.text_view));
            obj.set_child(Some(&scroller));

            let delegate = panel::SaveDelegate::new();
            delegate.connect_save(|delegate, task| {
                let delegate = delegate.clone();
                let task = task.clone();
                // Pretend that saving takes a few seconds.
                glib::timeout_add_local(Duration::from_millis(30), move || {
                    if task.cancellable().is_some_and(|c| c.is_cancelled()) {
                        task.return_result(Err(glib::Error::new(
                            gtk::gio::IOErrorEnum::Cancelled,
                            "Cancelled",
                        )));
                        return glib::ControlFlow::Break;
                    }
                    let progress = (delegate.progress() + 0.005).min(1.0);
                    delegate.set_progress(progress);
                    if progress >= 1.0 {
                        task.return_result(Ok(()));
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
                true
            });
            let weak = obj.downgrade();
            let close = move |_: &panel::SaveDelegate| {
                if let Some(page) = weak.upgrade() {
                    page.force_close();
                }
            };
            delegate.connect_discard(close.clone());
            delegate.connect_close(close);
            obj.bind_property("title", &delegate, "title")
                .sync_create()
                .build();
            obj.bind_property("icon", &delegate, "icon")
                .sync_create()
                .build();
            delegate.set_subtitle(Some("~/Documents"));
            obj.set_save_delegate(Some(&delegate));
        }
    }

    impl WidgetImpl for ExamplePage {}

    impl PanelWidgetImpl for ExamplePage {
        fn default_focus(&self) -> Option<gtk::Widget> {
            Some(self.text_view.clone().upcast())
        }
    }

    use gtk::prelude::*;
}

glib::wrapper! {
    pub struct ExamplePage(ObjectSubclass<imp::ExamplePage>)
        @extends panel::Widget, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
