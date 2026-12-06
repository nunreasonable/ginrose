//! The fixed list of things no cosmetic file holds: the start of programs,
//! archives, documents and scripts. The parsers already refuse any byte that
//! is not part of the format; this list is a second net, and the one that
//! looks inside text the formats allow (font names, Vorbis comments).
//!
//! Sources: Wikipedia, "List of file signatures"; libmagic's Magdir
//! (github.com/file/file); the format specifications named per entry.

type Check<T = ()> = Result<T, String>;

/// Searched in the whole file. Each is long enough (6 bytes or more) that
/// compressed or random data does not hold it by chance.
const ANYWHERE: &[(&[u8], &str)] = &[
    (b"\x7fELF\x02\x01\x01", "a Linux program (ELF, 64-bit)"),
    (b"\x7fELF\x01\x01\x01", "a Linux program (ELF, 32-bit)"),
    (
        b"<roblox!\x89\xff\r\n\x1a\n",
        "a Roblox model or place (binary)",
    ), // RobloxAPI/spec rbxl.md
    (b"<roblox xmlns", "a Roblox model or place (XML)"),
    (b"<roblox version", "a Roblox model or place (XML)"),
    (b"Rar!\x1a\x07\x00", "a RAR archive"),
    (b"Rar!\x1a\x07\x01\x00", "a RAR archive"),
    (b"7z\xbc\xaf\x27\x1c", "a 7z archive"),
    (b"\xfd7zXZ\x00", "an xz archive"),
    (
        b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1",
        "an Office (OLE2) document",
    ),
    (b"!<arch>\n", "an ar archive"),
    (b"dex\n035\x00", "an Android program (dex)"),
    (b"dex\n036\x00", "an Android program (dex)"),
    (b"dex\n037\x00", "an Android program (dex)"),
    (b"dex\n038\x00", "an Android program (dex)"),
    (b"dex\n039\x00", "an Android program (dex)"),
    (b"PK\x03\x04\x14\x00", "a ZIP archive"),
    (b"PK\x03\x04\x0a\x00", "a ZIP archive"),
    (b"PK\x05\x06\x00\x00\x00\x00", "a ZIP archive"),
    (b"PK\x01\x02\x14\x00", "a ZIP archive"),
    (b"bplist00", "an Apple binary property list"),
    (b"<?xpacket", "XMP metadata"),
    (b"\x00asm\x01\x00\x00\x00", "a WebAssembly program"), // webassembly.github.io binary/modules
    (b"\x1bLuaS\x00", "Lua bytecode (5.3)"),
    (b"\x1bLuaT\x00", "Lua bytecode (5.4)"),
    (b"\x1bLuaQ\x00", "Lua bytecode (5.1)"),
    (b"\x1bLuaR\x00", "Lua bytecode (5.2)"),
    (
        b"\x4c\x00\x00\x00\x01\x14\x02\x00",
        "a Windows shortcut (LNK)",
    ), // Magdir/windows
    (b"MSCF\x00\x00\x00\x00", "a Windows cabinet (CAB)"),
    (b"%PDF-1.", "a PDF document"),
    (b"%PDF-2.", "a PDF document"),
    (b"%!PS-Adobe", "a PostScript document"),
    (b"{\\rtf1", "an RTF document"),
    (b"#!/bin/", "a shell script"),
    (b"#!/usr/", "a shell script"),
    (b"REGEDIT4", "a Windows registry file"),
    (b"Windows Registry Editor", "a Windows registry file"),
    (b"FasdUAS", "an AppleScript"),
    (b"\xca\xfe\xba\xbe\x00\x00\x00", "a Mac or Java program"),
    (
        b"\xcf\xfa\xed\xfe\x07\x00\x00\x01",
        "a Mac program (Mach-O x86_64)",
    ),
    (
        b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01",
        "a Mac program (Mach-O arm64)",
    ),
    (
        b"This program cannot be run in DOS mode",
        "a Windows program (PE)",
    ),
    (b"\x28\xb5\x2f\xfd", "a zstd archive"),
];

/// Searched, ignoring case, in text the format allows: names, comments,
/// metadata. Markup and script openers that some viewer may run.
const IN_TEXT: &[(&str, &str)] = &[
    ("<script", "HTML script"),
    ("<?php", "PHP"),
    ("<svg", "SVG"),
    ("<?xml", "XML"),
    ("<!doctype", "HTML"),
    ("<html", "HTML"),
    ("<iframe", "HTML"),
    ("javascript:", "a script link"),
    ("data:", "an embedded file (data: link)"),
    ("http://", "a link"),
    ("https://", "a link"),
    ("file://", "a link"),
    ("rbxasset", "a Roblox asset link"),
    ("rbxassetid", "a Roblox asset link"),
    ("loadstring", "Lua code"),
    ("require(", "Lua or JavaScript code"),
    ("getfenv", "Lua code"),
    ("setfenv", "Lua code"),
    ("game:getservice", "Roblox Lua code"),
    ("game.players", "Roblox Lua code"),
    ("local function", "Lua code"),
    ("function(", "Lua or JavaScript code"),
    ("eval(", "script code"),
    ("powershell", "a Windows command"),
    ("cmd.exe", "a Windows command"),
    ("/bin/sh", "a shell command"),
];

