//! A Rust implementation of [libpanel], the dock and panel widgets for GTK 4.
//!
//! [libpanel]: https://gitlab.gnome.org/GNOME/libpanel

mod action;
mod application;
mod changes_dialog;
mod dock;
mod dock_child;
mod document_workspace;
mod drop_controls;
mod drop_zone;
mod frame;
mod frame_header;
mod frame_header_bar;
mod frame_header_bar_row;
mod frame_switcher;
mod frame_tab_bar;
mod grid;
mod grid_column;
mod gsettings_action_group;
mod handle;
mod inhibitor;
mod init;
mod joined_menu;
mod layered_settings;
mod mapping;
mod maximized_controls;
mod menu_manager;
mod omni_bar;
mod paned;
mod position;
mod priority;
mod progress_icon;
mod resizer;
mod save_delegate;
mod save_dialog;
mod save_dialog_row;
mod scaler;
mod session;
mod session_item;
mod settings;
mod settings_actions;
mod statusbar;
mod subclass;
mod switcher_content;
mod theme_selector;
mod toggle_button;
mod types;
mod util;
mod widget;
mod workbench;
mod workspace;

pub use action::ActionMuxer;
pub use application::Application;
pub use changes_dialog::ChangesDialog;
pub use dock::Dock;
pub(crate) use dock_child::DockChild;
pub use document_workspace::DocumentWorkspace;
pub use frame::Frame;
pub use frame_header::FrameHeader;
pub use frame_header_bar::FrameHeaderBar;
pub use frame_switcher::FrameSwitcher;
pub use frame_tab_bar::FrameTabBar;
pub use grid::Grid;
pub use grid_column::GridColumn;
pub use gsettings_action_group::GSettingsActionGroup;
pub use inhibitor::Inhibitor;
pub use init::{finalize, init, UPSTREAM_VERSION};
pub use layered_settings::LayeredSettings;
pub use menu_manager::MenuManager;
pub use omni_bar::OmniBar;
pub use paned::Paned;
pub use position::Position;
pub use save_delegate::{SaveDelegate, SaveFuture, SaveTask};
pub use save_dialog::SaveDialog;
pub use session::Session;
pub use session_item::SessionItem;
pub use settings::Settings;
pub use statusbar::Statusbar;
pub use theme_selector::ThemeSelector;
pub use toggle_button::ToggleButton;
pub use types::{Area, TitleDisplay, TitleOverflow};
pub use widget::{
    Widget, WIDGET_KIND_ANY, WIDGET_KIND_DOCUMENT, WIDGET_KIND_UNKNOWN, WIDGET_KIND_UTILITY,
};
pub use workbench::Workbench;
pub use workspace::Workspace;

/// The extension traits of the widgets.
pub mod prelude {
    pub use crate::dock::{PanelDockExt, PanelDockPropertiesExt};
    pub use crate::document_workspace::{
        PanelDocumentWorkspaceExt, PanelDocumentWorkspacePropertiesExt,
    };
    pub use crate::frame::{PanelFrameExt, PanelFramePropertiesExt};
    pub use crate::frame_header::FrameHeaderExt;
    pub use crate::grid::PanelGridExt;
    pub use crate::omni_bar::{PanelOmniBarExt, PanelOmniBarPropertiesExt};
    pub use crate::save_delegate::{SaveDelegateExt, SaveDelegatePropertiesExt};
    pub use crate::widget::{PanelWidgetExt, PanelWidgetPropertiesExt};
    pub use crate::workbench::{PanelWorkbenchExt, PanelWorkbenchPropertiesExt};
    pub use crate::workspace::{PanelWorkspaceExt, PanelWorkspacePropertiesExt};
}

/// The traits needed to subclass the widgets.
pub mod subclass_prelude {
    pub use crate::application::PanelApplicationImpl;
    pub use crate::dock::{PanelDockImpl, PanelDockImplExt};
    pub use crate::document_workspace::{
        PanelDocumentWorkspaceImpl, PanelDocumentWorkspaceImplExt,
    };
    pub use crate::frame::{PanelFrameImpl, PanelFrameImplExt};
    pub use crate::frame_header::FrameHeaderImpl;
    pub use crate::grid::{PanelGridImpl, PanelGridImplExt};
    pub use crate::omni_bar::PanelOmniBarImpl;
    pub use crate::save_delegate::{SaveDelegateImpl, SaveDelegateImplExt};
    pub use crate::widget::{PanelWidgetClassExt, PanelWidgetImpl, PanelWidgetImplExt};
    pub use crate::workbench::{PanelWorkbenchClassExt, PanelWorkbenchImpl, PanelWorkbenchImplExt};
    pub use crate::workspace::{PanelWorkspaceClassExt, PanelWorkspaceImpl};
}
