//! A performance panel over the game: frame rate and frame times, Roblox's CPU
//! and memory, and the GPU's load, memory and temperature, with the last 30
//! seconds of frame rate. Ginrose draws it once a second into a picture that
//! ginrose-rosemary keeps over every frame (`ROSEMARY_HUD_IMAGE`), from the
//! frame times Rosemary writes (`ROSEMARY_FRAME_STATS`). Opt-in.

use std::collections::VecDeque;
use std::f64::consts::PI;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use gtk::cairo;

use crate::config::Config;
use crate::paths;

/// The positions Rosemary accepts, as for the server region.
pub const POSITIONS: [(&str, &str); 6] = crate::region::POSITIONS;

pub const DEFAULT_POSITION: &str = "top-left";

/// How often the panel is drawn again.
const PERIOD: Duration = Duration::from_secs(1);

/// Frame rates the graph keeps, one a period.
const HISTORY: usize = 30;

/// A frame report older than this means the game has stopped presenting.
const STALE: Duration = Duration::from_secs(3);

const COLUMNS: usize = 4;
const CELL_WIDTH: f64 = 96.0;
const CELL_HEIGHT: f64 = 40.0;
const PADDING: f64 = 12.0;
const GRAPH_HEIGHT: f64 = 36.0;
const GRAPH_GAP: f64 = 6.0;
const RADIUS: f64 = 10.0;
/// The launcher's logo, left of the readings.
const LOGO: f64 = 30.0;
const LOGO_GAP: f64 = 12.0;
const LABEL_SIZE: f64 = 10.0;
const VALUE_SIZE: f64 = 15.0;
const PLATE: (f64, f64, f64) = (0.08, 0.08, 0.11);
const LABEL: (f64, f64, f64) = (0.62, 0.62, 0.68);
const VALUE: (f64, f64, f64) = (0.95, 0.95, 0.97);
const GRID: (f64, f64, f64) = (0.22, 0.22, 0.27);

fn picture_path() -> PathBuf {
    paths::runtime_dir().join("ginrose-hud.pam")
}

fn frames_path() -> PathBuf {
    paths::runtime_dir().join("ginrose-frames.txt")
}

/// Where `name` is in [`POSITIONS`], or the default's place.
pub fn position_index(name: &str) -> u32 {
    let name = match name {
        "" => DEFAULT_POSITION,
        name => name,
    };
    POSITIONS
        .iter()
        .position(|(position, _)| *position == name)
        .unwrap_or_default() as u32
}

/// The position at `index` in [`POSITIONS`], or the default.
pub fn position_name(index: u32) -> &'static str {
    POSITIONS
        .get(index as usize)
        .map_or(DEFAULT_POSITION, |(name, _)| name)
}

/// Ask Rosemary for the panel and the frame times, starting with neither.
pub fn environment(config: &Config, command: &mut Command) {
    if !config.perf_hud {
        return;
    }
    let (picture, frames) = (picture_path(), frames_path());
    let _ = std::fs::write(&picture, b"");
    let _ = std::fs::remove_file(&frames);
    command.env("ROSEMARY_HUD_IMAGE", picture);
    command.env(
        "ROSEMARY_HUD_POSITION",
        position_name(position_index(&config.perf_hud_position)),
    );
    command.env("ROSEMARY_FRAME_STATS", frames);
}

/// Draw the panel until the process `pid` started is gone.
pub fn start(config: &Config, pid: u32) {
    if !config.perf_hud {
        return;
    }
    let gpu = chosen_gpu(&config.gpu);
    std::thread::spawn(move || run(pid, gpu));
}

