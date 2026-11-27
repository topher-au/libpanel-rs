use adw::prelude::*;
use gtk::glib;
use gtk::subclass::prelude::*;
use std::cell::{OnceCell, RefCell};

use crate::prelude::*;
use crate::subclass_prelude::FrameHeaderImpl;
use crate::util;
use crate::{Frame, FrameHeader, Widget};

mod imp {
    use super::*;

    pub struct Connections {
        frame: Frame,
        closeable: glib::SignalHandlerId,
        setup_menu: glib::SignalHandlerId,
    }

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::FrameTabBar)]
    pub struct FrameTabBar {
        #[property(get = Self::frame, set = Self::set_frame, explicit_notify, nullable, override_interface = FrameHeader)]
        pub frame: std::marker::PhantomData<Option<Frame>>,
        #[property(get = Self::autohides, set = Self::set_autohide, explicit_notify)]
        pub autohide: std::marker::PhantomData<bool>,
        #[property(name = "expand-tabs", get = Self::expands_tabs, set = Self::set_expand_tabs, explicit_notify, default = true)]
        pub expand_tabs: std::marker::PhantomData<bool>,
        #[property(get = Self::is_inverted, set = Self::set_inverted, explicit_notify)]
        pub inverted: std::marker::PhantomData<bool>,

        pub connections: RefCell<Option<Connections>>,
        pub tab_bar: adw::TabBar,
        pub start_area: OnceCell<gtk::Box>,
        pub end_area: OnceCell<gtk::Box>,
        pub menu_button: gtk::MenuButton,
        pub close_button: gtk::Button,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FrameTabBar {
        const NAME: &'static str = "PanelFrameTabBar";
        type Type = super::FrameTabBar;
        type ParentType = gtk::Widget;
        type Interfaces = (FrameHeader,);

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<gtk::BinLayout>();
            class.set_css_name("panelframetabbar");
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for FrameTabBar {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            let overlay = gtk::Overlay::new();
            overlay.set_parent(&*obj);

            let handle = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            handle.set_valign(gtk::Align::Start);
            handle.set_hexpand(true);
            handle.add_css_class("focus-handle");
            overlay.add_overlay(&handle);

            self.tab_bar.add_css_class("inline");
            self.tab_bar.set_autohide(false);
            let weak = obj.downgrade();
            self.tab_bar.connect_notify_local(None, move |_, pspec| {
                if let Some(obj) = weak.upgrade() {
                    // Forward changes of the wrapped properties.
                    if obj.find_property(pspec.name()).is_some() {
                        obj.notify(pspec.name());
                    }
                }
            });
            overlay.set_child(Some(&self.tab_bar));

            let end_area = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            self.tab_bar.set_end_action_widget(Some(&end_area));

            self.menu_button.set_css_classes(&["flat"]);
            self.menu_button.set_icon_name("pan-down-symbolic");
            self.menu_button.set_valign(gtk::Align::Center);
            end_area.append(&self.menu_button);

            self.close_button.set_action_name(Some("frame.close"));
            self.close_button
                .set_css_classes(&["flat", "circular", "frame-close-button"]);
            self.close_button.set_icon_name("window-close-symbolic");
            self.close_button.set_valign(gtk::Align::Center);
            end_area.append(&self.close_button);
            self.end_area.set(end_area).expect("constructed once");

            let click = gtk::GestureClick::new();
            let weak = obj.downgrade();
            click.connect_pressed(move |_, _, _, _| {
                if let Some(obj) = weak.upgrade() {
                    if let Some(frame) = obj.imp().frame() {
                        obj.imp()
                            .menu_button
                            .set_menu_model(frame.tab_menu().as_ref());
                    }
                }
            });
            obj.add_controller(click);
        }

        fn dispose(&self) {
            self.set_frame(None);
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for FrameTabBar {}

    impl FrameHeaderImpl for FrameTabBar {
        fn can_drop(&self, widget: &Widget) -> bool {
            widget.kind() == crate::WIDGET_KIND_DOCUMENT
        }

        fn add_prefix(&self, priority: i32, child: &gtk::Widget) {
            let area = self.start_area.get_or_init(|| {
                let area = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                self.tab_bar.set_start_action_widget(Some(&area));
                area
            });
            crate::priority::insert(area, priority, child);
        }

        fn add_suffix(&self, priority: i32, child: &gtk::Widget) {
            if let Some(area) = self.end_area.get() {
                crate::priority::insert(area, priority, child);
            }
        }
    }

    impl FrameTabBar {
        fn frame(&self) -> Option<Frame> {
            self.connections.borrow().as_ref().map(|c| c.frame.clone())
        }

        fn set_frame(&self, frame: Option<Frame>) {
            if self.frame() == frame {
                return;
            }
            if let Some(old) = self.connections.take() {
                old.frame.disconnect(old.closeable);
                old.frame.tab_view().disconnect(old.setup_menu);
                self.tab_bar.set_view(None::<&adw::TabView>);
                self.menu_button
                    .set_menu_model(None::<&gtk::gio::MenuModel>);
            }
            if let Some(frame) = frame {
                let tab_view = frame.tab_view();
                let menu = frame.tab_menu();

                let weak = self.obj().downgrade();
                let closeable = frame.connect_closeable_notify(move |frame| {
                    if let Some(obj) = weak.upgrade() {
                        obj.imp().close_button.set_visible(frame.closeable());
                    }
                });
                let setup_menu = tab_view.connect_setup_menu(|tab_view, page| {
                    if let Some(page) = page {
                        if tab_view.selected_page().as_ref() != Some(page) {
                            tab_view.set_selected_page(page);
                        }
                    }
                });

                self.menu_button.set_menu_model(menu.as_ref());
                self.tab_bar.set_view(Some(&tab_view));
                self.close_button.set_visible(frame.closeable());
                self.connections.replace(Some(Connections {
                    frame,
                    closeable,
                    setup_menu,
                }));
            }
            self.obj().notify("frame");
        }

        fn autohides(&self) -> bool {
            self.tab_bar.is_autohide()
        }

        fn set_autohide(&self, autohide: bool) {
            self.tab_bar.set_autohide(autohide);
        }

        fn expands_tabs(&self) -> bool {
            self.tab_bar.expands_tabs()
        }

        fn set_expand_tabs(&self, expand_tabs: bool) {
            self.tab_bar.set_expand_tabs(expand_tabs);
        }

        fn is_inverted(&self) -> bool {
            self.tab_bar.is_inverted()
        }

        fn set_inverted(&self, inverted: bool) {
            self.tab_bar.set_inverted(inverted);
        }
    }
}

glib::wrapper! {
    /// A [`FrameHeader`] showing a tab bar, typically used for documents.
    pub struct FrameTabBar(ObjectSubclass<imp::FrameTabBar>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, FrameHeader;
}

impl Default for FrameTabBar {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameTabBar {
    pub fn new() -> Self {
        glib::Object::new()
    }
}
