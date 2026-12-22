//! The GPUs Roblox can draw with, and the environment that makes Rosemary use
//! the one chosen.
//!
//! A GPU is named by its PCI ids, `vendor:device` in lowercase hex, with `:n`
//! after them when there are several of the same card (`n` counts from 0, in
//! the order of their PCI addresses). Rosemary reads that name from
//! `ROSEMARY_METAL_DEVICE`. Older Rosemary builds, and the official one, ignore
//! it, so Ginrose also limits Vulkan to the card's own driver when it can.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Gpu {
    /// `vendor:device[:n]`, as Ginrose's config and Rosemary name the card.
    pub id: String,
    /// The PCI address, such as `0000:01:00.0`.
    pub pci: String,
    pub name: String,
    /// The kernel driver: `nvidia`, `i915`, `xe`, `amdgpu`, `nouveau`.
    pub driver: String,
}

/// The first PCI device id of NVIDIA's Blackwell cards (GeForce RTX 50),
/// the first whose DLSS makes more than one frame between two drawn.
const FIRST_MULTI_FRAME: u32 = 0x2b80;

/// The first id of its Ada cards (GeForce RTX 40), the first with DLSS Frame
/// Generation.
const FIRST_FRAMES: u32 = 0x2680;

/// The first id of its Ampere cards (GeForce RTX 30). Everything since runs
/// DLSS.
const FIRST_AMPERE: u32 = 0x2200;

/// The ids of its Turing cards with RTX (GeForce RTX 20). The GTX 16 ones,
/// which cannot run DLSS, are past them.
const TURING_RTX: std::ops::Range<u32> = 0x1e00..0x1f80;

impl Gpu {
    /// The PCI device id, on an NVIDIA card with NVIDIA's own driver.
    fn nvidia_device(&self) -> Option<u32> {
        let mut parts = self.id.split(':');
        if parts.next() != Some("10de") || self.driver != "nvidia" {
            return None;
        }
        u32::from_str_radix(parts.next()?, 16).ok()
    }

    /// Whether NVIDIA DLSS runs on this card.
    pub fn runs_dlss(&self) -> bool {
        self.nvidia_device()
            .is_some_and(|d| d >= FIRST_AMPERE || TURING_RTX.contains(&d))
    }

    /// Whether DLSS Frame Generation runs on this card.
    pub fn makes_frames(&self) -> bool {
        self.nvidia_device().is_some_and(|d| d >= FIRST_FRAMES)
    }

    /// Whether DLSS Frame Generation can make 3x and 4x on this card.
    pub fn makes_several_frames(&self) -> bool {
        self.nvidia_device().is_some_and(|d| d >= FIRST_MULTI_FRAME)
    }
}

/// Where `pci.ids` is, by distribution.
const PCI_IDS: &[&str] = &[
    "/usr/share/hwdata/pci.ids",
    "/usr/share/misc/pci.ids",
    "/usr/share/pci.ids",
    "/usr/local/share/pciids/pci.ids",
];

fn pci_ids() -> String {
    PCI_IDS
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default()
}

/// This machine's GPUs, without those handed to a virtual machine.
#[cfg(target_os = "linux")]
pub fn list() -> Vec<Gpu> {
    list_in(Path::new("/sys"), &pci_ids())
}

/// This machine's GPUs, from `pciconf`.
#[cfg(target_os = "freebsd")]
pub fn list() -> Vec<Gpu> {
    let out = crate::process::command("pciconf").arg("-lv").output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    parse_pciconf(&text.unwrap_or_default())
}

/// Rosemary does not run here yet, so there is nothing to choose from.
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub fn list() -> Vec<Gpu> {
    Vec::new()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// A card as found: its PCI address, vendor and device ids, driver and name.
type Card = (String, String, String, String, String);

/// The GPUs under `sys`'s DRM cards. A GPU bound to `vfio-pci` has no DRM card,
/// and is left out anyway.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn list_in(sys: &Path, pci_ids: &str) -> Vec<Gpu> {
    let Ok(entries) = std::fs::read_dir(sys.join("class/drm")) else {
        return Vec::new();
    };
    let cards = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_prefix("card")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .filter_map(|e| {
            let device = e.path().join("device");
            let uevent = read(&device.join("uevent"));
            let field = |key: &str| {
                let line = uevent.lines().find_map(|l| l.strip_prefix(key));
                line.unwrap_or("").to_string()
            };
            let (pci, driver) = (field("PCI_SLOT_NAME="), field("DRIVER="));
            let vendor = hex(&read(&device.join("vendor")));
            let id = hex(&read(&device.join("device")));
            if vendor.is_empty() || pci.is_empty() || driver == "vfio-pci" {
                return None;
            }
            let name = name(pci_ids, &vendor, &id);
            Some((pci, vendor, id, driver, name))
        })
        .collect();
    numbered(cards)
}

