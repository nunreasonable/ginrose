//! TrueType and CFF OpenType fonts. Ginrose checks the table directory, the
//! outline tables, every hinting program and every CFF charstring, draws
//! every glyph with and without hinting, and writes the font again with only
//! the tables a text font needs and a short `name` table.
//!
//! Sources: the OpenType specification (learn.microsoft.com/typography,
//! otff, head, maxp, loca, glyf, tt_instructions), Adobe TN 5177 (Type 2
//! charstrings), the OTS design (github.com/khaledhosny/ots), and:
//! CVE-2025-27363 (FreeType, variable composite glyphs), CVE-2020-15999
//! (FreeType, PNG bitmaps), CVE-2022-27404 (FreeType, table directory),
//! CVE-2023-41990 (Apple ADJUST, undefined opcodes 0x8F and 0x90),
//! CVE-2011-3402 (win32k TrueType), CVE-2015-0093 (ATMFD `blend`),
//! CVE-2015-0074 (unbounded charstrings), CVE-2025-23022 (FreeType flex).

use skrifa::outline::{DrawSettings, Engine, HintingInstance, HintingOptions, OutlinePen};
use skrifa::raw::{FontRef, TableProvider};
use skrifa::{GlyphId, MetadataProvider};

type Check<T = ()> = Result<T, String>;

/// Tables a text font may keep.
const KEEP: &[&[u8; 4]] = &[
    b"BASE", b"CFF ", b"GDEF", b"GPOS", b"GSUB", b"LTSH", b"OS/2", b"VDMX", b"VORG", b"cmap",
    b"cvt ", b"fpgm", b"gasp", b"glyf", b"hdmx", b"head", b"hhea", b"hmtx", b"kern", b"loca",
    b"maxp", b"name", b"post", b"prep", b"vhea", b"vmtx",
];

/// Tables that refuse the font: variations, bitmaps, SVG, colour layers and
/// other shaping engines.
const REFUSE: &[(&[u8; 4], &str)] = &[
    (b"fvar", "a variable font"),
    (b"gvar", "a variable font"),
    (b"avar", "a variable font"),
    (b"cvar", "a variable font"),
    (b"HVAR", "a variable font"),
    (b"VVAR", "a variable font"),
    (b"MVAR", "a variable font"),
    (b"CFF2", "a variable font"),
    (b"EBDT", "a bitmap font"),
    (b"EBLC", "a bitmap font"),
    (b"EBSC", "a bitmap font"),
    (b"CBDT", "a bitmap font"),
    (b"CBLC", "a bitmap font"),
    (b"sbix", "a bitmap font"),
    (b"bdat", "a bitmap font"),
    (b"bloc", "a bitmap font"),
    (b"SVG ", "an SVG font"),
    (b"COLR", "a colour font"),
    (b"CPAL", "a colour font"),
    (b"Silf", "a Graphite font"),
    (b"Glat", "a Graphite font"),
    (b"Gloc", "a Graphite font"),
    (b"morx", "an AAT font"),
    (b"mort", "an AAT font"),
    (b"kerx", "an AAT font"),
];

const MAX_PROGRAM: usize = 64 << 10;

fn be16(bytes: &[u8], at: usize) -> Check<u16> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or_else(|| "a font table is cut short".into())
}

fn be32(bytes: &[u8], at: usize) -> Check<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
        .ok_or_else(|| "a font table is cut short".into())
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0u32, |sum, word| {
        let mut padded = [0; 4];
        padded[..word.len()].copy_from_slice(word);
        sum.wrapping_add(u32::from_be_bytes(padded))
    })
}

struct Table<'a> {
    tag: [u8; 4],
    data: &'a [u8],
}

