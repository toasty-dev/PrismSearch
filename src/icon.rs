use std::fmt::{self, Display, Formatter};

#[derive(Clone, Copy)]
pub enum Icon {
    Add,
    Back,
    Book,
    Calculator,
    Clock,
    Cloud,
    Convert,
    Direct,
    Display,
    Down,
    Gear,
    Globe,
    Grip,
    Image,
    Layers,
    Map,
    Network,
    News,
    Palette,
    Search,
    Shopping,
    Sparkles,
    Trash,
    Up,
    Video,
}

impl Display for Icon {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let shape = match self {
            Self::Add => r#"<path d="M12 5v14M5 12h14"/>"#,
            Self::Back => r#"<path d="M19 12H5m7 7-7-7 7-7"/>"#,
            Self::Book => {
                r#"<path d="M12 6a6 6 0 0 0-4-2H3v15h5a6 6 0 0 1 4 2 6 6 0 0 1 4-2h5V4h-5a6 6 0 0 0-4 2zm0 0v15"/>"#
            }
            Self::Calculator => {
                r#"<rect x="5" y="3" width="14" height="18" rx="2"/><path d="M8 7h8m-8 5h2m4 0h2m-8 4h2m4 0h2"/>"#
            }
            Self::Clock => r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#,
            Self::Cloud => {
                r#"<path d="M6 18a4 4 0 1 1 1-7.9 5.5 5.5 0 0 1 10.6.9 3.5 3.5 0 1 1 .9 7z"/>"#
            }
            Self::Convert => r#"<path d="M4 8h15m-4-4 4 4-4 4m5 4H5m4-4-4 4 4 4"/>"#,
            Self::Direct => r#"<path d="M4 12h15m-5-5 5 5-5 5"/>"#,
            Self::Display => {
                r#"<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M12 17v4m-4 0h8"/>"#
            }
            Self::Down => r#"<path d="M12 5v14m-5-5 5 5 5-5"/>"#,
            Self::Gear => {
                r#"<path d="m9 3-.6 2.5-1.8 1-2.5-.7-2 3.4 1.9 1.9v2l-1.9 1.9 2 3.4 2.5-.7 1.8 1 .6 2.5h4l.6-2.5 1.8-1 2.5.7 2-3.4-1.9-1.9v-2l1.9-1.9-2-3.4-2.5.7-1.8-1L13 3z" transform="translate(1)"/><circle cx="12" cy="12" r="3"/>"#
            }
            Self::Globe => {
                r#"<circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><path d="M3 12h18"/>"#
            }
            Self::Grip => {
                r#"<path d="M9 5h.01m5.99 0h.01M9 12h.01m5.99 0h.01M9 19h.01m5.99 0h.01" stroke-width="3"/>"#
            }
            Self::Image => {
                r#"<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="8" cy="9" r="1.5"/><path d="m3 17 5-4 4 3 4-5 5 5"/>"#
            }
            Self::Layers => r#"<path d="m12 3 9 5-9 5-9-5 9-5zM3 12l9 5 9-5M3 16l9 5 9-5"/>"#,
            Self::Map => {
                r#"<path d="M19 10c0 5-7 10-7 10s-7-5-7-10a7 7 0 1 1 14 0z"/><circle cx="12" cy="10" r="2"/>"#
            }
            Self::Network => {
                r#"<circle cx="12" cy="5" r="2"/><circle cx="5" cy="18" r="2"/><circle cx="19" cy="18" r="2"/><path d="m11 7-5 9m7-9 5 9M7 18h10"/>"#
            }
            Self::News => {
                r#"<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M8 8h8m-8 4h8m-8 4h4"/>"#
            }
            Self::Palette => {
                r#"<path d="M12 3a9 9 0 0 0 0 18h1.5a1.5 1.5 0 0 0 1-2.6 1.5 1.5 0 0 1 1-2.6H18c2 0 3-1.3 3-3.3A9 9 0 0 0 12 3zM7 12h.01M9 7.5h.01M14 7h.01M17.5 10.5h.01"/>"#
            }
            Self::Search => r#"<circle cx="10.5" cy="10.5" r="6.5"/><path d="m16 16 4.5 4.5"/>"#,
            Self::Shopping => r#"<path d="M4 8h16l1 13H3L4 8zm4 2V7a4 4 0 0 1 8 0v3"/>"#,
            Self::Sparkles => {
                r#"<path d="M10 3l2.2 6.8L19 12l-6.8 2.2L10 21l-2.2-6.8L1 12l6.8-2.2L10 3zm9 0v6m-3-3h6m-2 11v4m-2-2h4"/>"#
            }
            Self::Trash => r#"<path d="M4 7h16M9 7V4h6v3m3 0-1 14H7L6 7m4 4v6m4-6v6"/>"#,
            Self::Up => r#"<path d="M12 19V5m-5 5 5-5 5 5"/>"#,
            Self::Video => {
                r#"<rect x="3" y="5" width="18" height="14" rx="3"/><path d="m10 9 5 3-5 3z"/>"#
            }
        };
        write!(
            f,
            r#"<svg class="ui-icon" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">{shape}</svg>"#
        )
    }
}