/// Searched at the start of text the format allows: magics too short to
/// look for anywhere in a file.
const TEXT_STARTS: &[(&[u8], &str)] = &[
    (b"MZ", "a Windows program (PE)"),
    (b"\x7fELF", "a Linux program (ELF)"),
    (b"\xfe\xed\xfa", "a Mac program (Mach-O)"),
    (b"\xce\xfa\xed\xfe", "a Mac program (Mach-O)"),
    (b"\xcf\xfa\xed\xfe", "a Mac program (Mach-O)"),
    (b"\xca\xfe\xba\xbe", "a Mac or Java program"),
    (b"\x00asm", "a WebAssembly program"),
    (b"\x1bLua", "Lua bytecode"),
    (b"\x1bLJ", "LuaJIT bytecode"),
    (b"PK", "a ZIP archive"),
    (b"\x1f\x8b", "a gzip archive"),
    (b"BZh", "a bzip2 archive"),
    (b"\x04\x22\x4d\x18", "an lz4 archive"),
    (b"xar!", "a xar archive"),
    (b"hsqs", "a squashfs image"),
    (b"070701", "a cpio archive"),
    (b"070707", "a cpio archive"),
    (b"#!", "a script"),
    (b"%PDF", "a PDF document"),
    (b"RIFF", "a RIFF file (WebP, WAV, AVI)"),
    (b"GIF8", "a GIF image"),
    (b"\xef\xbb\xbf", "a text file with a byte-order mark"),
];

fn find(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Check a whole file.
pub fn whole(bytes: &[u8]) -> Check {
    for (needle, what) in ANYWHERE {
        if find(bytes, needle) {
            return Err(format!("the file holds {what}"));
        }
    }
    // tar's header has `ustar` at 257 (Magdir/archive).
    if bytes.get(257..262) == Some(b"ustar") {
        return Err("the file holds a tar archive".into());
    }
    // ISO 9660 volumes have `CD001` at 0x8001, 0x8801 or 0x9001.
    if [0x8001, 0x8801, 0x9001]
        .iter()
        .any(|&at| bytes.get(at..at + 5) == Some(b"CD001"))
    {
        return Err("the file holds a disk image (ISO 9660)".into());
    }
    // A dmg ends with a 512-byte `koly` trailer.
    if bytes.len() >= 512 && bytes[bytes.len() - 512..].starts_with(b"koly") {
        return Err("the file holds a disk image (dmg)".into());
    }
    // A ZIP's directory end is in its last 64 KiB plus 22 bytes, and its
    // comment length reaches the end of the file.
    let tail = bytes.len().saturating_sub((64 << 10) + 22);
    for at in tail..bytes.len().saturating_sub(21) {
        if bytes[at..].starts_with(b"PK\x05\x06") {
            let comment = u16::from_le_bytes([bytes[at + 20], bytes[at + 21]]) as usize;
            if at + 22 + comment == bytes.len() {
                return Err("the file ends with a ZIP archive".into());
            }
        }
    }
    Ok(())
}

/// Check text the format allows, such as a font's names or an Ogg file's
/// comments.
pub fn text(bytes: &[u8]) -> Check {
    for (magic, what) in TEXT_STARTS {
        if bytes.starts_with(magic) {
            return Err(format!("the file's text starts like {what}"));
        }
    }
    let lower = bytes.to_ascii_lowercase();
    for (needle, what) in IN_TEXT {
        if find(&lower, needle.as_bytes()) {
            return Err(format!("the file's text holds {what}"));
        }
    }
    whole(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_and_archives_are_found() {
        let mut image = b"\x89PNG\r\n\x1a\n".to_vec();
        image.extend_from_slice(&[0x55; 300]);
        assert!(whole(&image).is_ok());
        for planted in [
            &b"\x7fELF\x02\x01\x01\x00"[..],
            b"<roblox!\x89\xff\r\n\x1a\n\x00",
            b"PK\x03\x04\x14\x00\x00",
            b"This program cannot be run in DOS mode.",
        ] {
            let mut bad = image.clone();
            bad.splice(100..100, planted.iter().copied());
            assert!(whole(&bad).is_err());
        }
        let mut zip = image.clone();
        zip.extend_from_slice(b"PK\x05\x06\x01\x00\x01\x00\x01\x00\x01\x00");
        zip.extend_from_slice(&[0; 8]);
        zip.extend_from_slice(&[3, 0, b'a', b'b', b'c']);
        assert!(whole(&zip).is_err());
    }

    #[test]
    fn scripts_in_text_are_found() {
        assert!(text(b"Arimo Regular").is_ok());
        assert!(text(b"Copyright 2010 Google Inc.").is_ok());
        assert!(text(b"x <SCRIPT>alert(1)</script>").is_err());
        assert!(text(b"loadstring(game:HttpGet(u))()").is_err());
        assert!(text(b"MZ\x90\x00").is_err());
    }
}