/// `0x10DE` as `10de`.
fn hex(text: &str) -> String {
    text.trim().trim_start_matches("0x").to_ascii_lowercase()
}

/// The cards in order of PCI address, each with its id: `:n` is added when
/// there are several of the same.
fn numbered(mut cards: Vec<Card>) -> Vec<Gpu> {
    cards.sort();
    cards.dedup_by(|a, b| a.0 == b.0);
    let mut gpus: Vec<Gpu> = Vec::new();
    for (pci, vendor, device, driver, name) in &cards {
        let id = format!("{vendor}:{device}");
        let same = cards.iter().filter(|c| c.1 == *vendor && c.2 == *device);
        let id = match same.count() {
            1 => id,
            _ => {
                let n = gpus
                    .iter()
                    .filter(|g| g.id.starts_with(&format!("{id}:")))
                    .count();
                format!("{id}:{n}")
            }
        };
        gpus.push(Gpu {
            id,
            pci: pci.clone(),
            name: name.clone(),
            driver: driver.clone(),
        });
    }
    gpus
}

/// A card's name from `pci.ids`, short: "NVIDIA GeForce RTX 5060 Ti", not
/// "NVIDIA Corporation GB206 [GeForce RTX 5060 Ti]". Without one, the vendor
/// and the ids.
fn name(pci_ids: &str, vendor: &str, device: &str) -> String {
    let short = |text: &str| match (text.find('['), text.rfind(']')) {
        (Some(a), Some(b)) if a < b => text[a + 1..b].to_string(),
        _ => text.to_string(),
    };
    let mut vendor_name = None;
    for line in pci_ids.lines() {
        if vendor_name.is_none() {
            vendor_name = line.strip_prefix(vendor).filter(|r| r.starts_with("  "));
            continue;
        }
        if !line.starts_with('\t') && !line.starts_with('#') && !line.is_empty() {
            break;
        }
        if let Some(rest) = line.strip_prefix('\t').and_then(|l| l.strip_prefix(device))
            && rest.starts_with("  ")
        {
            let vendor = short(vendor_name.unwrap_or("").trim());
            let vendor = vendor.split(['/', ' ']).next().unwrap_or("");
            return format!("{vendor} {}", short(rest.trim()));
        }
    }
    let label = match vendor {
        "10de" => "NVIDIA GPU",
        "8086" => "Intel GPU",
        "1002" => "AMD GPU",
        _ => "GPU",
    };
    format!("{label} ({vendor}:{device})")
}

/// The display devices in `pciconf -lv`. FreeBSD names every one `vgapci`, so
/// the driver is the one each vendor's cards use there.
#[cfg_attr(not(target_os = "freebsd"), allow(dead_code))]
fn parse_pciconf(text: &str) -> Vec<Gpu> {
    let mut cards: Vec<Card> = Vec::new();
    let mut vendor_name = String::new();
    let mut display = false;
    for line in text.lines() {
        let quoted = || {
            line.split_once('\'')
                .map(|(_, r)| r.trim().trim_end_matches('\''))
        };
        if !line.starts_with(char::is_whitespace) {
            let value = |key: &str| {
                let word = line.split_whitespace().find_map(|w| w.strip_prefix(key));
                word.map(hex).unwrap_or_default()
            };
            let pci = line
                .split_once('@')
                .and_then(|(_, rest)| rest.strip_prefix("pci"))
                .and_then(|rest| rest.split(char::is_whitespace).next())
                .map(|pci| pci.trim_end_matches(':').to_string());
            display = value("class=").starts_with("03") && pci.is_some();
            if display {
                let (vendor, device) = (value("vendor="), value("device="));
                let driver = match vendor.as_str() {
                    "10de" => "nvidia",
                    "8086" => "i915",
                    "1002" => "amdgpu",
                    _ => "",
                };
                let name = name("", &vendor, &device);
                cards.push((pci.unwrap(), vendor, device, driver.into(), name));
            }
        } else if display && line.trim_start().starts_with("vendor") {
            vendor_name = quoted().unwrap_or("").to_string();
        } else if display
            && line.trim_start().starts_with("device")
            && let Some(device) = quoted()
            && let Some(card) = cards.last_mut()
        {
            // Written as pci.ids has it, to name it the same way.
            let ids = format!("{}  {vendor_name}\n\t{}  {device}\n", card.1, card.2);
            card.4 = name(&ids, &card.1, &card.2);
        }
    }
    numbered(cards)
}

