use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib};

use crate::prelude::*;
use crate::subclass::{class_struct, parent_vtable};
use crate::subclass_prelude::PanelWorkspaceImpl;
use crate::{
    Area, Dock, Frame, FrameSwitcher, FrameTabBar, Grid, GridColumn, Paned, Position, Statusbar,
    Widget, Workspace,
};

mod imp {
    use super::*;
    use glib::subclass::object::DerivedObjectProperties;

    #[repr(C)]
    pub struct DocumentWorkspaceClass {
        pub parent_class: <Workspace as glib::object::ObjectType>::GlibClassType,
        pub create_frame: fn(&super::DocumentWorkspace, &Position) -> Frame,
        pub add_widget: fn(&super::DocumentWorkspace, &Widget, &Position) -> bool,
    }

    class_struct!(DocumentWorkspaceClass, DocumentWorkspace, Workspace);

    /// The depth requested when a widget was added, used to order pages.
    fn depth_quark() -> glib::Quark {
        static QUARK: std::sync::OnceLock<glib::Quark> = std::sync::OnceLock::new();
        *QUARK.get_or_init(|| glib::Quark::from_str("panel-rs-depth"))
    }

    fn depth_of(widget: &Widget) -> u32 {
        // SAFETY: this quark only ever stores a u32, set in `add_with_depth`.
        unsafe {
            widget
                .qdata::<u32>(depth_quark())
                .map_or(0, |d| *d.as_ref())
        }
    }

    fn create_frame_default(_obj: &super::DocumentWorkspace, position: &Position) -> Frame {
        let frame = Frame::new();
        if position.area() == Area::Center {
            frame.set_header(Some(&FrameTabBar::new()));
        } else {
            frame.set_header(Some(&FrameSwitcher::new()));
        }
        frame
    }

    fn add_widget_default(
        obj: &super::DocumentWorkspace,
        widget: &Widget,
        position: &Position,
    ) -> bool {
        let Some(frame) = obj.imp().find_frame(position) else {
            return false;
        };
        let depth = position.depth_set().then(|| position.depth());
        add_with_depth(&frame, widget, depth);
        true
    }

