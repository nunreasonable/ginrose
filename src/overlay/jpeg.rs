//! JPEG images (the sun, the moon and some menu backgrounds). Ginrose walks
//! every marker, allows only the ones a plain baseline or progressive JPEG
//! needs, and decodes the whole image. The file is not written again, so
//! nothing may follow its end.
//!
//! Rules from ITU-T T.81 and from these bugs: CVE-2004-0200 (GDI+, comment
//! with a short length), CVE-2013-6629 (libjpeg, repeated component ids),
//! CVE-2025-43300 (ImageIO, lossless JPEG), CVE-2021-28021 (stb_image),
//! CVE-2023-21036 (aCropalypse: data after EOI).

type Check<T = ()> = Result<T, String>;

const MAX_SIDE: u16 = 8192;
const MAX_SCANS: usize = 64;
const METADATA: &str = "remove the metadata (Exif, ICC profile, comments) and save it again";

fn be16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

/// The end of the entropy-coded data that starts at `at`: the next marker
/// other than a restart.
fn scan_end(bytes: &[u8], mut at: usize, restarts: bool) -> Check<usize> {
    while at + 1 < bytes.len() {
        if bytes[at] == 0xff {
            match bytes[at + 1] {
                0x00 => at += 2,
                0xd0..=0xd7 if restarts => at += 2,
                0xd0..=0xd7 => {
                    return Err("the JPEG image has restart markers but no interval".into());
                }
                _ => return Ok(at),
            }
        } else {
            at += 1;
        }
    }
    Err("the JPEG image ends inside its data".into())
}

fn walk(bytes: &[u8]) -> Check<(u16, u16)> {
    if !bytes.starts_with(&[0xff, 0xd8]) {
        return Err("not a JPEG image".into());
    }
    let mut at = 2;
    let mut frame: Option<(u16, u16, bool, Vec<u8>)> = None;
    let mut scans = 0;
    let mut restarts = false;
    loop {
        if at + 2 > bytes.len() || bytes[at] != 0xff {
            return Err("the JPEG image has bytes outside a marker".into());
        }
        let marker = bytes[at + 1];
        if marker == 0xd9 {
            if at + 2 != bytes.len() {
                return Err("the JPEG image has data after its end (EOI)".into());
            }
            break;
        }
        if at + 4 > bytes.len() {
            return Err("the JPEG image ends inside a marker".into());
        }
        let length = be16(bytes, at + 2) as usize;
        if length < 2 || at + 2 + length > bytes.len() {
            return Err("a JPEG marker has a bad length".into());
        }
        let data = &bytes[at + 4..at + 2 + length];
        match marker {
            // APP0: JFIF, with no thumbnail.
            0xe0 => {
                if !data.starts_with(b"JFIF\0")
                    || data.len() != 14
                    || data[12] != 0
                    || data[13] != 0
                {
                    return Err(format!(
                        "the JPEG image has extra data in its header; {METADATA}"
                    ));
                }
            }
            // DQT and DHT: the decoder checks their content.
            0xdb | 0xc4 => {}
            0xdd => {
                if length != 4 {
                    return Err("the JPEG restart interval is bad".into());
                }
                restarts = be16(data, 0) != 0;
            }
            // SOF0, SOF1 (baseline, extended) and SOF2 (progressive), 8-bit.
            0xc0..=0xc2 => {
                if frame.is_some() {
                    return Err("the JPEG image has two frames".into());
                }
                if data.len() < 6 || data[0] != 8 {
                    return Err("only 8-bit JPEG images are allowed".into());
                }
                let (height, width) = (be16(data, 1), be16(data, 3));
                let count = data[5] as usize;
                if height == 0 || width == 0 || height > MAX_SIDE || width > MAX_SIDE {
                    return Err(format!(
                        "the JPEG image must be 1 to {MAX_SIDE} pixels on each side"
                    ));
                }
                if !matches!(count, 1 | 3) || data.len() != 6 + 3 * count {
                    return Err("the JPEG image must have 1 or 3 colour components".into());
                }
                let mut ids = Vec::new();
                for c in data[6..].as_chunks::<3>().0 {
                    let (h, v) = (c[1] >> 4, c[1] & 15);
                    if ids.contains(&c[0])
                        || !(1..=4).contains(&h)
                        || !(1..=4).contains(&v)
                        || c[2] > 3
                    {
                        return Err("the JPEG frame has a bad component".into());
                    }
                    ids.push(c[0]);
                }
                frame = Some((width, height, marker == 0xc2, ids));
            }
            0xda => {
                let Some((_, _, progressive, ids)) = &frame else {
                    return Err("the JPEG image has data before its frame".into());
                };
                let count = data.first().copied().unwrap_or(0) as usize;
                if !(1..=4).contains(&count) || data.len() != 1 + 2 * count + 3 {
                    return Err("the JPEG scan header is bad".into());
                }
                let mut used = Vec::new();
                for c in data[1..1 + 2 * count].as_chunks::<2>().0 {
                    if !ids.contains(&c[0]) || used.contains(&c[0]) {
                        return Err("the JPEG scan names a bad component".into());
                    }
                    used.push(c[0]);
                }
                scans += 1;
                if (!progressive && scans > 1) || scans > MAX_SCANS {
                    return Err("the JPEG image has too many scans".into());
                }
                at = scan_end(bytes, at + 2 + length, restarts)?;
                continue;
            }
            // APP14 "Adobe": the colour transform, 12 bytes, or up to 31
            // as Photoshop writes it.
            0xee => {
                if !data.starts_with(b"Adobe") || !(12..=31).contains(&data.len()) {
                    return Err(format!(
                        "the JPEG image has extra data in its header; {METADATA}"
                    ));
                }
            }
            0xfe => return Err(format!("the JPEG image has a comment; {METADATA}")),
            0xe1..=0xef => return Err(format!("the JPEG image has metadata; {METADATA}")),
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return Err("only baseline and progressive JPEG images are allowed".into());
            }
            _ => {
                return Err(format!(
                    "the JPEG image has a marker (0xff{marker:02x}) that is not allowed"
                ));
            }
        }
        at += 2 + length;
    }
    match frame {
        Some((width, height, _, _)) if scans > 0 => Ok((width, height)),
        _ => Err("the JPEG image has no image data".into()),
    }
}