fn run(pid: u32, gpu: Option<crate::gpu::Gpu>) {
    let mut cpu = CpuMeter::default();
    let nvidia = gpu
        .as_ref()
        .filter(|gpu| gpu.driver == "nvidia")
        .and_then(|gpu| NvidiaSmi::start(&gpu.pci));
    let mut history = VecDeque::with_capacity(HISTORY);
    while alive(pid) {
        let started = Instant::now();
        let frames = read_frames(&frames_path());
        if let Some(frames) = &frames {
            if history.len() == HISTORY {
                history.pop_front();
            }
            history.push_back(frames.fps());
        }
        let (gpu_load, vram, gpu_temp) = match (&nvidia, &gpu) {
            (Some(smi), _) => smi.latest(),
            (None, Some(gpu)) => sysfs_gpu(&gpu.pci),
            (None, None) => (None, None, None),
        };
        let tree = process_tree(pid);
        let sample = Sample {
            frames,
            cpu: cpu.percent(&tree),
            ram_mib: resident_mib(&tree),
            gpu_load,
            vram_mib: vram,
            gpu_temp,
        };
        write(draw(&sample, &history));
        std::thread::sleep(PERIOD.saturating_sub(started.elapsed()));
    }
    write(None);
}

/// Replace the file whole, so Rosemary never reads half a picture.
fn write(picture: Option<Vec<u8>>) {
    let path = picture_path();
    let partial = path.with_extension("part");
    if std::fs::write(&partial, picture.unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&partial, &path);
    }
}

fn alive(pid: u32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

/// The GPU Rosemary draws with: the one chosen, or the first discrete one.
fn chosen_gpu(chosen: &str) -> Option<crate::gpu::Gpu> {
    let gpus = crate::gpu::list();
    gpus.iter()
        .find(|gpu| !chosen.is_empty() && gpu.id == chosen)
        .or_else(|| {
            gpus.iter()
                .find(|gpu| matches!(gpu.driver.as_str(), "nvidia" | "amdgpu"))
        })
        .or(gpus.first())
        .cloned()
}

/// One second of frames, as Rosemary reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frames {
    frames: u32,
    seconds: f64,
    worst_ms: f64,
}

impl Frames {
    fn fps(&self) -> f64 {
        f64::from(self.frames) / self.seconds
    }

    fn frame_ms(&self) -> Option<f64> {
        (self.frames > 0).then(|| self.seconds * 1000.0 / f64::from(self.frames))
    }
}

/// The last report, or no frames at all when it is old: Rosemary writes
/// nothing while nothing is presented.
fn read_frames(path: &Path) -> Option<Frames> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default();
    if age > STALE {
        return Some(Frames {
            frames: 0,
            seconds: age.as_secs_f64(),
            worst_ms: age.as_secs_f64() * 1000.0,
        });
    }
    parse_frames(&std::fs::read_to_string(path).ok()?)
}

fn parse_frames(text: &str) -> Option<Frames> {
    let field = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
            .and_then(|value| value.trim().parse::<f64>().ok())
    };
    let frames = Frames {
        frames: field("frames")? as u32,
        seconds: field("seconds")?,
        worst_ms: field("worst_ms")?,
    };
    (frames.seconds > 0.0).then_some(frames)
}

/// The process and every process under it: Rosemary, Roblox in it, and
/// their helpers.
#[cfg(target_os = "linux")]
fn process_tree(root: u32) -> Vec<u32> {
    let mut parents = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        if let Some(parent) = stat_fields(pid).and_then(|f| f.get(1)?.parse().ok()) {
            parents.push((pid, parent));
        }
    }
    descendants(root, &parents)
}

#[cfg(not(target_os = "linux"))]
fn process_tree(root: u32) -> Vec<u32> {
    let parents: Vec<(u32, u32)> = ps(&["pid=", "ppid="])
        .iter()
        .filter_map(|fields| Some((fields.first()?.parse().ok()?, fields.get(1)?.parse().ok()?)))
        .collect();
    descendants(root, &parents)
}

fn descendants(root: u32, parents: &[(u32, u32)]) -> Vec<u32> {
    let mut tree = vec![root];
    let mut at = 0;
    while at < tree.len() {
        let parent = tree[at];
        tree.extend(
            parents
                .iter()
                .filter(|(_, p)| *p == parent)
                .map(|(pid, _)| *pid),
        );
        at += 1;
    }
    tree
}

/// `/proc/<pid>/stat` from the state on, so a name with spaces or brackets
/// cannot shift the fields.
#[cfg(target_os = "linux")]
fn stat_fields(pid: u32) -> Option<Vec<String>> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = &stat[stat.rfind(')')? + 1..];
    Some(rest.split_whitespace().map(str::to_string).collect())
}