    fn add_with_depth(frame: &Frame, widget: &Widget, depth: Option<u32>) {
        let previous = frame.visible_child();
        let depth = depth.unwrap_or(u32::MAX);
        // SAFETY: see `depth_of`.
        unsafe { widget.set_qdata(depth_quark(), depth) };

        let before = (0..frame.n_pages())
            .filter_map(|i| frame.page(i))
            .find(|page| depth < depth_of(page));
        frame.add_before(widget, before.as_ref());

        if let Some(previous) = previous {
            frame.set_visible_child(Some(&previous));
        }
    }

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(file = "../resources/ui/panel-document-workspace.ui")]
    #[properties(wrapper_type = super::DocumentWorkspace, ext_trait = PanelDocumentWorkspacePropertiesExt)]
    pub struct DocumentWorkspace {
        #[template_child]
        #[property(get = |imp: &Self| imp.dock.get(), type = Dock)]
        pub dock: TemplateChild<Dock>,
        #[template_child]
        #[property(get = |imp: &Self| imp.grid.get(), type = Grid)]
        pub grid: TemplateChild<Grid>,
        #[template_child]
        #[property(get = |imp: &Self| imp.statusbar.get(), type = Statusbar)]
        pub statusbar: TemplateChild<Statusbar>,
        #[template_child]
        pub titlebar_bin: TemplateChild<adw::Bin>,
        #[template_child]
        pub start_area: TemplateChild<Paned>,
        #[template_child]
        pub end_area: TemplateChild<Paned>,
        #[template_child]
        pub top_area: TemplateChild<Paned>,
        #[template_child]
        pub bottom_area: TemplateChild<Paned>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DocumentWorkspace {
        const NAME: &'static str = "PanelDocumentWorkspace";
        type Type = super::DocumentWorkspace;
        type ParentType = Workspace;
        type Class = DocumentWorkspaceClass;
        type Interfaces = (gtk::Buildable,);

        fn class_init(class: &mut Self::Class) {
            class.create_frame = create_frame_default;
            class.add_widget = add_widget_default;
            Dock::ensure_type();
            Grid::ensure_type();
            Paned::ensure_type();
            Statusbar::ensure_type();
            class.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for DocumentWorkspace {
        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: std::sync::OnceLock<Vec<glib::ParamSpec>> =
                std::sync::OnceLock::new();
            PROPERTIES.get_or_init(|| {
                // The derived properties come first so their ids stay valid.
                let mut properties = Self::derived_properties().to_vec();
                properties.push(glib::ParamSpecOverride::for_class::<gtk::Window>(
                    "titlebar",
                ));
                properties
            })
        }

        fn property(&self, id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "titlebar" => self.titlebar().to_value(),
                _ => self.derived_property(id, pspec),
            }
        }

        fn set_property(&self, id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            match pspec.name() {
                "titlebar" => self.set_titlebar(value.get().expect("type checked by GObject")),
                _ => self.derived_set_property(id, value, pspec),
            }
        }

        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> =
                std::sync::OnceLock::new();
            SIGNALS.get_or_init(|| {
                use glib::subclass::Signal;
                vec![
                    Signal::builder("add-widget")
                        .param_types([Widget::static_type(), Position::static_type()])
                        .return_type::<bool>()
                        .run_last()
                        .accumulator(|_, _, value| std::ops::ControlFlow::Break(value.clone()))
                        .class_handler(|values| {
                            let obj = values[0].get::<super::DocumentWorkspace>().unwrap();
                            let widget = values[1].get::<Widget>().unwrap();
                            let position = values[2].get::<Position>().unwrap();
                            let add = obj.class().as_ref().add_widget;
                            Some(add(&obj, &widget, &position).to_value())
                        })
                        .build(),
                    Signal::builder("create-frame")
                        .param_types([Position::static_type()])
                        .return_type::<Option<Frame>>()
                        .run_last()
                        .accumulator(|_, _, value| std::ops::ControlFlow::Break(value.clone()))
                        .class_handler(|values| {
                            let obj = values[0].get::<super::DocumentWorkspace>().unwrap();
                            let position = values[1].get::<Position>().unwrap();
                            let create = obj.class().as_ref().create_frame;
                            Some(Some(create(&obj, &position)).to_value())
                        })
                        .build(),
                ]
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            let weak = self.obj().downgrade();
            self.dock.connect_create_frame(move |_, position| {
                weak.upgrade()
                    .and_then(|obj| obj.emit_by_name::<Option<Frame>>("create-frame", &[position]))
                    .unwrap_or_default()
            });
        }
    }

    impl WidgetImpl for DocumentWorkspace {}
    impl WindowImpl for DocumentWorkspace {}
    impl ApplicationWindowImpl for DocumentWorkspace {}
    impl AdwApplicationWindowImpl for DocumentWorkspace {}
    impl PanelWorkspaceImpl for DocumentWorkspace {}

    impl BuildableImpl for DocumentWorkspace {
        fn add_child(&self, builder: &gtk::Builder, child: &glib::Object, type_: Option<&str>) {
            match child.downcast_ref::<gtk::Widget>() {
                Some(widget) if type_ == Some("titlebar") => {
                    self.set_titlebar(Some(widget.clone()))
                }
                _ => self.parent_add_child(builder, child, type_),
            }
        }

        fn internal_child(&self, builder: &gtk::Builder, name: &str) -> Option<glib::Object> {
            let child: &gtk::Widget = match name {
                "start_area" => self.start_area.upcast_ref(),
                "end_area" => self.end_area.upcast_ref(),
                "top_area" => self.top_area.upcast_ref(),
                "bottom_area" => self.bottom_area.upcast_ref(),
                "grid" => self.grid.upcast_ref(),
                "statusbar" => self.statusbar.upcast_ref(),
                "dock" => self.dock.upcast_ref(),
                _ => return self.parent_internal_child(builder, name),
            };
            Some(child.clone().upcast())
        }
    }

    impl DocumentWorkspace {
        pub(super) fn titlebar(&self) -> Option<gtk::Widget> {
            self.titlebar_bin.try_get().and_then(|bin| bin.child())
        }

        pub(super) fn set_titlebar(&self, titlebar: Option<gtk::Widget>) {
            if let Some(bin) = self.titlebar_bin.try_get() {
                if bin.child() != titlebar {
                    bin.set_child(titlebar.as_ref());
                    self.obj().notify("titlebar");
                }
            }
        }

        /// The first empty frame of the grid as (column, row).
        fn open_position(&self) -> Option<(u32, u32)> {
            (0..self.grid.n_columns()).find_map(|c| {
                self.grid
                    .column(c)
                    .frames()
                    .iter()
                    .position(|frame| frame.empty())
                    .map(|r| (c, r as u32))
            })
        }

        fn most_recent_position(&self) -> (u32, u32) {
            self.grid
                .most_recent_frame()
                .and_then(|frame| self.grid.frame_position(&frame))
                .unwrap_or((0, 0))
        }

        /// The frame at `position`, creating frames as necessary.
        fn find_frame(&self, position: &Position) -> Option<Frame> {
            let area = if position.area_set() {
                position.area()
            } else {
                Area::Center
            };
            let column = position.column_set().then(|| position.column());
            let row = position.row_set().then(|| position.row());

            let (paned, nth) = match area {
                Area::Center => {
                    let (column, row) = if column.is_none() && row.is_none() {
                        self.open_position()
                            .unwrap_or_else(|| self.most_recent_position())
                    } else {
                        (column.unwrap_or(0), row.unwrap_or(0))
                    };
                    let column: GridColumn = self.grid.column(column);
                    return column.row(row);
                }
                Area::Start => (&self.start_area, row),
                Area::End => (&self.end_area, row),
                Area::Top => (&self.top_area, column),
                Area::Bottom => (&self.bottom_area, column),
            };

            let nth = nth.unwrap_or(0);
            loop {
                if let Some(child) = paned.nth_child(nth) {
                    return child.downcast().ok();
                }
                let frame = self.obj().create_side_frame(area);
                paned.append(&frame);
            }
        }
    }
}

pub use imp::PanelDocumentWorkspacePropertiesExt;

glib::wrapper! {
    /// A ready-made [`Workspace`] with a dock, document grid and statusbar.
    pub struct DocumentWorkspace(ObjectSubclass<imp::DocumentWorkspace>)
        @extends Workspace, adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
                    gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl Default for DocumentWorkspace {
    fn default() -> Self {
        Self::new()
    }
}

impl DocumentWorkspace {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// A frame for one of the areas surrounding the grid.
    fn create_side_frame(&self, area: Area) -> Frame {
        let position = Position::new();
        position.set_area(area);
        let frame = self
            .emit_by_name::<Option<Frame>>("create-frame", &[&position])
            .unwrap_or_default();
        frame.set_orientation(match area {
            Area::Start | Area::End => gtk::Orientation::Vertical,
            _ => gtk::Orientation::Horizontal,
        });
        frame
    }
}

pub trait PanelDocumentWorkspaceExt: IsA<DocumentWorkspace> {
    /// The widget shown above the dock.
    fn titlebar_widget(&self) -> Option<gtk::Widget> {
        self.upcast_ref::<DocumentWorkspace>().imp().titlebar()
    }

    fn set_titlebar_widget(&self, titlebar: Option<&impl IsA<gtk::Widget>>) {
        self.upcast_ref::<DocumentWorkspace>()
            .imp()
            .set_titlebar(titlebar.map(|t| t.as_ref().clone()));
    }

    /// Adds `widget` at `position`, by default in the document grid. Returns
    /// whether it was added.
    fn add_widget(&self, widget: &impl IsA<Widget>, position: Option<&Position>) -> bool {
        let position = position.cloned().unwrap_or_default();
        self.upcast_ref::<DocumentWorkspace>()
            .emit_by_name("add-widget", &[widget.upcast_ref(), &position])
    }

    /// Connects to "create-frame". The first handler provides the frame.
    fn connect_create_frame<F: Fn(&Self, &Position) -> Frame + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local("create-frame", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let position = values[1].get::<Position>().unwrap();
            Some(f(&obj, &position).to_value())
        })
    }

    /// Connects to "add-widget". The first handler decides the outcome.
    fn connect_add_widget<F: Fn(&Self, &Widget, &Position) -> bool + 'static>(
        &self,
        f: F,
    ) -> glib::SignalHandlerId {
        self.connect_local("add-widget", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let widget = values[1].get::<Widget>().unwrap();
            let position = values[2].get::<Position>().unwrap();
            Some(f(&obj, &widget, &position).to_value())
        })
    }
}

