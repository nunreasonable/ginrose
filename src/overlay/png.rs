//! PNG textures, cursors and UI images. Ginrose walks every chunk, decodes
//! the image and writes a new RGBA PNG, so no chunk, trailer or metadata of
//! the user's file reaches Roblox.
//!
//! Rules from the PNG specification (W3C PNG-3) and from these bugs:
//! CVE-2015-8126 (libpng, PLTE larger than the bit depth allows),
//! CVE-2014-9495 (libpng, wide interlaced rows), CVE-2018-13785 and
//! CVE-2011-3026 (libpng, size math overflow), CVE-2023-21036 and
//! CVE-2023-28303 (aCropalypse: data after IEND), CVE-2020-15999 (FreeType,
//! PNG sizes above 65535).

type Check<T = ()> = Result<T, String>;

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_SIDE: u32 = 4096;

/// CRC-32 (ISO 3309, reflected 0xedb88320), as PNG uses.
fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for part in parts {
        for &byte in *part {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
    }
    !crc
}

fn be32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// Walk the chunks and check their order, sizes and CRCs; returns the
/// image's width and height.
fn walk(bytes: &[u8]) -> Check<(u32, u32)> {
    if !bytes.starts_with(SIGNATURE) {
        return Err("not a PNG image".into());
    }
    let mut at = SIGNATURE.len();
    let mut seen: Vec<[u8; 4]> = Vec::new();
    let mut header = None;
    let mut palette = 0usize;
    let mut ended = false;
    while at < bytes.len() {
        if ended {
            return Err("the PNG image has data after its end (IEND)".into());
        }
        if bytes.len() - at < 12 {
            return Err("the PNG image ends inside a chunk".into());
        }
        let length = be32(bytes, at) as usize;
        let kind: [u8; 4] = bytes[at + 4..at + 8].try_into().unwrap();
        if length > 0x7fff_ffff || length > bytes.len() - at - 12 {
            return Err("a PNG chunk is longer than the file".into());
        }
        let data = &bytes[at + 8..at + 8 + length];
        if crc32(&[&kind, data]) != be32(bytes, at + 8 + length) {
            return Err("a PNG chunk has a bad CRC".into());
        }
        let name = String::from_utf8_lossy(&kind).into_owned();
        let last = seen.last().copied();
        let after_data = seen.contains(b"IDAT");
        match &kind {
            b"IHDR" => {
                if !seen.is_empty() || length != 13 {
                    return Err("the PNG header (IHDR) is not first or has the wrong size".into());
                }
                let (width, height) = (be32(data, 0), be32(data, 4));
                let (depth, color) = (data[8], data[9]);
                if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
                    return Err(format!(
                        "the PNG image must be 1 to {MAX_SIDE} pixels on each side"
                    ));
                }
                let ok = match color {
                    0 => matches!(depth, 1 | 2 | 4 | 8),
                    3 => matches!(depth, 1 | 2 | 4 | 8),
                    2 | 4 | 6 => depth == 8,
                    _ => false,
                };
                if !ok {
                    return Err(
                        "the PNG colour type or bit depth is not allowed (no 16-bit)".into(),
                    );
                }
                if data[10] != 0 || data[11] != 0 {
                    return Err("the PNG compression or filter method is unknown".into());
                }
                if data[12] != 0 {
                    return Err("interlaced PNG images are not allowed".into());
                }
                header = Some((width, height, depth, color));
            }
            _ if header.is_none() => return Err("the PNG header (IHDR) is not first".into()),
            b"PLTE" => {
                let (_, _, depth, color) = header.unwrap();
                if color != 3 || after_data || seen.contains(b"PLTE") {
                    return Err("the PNG palette (PLTE) is misplaced".into());
                }
                palette = length / 3;
                if !length.is_multiple_of(3) || palette == 0 || palette > 1 << depth {
                    return Err("the PNG palette has a bad size".into());
                }
            }
            b"tRNS" => {
                let (_, _, _, color) = header.unwrap();
                let ok = match color {
                    0 => length == 2,
                    2 => length == 6,
                    3 => palette > 0 && length <= palette,
                    _ => false,
                };
                if !ok || after_data || seen.contains(b"tRNS") {
                    return Err("the PNG transparency (tRNS) is bad or misplaced".into());
                }
            }
            b"gAMA" | b"cHRM" | b"sRGB" | b"pHYs" => {
                let size = match &kind {
                    b"gAMA" => 4,
                    b"cHRM" => 32,
                    b"sRGB" => 1,
                    _ => 9,
                };
                if length != size || after_data || seen.contains(&kind) {
                    return Err(format!("the PNG {name} chunk is bad or misplaced"));
                }
            }
            // Common chunks image editors add. They are checked here and
            // left out of the new image.
            b"bKGD" | b"tIME" | b"sBIT" | b"iCCP" | b"tEXt" => {
                if length > 64 << 10 || (kind != *b"tEXt" && seen.contains(&kind)) {
                    return Err(format!("the PNG {name} chunk is too large or repeated"));
                }
                if kind == *b"tEXt" {
                    super::suspicious::text(data)?;
                }
            }
            b"IDAT" => {
                if after_data && last != Some(*b"IDAT") {
                    return Err("the PNG image data (IDAT) is split".into());
                }
                if header.unwrap().3 == 3 && palette == 0 {
                    return Err("the PNG image has no palette".into());
                }
            }
            b"IEND" => {
                if length != 0 || !after_data {
                    return Err("the PNG end (IEND) is bad or comes too early".into());
                }
                ended = true;
            }
            _ => {
                return Err(format!(
                    "the PNG image has a {name:?} chunk, which is not allowed"
                ));
            }
        }
        seen.push(kind);
        at += 12 + length;
    }
    if !ended {
        return Err("the PNG image has no end (IEND)".into());
    }
    let (width, height, _, _) = header.unwrap();
    Ok((width, height))
}

