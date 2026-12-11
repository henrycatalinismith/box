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
    /// What dimmed panes fade towards: black on dark themes, the pane
    /// background on light ones.
    pub pane_dim_color: u32,
    /// How much to dim unfocused panes in tabs with several panes,
    /// from 0 (not at all) to 1 (solid `pane_dim_color`).
    pub unfocused_pane_dim: f32,
    /// How much to dim every pane while the command palette or a rename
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
    /// Query matches in palette results, unselected and selected.
    pub panel_match: u32,
    pub panel_selected_match: u32,
    /// Coloured blobs behind sidebar tab icons.
    pub badge_bg_red: u32,
    pub badge_bg_orange: u32,
    pub badge_bg_yellow: u32,
    pub badge_bg_green: u32,
    pub badge_bg_teal: u32,
    pub badge_bg_blue: u32,
    pub badge_bg_purple: u32,
    pub badge_bg_pink: u32,
    pub badge_bg_gray: u32,
    pub badge_fg: u32,
}

impl Theme {
    pub fn badge_bg(&self, badge: procinfo::Badge) -> u32 {
        use procinfo::Badge::*;
        match badge {
            Red => self.badge_bg_red,
            Orange => self.badge_bg_orange,
            Yellow => self.badge_bg_yellow,
            Green => self.badge_bg_green,
            Teal => self.badge_bg_teal,
            Blue => self.badge_bg_blue,
            Purple => self.badge_bg_purple,
            Pink => self.badge_bg_pink,
            Gray => self.badge_bg_gray,
        }
    }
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
    pane_dim_color: 0x000000,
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
    panel_match: 0x60a5fa,
    panel_selected_match: 0xfde68a,
    badge_bg_red: 0xb04848,
    badge_bg_orange: 0xb8662e,
    badge_bg_yellow: 0xa88a2a,
    badge_bg_green: 0x4f9a4f,
    badge_bg_teal: 0x2f8f86,
    badge_bg_blue: 0x3f6fb8,
    badge_bg_purple: 0x7a58b0,
    badge_bg_pink: 0xb0507e,
    badge_bg_gray: 0x45454c,
    badge_fg: 0xf4f4f5,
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
    pane_dim_color: 0x000000,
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
    panel_match: 0x39a8f8,
    panel_selected_match: 0x39a8f8,
    badge_bg_red: 0xb83a34,
    badge_bg_orange: 0xb5602a,
    badge_bg_yellow: 0x9f7903,
    badge_bg_green: 0x5f7a0a,
    badge_bg_teal: 0x088e85,
    badge_bg_blue: 0x0d6fa8,
    badge_bg_purple: 0x6f4fa8,
    badge_bg_pink: 0xb03474,
    badge_bg_gray: 0x2a434a,
    badge_fg: 0xe8f4f7,
};

pub const LIGHTSTAR: Theme = Theme {
    name: "lightstar",
    terminal: Colors {
        foreground: 0x1b282d,
        background: 0xf4f8f1,
        ansi: [
            0x65747a, 0xe40018, 0x517e03, 0x906c04, 0x0676ba, 0xdb0381, 0x0a7f78, 0x38474b, 0x526165, 0xad000f,
            0x3c5d03, 0x6c5000, 0x00588d, 0xa60060, 0x025f5a, 0x1b282d,
        ],
    },
    window_bg: 0xe9f3f0,
    selected_tab_bg: 0xbcd6df,
    pane_bg: 0xf4f8f1,
    pane_border: 0xd6e3e0,
    focused_pane_border: 0x9fbcc6,
    pane_dim_color: 0xf4f8f1,
    unfocused_pane_dim: 0.35,
    overlay_pane_dim: 0.6,
    muted_text: 0x65747a,
    tab_text: 0x38474b,
    tab_text_bright: 0x1b282d,
    accent: 0x0676ba,
    error: 0xad000f,
    icon: 0x65747a,
    icon_hover: 0x1b282d,
    button_hover_bg: 0xd3e4e6,
    panel_bg: 0xf4f8f1,
    panel_border: 0xbcd6df,
    panel_selected_bg: 0xbcd6df,
    panel_selected_muted: 0x38474b,
    panel_match: 0x0676ba,
    panel_selected_match: 0x00588d,
    badge_bg_red: 0xc8323c,
    badge_bg_orange: 0xc0601e,
    badge_bg_yellow: 0xa07a08,
    badge_bg_green: 0x517e03,
    badge_bg_teal: 0x0a7f78,
    badge_bg_blue: 0x0676ba,
    badge_bg_purple: 0x7a58b0,
    badge_bg_pink: 0xc0207a,
    badge_bg_gray: 0x7f979f,
    badge_fg: 0xffffff,
};

pub const THEMES: [&Theme; 3] = [&BLACK, &DARKSTAR, &LIGHTSTAR];

pub fn by_name(name: &str) -> Option<&'static Theme> {
    THEMES.into_iter().find(|t| t.name == name)
}