impl<T: IsA<DocumentWorkspace>> PanelDocumentWorkspaceExt for T {}

/// Virtual methods of [`DocumentWorkspace`].
pub trait PanelDocumentWorkspaceImpl:
    PanelWorkspaceImpl + ObjectSubclass<Type: IsA<DocumentWorkspace>>
{
    /// Class handler of "create-frame".
    fn create_frame(&self, position: &Position) -> Frame {
        self.parent_create_frame(position)
    }

    /// Class handler of "add-widget".
    fn add_widget(&self, widget: &Widget, position: &Position) -> bool {
        self.parent_add_widget(widget, position)
    }
}

pub trait PanelDocumentWorkspaceImplExt: PanelDocumentWorkspaceImpl {
    fn parent_create_frame(&self, position: &Position) -> Frame {
        let obj = self.obj();
        (parent_vtable!(imp::DocumentWorkspaceClass).create_frame)(obj.upcast_ref(), position)
    }

    fn parent_add_widget(&self, widget: &Widget, position: &Position) -> bool {
        let obj = self.obj();
        (parent_vtable!(imp::DocumentWorkspaceClass).add_widget)(obj.upcast_ref(), widget, position)
    }
}

impl<T: PanelDocumentWorkspaceImpl> PanelDocumentWorkspaceImplExt for T {}

unsafe impl<T: PanelDocumentWorkspaceImpl> IsSubclassable<T> for DocumentWorkspace {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<T>(class);
        let class = class.as_mut();
        class.create_frame = |obj, position| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelDocumentWorkspaceImpl::create_frame(obj.imp(), position)
        };
        class.add_widget = |obj, widget, position| {
            let obj = obj.downcast_ref::<T::Type>().unwrap();
            PanelDocumentWorkspaceImpl::add_widget(obj.imp(), widget, position)
        };
    }
}
