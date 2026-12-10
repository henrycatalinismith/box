//! Built-in colour themes, picked with `theme` in the config file.

use terminal::Colors;

pub struct Theme {
    pub name: &'static str,
    pub terminal: Colors,
    /// Behind the sidebar and around the panes.
    pub window_bg: u32,
    /// Background of the selected tab row.
    pub selected_tab_bg: u32,
    /// The pane box. Matches the terminal's default background.
    pub pane_bg: u32,
    pub pane_border: u32,
    pub focused_pane_border: u32,
    /// How much to darken unfocused panes in tabs with several panes,
    /// from 0 (not at all) to 1 (black).
    pub unfocused_pane_dim: f32,
    /// How much to darken every pane while the command palette or a rename
    /// prompt is open.
    pub overlay_pane_dim: f32,
    /// Session names and secondary tab details.
    pub muted_text: u32,
    pub tab_text: u32,
    pub tab_text_bright: u32,
    /// Activity indicators.
    pub accent: u32,
    pub error: u32,
    /// Icon buttons, idle and hovered.
    pub icon: u32,
    pub icon_hover: u32,
    pub button_hover_bg: u32,
    /// The command palette and context menus.
    pub panel_bg: u32,
    pub panel_border: u32,
    pub panel_selected_bg: u32,
    pub panel_selected_muted: u32,
}

pub const BLACK: Theme = Theme {
    name: "black",
    terminal: Colors {
        foreground: 0xd8d8d8,
        background: 0x18181b,
        ansi: [
            0x1d1f21, 0xcc6666, 0xb5bd68, 0xf0c674, 0x81a2be, 0xb294bb, 0x8abeb7, 0xc5c8c6, 0x666666, 0xd54e53,
            0xb9ca4a, 0xe7c547, 0x7aa6da, 0xc397d8, 0x70c0b1, 0xeaeaea,
        ],
    },
    window_bg: 0x111113,
    selected_tab_bg: 0x27272a,
    pane_bg: 0x18181b,
    pane_border: 0x27272c,
    focused_pane_border: 0x3f3f46,
    unfocused_pane_dim: 0.25,
    overlay_pane_dim: 0.5,
    muted_text: 0x71717a,
    tab_text: 0xb4b8bd,
    tab_text_bright: 0xe6e8eb,
    accent: 0x60a5fa,
    error: 0xf87171,
    icon: 0x8b8b94,
    icon_hover: 0xf4f4f5,
    button_hover_bg: 0x3f3f46,
    panel_bg: 0x1c1c20,
    panel_border: 0x34343a,
    panel_selected_bg: 0x2563eb,
    panel_selected_muted: 0xdbeafe,
};

pub const DARKSTAR: Theme = Theme {
    name: "darkstar",
    terminal: Colors {
        foreground: 0xd4e5ea,
        background: 0x05181d,
        ansi: [
            0x728186, 0xf1302f, 0x758705, 0x9f7903, 0x0484ce, 0xe5348c, 0x088e85, 0xa9babf, 0x87979c, 0xff776b,
            0x95ab07, 0xca9a01, 0x39a8f8, 0xff6ead, 0x2ab3a8, 0xd4e5ea,
        ],
    },
    window_bg: 0x031216,
    selected_tab_bg: 0x163139,
    pane_bg: 0x05181d,
    pane_border: 0x12292f,
    focused_pane_border: 0x204a56,
    unfocused_pane_dim: 0.25,
    overlay_pane_dim: 0.5,
    muted_text: 0x87979c,
    tab_text: 0xa9babf,
    tab_text_bright: 0xd4e5ea,
    accent: 0x39a8f8,
    error: 0xff776b,
    icon: 0x87979c,
    icon_hover: 0xd4e5ea,
    button_hover_bg: 0x163f4b,
    panel_bg: 0x002029,
    panel_border: 0x204a56,
    panel_selected_bg: 0x163f4b,
    panel_selected_muted: 0xa9babf,
};

pub const THEMES: [&Theme; 2] = [&BLACK, &DARKSTAR];

pub fn by_name(name: &str) -> Option<&'static Theme> {
    THEMES.into_iter().find(|t| t.name == name)
}
