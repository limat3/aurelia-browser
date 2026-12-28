use super::{ChromeLayout, LayoutInput};
use ardia_state::model::EffectiveLayout;
use ardia_theme::layout::lights;

const CORNER_CLEARANCE: f32 = ardia_theme::tokens::space::M;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AddressChrome {
    #[default]
    Field,
    FieldHidden,
    InStrip,
    InSlimStrip,
    Bare,
}

impl AddressChrome {
    pub fn of(minimalism: bool, field_hidden: bool) -> Self {
        if minimalism {
            AddressChrome::Bare
        } else if field_hidden {
            AddressChrome::FieldHidden
        } else {
            AddressChrome::Field
        }
    }

    pub fn field_hidden(self) -> bool {
        self != AddressChrome::Field
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarPlace {
    AbovePage,
    InStrip,
    InSidebar,
    Nowhere,
}

impl ToolbarPlace {
    pub(super) fn of(input: &LayoutInput) -> Self {
        if input.address == AddressChrome::InSlimStrip {
            ToolbarPlace::Nowhere
        } else if !input.has_sidebar {
            ToolbarPlace::AbovePage
        } else if input.address == AddressChrome::Bare {
            ToolbarPlace::Nowhere
        } else if input.layout == EffectiveLayout::TopStrip
            && input.address == AddressChrome::InStrip
        {
            ToolbarPlace::InStrip
        } else if input.layout != EffectiveLayout::ArcSidebar {
            ToolbarPlace::AbovePage
        } else if input.address.field_hidden() {
            ToolbarPlace::Nowhere
        } else {
            ToolbarPlace::InSidebar
        }
    }

    pub(super) fn row_height(self, row: f32) -> f32 {
        if self == ToolbarPlace::AbovePage {
            row
        } else {
            0.0
        }
    }
}

impl ChromeLayout {
    pub fn sidebar_shows_address(&self) -> bool {
        self.layout == EffectiveLayout::ArcSidebar
    }

    pub fn toolbar_in_strip(&self) -> bool {
        self.toolbar_place == ToolbarPlace::InStrip && !self.page_full_screen
    }

    pub fn strip_corner(&self, cover: f32) -> Option<[f32; 2]> {
        let below = lights::TOP_STRIP_CENTER[1] + CORNER_CLEARANCE;
        let shown = self.strip.is_some() || self.strip_hidden();
        (shown && !self.window_frame.full_screen && cover >= below)
            .then(|| [self.card.right(), lights::TOP_STRIP_CENTER[1]])
    }

    pub fn toolbarless(&self) -> bool {
        self.toolbar_place != ToolbarPlace::AbovePage
    }
}