/// Read the table directory: sorted, unique, aligned, inside the file, not
/// overlapping, with good checksums and nothing between the tables but
/// zero padding.
fn directory(bytes: &[u8]) -> Check<Vec<Table<'_>>> {
    let version = be32(bytes, 0)?;
    if version != 0x0001_0000 && version != u32::from_be_bytes(*b"OTTO") {
        return Err("only TrueType and OpenType (CFF) fonts are allowed".into());
    }
    let count = be16(bytes, 4)? as usize;
    if count == 0 || count > 64 {
        return Err("the font has a bad table count".into());
    }
    let power = 1usize << count.ilog2();
    if be16(bytes, 6)? as usize != power * 16
        || be16(bytes, 8)? as usize != count.ilog2() as usize
        || be16(bytes, 10)? as usize != (count - power) * 16
    {
        return Err("the font's table directory header is bad".into());
    }
    let mut tables: Vec<Table> = Vec::new();
    let mut covered = vec![(0, 12 + 16 * count)];
    for i in 0..count {
        let record = 12 + 16 * i;
        let tag: [u8; 4] = bytes
            .get(record..record + 4)
            .ok_or("the font's table directory is cut short")?
            .try_into()
            .unwrap();
        let sum = be32(bytes, record + 4)?;
        let offset = be32(bytes, record + 8)? as usize;
        let length = be32(bytes, record + 12)? as usize;
        if !tag.iter().all(|b| (0x20..=0x7e).contains(b)) {
            return Err("the font has a bad table name".into());
        }
        if tables.last().is_some_and(|t| t.tag >= tag) {
            return Err("the font's tables are not sorted or are repeated".into());
        }
        if !offset.is_multiple_of(4)
            || offset
                .checked_add(length)
                .is_none_or(|end| end > bytes.len())
        {
            return Err("a font table is outside the file".into());
        }
        let data = &bytes[offset..offset + length];
        let sum_now = if &tag == b"head" && length >= 12 {
            let mut head = data.to_vec();
            head[8..12].fill(0);
            checksum(&head)
        } else {
            checksum(data)
        };
        if sum_now != sum {
            return Err(format!(
                "the font's {} table has a bad checksum",
                String::from_utf8_lossy(&tag)
            ));
        }
        covered.push((offset, offset + length));
        tables.push(Table { tag, data });
    }
    covered.sort_unstable();
    let mut end = 0;
    for (start, stop) in covered {
        if start < end {
            return Err("two font tables overlap".into());
        }
        if start - end > 3 || bytes[end..start].iter().any(|&b| b != 0) {
            return Err("the font has bytes outside its tables".into());
        }
        end = stop;
    }
    if bytes.len() - end > 3 || bytes[end..].iter().any(|&b| b != 0) {
        return Err("the font has bytes after its last table".into());
    }
    Ok(tables)
}

/// Walk a TrueType program: every byte must be an instruction or its push
/// data. IDEF (which defines new opcodes), DEBUG, the variation opcodes and
/// every undefined opcode refuse it.
fn program(code: &[u8]) -> Check {
    if code.len() > MAX_PROGRAM {
        return Err("a font hinting program is too long".into());
    }
    let mut at = 0;
    while at < code.len() {
        let op = code[at];
        let size = match op {
            0x40 => {
                2 + *code
                    .get(at + 1)
                    .ok_or("a font program ends inside a push")? as usize
            }
            0x41 => {
                2 + 2 * *code
                    .get(at + 1)
                    .ok_or("a font program ends inside a push")? as usize
            }
            0xb0..=0xb7 => 2 + (op & 7) as usize,
            0xb8..=0xbf => 3 + 2 * (op & 7) as usize,
            0x00..=0x27 | 0x29..=0x4e | 0x50..=0x7a | 0x7c..=0x7e => 1,
            0x80..=0x82 | 0x85..=0x88 | 0x8a..=0x8e | 0xc0..=0xff => 1,
            _ => {
                return Err(format!(
                    "a font hinting program has the opcode 0x{op:02X}, which is not allowed"
                ));
            }
        };
        at += size;
    }
    if at != code.len() {
        return Err("a font program ends inside a push".into());
    }
    Ok(())
}

