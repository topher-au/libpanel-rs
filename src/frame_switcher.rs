use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{cairo, gdk, gio, glib, graphene, gsk, pango};
use std::cell::{Cell, RefCell};

use crate::prelude::*;
use crate::scaler::Scaler;
use crate::subclass_prelude::FrameHeaderImpl;
use crate::switcher_content::SwitcherContent;
use crate::util;
use crate::{Dock, Frame, FrameHeader, TitleDisplay, TitleOverflow, Widget};

const TIMEOUT_EXPAND: std::time::Duration = std::time::Duration::from_millis(500);
const INDICATOR_SIZE: f64 = 16.0;
const MAX_DRAG_SIZE: f64 = 250.0;

mod imp {
    use super::*;

    pub struct Button {
        pub page: adw::TabPage,
        pub button: gtk::ToggleButton,
        pub page_handler: glib::SignalHandlerId,
    }

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::FrameSwitcher)]
    pub struct FrameSwitcher {
        #[property(get = Self::frame, set = Self::set_frame, explicit_notify, nullable, override_interface = FrameHeader)]
        pub frame: RefCell<Option<Frame>>,
        #[property(get = Self::orientation, set = Self::set_orientation, override_interface = gtk::Orientable)]
        pub orientation: std::marker::PhantomData<gtk::Orientation>,
        /// What each button shows.
        #[property(name = "title-display", get, set = Self::set_title_display, explicit_notify, builder(TitleDisplay::default()))]
        pub title_display: Cell<TitleDisplay>,
        /// What a button does when its title does not fit.
        #[property(name = "title-overflow", get, set = Self::set_title_overflow, explicit_notify, builder(TitleOverflow::default()))]
        pub title_overflow: Cell<TitleOverflow>,

        pub pages: RefCell<Option<(gtk::SelectionModel, [glib::SignalHandlerId; 2])>>,
        pub buttons: RefCell<Vec<Button>>,
        pub drag_panel: RefCell<Option<Widget>>,
        pub drag_dock: glib::WeakRef<Dock>,
        pub drop_before: RefCell<Option<gtk::ToggleButton>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FrameSwitcher {
        const NAME: &'static str = "PanelFrameSwitcher";
        type Type = super::FrameSwitcher;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Orientable, FrameHeader);

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<gtk::BoxLayout>();
            class.set_css_name("panelframeswitcher");
            class.set_accessible_role(gtk::AccessibleRole::TabList);
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for FrameSwitcher {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.add_css_class("linked");
            crate::dock::update_orientation(&*obj, gtk::Orientation::Horizontal);

            let click = gtk::GestureClick::new();
            click.set_button(gdk::BUTTON_PRIMARY);
            click.set_propagation_phase(gtk::PropagationPhase::Capture);
            let weak = obj.downgrade();
            click.connect_pressed(move |_, n_presses, x, y| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_pressed(n_presses, x, y);
                }
            });
            obj.add_controller(click);

            let drag = gtk::DragSource::new();
            drag.set_actions(gdk::DragAction::COPY | gdk::DragAction::MOVE);
            drag.set_propagation_phase(gtk::PropagationPhase::Capture);
            let weak = obj.downgrade();
            drag.connect_prepare(move |_, x, y| weak.upgrade()?.imp().on_drag_prepare(x, y));
            let weak = obj.downgrade();
            drag.connect_drag_begin(move |source, _| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_drag_begin(source);
                }
            });
            let weak = obj.downgrade();
            drag.connect_drag_end(move |_, _, _| {
                if let Some(obj) = weak.upgrade() {
                    obj.imp().on_drag_end();
                }
            });
            obj.add_controller(drag);
        }

        fn dispose(&self) {
            self.unset_frame();
            util::unparent_children(&*self.obj());
        }
    }

    impl WidgetImpl for FrameSwitcher {
        fn grab_focus(&self) -> bool {
            util::children(&*self.obj()).any(|child| child.grab_focus())
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let mut focused = None;
            for child in util::children(&*obj) {
                if child.has_focus() {
                    focused = Some(child);
                } else {
                    obj.snapshot_child(&child, snapshot);
                }
            }
            if let Some(focused) = focused {
                obj.snapshot_child(&focused, snapshot);
            }

            let horizontal = self.orientation() == gtk::Orientation::Horizontal;
            let size = INDICATOR_SIZE as f32;
            let before = self.drop_before.borrow().clone();

            let point = if let Some(before) = before {
                let is_first = before.prev_sibling().is_none();
                obj.compute_bounds(&before).map(|alloc| {
                    let nudge = if is_first { 3.0 } else { 0.0 };
                    if horizontal {
                        (-alloc.x() - size - 3.0 + nudge, alloc.height() - size - 3.0)
                    } else {
                        (alloc.width() - size - 2.0, -alloc.y() - size - 3.0 + nudge)
                    }
                })
            } else {
                obj.last_child()
                    .filter(|_| self.frame().is_some_and(|f| f.in_drop()))
                    .and_then(|last| obj.compute_bounds(&last))
                    .map(|alloc| {
                        if horizontal {
                            (alloc.width() - size, alloc.height() - size - 3.0)
                        } else {
                            (alloc.width() - size - 2.0, alloc.height() - size)
                        }
                    })
            };

            if let Some((x, y)) = point {
                if let Some(indicator) = self.indicator_node() {
                    snapshot.save();
                    snapshot.translate(&graphene::Point::new(x, y));
                    snapshot.append_node(indicator);
                    snapshot.restore();
                }
            }
        }
    }

    impl OrientableImpl for FrameSwitcher {}

    impl FrameHeaderImpl for FrameSwitcher {
        fn can_drop(&self, widget: &Widget) -> bool {
            widget.kind() != crate::WIDGET_KIND_DOCUMENT
        }

        fn add_prefix(&self, _priority: i32, _child: &gtk::Widget) {
            glib::g_critical!(
                "Panel",
                "PanelFrameSwitcher does not support prefix widgets"
            );
        }

        fn add_suffix(&self, _priority: i32, _child: &gtk::Widget) {
            glib::g_critical!(
                "Panel",
                "PanelFrameSwitcher does not support suffix widgets"
            );
        }
    }

    impl FrameSwitcher {
        fn box_layout(&self) -> gtk::BoxLayout {
            self.obj()
                .layout_manager()
                .and_downcast()
                .expect("box layout")
        }

        fn orientation(&self) -> gtk::Orientation {
            self.box_layout().orientation()
        }

        fn set_orientation(&self, orientation: gtk::Orientation) {
            if self.orientation() != orientation {
                self.box_layout().set_orientation(orientation);
                crate::dock::update_orientation(&*self.obj(), orientation);
                self.obj().notify("orientation");
            }
        }

        fn set_title_display(&self, display: TitleDisplay) {
            if self.title_display.replace(display) != display {
                self.update_buttons();
                self.obj().notify_title_display();
            }
        }

        fn set_title_overflow(&self, overflow: TitleOverflow) {
            if self.title_overflow.replace(overflow) != overflow {
                self.update_buttons();
                self.obj().notify_title_overflow();
            }
        }

        fn update_buttons(&self) {
            for entry in self.buttons.borrow().iter() {
                self.update_button(&entry.page, &entry.button);
            }
        }

        fn frame(&self) -> Option<Frame> {
            self.frame.borrow().clone()
        }

        fn set_frame(&self, frame: Option<Frame>) {
            if *self.frame.borrow() == frame {
                return;
            }
            self.unset_frame();
            if let Some(frame) = frame {
                let pages = frame.pages();
                self.frame.replace(Some(frame));

                let weak = self.obj().downgrade();
                let items = pages.connect_items_changed(move |_, _, _, _| {
                    if let Some(obj) = weak.upgrade() {
                        obj.imp().clear();
                        obj.imp().populate();
                    }
                });
                let weak = self.obj().downgrade();
                let selection = pages.connect_selection_changed(move |_, position, n_items| {
                    if let Some(obj) = weak.upgrade() {
                        obj.imp().sync_selection(position, n_items);
                    }
                });
                self.pages.replace(Some((pages, [items, selection])));
                self.populate();
            }
            self.obj().queue_resize();
            self.obj().notify("frame");
        }

        fn unset_frame(&self) {
            if let Some((pages, handlers)) = self.pages.take() {
                for handler in handlers {
                    pages.disconnect(handler);
                }
            }
            self.clear();
            self.frame.take();
        }

        fn pages(&self) -> Option<gtk::SelectionModel> {
            self.pages.borrow().as_ref().map(|(pages, _)| pages.clone())
        }

        fn clear(&self) {
            self.drop_before.take();
            let buttons = self.buttons.take();
            for entry in buttons {
                entry.page.disconnect(entry.page_handler);
                entry.button.unparent();
            }
        }

        fn populate(&self) {
            let Some(pages) = self.pages() else {
                return;
            };
            for position in 0..pages.n_items() {
                self.add_button(&pages, position);
            }
        }

        fn add_button(&self, pages: &gtk::SelectionModel, position: u32) {
            let Some(page) = pages.item(position).and_downcast::<adw::TabPage>() else {
                return;
            };
            let obj = self.obj();
            let button: gtk::ToggleButton = glib::Object::builder()
                .property("accessible-role", gtk::AccessibleRole::Tab)
                .build();
            button.set_focus_on_click(false);
            if self.orientation() == gtk::Orientation::Horizontal {
                button.set_hexpand(true);
            } else {
                button.set_vexpand(true);
            }

            super::add_switch_on_hover(&button);

            self.update_button(&page, &button);
            button.set_parent(&*obj);
            let selected = pages.is_selected(position);
            button.set_active(selected);
            button.update_state(&[gtk::accessible::State::Selected(Some(selected))]);

            let weak = obj.downgrade();
            button.connect_active_notify(move |button| {
                let Some(pages) = weak.upgrade().and_then(|obj| obj.imp().pages()) else {
                    return;
                };
                if button.is_active() {
                    pages.select_item(position, true);
                } else {
                    button.set_active(pages.is_selected(position));
                }
            });

            let weak = button.downgrade();
            let weak_obj = obj.downgrade();
            let page_handler = page.connect_notify_local(None, move |page, _| {
                if let (Some(obj), Some(button)) = (weak_obj.upgrade(), weak.upgrade()) {
                    obj.imp().update_button(page, &button);
                }
            });

            self.buttons.borrow_mut().push(Button {
                page,
                button,
                page_handler,
            });
        }

        fn sync_selection(&self, position: u32, n_items: u32) {
            let Some(pages) = self.pages() else {
                return;
            };
            for i in position..position.saturating_add(n_items).min(pages.n_items()) {
                let page = pages.item(i).and_downcast::<adw::TabPage>();
                let button = self
                    .buttons
                    .borrow()
                    .iter()
                    .find(|b| Some(&b.page) == page.as_ref())
                    .map(|b| b.button.clone());
                if let Some(button) = button {
                    let selected = pages.is_selected(i);
                    button.set_active(selected);
                    button.update_state(&[gtk::accessible::State::Selected(Some(selected))]);
                }
            }
        }

        /// The toggle button at the given point and its page index.
        fn button_at(&self, x: f64, y: f64) -> Option<(gtk::ToggleButton, u32)> {
            let picked = self.obj().pick(x, y, gtk::PickFlags::DEFAULT)?;
            let button = match picked.downcast::<gtk::ToggleButton>() {
                Ok(button) => button,
                Err(widget) => util::ancestor::<gtk::ToggleButton>(&widget)?,
            };
            let index = std::iter::successors(button.prev_sibling(), |w| w.prev_sibling())
                .filter(|w| w.is::<gtk::ToggleButton>())
                .count() as u32;
            Some((button, index))
        }

        fn on_pressed(&self, n_presses: i32, x: f64, y: f64) {
            if n_presses != 2 {
                return;
            }
            let (Some(frame), Some((_, index))) = (self.frame(), self.button_at(x, y)) else {
                return;
            };
            if let Some(widget) = frame.page(index) {
                widget.maximize();
            }
        }

        fn on_drag_prepare(&self, x: f64, y: f64) -> Option<gdk::ContentProvider> {
            let frame = self.frame()?;
            let (button, index) = self.button_at(x, y)?;
            if !button.is_active() {
                button.set_active(true);
            }
            let page = frame.page(index).filter(|page| page.reorderable())?;
            let content = gdk::ContentProvider::for_value(&page.to_value());
            self.drag_panel.replace(Some(page));
            Some(content)
        }

        fn on_drag_begin(&self, source: &gtk::DragSource) {
            let Some(panel) = self.drag_panel.borrow().clone() else {
                return;
            };
            let obj = self.obj();
            if let Some(paintable) = drag_icon(obj.upcast_ref(), &panel) {
                source.set_icon(Some(&paintable), 0, 0);
            }
            if let Some(dock) = util::ancestor::<Dock>(&*obj) {
                self.drag_dock.set(Some(&dock));
                dock.begin_drag(&panel);
            }
        }

        fn on_drag_end(&self) {
            let panel = self.drag_panel.take();
            if let (Some(dock), Some(panel)) = (self.drag_dock.upgrade(), panel) {
                dock.end_drag(&panel);
            }
            self.drag_dock.set(None);
        }

        /// Renders the marker showing where a dragged page will be inserted.
        fn indicator_node(&self) -> Option<gsk::RenderNode> {
            let obj = self.obj();
            // The colour comes from the "drop-indicator" style class.
            #[allow(deprecated)]
            let color = {
                use gtk::prelude::StyleContextExt;
                let context = obj.style_context();
                context.save();
                context.add_class("drop-indicator");
                let color = context.color();
                context.restore();
                color
            };

            let snapshot = gtk::Snapshot::new();
            {
                let size = INDICATOR_SIZE;
                let cr: cairo::Context =
                    snapshot.append_cairo(&graphene::Rect::new(0.0, 0.0, size as f32, size as f32));
                cr.set_source_color(&color);
                cr.set_line_width(1.0);
                cr.translate(0.5, 0.5);
                let drawn = if self.orientation() == gtk::Orientation::Horizontal {
                    cr.move_to(size / 2.0, 0.0);
                    cr.line_to(size / 2.0, size / 2.0);
                    cr.stroke().and_then(|()| {
                        cr.arc(size / 2.0, size - 5.0, 4.0, 0.0, 2.0 * std::f64::consts::PI);
                        cr.fill()
                    })
                } else {
                    cr.move_to(0.0, size / 2.0);
                    cr.line_to(size / 2.0, size / 2.0);
                    cr.stroke().and_then(|()| {
                        cr.arc(size - 5.0, size / 2.0, 4.0, 0.0, 2.0 * std::f64::consts::PI);
                        cr.fill()
                    })
                };
                if let Err(error) = drawn {
                    glib::g_warning!("Panel", "Failed to draw drop indicator: {}", error);
                }
            }
            snapshot.to_node()
        }

        fn update_button(&self, page: &adw::TabPage, button: &gtk::ToggleButton) {
            let title = Some(page.title()).filter(|t| !t.is_empty());
            let icon = page.icon();
            let tooltip = page
                .tooltip()
                .filter(|t| !t.is_empty())
                .or_else(|| title.clone());

            let content = button_content(
                icon.as_ref(),
                title.as_deref(),
                self.title_display.get(),
                self.title_overflow.get(),
            );
            if let Some((child, style)) = content {
                child.set_halign(gtk::Align::Center);
                for class in ["image-button", "text-button", "image-text-button"] {
                    button.remove_css_class(class);
                }
                button.set_child(Some(&child));
                button.add_css_class(style);
            }
            button.set_tooltip_text(tooltip.as_deref());
            if let Some(title) = &title {
                button.update_property(&[gtk::accessible::Property::Label(title)]);
            }

            button.set_visible(title.is_some() || icon.is_some());
            if page.needs_attention() {
                button.add_css_class("needs-attention");
            } else {
                button.remove_css_class("needs-attention");
            }
        }
    }

    /// The child of a button and the style class describing it, or `None` if
    /// there is neither an icon nor a title.
    fn button_content(
        icon: Option<&gio::Icon>,
        title: Option<&str>,
        display: TitleDisplay,
        overflow: TitleOverflow,
    ) -> Option<(gtk::Widget, &'static str)> {
        // Each part stands in for the other if it is missing.
        let shows_title = display != TitleDisplay::Icon || icon.is_none();
        let shows_icon = display != TitleDisplay::Title || title.is_none();
        let image = icon.map(gtk::Image::from_gicon);
        let Some(title) = title.filter(|_| shows_title) else {
            return image.map(|image| (image.upcast(), "image-button"));
        };

        let shows_icon = shows_icon && image.is_some();
        let style = if shows_icon {
            "image-text-button"
        } else {
            "text-button"
        };
        let label = gtk::Label::new(Some(title));
        let child = match image {
            Some(image) if overflow == TitleOverflow::IconOnly => {
                SwitcherContent::new(image, label, shows_icon).upcast()
            }
            image => {
                if overflow != TitleOverflow::Full {
                    label.set_ellipsize(pango::EllipsizeMode::End);
                }
                match image.filter(|_| shows_icon) {
                    Some(image) => {
                        // The theme spaces the box of an image-text-button.
                        let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                        content.append(&image);
                        content.append(&label);
                        content.upcast()
                    }
                    None => label.upcast(),
                }
            }
        };
        Some((child, style))
    }
}

