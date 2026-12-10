//! Windows icon files (`.ico`) with 32-bit bitmaps.
//!
//! Every image is a bottom-up BGRA bitmap followed by its 1-bit AND mask, the layout every Windows version reads. The alpha channel carries the transparency, and the mask repeats it for programs that ignore alpha.

use anyhow::{Context, Result, bail};

use crate::Image;

/// Length of the icon directory header.
const DIRECTORY_HEADER: usize = 6;
/// Length of one directory entry.
const DIRECTORY_ENTRY: usize = 16;
/// Length of a `BITMAPINFOHEADER`.
const BITMAP_HEADER: u32 = 40;

/// Encodes `images` as one icon file, in the given order.
///
/// # Errors
///
/// Fails if an image is not 1 to 256 pixels wide, its pixel buffer does not match its size, or there are more images than the format can list.
pub(crate) fn encode(images: &[Image]) -> Result<Vec<u8>> {
    let count = u16::try_from(images.len()).context("too many images for one icon")?;
    let bitmaps = images.iter().map(bitmap).collect::<Result<Vec<_>>>()?;
    let mut out = Vec::new();
    // Reserved, then type 1: an icon rather than a cursor.
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&count.to_le_bytes());
    let mut offset = DIRECTORY_HEADER + DIRECTORY_ENTRY * images.len();
    for (image, data) in images.iter().zip(&bitmaps) {
        let side = size_byte(image.size)?;
        // Width, height, no palette, reserved, one colour plane, 32 bits per pixel.
        out.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&u32::try_from(data.len())?.to_le_bytes());
        out.extend_from_slice(&u32::try_from(offset)?.to_le_bytes());
        offset += data.len();
    }
    for data in &bitmaps {
        out.extend_from_slice(data);
    }
    Ok(out)
}

/// The size byte of a directory entry: 1 to 255 as they are, 256 as 0.
fn size_byte(size: u32) -> Result<u8> {
    match size {
        256 => Ok(0),
        1..=255 => Ok(u8::try_from(size)?),
        _ => bail!("an icon image must be 1 to 256 pixels wide, not {size}"),
    }
}

/// The bitmap of one image: its header, the BGRA rows from the bottom up, then the AND mask rows from the bottom up.
fn bitmap(image: &Image) -> Result<Vec<u8>> {
    size_byte(image.size)?;
    let rows: Vec<&[u8]> = image.rows()?.collect();
    let width = i32::try_from(image.size)?;
    let mask_stride = usize::try_from(image.size)?.div_ceil(32) * 4;
    let mut out = Vec::with_capacity(40 + image.rgba.len() + mask_stride * rows.len());
    out.extend_from_slice(&BITMAP_HEADER.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    // The height counts the colour bitmap and the mask together.
    out.extend_from_slice(&(width * 2).to_le_bytes());
    // One plane, 32 bits per pixel.
    out.extend_from_slice(&[1, 0, 32, 0]);
    // Uncompressed (BI_RGB), so the image size may be 0; resolution and palette fields are unused.
    out.extend_from_slice(&[0; 24]);
    for row in rows.iter().rev() {
        for &[r, g, b, a] in row.as_chunks::<4>().0 {
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    for row in rows.iter().rev() {
        let mut mask = vec![0u8; mask_stride];
        for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
            // A set bit marks a transparent pixel; bits run from the high bit of each byte.
            if pixel[3] == 0
                && let Some(byte) = mask.get_mut(x / 8)
            {
                *byte |= 0x80 >> (x % 8);
            }
        }
        out.extend_from_slice(&mask);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    /// A `size` × `size` image whose top left pixel is transparent red and every other pixel opaque blue.
    fn sample(size: u32) -> Image {
        let mut rgba = [0, 0, 255, 255].repeat((size * size) as usize);
        rgba[..4].copy_from_slice(&[255, 0, 0, 0]);
        Image { size, rgba }
    }

    #[test]
    fn directory_lists_every_image_with_its_offset() {
        let ico = encode(&[sample(16), sample(256)]).unwrap();
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 2, 0]);
        // 16 is written as is, 256 as 0.
        assert_eq!(&ico[6..14], &[16, 16, 0, 0, 1, 0, 32, 0]);
        assert_eq!(&ico[22..30], &[0, 0, 0, 0, 1, 0, 32, 0]);
        let (first_len, first_at) = (u32_at(&ico, 14) as usize, u32_at(&ico, 18) as usize);
        let (second_len, second_at) = (u32_at(&ico, 30) as usize, u32_at(&ico, 34) as usize);
        assert_eq!(first_at, 6 + 2 * 16);
        // 16 rows of 16 pixels and 16 mask rows of 4 bytes.
        assert_eq!(first_len, 40 + 16 * 16 * 4 + 16 * 4);
        assert_eq!(second_at, first_at + first_len);
        assert_eq!(second_at + second_len, ico.len());
    }

    #[test]
    fn bitmap_is_bottom_up_bgra_with_a_mask_for_transparent_pixels() {
        let data = bitmap(&sample(2)).unwrap();
        assert_eq!(u32_at(&data, 0), 40);
        assert_eq!(u32_at(&data, 4), 2);
        assert_eq!(u32_at(&data, 8), 4);
        assert_eq!(&data[12..16], &[1, 0, 32, 0]);
        // The bottom row comes first, so the transparent top left pixel opens the second row.
        assert_eq!(&data[40..48], &[255, 0, 0, 255, 255, 0, 0, 255]);
        assert_eq!(&data[48..56], &[0, 0, 255, 0, 255, 0, 0, 255]);
        // Mask rows are 4 bytes; only the top left pixel is masked.
        assert_eq!(&data[56..64], &[0, 0, 0, 0, 0x80, 0, 0, 0]);
        assert_eq!(data.len(), 64);
    }

    #[test]
    fn sizes_beyond_256_are_rejected() {
        assert!(encode(&[sample(512)]).is_err());
    }
}