/// Decode to 8-bit RGBA.
pub(crate) fn decode(bytes: &[u8]) -> Check<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new_with_limits(
        std::io::Cursor::new(bytes),
        png::Limits { bytes: 256 << 20 },
    );
    decoder.ignore_checksums(false);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|e| format!("bad PNG: {e}"))?;
    let size = reader
        .output_buffer_size()
        .ok_or("the PNG image is too large")?;
    let mut buffer = vec![0; size];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|e| format!("bad PNG: {e}"))?;
    reader.finish().map_err(|e| format!("bad PNG: {e}"))?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err("the PNG image did not decode to 8 bits".into());
    }
    let pixels = (info.width * info.height) as usize;
    let data = &buffer[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("the PNG palette was not expanded".into()),
    };
    if rgba.len() != pixels * 4 {
        return Err("the PNG image decoded to the wrong size".into());
    }
    Ok((info.width, info.height, rgba))
}

fn encode(width: u32, height: u32, rgba: &[u8]) -> Check<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// Check `input` as a replacement for `original` and write it again.
pub fn rebuild(input: &[u8], original: &[u8]) -> Check<Vec<u8>> {
    if !original.starts_with(SIGNATURE) {
        return Err("Roblox's own file is not a PNG image".into());
    }
    walk(input)?;
    let (width, height, rgba) = decode(input)?;
    let out = encode(width, height, &rgba)?;
    walk(&out)?;
    Ok(out)
}

#[cfg(test)]
pub fn sample(width: u32, height: u32) -> Vec<u8> {
    let rgba: Vec<u8> = (0..width * height * 4).map(|i| (i % 253) as u8).collect();
    encode(width, height, &rgba).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
        out
    }

    /// `good` with `extra` put before the image data.
    fn with_chunk(good: &[u8], extra: &[u8]) -> Vec<u8> {
        let mut bad = good[..33].to_vec();
        bad.extend_from_slice(extra);
        bad.extend_from_slice(&good[33..]);
        bad
    }

    #[test]
    fn an_image_is_written_again() {
        let good = sample(16, 8);
        let out = rebuild(&good, &good).unwrap();
        assert_eq!(decode(&out).unwrap(), decode(&good).unwrap());
        let gamma = with_chunk(&good, &chunk(b"gAMA", &45455u32.to_be_bytes()));
        let out = rebuild(&gamma, &good).unwrap();
        assert!(!out.windows(4).any(|w| w == b"gAMA"));
        let text = with_chunk(&good, &chunk(b"tEXt", b"Software\0GIMP 2.10"));
        let out = rebuild(&text, &good).unwrap();
        assert!(!out.windows(4).any(|w| w == b"tEXt"));
    }

    #[test]
    fn bad_images_are_refused() {
        let good = sample(16, 8);

        let mut zip = good.clone();
        zip.extend_from_slice(b"PK\x03\x04\x14\x00rest");
        assert!(rebuild(&zip, &good).is_err());

        let mut crop = good.clone();
        crop.extend_from_slice(&[0; 40]);
        assert!(rebuild(&crop, &good).is_err());

        for (kind, data) in [
            (b"tEXt", &b"Comment\0<script>x</script>"[..]),
            (b"zTXt", b"Comment\0\0x"),
            (b"eXIf", b"MM\0*"),
            (b"acTL", b"\0\0\0\x01\0\0\0\0"),
            (b"zzZz", b"x"),
        ] {
            assert!(rebuild(&with_chunk(&good, &chunk(kind, data)), &good).is_err());
        }

        let mut bad_crc = good.clone();
        let n = bad_crc.len();
        bad_crc[n - 20] ^= 1;
        assert!(rebuild(&bad_crc, &good).is_err());

        let mut sixteen = good.clone();
        sixteen[24] = 16;
        let crc = crc32(&[b"IHDR", &sixteen[16..29]]);
        sixteen[29..33].copy_from_slice(&crc.to_be_bytes());
        assert!(rebuild(&sixteen, &good).is_err());

        let mut interlaced = good.clone();
        interlaced[28] = 1;
        let crc = crc32(&[b"IHDR", &interlaced[16..29]]);
        interlaced[29..33].copy_from_slice(&crc.to_be_bytes());
        assert!(rebuild(&interlaced, &good).is_err());

        let mut wide = good.clone();
        wide[16..20].copy_from_slice(&70000u32.to_be_bytes());
        let crc = crc32(&[b"IHDR", &wide[16..29]]);
        wide[29..33].copy_from_slice(&crc.to_be_bytes());
        assert!(rebuild(&wide, &good).is_err());
    }

    #[test]
    fn roblox_s_own_images_pass() {
        let Some(build) = crate::roblox::installed() else {
            return;
        };
        let textures = build
            .app()
            .join("Contents/Resources/content/textures/Cursors/KeyboardMouse");
        for entry in std::fs::read_dir(textures).unwrap().flatten() {
            let bytes = std::fs::read(entry.path()).unwrap();
            if let Err(e) = rebuild(&bytes, &bytes) {
                panic!("{}: {e}", entry.path().display());
            }
        }
    }
}