/// Switches to the page of `button` when a drag hovers over it.
pub(crate) fn add_switch_on_hover(button: &gtk::ToggleButton) {
    let timer: std::rc::Rc<RefCell<Option<glib::SourceId>>> = Default::default();
    let motion = gtk::DropControllerMotion::new();

    let pending = timer.clone();
    motion.connect_enter(move |motion, _, _| {
        let Some(button) = motion.widget().and_downcast::<gtk::ToggleButton>() else {
            return;
        };
        if button.is_active() || pending.borrow().is_some() {
            return;
        }
        let fired = pending.clone();
        let weak = button.downgrade();
        let source = glib::timeout_add_local_once(TIMEOUT_EXPAND, move || {
            fired.take();
            if let Some(button) = weak.upgrade() {
                button.set_active(true);
            }
        });
        pending.replace(Some(source));
    });
    motion.connect_leave(move |_| {
        if let Some(source) = timer.take() {
            source.remove();
        }
    });
    button.add_controller(motion);
}

/// A scaled-down picture of `panel`, or its icon.
pub(crate) fn drag_icon(source: &gtk::Widget, panel: &Widget) -> Option<gdk::Paintable> {
    let paintable = gtk::WidgetPaintable::new(Some(panel)).upcast::<gdk::Paintable>();
    let width = f64::from(paintable.intrinsic_width());
    let height = f64::from(paintable.intrinsic_height());

    if width > 0.0 && height > 0.0 {
        if width <= MAX_DRAG_SIZE && height <= MAX_DRAG_SIZE {
            return Some(paintable);
        }
        let ratio = width.max(height) / MAX_DRAG_SIZE;
        return Some(Scaler::new(&paintable, ratio).upcast());
    }

    let icon_name = panel.icon_name()?;
    let theme = gtk::IconTheme::for_display(&source.display());
    Some(
        theme
            .lookup_icon(
                &icon_name,
                &[],
                32,
                source.scale_factor(),
                gtk::TextDirection::None,
                gtk::IconLookupFlags::empty(),
            )
            .upcast(),
    )
}

glib::wrapper! {
    /// A [`FrameHeader`] showing one toggle button per page.
    ///
    /// By default each button shows the page's icon, or its title if it has no
    /// icon. See [`TitleDisplay`] and [`TitleOverflow`] for the alternatives.
    pub struct FrameSwitcher(ObjectSubclass<imp::FrameSwitcher>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable, FrameHeader;
}

impl Default for FrameSwitcher {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameSwitcher {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// The widget whose page is represented by `button`.
    pub(crate) fn widget_for_button(&self, button: &gtk::Widget) -> Option<Widget> {
        self.imp()
            .buttons
            .borrow()
            .iter()
            .find(|b| b.button.upcast_ref::<gtk::Widget>() == button)
            .and_then(|b| b.page.child().downcast().ok())
    }

    /// Draws the drop indicator before the button of `widget`.
    pub(crate) fn set_drop_before(&self, widget: Option<&Widget>) {
        let imp = self.imp();
        let button = widget.and_then(|widget| {
            imp.buttons
                .borrow()
                .iter()
                .find(|b| b.page.child() == *widget.upcast_ref::<gtk::Widget>())
                .map(|b| b.button.clone())
        });
        imp.drop_before.replace(button);
        self.queue_draw();
    }
}
