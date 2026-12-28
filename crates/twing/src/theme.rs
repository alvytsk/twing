use gpui::{App, Global, Hsla, SharedString, rgb};

/// Semantic design tokens, see `docs/design-system.md`.
pub struct Theme {
    pub bg_app: Hsla,
    pub bg_surface: Hsla,
    pub bg_elevated: Hsla,
    pub border: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub accent: Hsla,
    pub ok: Hsla,
    pub warn: Hsla,
    pub error: Hsla,
    pub font_family: SharedString,
}

impl Global for Theme {}

impl Theme {
    pub fn install(cx: &mut App) {
        let font_family = ui_font(&cx.text_system().all_font_names());
        cx.set_global(Self {
            bg_app: rgb(0x151515).into(),
            bg_surface: rgb(0x1b1b1b).into(),
            bg_elevated: rgb(0x222222).into(),
            border: rgb(0x303030).into(),
            text_primary: rgb(0xe6e6e6).into(),
            text_secondary: rgb(0x9ca3af).into(),
            accent: rgb(0x7aa2f7).into(),
            ok: rgb(0x8cbf7f).into(),
            warn: rgb(0xd9a860).into(),
            error: rgb(0xe07a7a).into(),
            font_family,
        });
    }
}

/// GPUI maps the system font to IBM Plex Sans on Linux, which is rarely installed.
fn ui_font(installed: &[String]) -> SharedString {
    const PREFERRED: [&str; 4] = ["Inter", "Adwaita Sans", "Cantarell", "Noto Sans"];
    PREFERRED
        .into_iter()
        .filter(|_| cfg!(target_os = "linux"))
        .find(|name| installed.iter().any(|font| font == name))
        .unwrap_or(".SystemUIFont")
        .into()
}

pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}
