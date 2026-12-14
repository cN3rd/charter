//! Texture cache for the session's decoded artwork.

/// Convert the host's plain preview into the renderer's image.
pub(crate) fn color_image(preview: &charter_session::Preview) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied(preview.size, &preview.rgba)
}

/// Texture last uploaded for a model preview key.
#[derive(Default)]
pub(crate) struct Artwork {
    /// Texture and the model key identifying the pixels it displays.
    shown: Option<(u64, egui::TextureHandle)>,
}

impl std::fmt::Debug for Artwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Artwork")
            .field("key", &self.shown.as_ref().map(|(key, _)| key))
            .finish()
    }
}

impl Artwork {
    /// Show the model's current pixels, making a texture only when their key changes.
    #[expect(
        clippy::non_ascii_literal,
        reason = "the loading label uses an ellipsis"
    )]
    pub(crate) fn shown(
        &mut self,
        ctx: &egui::Context,
        display: (u64, Result<&charter_session::Preview, &'static str>),
    ) -> Result<&egui::TextureHandle, &'static str> {
        let (key, image) = display;
        let image = match image {
            Ok(image) => image,
            Err(why) => {
                self.shown = None;
                return Err(why);
            }
        };
        if self.shown.as_ref().is_none_or(|(was, _)| *was != key) {
            let texture =
                ctx.load_texture("artwork", color_image(image), egui::TextureOptions::LINEAR);
            self.shown = Some((key, texture));
        }
        self.shown
            .as_ref()
            .map(|(_, texture)| texture)
            .ok_or("Reading…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_preview_keeps_its_unmultiplied_rgba_pixels() {
        let image = color_image(&charter_session::Preview {
            size: [1, 1],
            rgba: vec![255, 0, 0, 128],
        });
        assert_eq!(image.resolution(), [1, 1]);
        assert_eq!(
            image.pixels()[0],
            egui::Color32::from_rgba_unmultiplied(255, 0, 0, 128)
        );
    }

    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test compares the artwork loading label with its ellipsis"
    )]
    fn a_file_that_is_not_a_picture_previews_why_and_leaves_taken_artwork_alone() {
        let ctx = egui::Context::default();
        let mut artwork = Artwork::default();
        assert_eq!(
            artwork.shown(&ctx, (0, Err("Reading…"))).err(),
            Some("Reading…")
        );
        assert_eq!(
            artwork
                .shown(&ctx, (1, Err("Not a picture beside the song")))
                .err(),
            Some("Not a picture beside the song")
        );
        let mut taken = Artwork::default();
        let preview = charter_session::Preview {
            size: [1, 1],
            rgba: vec![255, 0, 0, 255],
        };
        taken.shown(&ctx, (2, Ok(&preview))).unwrap();
        let unsaved = Artwork::default()
            .shown(&ctx, (3, Err("Shown once the song is saved")))
            .err();
        assert_eq!(unsaved, Some("Shown once the song is saved"));
    }

    #[test]
    fn a_saved_picture_shows_one_texture_until_the_file_is_read_again() {
        let ctx = egui::Context::default();
        let mut artwork = Artwork::default();
        let red = charter_session::Preview {
            size: [1, 1],
            rgba: vec![255, 0, 0, 255],
        };
        let blue = charter_session::Preview {
            size: [1, 1],
            rgba: vec![0, 0, 255, 255],
        };
        let first = artwork.shown(&ctx, (1, Ok(&red))).unwrap().id();
        assert_eq!(artwork.shown(&ctx, (1, Ok(&red))).unwrap().id(), first);
        let second = artwork.shown(&ctx, (2, Ok(&blue))).unwrap().id();
        assert_ne!(first, second);
        assert_eq!(artwork.shown(&ctx, (2, Ok(&blue))).unwrap().id(), second);
    }
}