fn find<'a>(tables: &'a [Table], tag: &[u8; 4]) -> Option<&'a [u8]> {
    tables.iter().find(|t| &t.tag == tag).map(|t| t.data)
}

/// Check the glyf table glyph by glyph.
fn glyphs(tables: &[Table], count: u16) -> Check {
    let head = find(tables, b"head").unwrap();
    let loca = find(tables, b"loca").ok_or("the font has glyf but no loca")?;
    let glyf = find(tables, b"glyf").ok_or("the font has loca but no glyf")?;
    let long = match be16(head, 50)? {
        0 => false,
        1 => true,
        _ => return Err("the font's head has a bad loca format".into()),
    };
    let entries = count as usize + 1;
    if loca.len() != entries * if long { 4 } else { 2 } {
        return Err("the font's loca has the wrong size".into());
    }
    let offset = |i: usize| -> Check<usize> {
        Ok(if long {
            be32(loca, i * 4)? as usize
        } else {
            be16(loca, i * 2)? as usize * 2
        })
    };
    let mut components: Vec<Vec<u16>> = vec![Vec::new(); count as usize];
    for (gid, parts) in components.iter_mut().enumerate() {
        let (start, end) = (offset(gid)?, offset(gid + 1)?);
        if start > end || end > glyf.len() {
            return Err("the font's loca is not in order".into());
        }
        if start == end {
            continue;
        }
        let glyph = &glyf[start..end];
        let contours = be16(glyph, 0)? as i16;
        let mut at = 10;
        if contours >= 0 {
            let mut last: Option<u16> = None;
            for _ in 0..contours {
                let point = be16(glyph, at)?;
                if last.is_some_and(|l| point <= l) {
                    return Err("a font glyph has contours out of order".into());
                }
                last = Some(point);
                at += 2;
            }
            let points = last.map_or(0, |l| l as usize + 1);
            let length = be16(glyph, at)? as usize;
            at += 2;
            program(
                glyph
                    .get(at..at + length)
                    .ok_or("a font glyph is cut short")?,
            )?;
            at += length;
            let (mut flags, mut coordinates) = (0, 0);
            while flags < points {
                let flag = *glyph.get(at).ok_or("a font glyph is cut short")?;
                at += 1;
                if flag & 0x80 != 0 {
                    return Err("a font glyph sets a reserved flag".into());
                }
                let mut repeat = 1;
                if flag & 0x08 != 0 {
                    repeat += *glyph.get(at).ok_or("a font glyph is cut short")? as usize;
                    at += 1;
                }
                if flags + repeat > points {
                    return Err("a font glyph repeats a flag too far".into());
                }
                let x = if flag & 0x02 != 0 {
                    1
                } else if flag & 0x10 != 0 {
                    0
                } else {
                    2
                };
                let y = if flag & 0x04 != 0 {
                    1
                } else if flag & 0x20 != 0 {
                    0
                } else {
                    2
                };
                coordinates += repeat * (x + y);
                flags += repeat;
            }
            at += coordinates;
        } else {
            let mut instructions = false;
            loop {
                let flags = be16(glyph, at)?;
                let component = be16(glyph, at + 2)?;
                // Bit 4 is reserved too, but old tools set it and every
                // renderer ignores it.
                if flags & 0xe000 != 0 || component >= count {
                    return Err("a font glyph has a bad component".into());
                }
                let scales = [0x0008, 0x0040, 0x0080]
                    .iter()
                    .filter(|&&f| flags & f != 0)
                    .count();
                if scales > 1 {
                    return Err("a font glyph has a bad component".into());
                }
                parts.push(component);
                at += 4 + if flags & 1 != 0 { 4 } else { 2 };
                at += match () {
                    _ if flags & 0x0008 != 0 => 2,
                    _ if flags & 0x0040 != 0 => 4,
                    _ if flags & 0x0080 != 0 => 8,
                    _ => 0,
                };
                instructions |= flags & 0x0100 != 0;
                if flags & 0x0020 == 0 {
                    break;
                }
            }
            if instructions {
                let length = be16(glyph, at)? as usize;
                at += 2;
                program(
                    glyph
                        .get(at..at + length)
                        .ok_or("a font glyph is cut short")?,
                )?;
                at += length;
            }
        }
        if at > glyph.len() || glyph.len() - at > 3 || glyph[at..].iter().any(|&b| b != 0) {
            return Err("a font glyph has bytes outside its outline".into());
        }
    }
    // Components must not loop, nor nest deeper than 16.
    fn depth(gid: u16, components: &[Vec<u16>], level: usize) -> Check {
        if level > 16 {
            return Err("a font glyph's components loop or nest too deep".into());
        }
        for &c in &components[gid as usize] {
            depth(c, components, level + 1)?;
        }
        Ok(())
    }
    for gid in 0..count {
        if !components[gid as usize].is_empty() {
            depth(gid, &components, 0)?;
        }
    }
    Ok(())
}