/// `ps` output for every process, split into the fields asked for.
#[cfg(not(target_os = "linux"))]
fn ps(fields: &[&str]) -> Vec<Vec<String>> {
    let mut command = crate::process::command("ps");
    command.arg("-ax");
    for field in fields {
        command.arg("-o").arg(field);
    }
    let Ok(out) = command.output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| line.split_whitespace().map(str::to_string).collect())
        .collect()
}

/// CPU time of a set of processes, as a percentage of one core over the
/// time since the last reading.
#[derive(Default)]
struct CpuMeter {
    last: Option<(Instant, f64)>,
}

impl CpuMeter {
    #[cfg(target_os = "linux")]
    fn percent(&mut self, tree: &[u32]) -> Option<f64> {
        // SAFETY: sysconf has no preconditions.
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
        let seconds: f64 = tree
            .iter()
            .filter_map(|pid| {
                let fields = stat_fields(*pid)?;
                // utime and stime, fields 14 and 15 of the whole line.
                let user: f64 = fields.get(11)?.parse().ok()?;
                let system: f64 = fields.get(12)?.parse().ok()?;
                Some((user + system) / ticks)
            })
            .sum();
        let now = Instant::now();
        let percent = self.last.map(|(then, used)| {
            100.0 * (seconds - used).max(0.0) / now.duration_since(then).as_secs_f64()
        });
        self.last = Some((now, seconds));
        percent
    }

    #[cfg(not(target_os = "linux"))]
    fn percent(&mut self, tree: &[u32]) -> Option<f64> {
        let rows = ps(&["pid=", "%cpu="]);
        let total = rows
            .iter()
            .filter(|row| {
                row.first()
                    .and_then(|p| p.parse().ok())
                    .is_some_and(|p: u32| tree.contains(&p))
            })
            .filter_map(|row| row.get(1)?.parse::<f64>().ok())
            .sum();
        Some(total)
    }
}