/// Check a JPEG image whole.
pub fn check(bytes: &[u8]) -> Check {
    use zune_core::options::DecoderOptions;
    let (width, height) = walk(bytes)?;
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(MAX_SIDE as usize)
        .set_max_height(MAX_SIDE as usize);
    let mut decoder =
        zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(bytes), options);
    let pixels = decoder.decode().map_err(|e| format!("bad JPEG: {e:?}"))?;
    let info = decoder.info().ok_or("bad JPEG: no header")?;
    if (info.width, info.height) != (width, height) || pixels.is_empty() {
        return Err("the JPEG image decoded to the wrong size".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roblox(path: &str) -> Option<Vec<u8>> {
        let build = crate::roblox::installed()?;
        std::fs::read(build.app().join("Contents/Resources").join(path)).ok()
    }

    /// moon.jpg without its Photoshop metadata (APP13): progressive JFIF
    /// with the Adobe colour marker.
    fn plain_moon() -> Option<Vec<u8>> {
        let moon = roblox("content/sky/moon.jpg")?;
        let mut at = 2;
        while moon[at + 1] != 0xed {
            at += 2 + be16(&moon, at + 2) as usize;
        }
        let end = at + 2 + be16(&moon, at + 2) as usize;
        Some([&moon[..at], &moon[end..]].concat())
    }

    #[test]
    fn plain_jpeg_images_pass() {
        let Some(moon) = plain_moon() else {
            return;
        };
        check(&moon).unwrap();
        let original = roblox("content/sky/moon.jpg").unwrap();
        assert!(check(&original).unwrap_err().contains("metadata"));
        // sun.jpg has Exif, which is refused.
        let sun = roblox("content/sky/sun.jpg").unwrap();
        assert!(check(&sun).unwrap_err().contains("metadata"));
    }

    #[test]
    fn bad_jpeg_images_are_refused() {
        let Some(moon) = plain_moon() else {
            return;
        };
        let mut trailing = moon.clone();
        trailing.extend_from_slice(b"PK\x03\x04");
        assert!(check(&trailing).is_err());

        let mut comment = moon[..2].to_vec();
        comment.extend_from_slice(&[0xff, 0xfe, 0x00, 0x05, b'h', b'i', b'!']);
        comment.extend_from_slice(&moon[2..]);
        assert!(check(&comment).is_err());

        let mut short_comment = moon[..2].to_vec();
        short_comment.extend_from_slice(&[0xff, 0xfe, 0x00, 0x00]);
        short_comment.extend_from_slice(&moon[2..]);
        assert!(check(&short_comment).is_err());

        let mut cut = moon.clone();
        cut.truncate(moon.len() - 2);
        assert!(check(&cut).is_err());
    }
}