/// The state of one CFF glyph's run.
struct Charstring<'a> {
    globals: &'a skrifa::raw::ps::cff::index::Index<'a>,
    locals: &'a skrifa::raw::ps::cff::index::Index<'a>,
    stack: Vec<f64>,
    stems: usize,
    calls: Vec<(bool, usize)>,
    steps: usize,
    ended: bool,
}

impl Charstring<'_> {
    /// Run `code`; returns at `return` or `endchar`. Only path, hint and
    /// call operators are allowed: no arithmetic, no storage, no `random`,
    /// no `blend`, so every operand is a number written in the font.
    fn run(&mut self, code: &[u8]) -> Check {
        if code.len() > 65535 {
            return Err("a font charstring is too long".into());
        }
        let mut at = 0;
        while at < code.len() {
            self.steps += 1;
            if self.steps > 200_000 {
                return Err("a font charstring runs too long".into());
            }
            let op = code[at];
            at += 1;
            let number = |len: usize| {
                code.get(at..at + len)
                    .ok_or("a font charstring is cut short")
            };
            match op {
                32..=246 => self.stack.push(f64::from(op) - 139.0),
                247..=250 => {
                    let b = number(1)?[0];
                    self.stack
                        .push((f64::from(op) - 247.0) * 256.0 + f64::from(b) + 108.0);
                    at += 1;
                }
                251..=254 => {
                    let b = number(1)?[0];
                    self.stack
                        .push(-(f64::from(op) - 251.0) * 256.0 - f64::from(b) - 108.0);
                    at += 1;
                }
                28 => {
                    let b = number(2)?;
                    self.stack.push(f64::from(i16::from_be_bytes([b[0], b[1]])));
                    at += 2;
                }
                255 => {
                    let b = number(4)?;
                    self.stack
                        .push(f64::from(i32::from_be_bytes(b.try_into().unwrap())) / 65536.0);
                    at += 4;
                }
                1 | 3 | 18 | 23 => {
                    self.stems += self.stack.len() / 2;
                    self.stack.clear();
                }
                19 | 20 => {
                    self.stems += self.stack.len() / 2;
                    self.stack.clear();
                    at += self.stems.div_ceil(8);
                    if at > code.len() {
                        return Err("a font charstring's hint mask is cut short".into());
                    }
                }
                4..=8 | 21 | 22 | 24..=27 | 30 | 31 => self.stack.clear(),
                12 => {
                    let escape = number(1)?[0];
                    at += 1;
                    if !(34..=37).contains(&escape) {
                        return Err(format!(
                            "a font charstring uses the operator 12 {escape}, which is not allowed"
                        ));
                    }
                    self.stack.clear();
                }
                10 | 29 => {
                    let global = op == 29;
                    let index = self
                        .stack
                        .pop()
                        .ok_or("a font charstring calls with no number")?;
                    let subrs = if global { self.globals } else { self.locals };
                    let index = index + f64::from(subrs.subr_bias());
                    if index.fract() != 0.0 || index < 0.0 || index >= f64::from(subrs.count()) {
                        return Err("a font charstring calls a routine that does not exist".into());
                    }
                    let index = index as usize;
                    if self.calls.len() >= 10 || self.calls.contains(&(global, index)) {
                        return Err("a font charstring's calls nest too deep or loop".into());
                    }
                    let body = subrs.get(index).ok_or("a font routine is missing")?;
                    self.calls.push((global, index));
                    self.run(body)?;
                    self.calls.pop();
                    if self.ended {
                        return Ok(());
                    }
                }
                11 => {
                    if self.calls.is_empty() {
                        return Err("a font charstring returns from outside a routine".into());
                    }
                    return Ok(());
                }
                14 => {
                    self.ended = true;
                    return Ok(());
                }
                _ => {
                    return Err(format!(
                        "a font charstring uses the operator {op}, which is not allowed"
                    ));
                }
            }
            if self.stack.len() > 48 || self.stems > 96 {
                return Err("a font charstring uses too much stack or too many hints".into());
            }
        }
        if self.calls.is_empty() {
            Err("a font charstring has no end".into())
        } else {
            Err("a font routine has no return".into())
        }
    }
}

