//! Ogg Vorbis sounds (the cosmetic three: `ouch`, `oof`, `volume_slider`).
//! Ginrose reads every page and every header bit itself, then decodes all
//! the audio with lewton. The file is not written again.
//!
//! Rules from the Vorbis I specification (xiph.org/vorbis/doc/Vorbis_I_spec)
//! and RFC 3533, and these decoder bugs, all in the setup header:
//! CVE-2018-5146 and CVE-2018-5147 (libvorbis and Tremor, residue book
//! wider than its partition), CVE-2008-1419 and CVE-2026-8946 (codebook of
//! zero dimensions), CVE-2008-1420 and CVE-2008-1423 (size math overflow),
//! CVE-2019-13217 to CVE-2019-13223 (stb_vorbis: code lengths above 32,
//! repeated floor X values, coupling steps), CVE-2023-45675 to
//! CVE-2023-45682 and CVE-2023-47212 (stb_vorbis: comment lengths and
//! counts, 16 submaps).

type Check<T = ()> = Result<T, String>;

const MAX_COMMENTS: usize = 4 << 10;
const MAX_DIMENSIONS: u32 = 32;
const MAX_ENTRIES: u32 = 1 << 16;

/// CRC-32 as Ogg uses it: polynomial 0x04c11db7, not reflected, starting at 0.
fn crc(page: &[u8]) -> u32 {
    let mut crc = 0u32;
    for (i, &byte) in page.iter().enumerate() {
        let byte = if (22..26).contains(&i) { 0 } else { byte };
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04c1_1db7
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// A packet and whether it ended on the last segment of its page.
struct Packet {
    data: Vec<u8>,
    ends_page: bool,
}

/// Split the file into packets, checking each page.
fn pages(bytes: &[u8]) -> Check<Vec<Packet>> {
    let mut packets: Vec<Packet> = Vec::new();
    let mut open = false;
    let mut at = 0;
    let mut sequence = 0u32;
    let mut serial = None;
    let mut granule = 0i64;
    while at < bytes.len() {
        if bytes.len() - at < 27 || &bytes[at..at + 4] != b"OggS" || bytes[at + 4] != 0 {
            return Err("the Ogg file has bytes outside a page".into());
        }
        let flags = bytes[at + 5];
        let page_granule = i64::from_le_bytes(bytes[at + 6..at + 14].try_into().unwrap());
        let page_serial = u32::from_le_bytes(bytes[at + 14..at + 18].try_into().unwrap());
        let page_sequence = u32::from_le_bytes(bytes[at + 18..at + 22].try_into().unwrap());
        let stored = u32::from_le_bytes(bytes[at + 22..at + 26].try_into().unwrap());
        let segments = bytes[at + 26] as usize;
        let table = at + 27;
        if bytes.len() < table + segments {
            return Err("the Ogg file ends inside a page".into());
        }
        let lacing = &bytes[table..table + segments];
        let body: usize = lacing.iter().map(|&l| l as usize).sum();
        let end = table + segments + body;
        if bytes.len() < end {
            return Err("the Ogg file ends inside a page".into());
        }
        if crc(&bytes[at..end]) != stored {
            return Err("an Ogg page has a bad CRC".into());
        }
        let first = at == 0;
        let last = end == bytes.len();
        if flags & !7 != 0
            || (flags & 2 != 0) != first
            || (flags & 4 != 0) != last
            || (flags & 1 != 0) != open
        {
            return Err("the Ogg page flags are bad (one stream, start and end only once)".into());
        }
        if *serial.get_or_insert(page_serial) != page_serial {
            return Err("the Ogg file has more than one stream".into());
        }
        if page_sequence != sequence {
            return Err("the Ogg pages are out of order".into());
        }
        sequence += 1;
        if page_granule != -1 {
            if page_granule < granule {
                return Err("the Ogg page positions go back".into());
            }
            granule = page_granule;
        }
        if segments == 0 {
            return Err("an Ogg page is empty".into());
        }
        let mut offset = table + segments;
        for (i, &size) in lacing.iter().enumerate() {
            if !open {
                packets.push(Packet {
                    data: Vec::new(),
                    ends_page: false,
                });
            }
            let packet = packets.last_mut().unwrap();
            packet
                .data
                .extend_from_slice(&bytes[offset..offset + size as usize]);
            offset += size as usize;
            open = size == 255;
            packet.ends_page = !open && i + 1 == segments;
        }
        at = end;
    }
    if open {
        return Err("the Ogg file ends inside a packet".into());
    }
    Ok(packets)
}

/// Bits read least significant first, as Vorbis packs them.
struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn read(&mut self, count: u32) -> Check<u32> {
        let mut value = 0u32;
        for i in 0..count {
            let byte = *self
                .bytes
                .get(self.at / 8)
                .ok_or("a Vorbis header ends too early")?;
            value |= u32::from((byte >> (self.at % 8)) & 1) << i;
            self.at += 1;
        }
        Ok(value)
    }

    /// The header must end here: the rest of the byte zero, no bytes after.
    fn end(&mut self) -> Check {
        while !self.at.is_multiple_of(8) {
            if self.read(1)? != 0 {
                return Err("a Vorbis header has stray bits at its end".into());
            }
        }
        if self.at / 8 != self.bytes.len() {
            return Err("a Vorbis header has bytes after its end".into());
        }
        Ok(())
    }
}

fn ilog(x: u32) -> u32 {
    32 - x.leading_zeros()
}

/// The greatest r with r^dim ≤ entries.
fn lookup1_values(entries: u32, dimensions: u32) -> u32 {
    let fits = |r: u64| {
        let mut product = 1u64;
        for _ in 0..dimensions {
            product = product.saturating_mul(r);
        }
        product <= u64::from(entries)
    };
    let mut r = 0;
    while fits(u64::from(r) + 1) {
        r += 1;
    }
    r
}

struct Book {
    dimensions: u32,
    entries: u32,
    lookup: bool,
}

fn codebook(bits: &mut Bits) -> Check<Book> {
    if bits.read(24)? != 0x56_4342 {
        return Err("a Vorbis codebook has a bad sync pattern".into());
    }
    let dimensions = bits.read(16)?;
    let entries = bits.read(24)?;
    if dimensions == 0 || dimensions > MAX_DIMENSIONS || entries == 0 || entries > MAX_ENTRIES {
        return Err("a Vorbis codebook has a bad size".into());
    }
    if bits.read(1)? == 1 {
        // Ordered: runs of entries, each one bit longer.
        let mut entry = 0;
        let mut length = bits.read(5)? + 1;
        while entry < entries {
            let run = bits.read(ilog(entries - entry))?;
            if entry + run > entries || (run > 0 && length > 32) {
                return Err("a Vorbis codebook has bad code lengths".into());
            }
            entry += run;
            length += 1;
        }
    } else {
        let sparse = bits.read(1)? == 1;
        for _ in 0..entries {
            if !sparse || bits.read(1)? == 1 {
                bits.read(5)?;
            }
        }
    }
    let lookup = bits.read(4)?;
    match lookup {
        0 => {}
        1 | 2 => {
            bits.read(32)?;
            bits.read(32)?;
            let value_bits = bits.read(4)? + 1;
            bits.read(1)?;
            let values = if lookup == 1 {
                lookup1_values(entries, dimensions)
            } else {
                entries * dimensions
            };
            if values == 0 {
                return Err("a Vorbis codebook has no values".into());
            }
            for _ in 0..values {
                bits.read(value_bits)?;
            }
        }
        _ => return Err("a Vorbis codebook has a bad lookup type".into()),
    }
    Ok(Book {
        dimensions,
        entries,
        lookup: lookup != 0,
    })
}

fn book_number(bits: &mut Bits, books: &[Book]) -> Check<usize> {
    let number = bits.read(8)? as usize;
    if number >= books.len() {
        return Err("a Vorbis header names a codebook that does not exist".into());
    }
    Ok(number)
}

fn floor1(bits: &mut Bits, books: &[Book]) -> Check {
    let partitions = bits.read(5)?;
    let mut classes = Vec::new();
    for _ in 0..partitions {
        classes.push(bits.read(4)?);
    }
    let class_count = classes.iter().max().map_or(0, |m| m + 1);
    let mut dimensions = Vec::new();
    for _ in 0..class_count {
        dimensions.push(bits.read(3)? + 1);
        let subclasses = bits.read(2)?;
        if subclasses > 0 {
            book_number(bits, books)?;
        }
        for _ in 0..1 << subclasses {
            let book = bits.read(8)?;
            if book as usize > books.len() {
                return Err("a Vorbis floor names a codebook that does not exist".into());
            }
        }
    }
    bits.read(2)?;
    let range_bits = bits.read(4)?;
    let mut x = vec![0, 1 << range_bits];
    for class in classes {
        for _ in 0..dimensions[class as usize] {
            x.push(bits.read(range_bits)?);
        }
    }
    if x.len() > 65 {
        return Err("a Vorbis floor has too many points".into());
    }
    let mut sorted = x.clone();
    sorted.sort_unstable();
    sorted.dedup();
    if sorted.len() != x.len() {
        return Err("a Vorbis floor repeats a point".into());
    }
    Ok(())
}

fn residue(bits: &mut Bits, books: &[Book], kind: u32, limit: u32) -> Check {
    let begin = bits.read(24)?;
    let end = bits.read(24)?;
    let partition = bits.read(24)? + 1;
    let classifications = bits.read(6)? + 1;
    let classbook = &books[book_number(bits, books)?];
    if begin > end || end > limit || partition > limit {
        return Err("a Vorbis residue has a bad range".into());
    }
    let mut product = 1u64;
    for _ in 0..classbook.dimensions {
        product = product.saturating_mul(u64::from(classifications));
    }
    if product > u64::from(classbook.entries) {
        return Err("a Vorbis residue's class book is too small".into());
    }
    let mut cascades = Vec::new();
    for _ in 0..classifications {
        let low = bits.read(3)?;
        let high = if bits.read(1)? == 1 { bits.read(5)? } else { 0 };
        cascades.push(high * 8 + low);
    }
    for cascade in cascades {
        for pass in 0..8 {
            if cascade & (1 << pass) != 0 {
                let book = &books[book_number(bits, books)?];
                if !book.lookup {
                    return Err("a Vorbis residue uses a codebook with no values".into());
                }
                // CVE-2018-5146: a book wider than, or not dividing, the
                // partition writes past it.
                if partition % book.dimensions != 0 || (kind == 0 && book.dimensions > partition) {
                    return Err("a Vorbis residue book does not fit its partition".into());
                }
            }
        }
    }
    Ok(())
}

fn mapping(bits: &mut Bits, channels: u32, floors: u32, residues: u32) -> Check {
    let submaps = if bits.read(1)? == 1 {
        bits.read(4)? + 1
    } else {
        1
    };
    if submaps > 15 {
        return Err("a Vorbis mapping has too many submaps".into());
    }
    if bits.read(1)? == 1 {
        let steps = bits.read(8)? + 1;
        if steps > channels {
            return Err("a Vorbis mapping couples more channels than there are".into());
        }
        let width = ilog(channels - 1);
        for _ in 0..steps {
            let (magnitude, angle) = (bits.read(width)?, bits.read(width)?);
            if magnitude == angle || magnitude >= channels || angle >= channels {
                return Err("a Vorbis mapping couples bad channels".into());
            }
        }
    }
    if bits.read(2)? != 0 {
        return Err("a Vorbis mapping sets reserved bits".into());
    }
    if submaps > 1 {
        for _ in 0..channels {
            if bits.read(4)? >= submaps {
                return Err("a Vorbis mapping names a bad submap".into());
            }
        }
    }
    for _ in 0..submaps {
        bits.read(8)?;
        if bits.read(8)? >= floors || bits.read(8)? >= residues {
            return Err("a Vorbis mapping names a floor or residue that does not exist".into());
        }
    }
    Ok(())
}

/// The identification header: channels and the long block size (log2).
fn identification(packet: &[u8]) -> Check<(u32, u32)> {
    if packet.len() != 30 || !packet.starts_with(b"\x01vorbis") {
        return Err("the Vorbis identification header is bad".into());
    }
    let version = u32::from_le_bytes(packet[7..11].try_into().unwrap());
    let channels = u32::from(packet[11]);
    let rate = u32::from_le_bytes(packet[12..16].try_into().unwrap());
    let (short, long) = (u32::from(packet[28] & 15), u32::from(packet[28] >> 4));
    if version != 0 || !(1..=2).contains(&channels) || !(8000..=96000).contains(&rate) {
        return Err("the sound must be Vorbis, 1 or 2 channels, 8 to 96 kHz".into());
    }
    if !(6..=13).contains(&short) || !(6..=13).contains(&long) || short > long || packet[29] != 1 {
        return Err("the Vorbis block sizes are bad".into());
    }
    Ok((channels, long))
}

fn comments(packet: &[u8]) -> Check {
    if !packet.starts_with(b"\x03vorbis") || packet.len() > MAX_COMMENTS + 64 {
        return Err("the Vorbis comment header is bad or too large".into());
    }
    let mut at = 7;
    let mut take = |count: usize| -> Check<&[u8]> {
        let part = packet
            .get(at..at + count)
            .ok_or("the Vorbis comment header is cut short")?;
        at += count;
        Ok(part)
    };
    let length = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap()) as usize;
    let vendor = take(4).map(length)?;
    let vendor = take(vendor)?;
    std::str::from_utf8(vendor).map_err(|_| "the Vorbis vendor is not UTF-8")?;
    super::suspicious::text(vendor)?;
    let count = take(4).map(length)?;
    if count > MAX_COMMENTS / 4 {
        return Err("the Vorbis comment header has too many comments".into());
    }
    for _ in 0..count {
        let size = take(4).map(length)?;
        let comment = take(size)?;
        let text = std::str::from_utf8(comment).map_err(|_| "a Vorbis comment is not UTF-8")?;
        let name = text.split_once('=').map(|(name, _)| name);
        if !name.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| (0x20..=0x7d).contains(&b))) {
            return Err("a Vorbis comment is not NAME=value".into());
        }
        super::suspicious::text(comment)?;
    }
    if take(1)? != [1] || at != packet.len() {
        return Err("the Vorbis comment header has a bad end".into());
    }
    Ok(())
}

