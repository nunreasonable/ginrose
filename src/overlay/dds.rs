//! DDS skybox faces (`sky512_*.tex`). Only the form Roblox ships is read: a
//! 2D, square, block-compressed (DXT1 or DXT5) image with an optional full or
//! partial mip chain. Ginrose writes a new header and copies only the block
//! data its own size math names; block data is fixed-size, so a decoder
//! cannot be misled by it.
//!
//! Rules from Microsoft's DDS programming guide (learn.microsoft.com,
//! direct3ddds/dx-graphics-dds-pguide) and from these decoder bugs:
//! CVE-2021-30939 (ImageIO, size checked against the file, not the data),
//! CVE-2022-41838 (OpenImageIO, format flags against bit count),
//! CVE-2023-44441 (GIMP, data length not checked), GHSA-3w9w-9833-gcpv
//! (DirectXTex, planar formats).

type Check<T = ()> = Result<T, String>;

const HEADER: usize = 128;
const CAPS: u32 = 0x1;
const HEIGHT: u32 = 0x2;
const WIDTH: u32 = 0x4;
const PIXELFORMAT: u32 = 0x1000;
const MIPMAPCOUNT: u32 = 0x20000;
const LINEARSIZE: u32 = 0x80000;
const DEPTH: u32 = 0x80_0000;
const FOURCC: u32 = 0x4;
const CAPS_COMPLEX: u32 = 0x8;
const CAPS_TEXTURE: u32 = 0x1000;
const CAPS_MIPMAP: u32 = 0x40_0000;

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

struct Image {
    side: u32,
    mips: u32,
    /// Bytes per 4×4 block: 8 for DXT1, 16 for DXT5.
    block: u64,
    fourcc: [u8; 4],
}

impl Image {
    /// The size of the block data, in u64 so no size can wrap.
    fn data_size(&self) -> u64 {
        (0..self.mips)
            .map(|level| {
                let side = (u64::from(self.side) >> level).max(1);
                let blocks = side.div_ceil(4);
                blocks * blocks * self.block
            })
            .sum()
    }
}

fn parse(bytes: &[u8]) -> Check<Image> {
    if bytes.len() < HEADER || &bytes[..4] != b"DDS " {
        return Err("not a DDS image".into());
    }
    if le32(bytes, 4) != 124 || le32(bytes, 76) != 32 {
        return Err("the DDS header has the wrong size".into());
    }
    let flags = le32(bytes, 8);
    let height = le32(bytes, 12);
    let width = le32(bytes, 16);
    let mips_field = le32(bytes, 28);
    let pf_flags = le32(bytes, 80);
    let fourcc: [u8; 4] = bytes[84..88].try_into().unwrap();
    let caps2 = le32(bytes, 112);
    let required = CAPS | HEIGHT | WIDTH | PIXELFORMAT;
    if flags & required != required || flags & DEPTH != 0 {
        return Err("the DDS header flags are not those of a 2D image".into());
    }
    if caps2 != 0 {
        return Err("the DDS image is a cube map or a volume, not one face".into());
    }
    if pf_flags != FOURCC {
        return Err("the DDS image is not block-compressed".into());
    }
    let block = match &fourcc {
        b"DXT1" => 8,
        b"DXT5" => 16,
        _ => return Err("the DDS image is not DXT1 or DXT5".into()),
    };
    if width != height || !width.is_power_of_two() || !(64..=2048).contains(&width) {
        return Err("a sky face must be square, a power of two, from 64 to 2048 pixels".into());
    }
    let full = width.ilog2() + 1;
    let mips = if flags & MIPMAPCOUNT != 0 {
        mips_field
    } else {
        1
    };
    if mips == 0 || mips > full {
        return Err("the DDS image has a bad mip count".into());
    }
    let image = Image {
        side: width,
        mips,
        block,
        fourcc,
    };
    if bytes.len() as u64 != HEADER as u64 + image.data_size() {
        return Err("the DDS image's size does not match its header".into());
    }
    Ok(image)
}