/// The folders the Vulkan loader looks for driver manifests in, in its order.
fn icd_dirs() -> Vec<PathBuf> {
    vulkan_dirs("icd.d")
}

/// Where the Vulkan loader looks for manifests of one kind (`icd.d`,
/// `implicit_layer.d`), in its order.
pub fn vulkan_dirs(kind: &str) -> Vec<PathBuf> {
    let list = |var: &str, fallback: &str| {
        let value = std::env::var(var).ok().filter(|v| !v.is_empty());
        value
            .unwrap_or_else(|| fallback.to_string())
            .split(':')
            .map(|dir| Path::new(dir).join("vulkan").join(kind))
            .collect::<Vec<_>>()
    };
    let mut dirs = list("XDG_CONFIG_DIRS", "/etc/xdg");
    dirs.push(Path::new("/etc/vulkan").join(kind));
    dirs.extend(list("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
    let mut unique = Vec::new();
    for dir in dirs {
        if !unique.contains(&dir) {
            unique.push(dir);
        }
    }
    unique
}

/// The driver library a Vulkan driver manifest names; empty when it names
/// none.
fn library_of(manifest: &Path) -> String {
    let json: Option<Value> = std::fs::read(manifest)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let library = json
        .as_ref()
        .and_then(|m| m["ICD"]["library_path"].as_str());
    library.unwrap_or("").to_string()
}

/// Every Vulkan driver manifest on this machine, with the library each names,
/// for the diagnostic.
pub fn all_icds() -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for dir in icd_dirs() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|f| f.extension().is_some_and(|e| e == "json"))
                .collect();
            files.sort();
            found.extend(files.into_iter().map(|f| {
                let library = library_of(&f);
                (f, library)
            }));
        }
    }
    found
}

/// The start of the file name of each kernel driver's Vulkan driver. Intel's
/// also matches `libvulkan_intel_hasvk`, the one for cards older than Skylake,
/// and the Vulkan loader gives each card to the one that drives it.
fn vulkan_library(driver: &str) -> Option<&'static str> {
    match driver {
        "nvidia" => Some("libGLX_nvidia"),
        "i915" | "xe" => Some("libvulkan_intel"),
        "amdgpu" => Some("libvulkan_radeon"),
        "nouveau" => Some("libvulkan_nouveau"),
        _ => None,
    }
}

/// The Vulkan driver manifests in `dirs` for cards that `driver` runs. A file
/// name in an earlier folder hides the same name in a later one.
fn icds_in(dirs: &[PathBuf], driver: &str) -> Vec<PathBuf> {
    let Some(library) = vulkan_library(driver) else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    let mut found = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for file in files {
            let name = file.file_name().unwrap_or_default().to_os_string();
            if file.extension().is_none_or(|e| e != "json") || seen.contains(&name) {
                continue;
            }
            seen.push(name);
            let path = library_of(&file);
            let file_name = Path::new(&path).file_name().unwrap_or_default();
            if file_name.to_string_lossy().starts_with(library) {
                found.push(file);
            }
        }
    }
    found
}

/// The GPU Roblox draws with: the one chosen, or else the one Rosemary takes
/// by itself, a dedicated GPU first.
pub fn in_use(chosen: &str) -> Option<Gpu> {
    let gpus = list();
    let dedicated = |g: &&Gpu| matches!(g.driver.as_str(), "nvidia" | "amdgpu");
    gpus.iter()
        .find(|g| g.id == chosen)
        .or_else(|| gpus.iter().find(dedicated))
        .or_else(|| gpus.first())
        .cloned()
}

