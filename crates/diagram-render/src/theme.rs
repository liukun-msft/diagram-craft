use diagram_core::IconBadge;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeName {
    #[default]
    Editorial,
    GithubDark,
    Blueprint,
    Mono,
    Auto,
}

impl ThemeName {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "editorial" | "light" | "editorial-light" => Some(Self::Editorial),
            "github-dark" | "dark" | "gh-dark" => Some(Self::GithubDark),
            "blueprint" | "blue" => Some(Self::Blueprint),
            "mono" | "monochrome" | "paper" | "print" => Some(Self::Mono),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Editorial => "editorial",
            Self::GithubDark => "github-dark",
            Self::Blueprint => "blueprint",
            Self::Mono => "mono",
            Self::Auto => "auto",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Theme {
    pub name: &'static str,
    pub background: &'static str,
    pub grid_dot: Option<&'static str>,
    pub title_color: &'static str,
    pub node_fill: &'static str,
    pub node_stroke: &'static str,
    pub node_text: &'static str,
    pub node_subtitle: &'static str,
    pub entity_header_fill: &'static str,
    pub entity_header_text: &'static str,
    pub entity_row_alt: &'static str,
    pub entity_key_fill: &'static str,
    pub entity_key_text: &'static str,
    pub group_fill: &'static str,
    pub group_stroke: &'static str,
    pub group_title: &'static str,
    pub edge_stroke: &'static str,
    pub edge_label_bg: &'static str,
    pub edge_label_border: &'static str,
    pub edge_label_text: &'static str,
    pub note_fill: &'static str,
    pub note_stroke: &'static str,
    pub note_text: &'static str,
    pub block_fill: &'static str,
    pub block_stroke: &'static str,
    pub block_tab_fill: &'static str,
    pub block_tab_text: &'static str,
    pub activation_fill: &'static str,
    pub activation_stroke: &'static str,
    pub lifeline_stroke: &'static str,
    pub shadow_color: &'static str,
    pub shadow_opacity: &'static str,
    pub font_family: &'static str,
}

impl Theme {
    pub fn from_name(name: ThemeName) -> Self {
        match name {
            ThemeName::Editorial | ThemeName::Auto => Self::editorial(),
            ThemeName::GithubDark => Self::github_dark(),
            ThemeName::Blueprint => Self::blueprint(),
            ThemeName::Mono => Self::mono(),
        }
    }

    pub fn editorial() -> Self {
        Self {
            name: "editorial",
            background: "#FFFFFF",
            grid_dot: Some("#E2E8F0"),
            title_color: "#0F172A",
            node_fill: "#FFFFFF",
            node_stroke: "#334155",
            node_text: "#0F172A",
            node_subtitle: "#64748B",
            entity_header_fill: "#1E293B",
            entity_header_text: "#F8FAFC",
            entity_row_alt: "#F8FAFC",
            entity_key_fill: "#DBEAFE",
            entity_key_text: "#1D4ED8",
            group_fill: "#F8FAFC",
            group_stroke: "#CBD5E1",
            group_title: "#475569",
            edge_stroke: "#475569",
            edge_label_bg: "#FFFFFF",
            edge_label_border: "#E2E8F0",
            edge_label_text: "#334155",
            note_fill: "#FEF9C3",
            note_stroke: "#CA8A04",
            note_text: "#713F12",
            block_fill: "#F8FAFC",
            block_stroke: "#94A3B8",
            block_tab_fill: "#E2E8F0",
            block_tab_text: "#1E293B",
            activation_fill: "#DBEAFE",
            activation_stroke: "#2563EB",
            lifeline_stroke: "#94A3B8",
            shadow_color: "#0F172A",
            shadow_opacity: "0.07",
            font_family: "'Noto Sans', 'Inter', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif",
        }
    }

    pub fn github_dark() -> Self {
        Self {
            name: "github-dark",
            background: "#0D1117",
            grid_dot: Some("#21262D"),
            title_color: "#F0F6FC",
            node_fill: "#161B22",
            node_stroke: "#3B434D",
            node_text: "#E6EDF3",
            node_subtitle: "#8B949E",
            entity_header_fill: "#1F6FEB",
            entity_header_text: "#FFFFFF",
            entity_row_alt: "#1C2128",
            entity_key_fill: "#1F2D46",
            entity_key_text: "#79C0FF",
            group_fill: "#12171F",
            group_stroke: "#30363D",
            group_title: "#8B949E",
            edge_stroke: "#7D8590",
            edge_label_bg: "#161B22",
            edge_label_border: "#30363D",
            edge_label_text: "#C9D1D9",
            note_fill: "#2A220A",
            note_stroke: "#D29922",
            note_text: "#F2CC60",
            block_fill: "#12171F",
            block_stroke: "#30363D",
            block_tab_fill: "#21262D",
            block_tab_text: "#E6EDF3",
            activation_fill: "#1F3A5F",
            activation_stroke: "#58A6FF",
            lifeline_stroke: "#484F58",
            shadow_color: "#000000",
            shadow_opacity: "0.35",
            font_family: "'Noto Sans', 'Inter', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif",
        }
    }