fn charstrings(cff: &[u8], count: u16) -> Check {
    use skrifa::raw::ps::cff::CffFontRef;
    let font = CffFontRef::new_cff(cff, 0, None).map_err(|e| format!("bad CFF table: {e:?}"))?;
    if font.charstrings().count() != u32::from(count) {
        return Err("the CFF table and maxp have a different glyph count".into());
    }
    for gid in 0..u32::from(count) {
        let gid = GlyphId::new(gid);
        let index = font
            .subfont_index(gid)
            .ok_or("a CFF glyph has no subfont")?;
        let subfont = font
            .subfont(index, &[])
            .map_err(|e| format!("bad CFF table: {e:?}"))?;
        let locals = match subfont.subrs_offset() as usize {
            0 => skrifa::raw::ps::cff::index::Index::Empty,
            at => {
                let data = cff.get(at..).ok_or("bad CFF table: routines outside it")?;
                skrifa::raw::ps::cff::index::Index::new(data, false)
                    .map_err(|e| format!("bad CFF table: {e:?}"))?
            }
        };
        let code = font
            .charstrings()
            .get(gid.to_u32() as usize)
            .ok_or("a CFF glyph is missing")?;
        let mut run = Charstring {
            globals: font.global_subrs(),
            locals: &locals,
            stack: Vec::new(),
            stems: 0,
            calls: Vec::new(),
            steps: 0,
            ended: false,
        };
        run.run(code)?;
    }
    Ok(())
}

struct Count(usize);

impl OutlinePen for Count {
    fn move_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }
    fn line_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }
    fn close(&mut self) {}
}

/// Draw every glyph, plain and hinted, and read every character mapping.
fn draw(bytes: &[u8]) -> Check {
    use skrifa::instance::{LocationRef, Size};
    let bad = |e: &dyn std::fmt::Debug| format!("the font cannot be drawn: {e:?}");
    let font = FontRef::new(bytes).map_err(|e| bad(&e))?;
    for table in [
        font.head().map(|_| ()),
        font.hhea().map(|_| ()),
        font.maxp().map(|_| ()),
    ] {
        table.map_err(|e| bad(&e))?;
    }
    font.hmtx().map_err(|e| bad(&e))?;
    let count = font.charmap().mappings().count();
    if count == 0 {
        return Err("the font maps no characters".into());
    }
    let outlines = font.outline_glyphs();
    let options = HintingOptions {
        engine: Engine::Interpreter,
        ..HintingOptions::default()
    };
    let hinting = HintingInstance::new(&outlines, Size::new(16.0), LocationRef::default(), options)
        .map_err(|e| bad(&e))?;
    let glyphs = font.maxp().map_err(|e| bad(&e))?.num_glyphs();
    for gid in 0..u32::from(glyphs) {
        let glyph = outlines
            .get(GlyphId::new(gid))
            .ok_or_else(|| format!("the font's glyph {gid} is missing"))?;
        let mut pen = Count(0);
        glyph
            .draw(
                DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                &mut pen,
            )
            .map_err(|e| bad(&e))?;
        glyph
            .draw(DrawSettings::hinted(&hinting, false), &mut pen)
            .map_err(|e| bad(&e))?;
    }
    Ok(())
}