#[cfg(target_os = "linux")]
fn resident_mib(tree: &[u32]) -> Option<u64> {
    let kib: u64 = tree
        .iter()
        .filter_map(|pid| {
            let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
            status
                .lines()
                .find_map(|line| line.strip_prefix("VmRSS:"))?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
        .sum();
    (kib > 0).then_some(kib / 1024)
}

#[cfg(not(target_os = "linux"))]
fn resident_mib(tree: &[u32]) -> Option<u64> {
    let kib: u64 = ps(&["pid=", "rss="])
        .iter()
        .filter(|row| {
            row.first()
                .and_then(|p| p.parse().ok())
                .is_some_and(|p: u32| tree.contains(&p))
        })
        .filter_map(|row| row.get(1)?.parse::<u64>().ok())
        .sum();
    (kib > 0).then_some(kib / 1024)
}

/// Load in percent, memory in MiB and temperature in degrees, from amdgpu's
/// files; other drivers have what they have.
fn sysfs_gpu(pci: &str) -> GpuReading {
    let device = Path::new("/sys/bus/pci/devices").join(pci);
    let number = |name: &str| -> Option<u64> {
        std::fs::read_to_string(device.join(name))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    let load = number("gpu_busy_percent").map(|load| load as u32);
    let vram = number("mem_info_vram_used").map(|bytes| bytes >> 20);
    let temperature = std::fs::read_dir(device.join("hwmon"))
        .into_iter()
        .flatten()
        .flatten()
        .find_map(|hwmon| {
            let millis: f64 = std::fs::read_to_string(hwmon.path().join("temp1_input"))
                .ok()?
                .trim()
                .parse()
                .ok()?;
            Some(millis / 1000.0)
        });
    (load, vram, temperature)
}

/// A GPU's load in percent, memory in MiB and temperature in degrees.
type GpuReading = (Option<u32>, Option<u64>, Option<f64>);

/// `nvidia-smi` printing the card's load, memory and temperature every
/// period, read on a thread of its own: starting it costs a lot, running it
/// costs little.
struct NvidiaSmi {
    child: Mutex<Child>,
    latest: Arc<Mutex<GpuReading>>,
}

impl NvidiaSmi {
    fn start(pci: &str) -> Option<Self> {
        let mut child = crate::process::command("nvidia-smi")
            .args([
                "--query-gpu=utilization.gpu,memory.used,temperature.gpu",
                "--format=csv,noheader,nounits",
                "-lms",
                &PERIOD.as_millis().to_string(),
                "-i",
                pci,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdout = child.stdout.take()?;
        let latest = Arc::new(Mutex::new((None, None, None)));
        let shared = latest.clone();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout)
                .lines()
                .map_while(Result::ok)
            {
                let values: Vec<&str> = line.split(',').map(str::trim).collect();
                if let [load, memory, temperature] = values[..] {
                    *shared.lock().unwrap_or_else(|e| e.into_inner()) = (
                        load.parse().ok(),
                        memory.parse().ok(),
                        temperature.parse().ok(),
                    );
                }
            }
        });
        Some(Self {
            child: Mutex::new(child),
            latest,
        })
    }

    fn latest(&self) -> GpuReading {
        *self.latest.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for NvidiaSmi {
    fn drop(&mut self) {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// What one drawing of the panel shows. A reading Ginrose cannot get here
/// is left out rather than shown as zero.
struct Sample {
    frames: Option<Frames>,
    cpu: Option<f64>,
    ram_mib: Option<u64>,
    gpu_load: Option<u32>,
    vram_mib: Option<u64>,
    gpu_temp: Option<f64>,
}

impl Sample {
    fn cells(&self) -> Vec<(&'static str, String)> {
        let mut cells = Vec::new();
        if let Some(frames) = &self.frames {
            cells.push(("FPS", format!("{:.0}", frames.fps())));
            if let Some(ms) = frames.frame_ms() {
                cells.push(("Frame time", format!("{ms:.1} ms")));
            }
            cells.push(("Slowest frame", format!("{:.1} ms", frames.worst_ms)));
        }
        if let Some(cpu) = self.cpu {
            cells.push(("Roblox CPU", format!("{cpu:.0}%")));
        }
        if let Some(ram) = self.ram_mib {
            cells.push(("Roblox RAM", format!("{ram} MiB")));
        }
        if let Some(load) = self.gpu_load {
            cells.push(("GPU load", format!("{load}%")));
        }
        if let Some(vram) = self.vram_mib {
            cells.push(("VRAM", format!("{vram} MiB")));
        }
        if let Some(temperature) = self.gpu_temp {
            cells.push(("GPU temp", format!("{temperature:.0} °C")));
        }
        cells
    }
}

fn rounded(context: &cairo::Context, width: f64, height: f64) {
    context.new_sub_path();
    context.arc(width - RADIUS, RADIUS, RADIUS, -PI / 2.0, 0.0);
    context.arc(width - RADIUS, height - RADIUS, RADIUS, 0.0, PI / 2.0);
    context.arc(RADIUS, height - RADIUS, RADIUS, PI / 2.0, PI);
    context.arc(RADIUS, RADIUS, RADIUS, PI, 3.0 * PI / 2.0);
    context.close_path();
}

/// The logo the launcher shows now, as for its own window.
fn logo_png() -> &'static [u8] {
    use crate::flavor::Flavor;
    match crate::flavor::current() {
        Flavor::Studio => include_bytes!("../assets/studio-icons/64.png"),
        Flavor::Arthemis => include_bytes!("../assets/arthemis-icons/64.png"),
        Flavor::Player if crate::ui::theme::december() => {
            include_bytes!("../assets/ginrose-december.png")
        }
        Flavor::Player => include_bytes!("../assets/icons/64.png"),
    }
}

/// `png` as a cairo surface, whose pixels are premultiplied.
fn logo_surface(png: &[u8]) -> Option<cairo::ImageSurface> {
    let (width, height, rgba) = crate::overlay::png::decode(png).ok()?;
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, width as i32, height as i32).ok()?;
    let stride = surface.stride() as usize;
    {
        let mut data = surface.data().ok()?;
        for (y, row) in rgba.chunks_exact(width as usize * 4).enumerate() {
            for (x, &[red, green, blue, alpha]) in row.as_chunks::<4>().0.iter().enumerate() {
                let times = |channel: u8| (u32::from(channel) * u32::from(alpha) / 255) as u8;
                let word = u32::from(alpha) << 24
                    | u32::from(times(red)) << 16
                    | u32::from(times(green)) << 8
                    | u32::from(times(blue));
                let at = y * stride + x * 4;
                data[at..at + 4].copy_from_slice(&word.to_ne_bytes());
            }
        }
    }
    surface.mark_dirty();
    Some(surface)
}

/// The graph's top: a little over most of the history, so one spike, such as
/// the menu's while a place loads, does not flatten the rest for 30 seconds.
fn graph_scale(history: &VecDeque<f64>) -> f64 {
    let mut sorted: Vec<f64> = history.iter().copied().collect();
    sorted.sort_by(f64::total_cmp);
    let typical = sorted
        .get(sorted.len() * 9 / 10)
        .copied()
        .unwrap_or_default();
    typical.max(60.0) * 1.15
}

/// The panel as an RGB_ALPHA PAM: a grid of readings over the frame rate
/// graph, on an opaque plate, since Rosemary copies pixels without blending.
fn draw(sample: &Sample, history: &VecDeque<f64>) -> Option<Vec<u8>> {
    let cells = sample.cells();
    let rows = cells.len().div_ceil(COLUMNS).max(1);
    let columns = cells.len().clamp(1, COLUMNS);
    let cells_left = PADDING + LOGO + LOGO_GAP;
    let width = (cells_left + PADDING + columns as f64 * CELL_WIDTH).ceil();
    let graph_top = PADDING + rows as f64 * CELL_HEIGHT + GRAPH_GAP;
    let height = (graph_top + GRAPH_HEIGHT + PADDING).ceil();
    let accent = crate::ui::theme::accent_rgb();

    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, width as i32, height as i32).ok()?;
    {
        let context = cairo::Context::new(&surface).ok()?;
        rounded(&context, width, height);
        context.set_source_rgb(PLATE.0, PLATE.1, PLATE.2);
        context.fill().ok()?;

        if let Some(logo) = logo_surface(logo_png()) {
            context.save().ok()?;
            context.translate(PADDING, PADDING);
            context.scale(
                LOGO / f64::from(logo.width()),
                LOGO / f64::from(logo.height()),
            );
            context.set_source_surface(&logo, 0.0, 0.0).ok()?;
            context.source().set_filter(cairo::Filter::Best);
            context.paint().ok()?;
            context.restore().ok()?;
        }

        for (index, (label, value)) in cells.iter().enumerate() {
            let x = cells_left + (index % COLUMNS) as f64 * CELL_WIDTH;
            let y = PADDING + (index / COLUMNS) as f64 * CELL_HEIGHT;
            context.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
            context.set_font_size(LABEL_SIZE);
            context.set_source_rgb(LABEL.0, LABEL.1, LABEL.2);
            context.move_to(x, y + LABEL_SIZE);
            context.show_text(label).ok()?;
            context.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            context.set_font_size(VALUE_SIZE);
            context.set_source_rgb(VALUE.0, VALUE.1, VALUE.2);
            context.move_to(x, y + LABEL_SIZE + 6.0 + VALUE_SIZE);
            context.show_text(value).ok()?;
        }

        let (left, right) = (PADDING, width - PADDING);
        let bottom = graph_top + GRAPH_HEIGHT;
        context.set_line_width(1.0);
        context.set_source_rgb(GRID.0, GRID.1, GRID.2);
        for step in 0..=2 {
            let y = (graph_top + GRAPH_HEIGHT * f64::from(step) / 2.0).round() + 0.5;
            context.move_to(left, y);
            context.line_to(right, y);
        }
        context.stroke().ok()?;
        let peak = graph_scale(history);
        if history.len() > 1 {
            let step = (right - left) / (HISTORY - 1) as f64;
            let start = right - step * (history.len() - 1) as f64;
            for (index, fps) in history.iter().enumerate() {
                let x = start + step * index as f64;
                let y = bottom - GRAPH_HEIGHT * (fps / peak).min(1.0);
                match index {
                    0 => context.move_to(x, y),
                    _ => context.line_to(x, y),
                }
            }
            context.set_line_width(2.0);
            context.set_source_rgb(accent.0, accent.1, accent.2);
            context.stroke().ok()?;
        }
        context.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        context.set_font_size(LABEL_SIZE);
        context.set_source_rgb(LABEL.0, LABEL.1, LABEL.2);
        let scale = format!("{:.0} fps", peak);
        let extents = context.text_extents(&scale).ok()?;
        context.move_to(right - extents.x_advance(), graph_top - 2.0);
        context.show_text(&scale).ok()?;
    }
    surface.flush();
    let (width, height) = (width as usize, height as usize);
    let stride = surface.stride() as usize;
    let data = surface.data().ok()?;
    let mut pam = format!(
        "P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
    )
    .into_bytes();
    for row in data.chunks_exact(stride).take(height) {
        // ARGB32 is one native-endian 32-bit word per pixel: 0xAARRGGBB.
        for pixel in row[..width * 4].as_chunks::<4>().0 {
            let word = u32::from_ne_bytes(*pixel);
            pam.extend_from_slice(&[
                (word >> 16) as u8,
                (word >> 8) as u8,
                word as u8,
                (word >> 24) as u8,
            ]);
        }
    }
    Some(pam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_report_is_read() {
        let frames = parse_frames("frames 120\nseconds 1.000\nworst_ms 21.50\n").unwrap();
        assert_eq!(frames.fps(), 120.0);
        assert!((frames.frame_ms().unwrap() - 8.333).abs() < 0.01);
        assert_eq!(frames.worst_ms, 21.5);
        assert_eq!(parse_frames("frames 3\n"), None);
    }

    #[test]
    fn a_process_tree_holds_every_descendant_and_nothing_else() {
        let parents = [(10, 1), (11, 10), (12, 11), (13, 1), (14, 10)];
        let mut tree = descendants(10, &parents);
        tree.sort();
        assert_eq!(tree, [10, 11, 12, 14]);
    }

    #[test]
    fn readings_that_cannot_be_had_are_left_out() {
        let sample = Sample {
            frames: None,
            cpu: Some(128.0),
            ram_mib: None,
            gpu_load: None,
            vram_mib: Some(2777),
            gpu_temp: None,
        };
        assert_eq!(
            sample.cells(),
            [
                ("Roblox CPU", "128%".to_string()),
                ("VRAM", "2777 MiB".to_string())
            ]
        );
    }

    #[test]
    fn one_spike_does_not_set_the_graph_scale() {
        let mut history: VecDeque<f64> = std::iter::repeat_n(100.0, HISTORY - 1).collect();
        history.push_front(1300.0);
        assert!((graph_scale(&history) - 115.0).abs() < 1e-9);
        assert!((graph_scale(&VecDeque::new()) - 69.0).abs() < 1e-9);
    }

    #[test]
    fn the_logo_decodes_at_its_size() {
        let logo = logo_surface(include_bytes!("../assets/icons/64.png")).expect("a logo");
        assert_eq!((logo.width(), logo.height()), (64, 64));
    }

    #[test]
    fn the_panel_is_an_opaque_pam_of_its_own_size() {
        let sample = Sample {
            frames: Some(Frames {
                frames: 88,
                seconds: 1.0,
                worst_ms: 14.0,
            }),
            cpu: Some(128.0),
            ram_mib: Some(1438),
            gpu_load: Some(76),
            vram_mib: Some(2777),
            gpu_temp: Some(70.0),
        };
        let history: VecDeque<f64> = (0..HISTORY).map(|i| 60.0 + i as f64).collect();
        let pam = draw(&sample, &history).expect("a picture");
        let end = pam.windows(7).position(|w| w == b"ENDHDR\n").unwrap() + 7;
        let header = std::str::from_utf8(&pam[..end]).unwrap();
        let number = |key: &str| -> usize {
            header
                .lines()
                .find_map(|line| line.strip_prefix(key))
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        };
        let (width, height) = (number("WIDTH "), number("HEIGHT "));
        assert_eq!(pam.len() - end, width * height * 4);
        let alpha = |x: usize, y: usize| pam[end + (y * width + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0, "a rounded corner is clear");
        assert_eq!(alpha(width / 2, height / 2), 255, "the plate is opaque");
    }
}
