//! A minimal PNG encoder for 8-bit RGBA images.
//!
//! The image data goes into stored (uncompressed) deflate blocks: icons are small and every package format compresses them again, so the encoder needs no compressor.

use anyhow::{Context, Result};

use crate::Image;

/// The eight bytes every PNG file starts with.
pub(crate) const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
/// Largest payload of one stored deflate block.
const MAX_STORED: usize = 0xFFFF;

/// Encodes `image` as a PNG file.
///
/// # Errors
///
/// Fails if the pixel buffer does not match the image size or the image is too large for a PNG chunk.
pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let rows = image.rows()?;
    // Each scanline starts with its filter type; 0 leaves the bytes as they are.
    let mut scanlines = Vec::with_capacity(image.rgba.len() + rows.len());
    for row in rows {
        scanlines.push(0);
        scanlines.extend_from_slice(row);
    }
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&image.size.to_be_bytes());
    header.extend_from_slice(&image.size.to_be_bytes());
    // Bit depth 8, colour type 6 (RGBA), deflate compression, adaptive filtering, no interlacing.
    header.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut out = SIGNATURE.to_vec();
    chunk(&mut out, *b"IHDR", &header)?;
    chunk(&mut out, *b"IDAT", &zlib_stored(&scanlines))?;
    chunk(&mut out, *b"IEND", &[])?;
    Ok(out)
}

/// Appends a chunk: its length, type, data and the CRC of type and data.
fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) -> Result<()> {
    let length = u32::try_from(data.len()).context("the image is too large for a PNG chunk")?;
    out.extend_from_slice(&length.to_be_bytes());
    let start = out.len();
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let crc = crc32(out.get(start..).unwrap_or_default());
    out.extend_from_slice(&crc.to_be_bytes());
    Ok(())
}

/// Wraps `data` in a zlib stream of stored deflate blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let blocks = data.len().div_ceil(MAX_STORED).max(1);
    let mut out = Vec::with_capacity(data.len() + blocks * 5 + 6);
    // CMF 0x78 selects deflate with a 32 KiB window; FLG 0x01 makes CMF * 256 + FLG a multiple of 31, as the format requires.
    out.extend_from_slice(&[0x78, 0x01]);
    let mut pieces = data.chunks(MAX_STORED).peekable();
    if pieces.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(piece) = pieces.next() {
        // BFINAL is bit 0 and BTYPE 00 (stored) bits 1 and 2; the rest of the byte pads the header to a byte boundary.
        out.push(u8::from(pieces.peek().is_none()));
        let length = u16::try_from(piece.len()).expect("pieces hold at most MAX_STORED bytes");
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(piece);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// CRC-32 with the polynomial of ISO 3309, which PNG chunks use.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let low_bit = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & low_bit);
        }
    }
    !crc
}

/// Adler-32 checksum, which ends a zlib stream.
fn adler32(data: &[u8]) -> u32 {
    const MODULUS: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % MODULUS;
        b = (b + a) % MODULUS;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chunks of a PNG file as type and data, with every CRC checked.
    fn chunks(png: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
        assert_eq!(&png[..8], &SIGNATURE);
        let mut rest = &png[8..];
        let mut chunks = Vec::new();
        while !rest.is_empty() {
            let length = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
            let kind: [u8; 4] = rest[4..8].try_into().unwrap();
            let data = &rest[8..8 + length];
            let crc = u32::from_be_bytes(rest[8 + length..12 + length].try_into().unwrap());
            assert_eq!(crc, crc32(&rest[4..8 + length]), "CRC of {kind:?}");
            chunks.push((kind, data.to_vec()));
            rest = &rest[12 + length..];
        }
        chunks
    }

    /// The payload of a zlib stream made of stored blocks, with the header, the block lengths and the checksum checked.
    fn unstore(stream: &[u8]) -> Vec<u8> {
        assert_eq!(&stream[..2], &[0x78, 0x01]);
        assert_eq!(u16::from_be_bytes([stream[0], stream[1]]) % 31, 0);
        let mut rest = &stream[2..];
        let mut data = Vec::new();
        loop {
            let last = rest[0] == 1;
            assert!(rest[0] <= 1, "a stored block header");
            let length = u16::from_le_bytes([rest[1], rest[2]]);
            assert_eq!(!length, u16::from_le_bytes([rest[3], rest[4]]));
            let length = usize::from(length);
            data.extend_from_slice(&rest[5..5 + length]);
            rest = &rest[5 + length..];
            if last {
                break;
            }
        }
        assert_eq!(rest, adler32(&data).to_be_bytes());
        data
    }

    #[test]
    fn checksums_match_known_values() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(adler32(b""), 1);
    }

    #[test]
    fn png_holds_the_header_and_the_unfiltered_rows() {
        let image = Image {
            size: 2,
            rgba: (0..16).collect(),
        };
        let chunks = chunks(&encode(&image).unwrap());
        let kinds: Vec<&[u8; 4]> = chunks.iter().map(|(kind, _)| kind).collect();
        assert_eq!(kinds, [b"IHDR", b"IDAT", b"IEND"]);
        assert_eq!(chunks[0].1, [0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0, 0, 0]);
        let mut rows = vec![0];
        rows.extend(0..8);
        rows.push(0);
        rows.extend(8..16);
        assert_eq!(unstore(&chunks[1].1), rows);
        assert!(chunks[2].1.is_empty());
    }

    #[test]
    fn long_data_is_split_into_stored_blocks() {
        // 200 rows of 801 bytes need three blocks.
        let image = Image {
            size: 200,
            rgba: (0..200 * 200 * 4).map(|i| (i % 251) as u8).collect(),
        };
        let chunks = chunks(&encode(&image).unwrap());
        let scanlines = unstore(&chunks[1].1);
        assert_eq!(scanlines.len(), 200 * 801);
        for (row, pixels) in scanlines.chunks(801).zip(image.rgba.chunks(800)) {
            assert_eq!(row[0], 0);
            assert_eq!(&row[1..], pixels);
        }
    }

    #[test]
    fn empty_data_still_makes_a_final_block() {
        assert_eq!(unstore(&zlib_stored(&[])), Vec::<u8>::new());
    }
}
