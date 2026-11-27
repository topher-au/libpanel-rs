use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, pango};
use std::cell::{Cell, RefCell};

use crate::frame_header_bar_row::FrameHeaderBarRow;
use crate::prelude::*;
use crate::subclass_prelude::FrameHeaderImpl;
use crate::util;
use crate::{Dock, Frame, FrameHeader, Widget};

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(file = "../resources/ui/panel-frame-header-bar.ui")]
    #[properties(wrapper_type = super::FrameHeaderBar)]
    pub struct FrameHeaderBar {
        #[template_child(id = "box")]
        pub vbox: TemplateChild<gtk::Box>,
        #[template_child]
        pub start_area: TemplateChild<gtk::Box>,
        #[template_child]
        pub end_area: TemplateChild<gtk::Box>,
        #[template_child]
        pub menu_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub list_view: TemplateChild<gtk::ListView>,
        #[template_child]
        pub title_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub drag_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub drag_source: TemplateChild<gtk::DragSource>,
        #[template_child]
        pub factory: TemplateChild<gtk::SignalListItemFactory>,
        #[template_child]
        pub menu_gesture: TemplateChild<gtk::GestureClick>,

        #[property(get = Self::frame, set = Self::set_frame, explicit_notify, nullable, override_interface = FrameHeader)]
        pub frame: RefCell<Option<Frame>>,
        #[property(name = "show-icon", get, set = Self::set_show_icon, explicit_notify)]
        pub show_icon: Cell<bool>,

        pub bindings: glib::BindingGroup,
        pub title: gtk::Label,
        pub modified: gtk::Label,
        pub image: gtk::Image,
        pub drag_panel: RefCell<Option<Widget>>,
        pub drag_dock: glib::WeakRef<Dock>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FrameHeaderBar {
        const NAME: &'static str = "PanelFrameHeaderBar";
        type Type = super::FrameHeaderBar;
        type ParentType = gtk::Widget;
        type Interfaces = (FrameHeader,);

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.set_layout_manager_type::<gtk::BinLayout>();
            class.set_css_name("panelframeheaderbar");
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for FrameHeaderBar {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            self.drag_button.set_cursor_from_name(Some("grab"));
            self.build_title();
            self.connect_factory();
            self.connect_drag_source();

            let weak = obj.downgrade();
            self.menu_gesture.connect_pressed(move |_, _, _, _| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().update_menu();
                }
            });
        }

        fn dispose(&self) {
            self.bindings.set_source(None::<&glib::Object>);
            self.set_frame(None);
            self.dispose_template();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for FrameHeaderBar {}

    impl FrameHeaderImpl for FrameHeaderBar {
        fn can_drop(&self, widget: &Widget) -> bool {
            widget.kind() == crate::WIDGET_KIND_DOCUMENT
        }

        fn page_changed(&self, page: Option<&Widget>) {
            let Some(title_button) = self.title_button.try_get() else {
                return;
            };
            if page.is_none() {
                self.title.set_label("");
                title_button.set_tooltip_text(None);
                self.title.set_attributes(None);
                self.image.clear();
                title_button.popdown();
            }
            self.modified.set_visible(page.is_some());
            self.menu_button.set_sensitive(page.is_some());
            self.drag_button.set_sensitive(page.is_some());
            self.bindings.set_source(page);
            title_button.set_sensitive(page.is_some());
            self.update_menu();
        }

        fn add_prefix(&self, priority: i32, child: &gtk::Widget) {
            crate::priority::insert(&self.start_area, priority, child);
        }

        fn add_suffix(&self, priority: i32, child: &gtk::Widget) {
            crate::priority::insert(&self.end_area, priority, child);
        }
    }

    impl FrameHeaderBar {
        fn frame(&self) -> Option<Frame> {
            self.frame.borrow().clone()
        }

        fn set_frame(&self, frame: Option<Frame>) {
            if *self.frame.borrow() == frame {
                return;
            }
            if let Some(list_view) = self.list_view.try_get() {
                list_view.set_model(gtk::SelectionModel::NONE);
                if let Some(frame) = &frame {
                    list_view.set_model(Some(&frame.pages()));
                }
            }
            self.frame.replace(frame);
            self.obj().notify("frame");
        }

        fn set_show_icon(&self, show_icon: bool) {
            if self.show_icon.replace(show_icon) != show_icon {
                self.obj().notify_show_icon();
            }
        }

        fn update_menu(&self) {
            if let Some(frame) = self.frame() {
                self.menu_button.set_menu_model(frame.tab_menu().as_ref());
            }
        }

        /// Replaces the child of the title button with icon, title and marker.
        fn build_title(&self) {
            let hbox = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            hbox.set_halign(gtk::Align::Start);

            self.modified.set_valign(gtk::Align::BaselineFill);
            self.modified.set_xalign(0.0);
            self.modified.set_single_line_mode(true);
            self.modified.set_width_chars(1);
            self.modified.set_max_width_chars(1);

            self.image.set_valign(gtk::Align::BaselineFill);
            self.obj()
                .bind_property("show-icon", &self.image, "visible")
                .sync_create()
                .build();

            self.title.set_valign(gtk::Align::BaselineFill);
            self.title.set_xalign(0.0);
            self.title.set_ellipsize(pango::EllipsizeMode::Middle);
            self.title.set_width_chars(5);

            hbox.append(&self.image);
            hbox.append(&self.title);
            hbox.append(&self.modified);

            if let Some(button) = self
                .title_button
                .first_child()
                .and_downcast::<gtk::Button>()
            {
                button.set_child(Some(&hbox));
            }

            self.bindings
                .bind("title", &self.title, "label")
                .transform_to(|_, value: &glib::Value| {
                    let title = value.get::<Option<String>>().ok()?;
                    Some(title.unwrap_or_default().to_value())
                })
                .build();
            self.bindings
                .bind("tooltip", &*self.title_button, "tooltip-text")
                .build();
            self.bindings
                .bind("modified", &self.modified, "label")
                .transform_to(|_, value: &glib::Value| {
                    let modified = value.get::<bool>().ok()?;
                    Some(if modified { "•" } else { "" }.to_value())
                })
                .build();
            self.bindings.bind("icon", &self.image, "gicon").build();
        }

        fn connect_factory(&self) {
            self.factory.connect_setup(|_, item| {
                if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                    item.set_child(Some(&FrameHeaderBarRow::new()));
                }
            });
            self.factory.connect_bind(|_, item| {
                let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                    return;
                };
                if let Some(row) = item.child().and_downcast::<FrameHeaderBarRow>() {
                    row.set_page(item.item().and_downcast::<adw::TabPage>());
                }
            });
            self.factory.connect_unbind(|_, item| {
                let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                    return;
                };
                if let Some(row) = item.child().and_downcast::<FrameHeaderBarRow>() {
                    row.set_page(None::<adw::TabPage>);
                }
            });
        }

        fn connect_drag_source(&self) {
            let weak = self.obj().downgrade();
            self.drag_source.connect_prepare(move |_, _, _| {
                let obj = weak.upgrade()?;
                let widget = obj
                    .imp()
                    .frame()?
                    .visible_child()
                    .filter(|w| w.reorderable())?;
                let content = gdk::ContentProvider::for_value(&widget.to_value());
                obj.imp().drag_panel.replace(Some(widget));
                Some(content)
            });
            let weak = self.obj().downgrade();
            self.drag_source.connect_drag_begin(move |source, _| {
                let Some(obj) = weak.upgrade() else {
                    return;
                };
                let imp = obj.imp();
                let Some(panel) = imp.drag_panel.borrow().clone() else {
                    return;
                };
                if let Some(paintable) = crate::frame_switcher::drag_icon(obj.upcast_ref(), &panel)
                {
                    source.set_icon(Some(&paintable), 0, 0);
                }
                if let Some(dock) = util::ancestor::<Dock>(&obj) {
                    imp.drag_dock.set(Some(&dock));
                    dock.begin_drag(&panel);
                }
            });
            let weak = self.obj().downgrade();
            self.drag_source.connect_drag_end(move |_, _, _| {
                let Some(obj) = weak.upgrade() else {
                    return;
                };
                let imp = obj.imp();
                let panel = imp.drag_panel.take();
                if let (Some(dock), Some(panel)) = (imp.drag_dock.upgrade(), panel) {
                    dock.end_drag(&panel);
                }
                imp.drag_dock.set(None);
            });
        }
    }
}

glib::wrapper! {
    /// A [`FrameHeader`] showing the title of the visible page, typically used
    /// for documents.
    pub struct FrameHeaderBar(ObjectSubclass<imp::FrameHeaderBar>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, FrameHeader;
}

impl Default for FrameHeaderBar {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameHeaderBar {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// The popover of the page menu, once a menu has been set.
    pub fn menu_popover(&self) -> Option<gtk::PopoverMenu> {
        self.imp().menu_button.popover().and_downcast()
    }
}