fn setup(packet: &[u8], channels: u32, long: u32) -> Check {
    if !packet.starts_with(b"\x05vorbis") {
        return Err("the Vorbis setup header is bad".into());
    }
    let bits = &mut Bits {
        bytes: packet,
        at: 7 * 8,
    };
    let mut books = Vec::new();
    for _ in 0..bits.read(8)? + 1 {
        books.push(codebook(bits)?);
    }
    for _ in 0..bits.read(6)? + 1 {
        if bits.read(16)? != 0 {
            return Err("the Vorbis setup header has a bad time value".into());
        }
    }
    let floors = bits.read(6)? + 1;
    for _ in 0..floors {
        // Floor 0 is legal but no encoder has written it since 2000.
        if bits.read(16)? != 1 {
            return Err("the Vorbis setup header has an old or unknown floor type".into());
        }
        floor1(bits, &books)?;
    }
    let residues = bits.read(6)? + 1;
    for _ in 0..residues {
        let kind = bits.read(16)?;
        if kind > 2 {
            return Err("the Vorbis setup header has an unknown residue type".into());
        }
        let limit = (1 << long) / 2 * if kind == 2 { channels } else { 1 };
        residue(bits, &books, kind, limit)?;
    }
    let mappings = bits.read(6)? + 1;
    for _ in 0..mappings {
        if bits.read(16)? != 0 {
            return Err("the Vorbis setup header has an unknown mapping type".into());
        }
        mapping(bits, channels, floors, residues)?;
    }
    for _ in 0..bits.read(6)? + 1 {
        bits.read(1)?;
        if bits.read(16)? != 0 || bits.read(16)? != 0 || bits.read(8)? >= mappings {
            return Err("the Vorbis setup header has a bad mode".into());
        }
    }
    if bits.read(1)? != 1 {
        return Err("the Vorbis setup header has a bad end".into());
    }
    bits.end()
}

