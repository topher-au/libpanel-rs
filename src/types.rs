use gtk::glib;

/// A region of a [`Dock`](crate::Dock).
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Default, glib::Enum)]
#[repr(i32)]
#[enum_type(name = "PanelArea")]
pub enum Area {
    Start,
    End,
    Top,
    Bottom,
    #[default]
    Center,
}

/// What the buttons of a [`FrameSwitcher`](crate::FrameSwitcher) show. A page
/// lacking the chosen part shows the one it has.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Default, glib::Enum)]
#[repr(i32)]
#[enum_type(name = "PanelTitleDisplay")]
pub enum TitleDisplay {
    /// The icon.
    #[default]
    Icon,
    /// The title.
    Title,
    /// The icon followed by the title.
    IconAndTitle,
}

/// What a [`FrameSwitcher`](crate::FrameSwitcher) button does when its title
/// does not fit.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Default, glib::Enum)]
#[repr(i32)]
#[enum_type(name = "PanelTitleOverflow")]
pub enum TitleOverflow {
    /// Show only the icon. The title of a page without one is ellipsized.
    IconOnly,
    /// Ellipsize the title, keeping the icon if it is displayed.
    Ellipsize,
    /// Always show the whole title, widening the switcher to fit.
    #[default]
    Full,
}

impl Area {
    /// The nick used when serializing the area.
    pub fn as_str(self) -> &'static str {
        match self {
            Area::Start => "start",
            Area::End => "end",
            Area::Top => "top",
            Area::Bottom => "bottom",
            Area::Center => "center",
        }
    }
}
