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