/// Sample count, peak and mean square of the decoded sound.
struct Level {
    samples: u64,
    peak: f64,
    mean_square: f64,
}

fn read(bytes: &[u8]) -> Check<Level> {
    let packets = pages(bytes)?;
    if packets.len() < 4 {
        return Err("the Ogg file has no sound".into());
    }
    if !packets[0].ends_page || !packets[2].ends_page {
        return Err("the Vorbis headers are not on their own pages".into());
    }
    let (channels, long) = identification(&packets[0].data)?;
    comments(&packets[1].data)?;
    setup(&packets[2].data, channels, long)?;
    let bad = |e: &dyn std::fmt::Debug| format!("bad Vorbis: {e:?}");
    let ident = lewton::header::read_header_ident(&packets[0].data).map_err(|e| bad(&e))?;
    let setup = lewton::header::read_header_setup(
        &packets[2].data,
        ident.audio_channels,
        (ident.blocksize_0, ident.blocksize_1),
    )
    .map_err(|e| bad(&e))?;
    let mut previous = lewton::audio::PreviousWindowRight::new();
    let mut level = Level {
        samples: 0,
        peak: 0.0,
        mean_square: 0.0,
    };
    let mut sum = 0.0;
    for packet in &packets[3..] {
        if packet.data.first().is_none_or(|b| b & 1 != 0) {
            return Err("the Vorbis sound has a packet that is not audio".into());
        }
        let decoded = lewton::audio::read_audio_packet(&ident, &setup, &packet.data, &mut previous)
            .map_err(|e| bad(&e))?;
        for channel in &decoded {
            for &sample in channel {
                let value = f64::from(sample) / 32768.0;
                level.peak = level.peak.max(value.abs());
                sum += value * value;
            }
        }
        level.samples += decoded.first().map_or(0, |c| c.len() as u64);
        if level.samples > 96_000 * 60 {
            return Err("the sound is longer than a minute".into());
        }
    }
    let total = level.samples * u64::from(channels);
    level.mean_square = if total == 0 { 0.0 } else { sum / total as f64 };
    Ok(level)
}