/// Make Rosemary draw with `chosen`, when it is on this machine: by name for
/// ginrose-rosemary, and by limiting Vulkan to that card's driver for any.
/// NVIDIA's driver also gets a shader cache big enough for Roblox. A GPU that
/// is not there leaves the choice to Rosemary.
pub fn environment(chosen: &str, command: &mut Command) {
    if chosen.is_empty() {
        return;
    }
    let gpus = list();
    let Some(gpu) = gpus.iter().find(|g| g.id == chosen) else {
        return;
    };
    command.env("ROSEMARY_METAL_DEVICE", &gpu.id);
    let icds = icds_in(&icd_dirs(), &gpu.driver);
    if !icds.is_empty() {
        command.env(
            "VK_DRIVER_FILES",
            std::env::join_paths(icds).unwrap_or_default(),
        );
    }
    if gpu.driver == "nvidia" {
        command.env("__GL_SHADER_DISK_CACHE_SIZE", "10737418240");
        command.env("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP", "1");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nvidia(id: &str) -> Gpu {
        Gpu {
            id: id.into(),
            pci: String::new(),
            name: String::new(),
            driver: "nvidia".into(),
        }
    }

    #[test]
    fn only_blackwell_cards_make_several_frames() {
        assert!(nvidia("10de:2d04").makes_several_frames());
        assert!(nvidia("10de:2b85:1").makes_several_frames());
        assert!(!nvidia("10de:2684").makes_several_frames());
        assert!(!nvidia("1002:7550").makes_several_frames());
    }

    #[test]
    fn each_generation_gets_the_dlss_it_can_run() {
        let runs = |id| {
            let card = nvidia(id);
            (card.runs_dlss(), card.makes_frames())
        };
        assert_eq!(runs("10de:1b80"), (false, false), "GTX 1080");
        assert_eq!(runs("10de:2184"), (false, false), "GTX 1660");
        assert_eq!(runs("10de:1f82"), (false, false), "GTX 1650");
        assert_eq!(runs("10de:1f08"), (true, false), "RTX 2060");
        assert_eq!(runs("10de:2503"), (true, false), "RTX 3060");
        assert_eq!(runs("10de:2882"), (true, true), "RTX 4060");
        assert_eq!(runs("10de:2d04"), (true, true), "RTX 5060 Ti");
        assert_eq!(runs("1002:7550"), (false, false), "not NVIDIA's");
        let mut open = nvidia("10de:2d04");
        open.driver = "nouveau".into();
        assert!(!open.runs_dlss(), "not NVIDIA's driver");
    }

    const IDS: &str = "# comment\n8086  Intel Corporation\n\t4680  Alder Lake-S GT1 [UHD Graphics 770]\n\t\t1458 418d  Board\n10de  NVIDIA Corporation\n\t2d04  GB206 [GeForce RTX 5060 Ti]\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t7480  Navi 33 [Radeon RX 7600/7600 XT]\n";

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ginrose-gpu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn card(sys: &Path, card: &str, vendor: &str, device: &str, driver: &str, pci: &str) {
        let dir = sys.join("class/drm").join(card).join("device");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("vendor"), format!("0x{vendor}\n")).unwrap();
        std::fs::write(dir.join("device"), format!("0x{device}\n")).unwrap();
        let uevent = format!("DRIVER={driver}\nPCI_SLOT_NAME={pci}\n");
        std::fs::write(dir.join("uevent"), uevent).unwrap();
    }

    #[test]
    fn lists_the_cards_in_sysfs_with_their_names() {
        let sys = temp("sysfs");
        card(&sys, "card0", "10de", "2d04", "nvidia", "0000:01:00.0");
        card(&sys, "card1", "8086", "4680", "i915", "0000:00:02.0");
        // A connector of card0, and a card without a PCI device.
        card(&sys, "card0-DP-2", "10de", "2d04", "nvidia", "0000:01:00.0");
        std::fs::create_dir_all(sys.join("class/drm/card2/device")).unwrap();
        let gpus = list_in(&sys, IDS);
        let ids: Vec<&str> = gpus.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["8086:4680", "10de:2d04"]);
        assert_eq!(gpus[0].name, "Intel UHD Graphics 770");
        assert_eq!(gpus[0].pci, "0000:00:02.0");
        assert_eq!(gpus[1].name, "NVIDIA GeForce RTX 5060 Ti");
        assert_eq!(gpus[1].driver, "nvidia");
        std::fs::remove_dir_all(&sys).unwrap();
    }

    #[test]
    fn two_equal_cards_are_counted_and_vfio_ones_left_out() {
        let sys = temp("twins");
        card(&sys, "card0", "1002", "7480", "amdgpu", "0000:03:00.0");
        card(&sys, "card1", "1002", "7480", "amdgpu", "0000:04:00.0");
        card(&sys, "card2", "10de", "2d04", "vfio-pci", "0000:01:00.0");
        let gpus = list_in(&sys, "");
        let ids: Vec<&str> = gpus.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["1002:7480:0", "1002:7480:1"]);
        assert_eq!(gpus[0].name, "AMD GPU (1002:7480)");
        assert!(list_in(&sys.join("nothing"), IDS).is_empty());
        std::fs::remove_dir_all(&sys).unwrap();
    }

    #[test]
    fn names_come_short_from_pci_ids() {
        assert_eq!(name(IDS, "1002", "7480"), "AMD Radeon RX 7600/7600 XT");
        assert_eq!(name(IDS, "8086", "9999"), "Intel GPU (8086:9999)");
        assert_eq!(name("", "1234", "5678"), "GPU (1234:5678)");
    }

    #[test]
    fn reads_freebsd_pciconf() {
        let text = "hostb0@pci0:0:0:0:\tclass=0x060000 rev=0x02 hdr=0x00 vendor=0x8086 device=0x4668\n    vendor     = 'Intel Corporation'\nvgapci0@pci0:1:0:0:\tclass=0x030000 rev=0xa1 hdr=0x00 vendor=0x10de device=0x2d04 subvendor=0x1458 subdevice=0x418d\n    vendor     = 'NVIDIA Corporation'\n    device     = 'GB206 [GeForce RTX 5060 Ti]'\n    class      = display\n";
        let gpus = parse_pciconf(text);
        assert_eq!(gpus.len(), 1);
        assert_eq!(gpus[0].id, "10de:2d04");
        assert_eq!(gpus[0].pci, "0:1:0:0");
        assert_eq!(gpus[0].name, "NVIDIA GeForce RTX 5060 Ti");
        assert_eq!(gpus[0].driver, "nvidia");
    }

    #[test]
    fn finds_each_drivers_vulkan_manifests() {
        let root = temp("icd");
        let (etc, share) = (root.join("etc"), root.join("share"));
        std::fs::create_dir_all(&etc).unwrap();
        std::fs::create_dir_all(&share).unwrap();
        let manifest = |dir: &Path, file: &str, library: &str| {
            let text = format!(
                r#"{{"file_format_version": "1.0.1", "ICD": {{"library_path": "{library}", "api_version": "1.4"}}}}"#
            );
            std::fs::write(dir.join(file), text).unwrap();
        };
        manifest(
            &share,
            "intel_icd.x86_64.json",
            "/usr/lib64/libvulkan_intel.so",
        );
        manifest(
            &share,
            "intel_hasvk_icd.x86_64.json",
            "/usr/lib64/libvulkan_intel_hasvk.so",
        );
        manifest(&share, "nvidia_icd.json", "libGLX_nvidia.so.0");
        manifest(&share, "lvp_icd.x86_64.json", "/usr/lib64/libvulkan_lvp.so");
        // The same file name earlier in the loader's order hides this one.
        manifest(&etc, "radeon_icd.x86_64.json", "/opt/libvulkan_radeon.so");
        manifest(
            &share,
            "radeon_icd.x86_64.json",
            "/usr/lib64/libvulkan_radeon.so",
        );
        std::fs::write(share.join("broken.json"), "{").unwrap();
        let dirs = [etc.clone(), share.clone()];
        let names = |driver| -> Vec<String> {
            icds_in(&dirs, driver)
                .iter()
                .map(|p| p.strip_prefix(&root).unwrap().display().to_string())
                .collect()
        };
        assert_eq!(names("nvidia"), ["share/nvidia_icd.json"]);
        assert_eq!(
            names("i915"),
            [
                "share/intel_hasvk_icd.x86_64.json",
                "share/intel_icd.x86_64.json"
            ]
        );
        assert_eq!(names("amdgpu"), ["etc/radeon_icd.x86_64.json"]);
        assert!(names("vfio-pci").is_empty());
        assert!(names("nouveau").is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