/// Check `input` as a replacement for the face `original` and write it again.
pub fn rebuild(input: &[u8], original: &[u8]) -> Check<Vec<u8>> {
    parse(original).map_err(|e| format!("Roblox's own file: {e}"))?;
    let image = parse(input)?;
    let mut flags = CAPS | HEIGHT | WIDTH | PIXELFORMAT | LINEARSIZE;
    let mut caps = CAPS_TEXTURE;
    if image.mips > 1 {
        flags |= MIPMAPCOUNT;
        caps |= CAPS_COMPLEX | CAPS_MIPMAP;
    }
    let top = u64::from(image.side).div_ceil(4).pow(2) * image.block;
    let mut out = Vec::with_capacity(input.len());
    out.extend_from_slice(b"DDS ");
    for value in [
        124, flags, image.side, image.side, top as u32, 0, image.mips,
    ] {
        out.extend_from_slice(&u32::to_le_bytes(value));
    }
    out.extend_from_slice(&[0; 44]);
    out.extend_from_slice(&u32::to_le_bytes(32));
    out.extend_from_slice(&u32::to_le_bytes(FOURCC));
    out.extend_from_slice(&image.fourcc);
    out.extend_from_slice(&[0; 20]);
    for value in [caps, 0, 0, 0, 0] {
        out.extend_from_slice(&u32::to_le_bytes(value));
    }
    debug_assert_eq!(out.len(), HEADER);
    out.extend_from_slice(&input[HEADER..]);
    parse(&out)?;
    Ok(out)
}

#[cfg(test)]
pub fn sample(side: u32, mips: u32, fourcc: &[u8; 4]) -> Vec<u8> {
    let block = if fourcc == b"DXT1" { 8 } else { 16 };
    let image = Image {
        side,
        mips,
        block,
        fourcc: *fourcc,
    };
    let mut out = vec![0; HEADER];
    out[..4].copy_from_slice(b"DDS ");
    out[4..8].copy_from_slice(&124u32.to_le_bytes());
    let flags = CAPS | HEIGHT | WIDTH | PIXELFORMAT | MIPMAPCOUNT;
    out[8..12].copy_from_slice(&flags.to_le_bytes());
    out[12..16].copy_from_slice(&side.to_le_bytes());
    out[16..20].copy_from_slice(&side.to_le_bytes());
    out[28..32].copy_from_slice(&mips.to_le_bytes());
    out[60..64].copy_from_slice(b"NVTT");
    out[76..80].copy_from_slice(&32u32.to_le_bytes());
    out[80..84].copy_from_slice(&FOURCC.to_le_bytes());
    out[84..88].copy_from_slice(fourcc);
    out.extend((0..image.data_size()).map(|i| (i * 7 % 251) as u8));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sky_face_is_written_again() {
        let original = sample(512, 10, b"DXT1");
        let input = sample(1024, 11, b"DXT5");
        let out = rebuild(&input, &original).unwrap();
        assert_eq!(out.len(), input.len());
        assert_eq!(&out[HEADER..], &input[HEADER..]);
        // The free header fields, where tools write their names, are zero.
        assert!(out[32..76].iter().all(|&b| b == 0));
        let no_mips = sample(256, 1, b"DXT1");
        assert!(rebuild(&no_mips, &original).is_ok());
    }

    #[test]
    fn bad_faces_are_refused() {
        let original = sample(512, 10, b"DXT1");
        let good = sample(512, 10, b"DXT1");

        let mut trailing = good.clone();
        trailing.extend_from_slice(b"\x7fELF\x02\x01\x01");
        assert!(rebuild(&trailing, &original).is_err());

        let mut short = good.clone();
        short.truncate(short.len() - 1);
        assert!(rebuild(&short, &original).is_err());
        assert!(rebuild(&good[..HEADER], &original).is_err());

        let mut cube = good.clone();
        cube[112..116].copy_from_slice(&0xfe00u32.to_le_bytes());
        assert!(rebuild(&cube, &original).is_err());

        let mut dx10 = good.clone();
        dx10[84..88].copy_from_slice(b"DX10");
        assert!(rebuild(&dx10, &original).is_err());

        let mut too_many_mips = good.clone();
        too_many_mips[28..32].copy_from_slice(&11u32.to_le_bytes());
        assert!(rebuild(&too_many_mips, &original).is_err());

        let mut zero_mips = good.clone();
        zero_mips[28..32].copy_from_slice(&0u32.to_le_bytes());
        assert!(rebuild(&zero_mips, &original).is_err());

        let mut not_square = good.clone();
        not_square[12..16].copy_from_slice(&256u32.to_le_bytes());
        assert!(rebuild(&not_square, &original).is_err());

        assert!(rebuild(&sample(4096, 1, b"DXT1"), &original).is_err());
    }
}