/// A new `name` table with only the names a font menu shows (family,
/// style, full name, version, PostScript name, typographic family and
/// style). Copyright, licence, links and descriptions are left out, so no
/// free text reaches Roblox; the kept names are checked.
fn names(name: &[u8]) -> Check<Vec<u8>> {
    const KEPT: &[u16] = &[1, 2, 3, 4, 5, 6, 16, 17];
    let count = be16(name, 2)? as usize;
    let storage = be16(name, 4)? as usize;
    let mut records = Vec::new();
    let mut strings = Vec::new();
    for i in 0..count {
        let at = 6 + 12 * i;
        let platform = be16(name, at)?;
        let id = be16(name, at + 6)?;
        let length = be16(name, at + 8)? as usize;
        let offset = storage + be16(name, at + 10)? as usize;
        let text = name
            .get(offset..offset + length)
            .ok_or("the font's name table is cut short")?;
        if !KEPT.contains(&id) {
            continue;
        }
        let shown: Vec<u8> = if platform == 1 {
            text.to_vec()
        } else {
            let units: Vec<u16> = text
                .chunks(2)
                .map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)]))
                .collect();
            String::from_utf16(&units)
                .map_err(|_| "a font name is not valid text")?
                .into_bytes()
        };
        super::suspicious::text(&shown)?;
        records.extend_from_slice(&name[at..at + 10]);
        records.extend_from_slice(&(strings.len() as u16).to_be_bytes());
        strings.extend_from_slice(text);
        if strings.len() > 0xffff {
            return Err("the font's names are too long".into());
        }
    }
    let kept = records.len() / 12;
    if kept == 0 {
        return Err("the font has no family name".into());
    }
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&(kept as u16).to_be_bytes());
    out.extend_from_slice(&((6 + records.len()) as u16).to_be_bytes());
    out.extend_from_slice(&records);
    out.extend_from_slice(&strings);
    Ok(out)
}

