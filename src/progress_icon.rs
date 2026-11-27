//! A small pie chart showing the progress of a save operation.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{cairo, glib};
use std::cell::Cell;
use std::f64::consts::PI;

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::ProgressIcon)]
    pub struct ProgressIcon {
        #[property(get, set = Self::set_progress, explicit_notify, minimum = 0.0, maximum = 1.0)]
        pub progress: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ProgressIcon {
        const NAME: &'static str = "PanelProgressIcon";
        type Type = super::ProgressIcon;
        type ParentType = gtk::DrawingArea;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("panelprogressicon");
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for ProgressIcon {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_size_request(16, 16);
            obj.set_valign(gtk::Align::Center);
            obj.set_halign(gtk::Align::Center);
            obj.set_draw_func(|area, cr, width, height| {
                let Some(icon) = area.downcast_ref::<super::ProgressIcon>() else {
                    return;
                };
                if let Err(error) = draw(icon, cr, width, height) {
                    glib::g_warning!("Panel", "Failed to draw progress: {}", error);
                }
            });
        }
    }

    impl WidgetImpl for ProgressIcon {}
    impl DrawingAreaImpl for ProgressIcon {}

    impl ProgressIcon {
        fn set_progress(&self, progress: f64) {
            let progress = progress.clamp(0.0, 1.0);
            if self.progress.replace(progress) != progress {
                self.obj().notify_progress();
                self.obj().queue_draw();
            }
        }
    }

    fn draw(
        icon: &super::ProgressIcon,
        cr: &cairo::Context,
        width: i32,
        height: i32,
    ) -> Result<(), cairo::Error> {
        let color = icon.color();
        let (red, green, blue, alpha) = (
            f64::from(color.red()),
            f64::from(color.green()),
            f64::from(color.blue()),
            f64::from(color.alpha()),
        );
        let (x, y) = (f64::from(width / 2), f64::from(height / 2));
        let radius = x;

        cr.set_source_rgba(red, green, blue, 0.15);
        cr.arc(x, y, radius, 0.0, 2.0 * PI);
        cr.fill()?;

        let progress = icon.progress();
        if progress > 0.0 {
            cr.set_source_rgba(red, green, blue, alpha);
            cr.arc(x, y, radius, -0.5 * PI, progress * 2.0 * PI - 0.5 * PI);
            if progress != 1.0 {
                cr.line_to(x, y);
                cr.line_to(x, 0.0);
            }
            cr.fill()?;
        }
        Ok(())
    }
}

glib::wrapper! {
    pub struct ProgressIcon(ObjectSubclass<imp::ProgressIcon>)
        @extends gtk::DrawingArea, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