/// Check `input` as a replacement for the sound `original`: no longer than
/// twice it, and no louder than it by more than 3 dB, so that a replaced
/// sound cannot be made to stand out in a game.
pub fn check(input: &[u8], original: &[u8]) -> Check {
    let theirs = read(original).map_err(|e| format!("Roblox's own file: {e}"))?;
    let ours = read(input)?;
    if ours.samples == 0 {
        return Err("the sound is empty".into());
    }
    if ours.samples > theirs.samples * 2 + 48_000 {
        return Err("the sound is more than twice as long as Roblox's".into());
    }
    let three_db = 10f64.powf(3.0 / 20.0);
    if ours.peak > (theirs.peak * three_db).min(1.0) + 1e-9
        || ours.mean_square > theirs.mean_square * three_db * three_db
    {
        return Err("the sound is more than 3 dB louder than Roblox's".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roblox(name: &str) -> Option<Vec<u8>> {
        let build = crate::roblox::installed()?;
        std::fs::read(
            build
                .app()
                .join("Contents/Resources/content/sounds")
                .join(name),
        )
        .ok()
    }

    #[test]
    fn roblox_s_own_sounds_pass() {
        for name in [
            "ouch.ogg",
            "oof.ogg",
            "volume_slider.ogg",
            "action_falling.ogg",
        ] {
            let Some(bytes) = roblox(name) else {
                return;
            };
            if let Err(e) = check(&bytes, &bytes) {
                panic!("{name}: {e}");
            }
        }
    }

    #[test]
    fn bad_sounds_are_refused() {
        let Some(oof) = roblox("oof.ogg") else {
            return;
        };
        let mut trailing = oof.clone();
        trailing.extend_from_slice(b"junk");
        assert!(check(&trailing, &oof).is_err());

        let mut bad_crc = oof.clone();
        let n = bad_crc.len();
        bad_crc[n - 10] ^= 1;
        assert!(check(&bad_crc, &oof).is_err());

        // A second stream after the first.
        let mut two = oof.clone();
        two.extend_from_slice(&oof);
        assert!(check(&two, &oof).is_err());

        // A sound with louder content than Roblox's.
        let ouch = roblox("ouch.ogg").unwrap();
        let quiet = roblox("volume_slider.ogg").unwrap();
        let (a, b) = (read(&ouch).unwrap(), read(&quiet).unwrap());
        if a.mean_square > b.mean_square * 2.0 {
            assert!(check(&ouch, &quiet).is_err());
        }
    }

    #[test]
    fn comment_counts_and_scripts_are_refused() {
        let mut packet = b"\x03vorbis".to_vec();
        packet.extend_from_slice(&4u32.to_le_bytes());
        packet.extend_from_slice(b"test");
        packet.extend_from_slice(&u32::MAX.to_le_bytes());
        packet.push(1);
        assert!(comments(&packet).is_err());

        let mut script = b"\x03vorbis".to_vec();
        script.extend_from_slice(&0u32.to_le_bytes());
        script.extend_from_slice(&1u32.to_le_bytes());
        let text = b"TITLE=loadstring(x)()";
        script.extend_from_slice(&(text.len() as u32).to_le_bytes());
        script.extend_from_slice(text);
        script.push(1);
        assert!(comments(&script).is_err());
    }
}