    pub fn blueprint() -> Self {
        Self {
            name: "blueprint",
            background: "#0E1F3D",
            grid_dot: Some("#1D3B6B"),
            title_color: "#E0F2FE",
            node_fill: "#142B52",
            node_stroke: "#7DD3FC",
            node_text: "#F0F9FF",
            node_subtitle: "#93C5FD",
            entity_header_fill: "#0284C7",
            entity_header_text: "#F0F9FF",
            entity_row_alt: "#19335E",
            entity_key_fill: "#0C4A6E",
            entity_key_text: "#7DD3FC",
            group_fill: "#112447",
            group_stroke: "#38BDF8",
            group_title: "#7DD3FC",
            edge_stroke: "#7DD3FC",
            edge_label_bg: "#0E1F3D",
            edge_label_border: "#38BDF8",
            edge_label_text: "#BAE6FD",
            note_fill: "#17325C",
            note_stroke: "#38BDF8",
            note_text: "#E0F2FE",
            block_fill: "#112447",
            block_stroke: "#38BDF8",
            block_tab_fill: "#0369A1",
            block_tab_text: "#F0F9FF",
            activation_fill: "#0369A1",
            activation_stroke: "#7DD3FC",
            lifeline_stroke: "#38BDF8",
            shadow_color: "#040A17",
            shadow_opacity: "0.30",
            font_family: "'Noto Sans', 'IBM Plex Sans', 'Segoe UI', Roboto, sans-serif",
        }
    }

    pub fn mono() -> Self {
        Self {
            name: "mono",
            background: "#FFFFFF",
            grid_dot: None,
            title_color: "#111827",
            node_fill: "#FFFFFF",
            node_stroke: "#111827",
            node_text: "#111827",
            node_subtitle: "#4B5563",
            entity_header_fill: "#111827",
            entity_header_text: "#FFFFFF",
            entity_row_alt: "#F3F4F6",
            entity_key_fill: "#E5E7EB",
            entity_key_text: "#111827",
            group_fill: "#F9FAFB",
            group_stroke: "#6B7280",
            group_title: "#111827",
            edge_stroke: "#1F2937",
            edge_label_bg: "#FFFFFF",
            edge_label_border: "#9CA3AF",
            edge_label_text: "#111827",
            note_fill: "#F3F4F6",
            note_stroke: "#374151",
            note_text: "#111827",
            block_fill: "#F9FAFB",
            block_stroke: "#4B5563",
            block_tab_fill: "#E5E7EB",
            block_tab_text: "#111827",
            activation_fill: "#E5E7EB",
            activation_stroke: "#111827",
            lifeline_stroke: "#6B7280",
            shadow_color: "#000000",
            shadow_opacity: "0.0",
            font_family: "'Noto Sans', 'Inter', 'Helvetica Neue', Arial, sans-serif",
        }
    }

    /// Semantic pill (fill, text) color for architecture icon badges.
    pub fn badge_colors(&self, badge: IconBadge) -> (&'static str, &'static str) {
        if self.name == "mono" {
            return ("#E5E7EB", "#111827");
        }
        if self.name == "blueprint" {
            return ("#0C4A6E", "#7DD3FC");
        }
        let dark = self.name == "github-dark";
        match badge {
            IconBadge::Db | IconBadge::Storage => {
                if dark {
                    ("#1F2D46", "#79C0FF")
                } else {
                    ("#DBEAFE", "#1D4ED8")
                }
            }
            IconBadge::Cache => {
                if dark {
                    ("#3D1E1E", "#FFA198")
                } else {
                    ("#FEE2E2", "#B91C1C")
                }
            }
            IconBadge::Queue => {
                if dark {
                    ("#33240C", "#F2CC60")
                } else {
                    ("#FEF3C7", "#B45309")
                }
            }
            IconBadge::Agent => {
                if dark {
                    ("#2C1E4A", "#D2A8FF")
                } else {
                    ("#EDE9FE", "#6D28D9")
                }
            }
            IconBadge::Gateway | IconBadge::Cloud => {
                if dark {
                    ("#13332C", "#56D364")
                } else {
                    ("#DCFCE7", "#15803D")
                }
            }
            IconBadge::Auth => {
                if dark {
                    ("#3B1F2B", "#FF9BCE")
                } else {
                    ("#FCE7F3", "#BE185D")
                }
            }
            IconBadge::Monitor => {
                if dark {
                    ("#132F3B", "#56D4DD")
                } else {
                    ("#CFFAFE", "#0E7490")
                }
            }
            IconBadge::Service | IconBadge::Worker | IconBadge::Client | IconBadge::None => {
                if dark {
                    ("#21262D", "#C9D1D9")
                } else {
                    ("#F1F5F9", "#334155")
                }
            }
        }
    }
}
