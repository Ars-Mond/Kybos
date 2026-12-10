//! macOS icon files (`.icns`) with PNG images.
//!
//! An icon file is a sequence of elements, each a four-letter type, its length and its data. macOS 10.7 and later read PNG data in every element type used here.

use anyhow::{Context, Result, bail};

use crate::{Image, png};

/// Encodes `images` as one icon file, in the given order.
///
/// # Errors
///
/// Fails if an image size has no element type or an image cannot be encoded as PNG.
pub(crate) fn encode(images: &[Image]) -> Result<Vec<u8>> {
    let mut elements = Vec::new();
    for image in images {
        let data = png::encode(image)?;
        let length = u32::try_from(data.len() + 8).context("the image is too large")?;
        elements.extend_from_slice(element_type(image.size)?);
        elements.extend_from_slice(&length.to_be_bytes());
        elements.extend_from_slice(&data);
    }
    let length = u32::try_from(elements.len() + 8).context("the icon is too large")?;
    let mut out = Vec::with_capacity(elements.len() + 8);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&elements);
    Ok(out)
}

/// The element type that holds a PNG image of `size` × `size` pixels.
fn element_type(size: u32) -> Result<&'static [u8; 4]> {
    Ok(match size {
        16 => b"icp4",
        32 => b"icp5",
        64 => b"icp6",
        128 => b"ic07",
        256 => b"ic08",
        512 => b"ic09",
        1024 => b"ic10",
        _ => bail!("macOS icons have no element for {size}×{size} pixels"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(size: u32) -> Image {
        Image {
            size,
            rgba: vec![255; (size * size * 4) as usize],
        }
    }

    #[test]
    fn elements_hold_png_images_and_the_lengths_add_up() {
        let icns = encode(&[image(16), image(32)]).unwrap();
        assert_eq!(&icns[..4], b"icns");
        assert_eq!(
            u32::from_be_bytes(icns[4..8].try_into().unwrap()) as usize,
            icns.len()
        );
        let mut rest = &icns[8..];
        let mut kinds = Vec::new();
        while !rest.is_empty() {
            let length = u32::from_be_bytes(rest[4..8].try_into().unwrap()) as usize;
            assert_eq!(&rest[8..16], &png::SIGNATURE);
            kinds.push(rest[..4].to_vec());
            rest = &rest[length..];
        }
        assert_eq!(kinds, [b"icp4".to_vec(), b"icp5".to_vec()]);
    }

    #[test]
    fn sizes_without_an_element_type_are_rejected() {
        assert!(encode(&[image(48)]).is_err());
    }
}
