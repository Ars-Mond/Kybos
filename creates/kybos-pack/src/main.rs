//! Release packaging helper for Kybos.
//!
//! `kybos-pack icons <dir>` writes the Kybos mark in the formats the installers need:
//!
//! - `kybos.ico` for the Windows installer and its shortcuts;
//! - `kybos.icns` for the macOS app bundle;
//! - `hicolor/`, PNG images and a scalable SVG laid out as the freedesktop icon theme expects under `/usr/share/icons`.

mod icns;
mod ico;
mod png;

use std::fs;
use std::path::Path;
use std::slice::ChunksExact;

use anyhow::{Context, Result, bail, ensure};

/// Sizes of the Windows icon: the small icon at 100 % to 250 % display scaling, the larger shell views and the jumbo size.
const ICO_SIZES: [u32; 10] = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];
/// Sizes of the macOS icon.
const ICNS_SIZES: [u32; 6] = [16, 32, 64, 128, 256, 512];
/// Sizes of the PNG images in the freedesktop icon theme.
const HICOLOR_SIZES: [u32; 8] = [16, 24, 32, 48, 64, 128, 256, 512];

const USAGE: &str = "usage: kybos-pack icons <output directory>";

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (Some(command), Some(dir), None) if command == "icons" => write_icons(Path::new(&dir)),
        _ => bail!(USAGE),
    }
}

/// A square image of straight-alpha RGBA pixels, `size` rows of `size` pixels from the top left.
pub(crate) struct Image {
    pub(crate) size: u32,
    pub(crate) rgba: Vec<u8>,
}

impl Image {
    /// The Kybos mark rendered at `size` × `size` pixels.
    fn mark(size: u32) -> Self {
        Self {
            size,
            rgba: kybos_ui::mark::rgba(size),
        }
    }

    /// The rows of the image from the top down, `size * 4` bytes each.
    ///
    /// # Errors
    ///
    /// Fails if the image is empty or its pixel buffer does not hold exactly `size` × `size` pixels.
    pub(crate) fn rows(&self) -> Result<ChunksExact<'_, u8>> {
        let side = usize::try_from(self.size)?;
        let stride = side.checked_mul(4).context("the image is too large")?;
        let expected = stride.checked_mul(side).context("the image is too large")?;
        ensure!(
            side > 0 && self.rgba.len() == expected,
            "the pixel buffer of a {0}×{0} image holds {1} bytes instead of {expected}",
            self.size,
            self.rgba.len()
        );
        Ok(self.rgba.chunks_exact(stride))
    }
}

/// Writes every icon file into `dir`, creating the folders it needs.
fn write_icons(dir: &Path) -> Result<()> {
    let marks = |sizes: &[u32]| {
        sizes
            .iter()
            .map(|&size| Image::mark(size))
            .collect::<Vec<_>>()
    };
    write(&dir.join("kybos.ico"), &ico::encode(&marks(&ICO_SIZES))?)?;
    write(&dir.join("kybos.icns"), &icns::encode(&marks(&ICNS_SIZES))?)?;
    let hicolor = dir.join("hicolor");
    for image in marks(&HICOLOR_SIZES) {
        let path = hicolor.join(format!("{0}x{0}/apps/kybos.png", image.size));
        write(&path, &png::encode(&image)?)?;
    }
    write(
        &hicolor.join("scalable/apps/kybos.svg"),
        kybos_ui::mark::svg().as_bytes(),
    )
}

/// Writes `bytes` to `path`, creating its parent folders.
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_reject_a_buffer_of_the_wrong_length() {
        let image = Image {
            size: 2,
            rgba: vec![0; 15],
        };
        assert!(image.rows().is_err());
        let empty = Image {
            size: 0,
            rgba: Vec::new(),
        };
        assert!(empty.rows().is_err());
    }

    #[test]
    fn icons_are_written_in_every_format() {
        let dir = std::env::temp_dir().join(format!("kybos-pack-icons-{}", std::process::id()));
        write_icons(&dir).unwrap();

        let ico = fs::read(dir.join("kybos.ico")).unwrap();
        assert_eq!(&ico[..6], &[0, 0, 1, 0, ICO_SIZES.len() as u8, 0]);
        let icns = fs::read(dir.join("kybos.icns")).unwrap();
        assert_eq!(&icns[..4], b"icns");
        for size in HICOLOR_SIZES {
            let png = fs::read(dir.join(format!("hicolor/{size}x{size}/apps/kybos.png"))).unwrap();
            // The width in IHDR, right after the signature, the chunk length and the chunk type.
            assert_eq!(&png[16..20], &size.to_be_bytes());
        }
        let svg = fs::read_to_string(dir.join("hicolor/scalable/apps/kybos.svg")).unwrap();
        assert_eq!(svg, kybos_ui::mark::svg());

        fs::remove_dir_all(&dir).unwrap();
    }
}
