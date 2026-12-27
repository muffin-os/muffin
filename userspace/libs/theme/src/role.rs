use crate::named::named_enum;

named_enum! {
    pub enum Role {
        Desktop = "desktop",
        DesktopPattern = "desktop-pattern",
        Surface = "surface",
        SurfaceRaised = "surface-raised",
        SurfaceSunken = "surface-sunken",
        Fill = "fill",
        FillHover = "fill-hover",
        FillPressed = "fill-pressed",
        Border = "border",
        BorderStrong = "border-strong",
        Text = "text",
        TextMuted = "text-muted",
        TextDisabled = "text-disabled",
        Link = "link",
        Selection = "selection",
        Accent = "accent",
        AccentHover = "accent-hover",
        AccentPressed = "accent-pressed",
        OnAccent = "on-accent",
        AccentBorder = "accent-border",
        DangerFill = "danger-fill",
        DangerBorder = "danger-border",
        DangerText = "danger-text",
        WarningFill = "warning-fill",
        WarningBorder = "warning-border",
        WarningText = "warning-text",
        SuccessFill = "success-fill",
        SuccessBorder = "success-border",
        SuccessText = "success-text",
        InfoFill = "info-fill",
        InfoBorder = "info-border",
        InfoText = "info-text",
        CursorFill = "cursor-fill",
        CursorOutline = "cursor-outline",
    }
}

/// The keyboard focus of a window or of a system overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Focused,
    Unfocused,
}

impl Role {
    pub(crate) const fn for_focus(self, focus: Focus) -> Self {
        match (focus, self) {
            (Focus::Unfocused, Self::Accent) => Self::Fill,
            (Focus::Unfocused, Self::AccentHover) => Self::FillHover,
            (Focus::Unfocused, Self::AccentPressed) => Self::FillPressed,
            (Focus::Unfocused, Self::AccentBorder) => Self::BorderStrong,
            (Focus::Unfocused, Self::OnAccent) => Self::Text,
            _ => self,
        }
    }
}
