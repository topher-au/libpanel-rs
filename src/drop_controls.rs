//! The drop target overlaid on a frame while a panel is being dragged.
//!
//! Where the panel is released decides whether it is added to the frame or the
//! frame is split. A preview of the outcome is drawn under the pointer.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, RefCell};

use crate::drop_zone;
use crate::prelude::*;
use crate::resizer::Resizer;
use crate::util;
use crate::{Area, Dock, Frame, FrameSwitcher, Grid, Paned, Widget};

mod imp {
    use super::*;

    /// The opacity of the preview's fill relative to its outline.
    const FILL_ALPHA: f32 = 0.3;
    /// Keeps empty dock areas large enough to drop onto.
    const MIN_SIZE: i32 = 48;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::DropControls)]
    pub struct DropControls {
        #[property(get, set = Self::set_area, builder(Area::Center))]
        pub area: Cell<Area>,

        pub drop_before: RefCell<Option<Widget>>,
        /// The zone under the pointer while a panel hovers over the frame.
        pub hover: Cell<Option<Area>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DropControls {
        const NAME: &'static str = "PanelDropControls";
        type Type = super::DropControls;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("paneldropcontrols");
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for DropControls {
        fn constructed(&self) {
            self.parent_constructed();
            self.setup_drop_target();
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

        fn unmap(&self) {
            self.drop_finished();
            self.parent_unmap();
        }

        fn measure(&self, _orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            (MIN_SIZE, MIN_SIZE, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(zone) = self.hover.get() else {
                return;
            };
            let obj = self.obj();
            let path = drop_zone::preview_path(zone, &self.content_bounds());
            let outline = obj.color();
            let fill = gdk::RGBA::new(
                outline.red(),
                outline.green(),
                outline.blue(),
                outline.alpha() * FILL_ALPHA,
            );
            snapshot.append_fill(&path, gsk::FillRule::Winding, &fill);
            snapshot.append_stroke(&path, &gsk::Stroke::new(1.0), &outline);
        }
    }

    impl DropControls {
        fn set_area(&self, area: Area) {
            self.area.set(area);
        }

        fn setup_drop_target(&self) {
            let obj = self.obj();
            let target = gtk::DropTarget::new(
                glib::Type::INVALID,
                gdk::DragAction::COPY | gdk::DragAction::MOVE,
            );
            target.set_types(&[Widget::static_type()]);
            target.set_preload(true);
            target.connect_accept(|_, _| true);

            let weak = obj.downgrade();
            target.connect_value_notify(move |target| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_value_notify(target);
                }
            });
            let weak = obj.downgrade();
            target.connect_enter(move |_, x, y| match weak.upgrade() {
                Some(obj) => obj.imp().on_motion(x, y),
                None => gdk::DragAction::empty(),
            });
            let weak = obj.downgrade();
            target.connect_motion(move |_, x, y| match weak.upgrade() {
                Some(obj) => obj.imp().on_motion(x, y),
                None => gdk::DragAction::empty(),
            });
            let weak = obj.downgrade();
            target.connect_drop(move |_, value, x, y| {
                weak.upgrade()
                    .is_some_and(|obj| obj.imp().on_drop(value, x, y))
            });
            let weak = obj.downgrade();
            target.connect_leave(move |_| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().drop_finished();
                }
            });
            obj.add_controller(target);
        }

        fn drop_finished(&self) {
            self.drop_before.take();
            self.hover.set(None);
            self.obj().queue_draw();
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

        /// The bounds of the frame's header, relative to this widget.
        fn header_bounds(&self) -> Option<graphene::Rect> {
            let obj = self.obj();
            util::ancestor::<Frame>(&*obj)?
                .header()?
                .compute_bounds(&*obj)
        }

        /// The part of the frame below or beside its header, which the zones
        /// divide.
        fn content_bounds(&self) -> graphene::Rect {
            let obj = self.obj();
            let (width, height) = (obj.width() as f32, obj.height() as f32);
            let full = graphene::Rect::new(0.0, 0.0, width, height);
            let Some(header) = self.header_bounds() else {
                return full;
            };
            let vertical = util::ancestor::<Frame>(&*obj)
                .is_some_and(|f| f.orientation() == gtk::Orientation::Vertical);
            if vertical {
                // The header runs along the top.
                let top = (header.y() + header.height()).clamp(0.0, height);
                graphene::Rect::new(0.0, top, width, height - top)
            } else if header.x() + header.width() / 2.0 < width / 2.0 {
                let left = (header.x() + header.width()).clamp(0.0, width);
                graphene::Rect::new(left, 0.0, width - left, height)
            } else {
                let right = header.x().clamp(0.0, width);
                graphene::Rect::new(0.0, 0.0, right, height)
            }
        }

        /// The zone at the given point. The header always adds to the frame,
        /// so that pages can be placed among its tabs.
        fn zone_at(&self, x: f64, y: f64) -> Area {
            let point = graphene::Point::new(x as f32, y as f32);
            if self
                .header_bounds()
                .is_some_and(|header| header.contains_point(&point))
            {
                return Area::Center;
            }
            let content = self.content_bounds();
            drop_zone::zone_at(
                self.area.get(),
                content.width(),
                content.height(),
                point.x() - content.x(),
                point.y() - content.y(),
            )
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
            let obj = self.obj();
            let Some(frame) = util::ancestor::<Frame>(&*obj) else {
                return gdk::DragAction::empty();
            };
            let zone = self.zone_at(x, y);
            if self.hover.replace(Some(zone)) != Some(zone) {
                obj.queue_draw();
            }
            let before = frame
                .header()
                .and_downcast::<FrameSwitcher>()
                .and_then(|switcher| self.page_under(&switcher, x, y));
            self.drop_before.replace(before.clone());
            // Also redraws the switcher's marker, which depends on the zone.
            frame.set_drop_before(before.as_ref());
            gdk::DragAction::MOVE
        }

        fn on_drop(&self, value: &glib::Value, x: f64, y: f64) -> bool {
            let success = self.perform_drop(value, self.zone_at(x, y)).is_some();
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
            // A position among the pages only applies to the frame itself.
            let before = (area == Area::Center)
                .then(|| self.drop_before.borrow().clone())
                .flatten();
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
    /// Whether a dragged panel would be added to the frame if released now.
    pub(crate) fn in_drop(&self) -> bool {
        self.imp().hover.get() == Some(Area::Center)
    }
}