/// Write a font from tables, with a fresh directory and checksums.
fn write(version: u32, tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let count = tables.len();
    let power = 1usize << count.ilog2();
    let mut out = Vec::new();
    out.extend_from_slice(&version.to_be_bytes());
    for value in [
        count,
        power * 16,
        count.ilog2() as usize,
        (count - power) * 16,
    ] {
        out.extend_from_slice(&(value as u16).to_be_bytes());
    }
    let mut offset = 12 + 16 * count;
    let mut head_at = None;
    for (tag, data) in tables {
        out.extend_from_slice(tag);
        let mut data = data.clone();
        if tag == b"head" {
            data[8..12].fill(0);
        }
        out.extend_from_slice(&checksum(&data).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        offset += data.len().next_multiple_of(4);
    }
    for (tag, data) in tables {
        if tag == b"head" {
            head_at = Some(out.len());
        }
        out.extend_from_slice(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    if let Some(at) = head_at {
        out[at + 8..at + 12].fill(0);
        let adjust = 0xb1b0_afbau32.wrapping_sub(checksum(&out));
        out[at + 8..at + 12].copy_from_slice(&adjust.to_be_bytes());
    }
    out
}

/// Check a font and write it again.
pub fn rebuild(bytes: &[u8]) -> Check<Vec<u8>> {
    let tables = directory(bytes)?;
    if let Some((_, what)) = REFUSE
        .iter()
        .find(|(tag, _)| tables.iter().any(|t| &t.tag == *tag))
    {
        return Err(format!("the font is {what}, which is not allowed"));
    }
    for tag in [b"head", b"hhea", b"hmtx", b"maxp", b"cmap", b"name"] {
        if find(&tables, tag).is_none() {
            return Err(format!(
                "the font has no {} table",
                String::from_utf8_lossy(tag)
            ));
        }
    }
    let head = find(&tables, b"head").unwrap();
    let units = be16(head, 18)?;
    if head.len() != 54
        || be32(head, 12)? != 0x5f0f_3cf5
        || !(16..=16384).contains(&units)
        || be16(head, 52)? != 0
    {
        return Err("the font's head table is bad".into());
    }
    let maxp = find(&tables, b"maxp").unwrap();
    let glyph_count = be16(maxp, 4)?;
    let cff = find(&tables, b"CFF ");
    let truetype = find(&tables, b"glyf").is_some() || find(&tables, b"loca").is_some();
    match (cff, truetype) {
        (Some(cff), false) => {
            if be32(maxp, 0)? != 0x0000_5000 || maxp.len() != 6 {
                return Err("the font's maxp table is bad".into());
            }
            charstrings(cff, glyph_count)?;
        }
        (None, true) => {
            if be32(maxp, 0)? != 0x0001_0000
                || maxp.len() != 32
                || !(1..=2).contains(&be16(maxp, 14)?)
            {
                return Err("the font's maxp table is bad".into());
            }
            glyphs(&tables, glyph_count)?;
        }
        _ => return Err("the font must have TrueType or CFF outlines, not both or neither".into()),
    }
    if glyph_count == 0 {
        return Err("the font has no glyphs".into());
    }
    for tag in [b"fpgm", b"prep"] {
        if let Some(code) = find(&tables, tag) {
            program(code)?;
        }
    }
    let mut kept = Vec::new();
    for table in &tables {
        if &table.tag == b"name" {
            kept.push((table.tag, names(table.data)?));
        } else if KEEP.contains(&&table.tag) {
            kept.push((table.tag, table.data.to_vec()));
        }
    }
    let out = write(be32(bytes, 0)?, &kept);
    directory(&out)?;
    draw(&out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roblox(name: &str) -> Option<Vec<u8>> {
        let build = crate::roblox::installed()?;
        std::fs::read(
            build
                .app()
                .join("Contents/Resources/content/fonts")
                .join(name),
        )
        .ok()
    }

    #[test]
    fn roblox_s_own_fonts_pass() {
        let Some(build) = crate::roblox::installed() else {
            return;
        };
        let fonts = build.app().join("Contents/Resources/content/fonts");
        let mut failed = Vec::new();
        for entry in std::fs::read_dir(fonts).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.ends_with(".ttf") || name.ends_with(".otf"))
                || name == "RobloxEmoji.ttf"
                || name == "TwemojiMozilla.ttf"
            {
                continue;
            }
            let bytes = std::fs::read(entry.path()).unwrap();
            match rebuild(&bytes) {
                Ok(out) => {
                    assert_eq!(rebuild(&out).unwrap(), out, "{name} is not stable");
                }
                Err(e) => failed.push(format!("{name}: {e}")),
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }

    #[test]
    fn bad_fonts_are_refused() {
        let Some(font) = roblox("Arimo-Regular.ttf") else {
            return;
        };
        let mut trailing = font.clone();
        trailing.extend_from_slice(&[0; 4]);
        trailing.extend_from_slice(b"MZ\x90\x00");
        assert!(rebuild(&trailing).is_err());

        let emoji = roblox("RobloxEmoji.ttf").unwrap();
        assert!(rebuild(&emoji).unwrap_err().contains("colour"));

        assert!(program(&[0xb0, 0x01, 0x8f]).is_err());
        assert!(program(&[0x90]).is_err());
        assert!(program(&[0x89]).is_err());
        assert!(program(&[0x40, 0x05, 1, 2]).is_err());
        assert!(program(&[0xb0, 0x01, 0x20, 0x41, 0x01, 0x00, 0x02]).is_ok());
    }
}
