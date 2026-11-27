//! The drop targets overlaid on a frame while a panel is being dragged.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};
use std::cell::{Cell, RefCell};

use crate::prelude::*;
use crate::resizer::Resizer;
use crate::util;
use crate::{Area, Dock, Frame, FrameSwitcher, Grid, Paned, Widget};

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(file = "../resources/ui/panel-drop-controls.ui")]
    #[properties(wrapper_type = super::DropControls)]
    pub struct DropControls {
        #[template_child]
        pub child: TemplateChild<gtk::Grid>,
        #[template_child]
        pub bottom: TemplateChild<gtk::Button>,
        #[template_child]
        pub center: TemplateChild<gtk::Button>,
        #[template_child]
        pub left: TemplateChild<gtk::Button>,
        #[template_child]
        pub right: TemplateChild<gtk::Button>,
        #[template_child]
        pub top: TemplateChild<gtk::Button>,

        #[property(get, set = Self::set_area, builder(Area::Center))]
        pub area: Cell<Area>,

        pub drop_before: RefCell<Option<Widget>>,
        pub in_drop: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DropControls {
        const NAME: &'static str = "PanelDropControls";
        type Type = super::DropControls;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.set_layout_manager_type::<gtk::BinLayout>();
            class.set_css_name("paneldropcontrols");
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for DropControls {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            self.setup_drop_target(self.bottom.upcast_ref(), Area::Bottom);
            self.setup_drop_target(self.center.upcast_ref(), Area::Center);
            self.setup_drop_target(self.left.upcast_ref(), Area::Start);
            self.setup_drop_target(self.right.upcast_ref(), Area::End);
            self.setup_drop_target(self.top.upcast_ref(), Area::Top);
            self.setup_drop_target(obj.upcast_ref(), Area::Center);
        }

        fn dispose(&self) {
            self.dispose_template();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for DropControls {
        fn root(&self) {
            self.parent_root();
            if util::ancestor::<Dock>(&*self.obj()).is_none() {
                glib::g_warning!(
                    "Panel",
                    "PanelDropControls added without a dock, this cannot work."
                );
            }
        }
    }

    impl DropControls {
        fn set_area(&self, area: Area) {
            self.area.set(area);
            let (top_bottom, left_right) = match area {
                Area::Start | Area::End => (true, false),
                Area::Top | Area::Bottom => (false, true),
                Area::Center => (true, true),
            };
            self.center.set_visible(true);
            self.top.set_visible(top_bottom);
            self.bottom.set_visible(top_bottom);
            self.left.set_visible(left_right);
            self.right.set_visible(left_right);
        }

        fn setup_drop_target(&self, widget: &gtk::Widget, area: Area) {
            let target = gtk::DropTarget::new(
                glib::Type::INVALID,
                gdk::DragAction::COPY | gdk::DragAction::MOVE,
            );
            target.set_types(&[Widget::static_type()]);
            target.set_preload(true);
            target.connect_accept(|_, _| true);

            let weak = self.obj().downgrade();
            target.connect_value_notify(move |target| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_value_notify(target);
                }
            });
            let weak = self.obj().downgrade();
            target.connect_motion(move |_, x, y| match weak.upgrade() {
                Some(obj) => obj.imp().on_motion(x, y),
                None => gdk::DragAction::empty(),
            });
            let weak = self.obj().downgrade();
            target.connect_drop(move |_, value, _, _| {
                weak.upgrade()
                    .is_some_and(|obj| obj.imp().on_drop(value, area))
            });
            let weak = self.obj().downgrade();
            target.connect_leave(move |_| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().drop_finished();
                }
            });
            let weak = self.obj().downgrade();
            target.connect_enter(move |_, _, _| {
                if let Some(obj) = weak.upgrade() {
                    let imp = obj.imp();
                    imp.in_drop.set(true);
                    imp.drop_before.take();
                    obj.queue_allocate();
                }
                gdk::DragAction::MOVE
            });
            widget.add_controller(target);
        }

        fn drop_finished(&self) {
            self.drop_before.take();
            self.in_drop.set(false);
            if let Some(frame) = util::ancestor::<Frame>(&*self.obj()) {
                frame.set_drop_before(None);
            }
        }

        fn on_value_notify(&self, target: &gtk::DropTarget) {
            let Some(panel) = target.value().and_then(|v| v.get::<Widget>().ok()) else {
                return;
            };
            let Some(header) = util::ancestor::<Frame>(&*self.obj()).and_then(|f| f.header())
            else {
                return;
            };
            if !panel.reorderable() || !header.can_drop(&panel) {
                target.reject();
            }
        }

        /// Finds the page under the pointer when hovering a frame switcher.
        fn page_under(&self, switcher: &FrameSwitcher, x: f64, y: f64) -> Option<Widget> {
            let obj = self.obj();
            let point = graphene::Point::new(x as f32, y as f32);
            let in_header = obj
                .compute_point(switcher, &point)
                .unwrap_or_else(graphene::Point::zero);
            let (hx, hy) = (f64::from(in_header.x()), f64::from(in_header.y()));
            if !switcher.contains(hx, hy) {
                return None;
            }

            let mut pick = switcher.pick(hx, hy, gtk::PickFlags::DEFAULT);
            while let Some(widget) = pick {
                if &widget == switcher.upcast_ref::<gtk::Widget>() {
                    break;
                }
                if widget.is::<gtk::ToggleButton>() {
                    let within = obj
                        .compute_point(&widget, &point)
                        .unwrap_or_else(graphene::Point::zero);
                    let past = match switcher.orientation() {
                        gtk::Orientation::Horizontal => {
                            within.x() > (widget.width() * 2 / 3) as f32
                        }
                        _ => within.y() > (widget.height() * 2 / 3) as f32,
                    };
                    let button = if past {
                        widget.next_sibling()
                    } else {
                        Some(widget)
                    };
                    return button.and_then(|b| switcher.widget_for_button(&b));
                }
                pick = widget.parent();
            }
            None
        }

        fn on_motion(&self, x: f64, y: f64) -> gdk::DragAction {
            let Some(frame) = util::ancestor::<Frame>(&*self.obj()) else {
                return gdk::DragAction::empty();
            };
            let before = frame
                .header()
                .and_downcast::<FrameSwitcher>()
                .and_then(|switcher| self.page_under(&switcher, x, y));
            frame.set_drop_before(before.as_ref());
            self.drop_before.replace(before);
            gdk::DragAction::MOVE
        }

        fn on_drop(&self, value: &glib::Value, area: Area) -> bool {
            let success = self.perform_drop(value, area).is_some();
            self.drop_finished();
            success
        }

        fn create_frame(&self, target: &Frame) -> Frame {
            match util::ancestor::<Dock>(&*self.obj()) {
                Some(dock) => dock.create_frame(&target.position()),
                None => Frame::new(),
            }
        }

        fn perform_drop(&self, value: &glib::Value, area: Area) -> Option<()> {
            let obj = self.obj();
            let before = self.drop_before.borrow().clone();
            let mut target = util::ancestor::<Frame>(&*obj)?;
            let panel = value.get::<Widget>().ok()?;
            let source = util::ancestor::<Frame>(&panel)?;
            if !panel.reorderable() || !target.header()?.can_drop(&panel) {
                return None;
            }
            let source_paned = util::ancestor::<Paned>(&panel)?;
            let paned = util::ancestor::<Paned>(&*obj)?;
            let grid = util::ancestor::<Grid>(&*obj);
            let orientation = target.orientation();

            if area != Area::Center {
                let before_target = matches!(area, Area::Start | Area::Top);
                match &grid {
                    Some(grid) => {
                        let (column, row) = grid.frame_position(&target)?;
                        target = match area {
                            Area::Start | Area::End => {
                                let column = column + u32::from(area == Area::End);
                                grid.insert_column(column);
                                grid.column(column).most_recent_frame()?
                            }
                            Area::Top => {
                                let grid_column = grid.column(column);
                                let row = if row == 0 {
                                    grid_column.prepend_frame();
                                    1
                                } else {
                                    row
                                };
                                grid_column.row(row - 1)?
                            }
                            _ => grid.column(column).row(row + 1)?,
                        };
                    }
                    None => {
                        let new_frame = self.create_frame(&target);
                        new_frame.set_orientation(orientation);
                        let sibling = if before_target {
                            previous_frame(&target)
                        } else {
                            Some(target.clone().upcast())
                        };
                        paned.insert_after(&new_frame, sibling.as_ref());
                        target = new_frame;
                    }
                }
            }

            if source == target && before.as_ref() == Some(&panel) {
                return None;
            }

            source.detach(&panel);
            target.add_before(&panel, before.as_ref());
            target.set_visible_child(Some(&panel));

            if grid.is_none() && source.empty() && source_paned.n_children() > 1 {
                source_paned.remove(&source);
            }

            Some(())
        }
    }

    /// The frame preceding `frame` within its paned.
    fn previous_frame(frame: &Frame) -> Option<gtk::Widget> {
        util::ancestor::<Resizer>(frame)?
            .prev_sibling()
            .and_downcast::<Resizer>()?
            .child()
    }
}

glib::wrapper! {
    pub struct DropControls(ObjectSubclass<imp::DropControls>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl DropControls {
    pub(crate) fn in_drop(&self) -> bool {
        self.imp().in_drop.get()
    }
}
