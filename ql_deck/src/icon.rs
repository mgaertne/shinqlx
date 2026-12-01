//! The icon of the application.

use eframe::egui::IconData;

/// Rendered from `assets/ql_deck.svg` with 256 × 256 pixels.
const PNG: &[u8] = include_bytes!("../assets/ql_deck.png");

/// The icon for the window.
pub fn icon() -> Option<IconData> {
    eframe::icon_data::from_png_bytes(PNG).ok()
}

#[cfg(test)]
mod icon_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    #[cfg_attr(
        miri,
        ignore = "takes most of a minute under Miri: decodes the picture of the icon"
    )]
    fn the_icon_can_be_read() {
        let icon = icon().expect("a picture");

        assert_eq!((icon.width, icon.height), (256, 256));
    }
}
