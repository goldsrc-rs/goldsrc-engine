//! TGA (Truevision TGA) image decoder for legacy GoldSrc skybox textures.
//!
//! Complies with the Scrooge Systems Mindset: zero-copy parsing, contiguous memory allocation,
//! explicit fail-fast validation and no external heavy dependencies.

use crate::error::FormatError;

/// Decoded true-color TGA image (uncompressed type 2 or RLE-compressed type 10).
#[derive(Debug, Clone)]
pub struct TgaImage {
    pub width: u32,
    pub height: u32,
    /// RGBA8 pixels buffer (4 bytes per pixel, length = width * height * 4).
    pub rgba: Vec<u8>,
}

/// Decodes an uncompressed (type 2) or RLE-compressed (type 10) 24-bit (BGR) or 32-bit (BGRA) TGA image.
#[allow(clippy::too_many_lines)]
pub fn decode_tga(bytes: &[u8]) -> Result<TgaImage, FormatError> {
    if bytes.len() < 18 {
        return Err(FormatError::BufferTooSmall {
            expected: 18,
            got: bytes.len(),
        });
    }

    let id_len = bytes[0] as usize;
    let color_map_type = bytes[1];
    let image_type = bytes[2];

    // Image type 2: Uncompressed True-Color, type 10: RLE True-Color
    if image_type != 2 && image_type != 10 {
        return Err(FormatError::UnsupportedFeature(format!(
            "Only uncompressed (type 2) and RLE (type 10) true-color TGA are supported, got type {image_type}"
        )));
    }

    // Color map should be absent for true-color TGA
    if color_map_type != 0 {
        return Err(FormatError::UnsupportedFeature(
            "Color-mapped TGA is not supported".into(),
        ));
    }

    let width = u32::from(u16::from_le_bytes([bytes[12], bytes[13]]));
    let height = u32::from(u16::from_le_bytes([bytes[14], bytes[15]]));
    let pixel_depth = bytes[16];
    let descriptor = bytes[17];

    if width == 0 || height == 0 {
        return Err(FormatError::MalformedData {
            location: "tga_header",
            reason: "Zero dimension in TGA image".into(),
        });
    }

    if pixel_depth != 24 && pixel_depth != 32 {
        return Err(FormatError::UnsupportedFeature(format!(
            "Unsupported TGA bit depth: {pixel_depth} (expected 24 or 32)"
        )));
    }

    let bytes_per_pixel = (pixel_depth / 8) as usize;
    let pixel_data_offset = 18usize
        .checked_add(id_len)
        .ok_or_else(|| FormatError::CorruptedData("tga id length overflow".into()))?;
    let total_pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| FormatError::CorruptedData("tga dimension overflow".into()))?;
    let rgba_len = total_pixels
        .checked_mul(4)
        .ok_or_else(|| FormatError::CorruptedData("tga rgba buffer overflow".into()))?;

    // Bit 5 of descriptor: 0 = origin at bottom-left, 1 = origin at top-left
    let top_to_bottom = (descriptor & 0x20) != 0;
    // Bit 4 of descriptor: 0 = origin at left, 1 = origin at right
    let right_to_left = (descriptor & 0x10) != 0;

    let mut rgba = vec![255u8; rgba_len];
    let w_usize = width as usize;

    let write_pixel = |rgba: &mut [u8], pixel_idx: usize, b: u8, g: u8, r: u8, a: u8| {
        let src_y = pixel_idx / w_usize;
        let src_x = pixel_idx % w_usize;
        let dst_y = if top_to_bottom {
            src_y
        } else {
            (height as usize) - 1 - src_y
        };
        let dst_x = if right_to_left {
            w_usize - 1 - src_x
        } else {
            src_x
        };
        let dst_idx = (dst_y * w_usize + dst_x) * 4;
        rgba[dst_idx] = r;
        rgba[dst_idx + 1] = g;
        rgba[dst_idx + 2] = b;
        rgba[dst_idx + 3] = a;
    };

    if image_type == 2 {
        let expected_data_len = total_pixels
            .checked_mul(bytes_per_pixel)
            .ok_or_else(|| FormatError::CorruptedData("tga data length overflow".into()))?;
        let total_bytes_needed = pixel_data_offset
            .checked_add(expected_data_len)
            .ok_or_else(|| FormatError::CorruptedData("tga offset overflow".into()))?;

        if bytes.len() < total_bytes_needed {
            return Err(FormatError::BufferTooSmall {
                expected: total_bytes_needed,
                got: bytes.len(),
            });
        }

        let raw_pixels = &bytes[pixel_data_offset..total_bytes_needed];
        for pixel_idx in 0..total_pixels {
            let src_idx = pixel_idx * bytes_per_pixel;
            let b = raw_pixels[src_idx];
            let g = raw_pixels[src_idx + 1];
            let r = raw_pixels[src_idx + 2];
            let a = if bytes_per_pixel == 4 {
                raw_pixels[src_idx + 3]
            } else {
                255
            };
            write_pixel(&mut rgba, pixel_idx, b, g, r, a);
        }
    } else {
        // Image type 10: RLE-compressed True-Color
        let mut cursor = pixel_data_offset;
        let mut pixel_idx = 0usize;

        while pixel_idx < total_pixels {
            if cursor >= bytes.len() {
                return Err(FormatError::BufferTooSmall {
                    expected: cursor + 1,
                    got: bytes.len(),
                });
            }
            let packet_header = bytes[cursor];
            cursor += 1;
            let count = ((packet_header & 0x7F) as usize) + 1;
            if pixel_idx
                .checked_add(count)
                .is_none_or(|n| n > total_pixels)
            {
                return Err(FormatError::CorruptedData(
                    "tga RLE packet exceeds image dimensions".into(),
                ));
            }

            if (packet_header & 0x80) != 0 {
                // Run-length packet: repeat a single pixel `count` times
                let end = cursor
                    .checked_add(bytes_per_pixel)
                    .ok_or_else(|| FormatError::CorruptedData("tga RLE offset overflow".into()))?;
                if end > bytes.len() {
                    return Err(FormatError::BufferTooSmall {
                        expected: end,
                        got: bytes.len(),
                    });
                }
                let b = bytes[cursor];
                let g = bytes[cursor + 1];
                let r = bytes[cursor + 2];
                let a = if bytes_per_pixel == 4 {
                    bytes[cursor + 3]
                } else {
                    255
                };
                cursor = end;
                for _ in 0..count {
                    write_pixel(&mut rgba, pixel_idx, b, g, r, a);
                    pixel_idx += 1;
                }
            } else {
                // Raw packet: read `count` distinct pixels
                let packet_bytes = count
                    .checked_mul(bytes_per_pixel)
                    .ok_or_else(|| FormatError::CorruptedData("tga RLE raw overflow".into()))?;
                let end = cursor
                    .checked_add(packet_bytes)
                    .ok_or_else(|| FormatError::CorruptedData("tga RLE offset overflow".into()))?;
                if end > bytes.len() {
                    return Err(FormatError::BufferTooSmall {
                        expected: end,
                        got: bytes.len(),
                    });
                }
                for _ in 0..count {
                    let b = bytes[cursor];
                    let g = bytes[cursor + 1];
                    let r = bytes[cursor + 2];
                    let a = if bytes_per_pixel == 4 {
                        bytes[cursor + 3]
                    } else {
                        255
                    };
                    cursor += bytes_per_pixel;
                    write_pixel(&mut rgba, pixel_idx, b, g, r, a);
                    pixel_idx += 1;
                }
            }
        }
    }

    Ok(TgaImage {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_tga_header(
        image_type: u8,
        width: u16,
        height: u16,
        bpp: u8,
        descriptor: u8,
    ) -> Vec<u8> {
        let mut h = vec![0u8; 18];
        h[2] = image_type;
        h[12..14].copy_from_slice(&width.to_le_bytes());
        h[14..16].copy_from_slice(&height.to_le_bytes());
        h[16] = bpp;
        h[17] = descriptor;
        h
    }

    #[test]
    fn test_decode_tga_type2_24bpp() {
        let mut bytes = make_tga_header(2, 2, 1, 24, 0x20);
        bytes.extend_from_slice(&[10, 20, 30, 40, 50, 60]);
        let img = decode_tga(&bytes).expect("type 2 decode");
        assert_eq!(img.width, 2);
        assert_eq!(img.height, 1);
        assert_eq!(img.rgba, vec![30, 20, 10, 255, 60, 50, 40, 255]);
    }

    #[test]
    fn test_decode_tga_type10_rle_mixed_24bpp() {
        let mut bytes = make_tga_header(10, 4, 1, 24, 0x20);
        // RLE packet: 3 pixels of BGR(1, 2, 3) -> RGB(3, 2, 1)
        bytes.push(0x80 | 2);
        bytes.extend_from_slice(&[1, 2, 3]);
        // Raw packet: 1 pixel of BGR(7, 8, 9) -> RGB(9, 8, 7)
        bytes.push(0);
        bytes.extend_from_slice(&[7, 8, 9]);
        let img = decode_tga(&bytes).expect("type 10 rle decode");
        assert_eq!(
            img.rgba,
            vec![3, 2, 1, 255, 3, 2, 1, 255, 3, 2, 1, 255, 9, 8, 7, 255]
        );
    }

    #[test]
    fn test_decode_tga_type10_rle_32bpp_and_truncated_err() {
        let mut bytes = make_tga_header(10, 2, 1, 32, 0x20);
        bytes.push(0x80 | 1);
        bytes.extend_from_slice(&[10, 20, 30, 128]);
        let img = decode_tga(&bytes).expect("type 10 32bpp decode");
        assert_eq!(img.rgba, vec![30, 20, 10, 128, 30, 20, 10, 128]);

        let mut truncated = make_tga_header(10, 4, 1, 24, 0x20);
        truncated.push(0x80 | 3);
        truncated.extend_from_slice(&[1, 2]);
        assert!(matches!(
            decode_tga(&truncated),
            Err(FormatError::BufferTooSmall { .. })
        ));
    }
}
