//! Hardware detection used to choose a rendering plan.
//!
//! Detection is best effort and never fails: when a value cannot be read the
//! field falls back to a conservative default, so the emulator still starts.

/// Vendor of the GPU that will run the presentation backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Apple,
    /// A PCI vendor id this build does not recognise.
    Other(u16),
    Unknown,
}

impl GpuVendor {
    pub fn from_pci_id(id: u16) -> Self {
        match id {
            0x10DE => Self::Nvidia,
            0x1002 => Self::Amd,
            0x8086 => Self::Intel,
            0x106B => Self::Apple,
            other => Self::Other(other),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Nvidia => "NVIDIA".to_string(),
            Self::Amd => "AMD".to_string(),
            Self::Intel => "Intel".to_string(),
            Self::Apple => "Apple".to_string(),
            Self::Other(id) => format!("PCI vendor {id:#06x}"),
            Self::Unknown => "Unknown GPU".to_string(),
        }
    }
}

/// Rough performance class, used to pick defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Four cores or less, or less than 8 GB of RAM.
    Entry,
    /// Six to eight cores with 8 GB of RAM or more.
    Mainstream,
    /// More than eight cores and more than 16 GB of RAM.
    HighEnd,
}

impl Tier {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Entry => "Entry",
            Self::Mainstream => "Mainstream",
            Self::HighEnd => "High end",
        }
    }
}

/// What the host machine looks like. Every field is best effort.
#[derive(Debug, Clone)]
pub struct HardwareProfile {
    pub cpu_physical: usize,
    pub cpu_logical: usize,
    pub ram_mb: u64,
    pub gpu_vendor: GpuVendor,
    pub gpu_name: Option<String>,
    pub vram_mb: Option<u64>,
    pub avx2: bool,
}

impl Default for HardwareProfile {
    fn default() -> Self {
        Self {
            cpu_physical: 0,
            cpu_logical: 0,
            ram_mb: 0,
            gpu_vendor: GpuVendor::Unknown,
            gpu_name: None,
            vram_mb: None,
            avx2: false,
        }
    }
}

impl HardwareProfile {
    /// Reads what the host exposes about itself. Never panics, never blocks.
    pub fn detect() -> Self {
        let mut profile = Self {
            cpu_logical: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1),
            ..Self::default()
        };

        #[cfg(target_os = "linux")]
        linux::fill(&mut profile);

        #[cfg(target_os = "macos")]
        macos::fill(&mut profile);

        if profile.cpu_physical == 0 {
            // SMT is the common case; overestimating only affects defaults.
            profile.cpu_physical = profile.cpu_logical.div_ceil(2);
        }

        profile
    }

    pub fn tier(&self) -> Tier {
        let cores = self.cpu_physical.max(1);
        let ram = if self.ram_mb == 0 { 8_192 } else { self.ram_mb };

        if cores <= 4 || ram < 8_192 {
            Tier::Entry
        } else if cores <= 8 || ram <= 16_384 {
            Tier::Mainstream
        } else {
            Tier::HighEnd
        }
    }

    /// One line for the settings window and for the log.
    pub fn summary(&self) -> String {
        let gpu = match &self.gpu_name {
            Some(name) => name.clone(),
            None => self.gpu_vendor.label(),
        };

        let ram = if self.ram_mb == 0 {
            "RAM unknown".to_string()
        } else {
            format!("{:.0} GB RAM", self.ram_mb as f64 / 1024.0)
        };

        let mut summary = format!(
            "{} cores / {} threads, {}, {}",
            self.cpu_physical, self.cpu_logical, ram, gpu
        );

        if let Some(vram) = self.vram_mb {
            summary.push_str(&format!(", {:.0} GB VRAM", vram as f64 / 1024.0));
        }
        if !self.avx2 {
            summary.push_str(", no AVX2");
        }

        summary
    }

    /// Recommended worker threads for the CPU subsystem: one per physical core,
    /// capped to the eight cores a PS4 exposes.
    pub fn recommended_threads(&self) -> usize {
        self.cpu_physical.clamp(1, 8)
    }
}

/// Infers the vendor from a marketing name, used where only a name is available.
pub fn vendor_from_name(name: &str) -> GpuVendor {
    let lower = name.to_ascii_lowercase();

    if lower.contains("nvidia")
        || lower.contains("geforce")
        || lower.contains("quadro")
        || lower.contains("rtx")
    {
        GpuVendor::Nvidia
    } else if lower.contains("amd") || lower.contains("radeon") {
        GpuVendor::Amd
    } else if lower.contains("intel")
        || lower.contains("iris")
        || lower.contains("uhd graphics")
        || lower.contains("arc a")
    {
        GpuVendor::Intel
    } else if lower.contains("apple m") {
        GpuVendor::Apple
    } else {
        GpuVendor::Unknown
    }
}

/// Extracts the physical core count and the AVX2 flag from `/proc/cpuinfo`.
pub fn parse_cpuinfo(text: &str) -> (usize, bool) {
    let mut pairs = std::collections::BTreeSet::new();
    let mut physical_id: Option<String> = None;
    let mut core_id: Option<String> = None;
    let mut avx2 = false;

    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();

        match key {
            // A new processor block starts here; ids below belong to it.
            "processor" => {
                physical_id = None;
                core_id = None;
            }
            "physical id" => physical_id = Some(value.to_string()),
            "core id" => core_id = Some(value.to_string()),
            "flags" | "Features" => {
                avx2 = value.split_whitespace().any(|flag| flag == "avx2");
            }
            _ => {}
        }

        if let (Some(package), Some(core)) = (&physical_id, &core_id) {
            pairs.insert((package.clone(), core.clone()));
        }
    }

    (pairs.len(), avx2)
}

/// Reads `MemTotal` from `/proc/meminfo`, in megabytes.
pub fn parse_meminfo(text: &str) -> u64 {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest
                .trim()
                .trim_end_matches("kB")
                .trim()
                .parse()
                .unwrap_or(0);
            return kb / 1024;
        }
    }
    0
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{GpuVendor, HardwareProfile};
    use std::path::{Path, PathBuf};

    pub fn fill(profile: &mut HardwareProfile) {
        if let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") {
            let (cores, avx2) = super::parse_cpuinfo(&text);
            profile.cpu_physical = cores;
            profile.avx2 = avx2;
        }

        if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
            profile.ram_mb = super::parse_meminfo(&text);
        }

        let cards = match std::fs::read_dir("/sys/class/drm") {
            Ok(entries) => entries,
            Err(_) => return,
        };

        for entry in cards.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }

            let device: PathBuf = entry.path().join("device");
            let vendor_id = read_hex(&device.join("vendor"));
            let driver = read_uevent(&device.join("uevent"), "DRIVER");

            if let Some(id) = vendor_id {
                profile.gpu_vendor = GpuVendor::from_pci_id(id as u16);
            }

            if let Some(driver) = &driver {
                profile.gpu_name = Some(match profile.gpu_vendor {
                    GpuVendor::Unknown => driver.clone(),
                    vendor => format!("{} ({})", vendor.label(), driver),
                });
            }

            if let Some(bytes) = read_hex(&device.join("mem_info_vram_total")) {
                profile.vram_mb = Some(bytes / 1024 / 1024);
            }

            if profile.gpu_vendor != GpuVendor::Unknown {
                return;
            }
        }
    }

    fn read_hex(path: &Path) -> Option<u64> {
        let text = std::fs::read_to_string(path).ok()?;
        let text = text.trim();
        let text = text.strip_prefix("0x").unwrap_or(text);
        u64::from_str_radix(text, 16).ok()
    }

    fn read_uevent(path: &Path, key: &str) -> Option<String> {
        let text = std::fs::read_to_string(path).ok()?;
        let prefix = format!("{key}=");
        for line in text.lines() {
            if let Some(value) = line.strip_prefix(&prefix) {
                return Some(value.trim().to_string());
            }
        }
        None
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::HardwareProfile;

    pub fn fill(profile: &mut HardwareProfile) {
        if let Some(cores) = sysctl("hw.physicalcpu") {
            profile.cpu_physical = cores as usize;
        }
        if let Some(bytes) = sysctl("hw.memsize") {
            profile.ram_mb = bytes / 1024 / 1024;
        }

        if cfg!(target_arch = "aarch64") {
            profile.gpu_vendor = super::GpuVendor::Apple;
            profile.gpu_name = Some("Apple GPU".to_string());
        } else if let Some(name) = command(&[
            "sh",
            "-c",
            "system_profiler SPDisplaysDataType 2>/dev/null | awk -F': ' '/Chipset Model/{print $2; exit}'",
        ]) {
            if !name.is_empty() {
                profile.gpu_vendor = super::vendor_from_name(&name);
                profile.gpu_name = Some(name);
            }
        }
    }

    fn sysctl(key: &str) -> Option<u64> {
        command(&["sysctl", "-n", key])?.trim().parse().ok()
    }

    fn command(args: &[&str]) -> Option<String> {
        let output = std::process::Command::new(args[0])
            .args(&args[1..])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CPUINFO: &str = "\
processor\t: 0
physical id\t: 0
core id\t\t: 0
flags\t\t: fpu vme sse2 ssse3 avx avx2

processor\t: 1
physical id\t: 0
core id\t\t: 1
flags\t\t: fpu vme sse2 ssse3 avx avx2

processor\t: 2
physical id\t: 1
core id\t\t: 0
flags\t\t: fpu vme sse2 ssse3 avx avx2
";

    const MEMINFO: &str = "\
MemTotal:       32743432 kB
MemFree:         1234567 kB
";

    #[test]
    fn cpuinfo_counts_unique_physical_cores() {
        let (cores, avx2) = parse_cpuinfo(CPUINFO);
        assert_eq!(cores, 3, "two packages, three distinct core ids");
        assert!(avx2);
    }

    #[test]
    fn cpuinfo_without_avx2_reports_legacy_cpu() {
        let text = "processor\t: 0\nphysical id\t: 0\ncore id\t\t: 0\nflags\t\t: fpu sse2\n";
        let (cores, avx2) = parse_cpuinfo(text);
        assert_eq!(cores, 1);
        assert!(!avx2);
    }

    #[test]
    fn meminfo_reports_megabytes() {
        assert_eq!(parse_meminfo(MEMINFO), 31_976);
        assert_eq!(parse_meminfo("MemFree: 10 kB"), 0);
    }

    #[test]
    fn vendor_ids_map_to_known_vendors() {
        assert_eq!(GpuVendor::from_pci_id(0x10DE), GpuVendor::Nvidia);
        assert_eq!(GpuVendor::from_pci_id(0x1002), GpuVendor::Amd);
        assert_eq!(GpuVendor::from_pci_id(0x8086), GpuVendor::Intel);
        assert_eq!(GpuVendor::from_pci_id(0x1234), GpuVendor::Other(0x1234));
    }

    #[test]
    fn names_map_to_vendors() {
        assert_eq!(
            vendor_from_name("NVIDIA GeForce RTX 4070"),
            GpuVendor::Nvidia
        );
        assert_eq!(vendor_from_name("AMD Radeon RX 7800 XT"), GpuVendor::Amd);
        assert_eq!(
            vendor_from_name("Intel(R) Iris(R) Xe Graphics"),
            GpuVendor::Intel
        );
        assert_eq!(vendor_from_name("Apple M2 Pro"), GpuVendor::Apple);
        assert_eq!(vendor_from_name("Some Accelerator"), GpuVendor::Unknown);
    }

    #[test]
    fn tiers_follow_cores_and_memory() {
        let mut profile = HardwareProfile {
            cpu_physical: 4,
            ram_mb: 16_384,
            ..HardwareProfile::default()
        };
        assert_eq!(profile.tier(), Tier::Entry);

        profile.cpu_physical = 8;
        profile.ram_mb = 16_384;
        assert_eq!(profile.tier(), Tier::Mainstream);

        profile.cpu_physical = 16;
        profile.ram_mb = 32_768;
        assert_eq!(profile.tier(), Tier::HighEnd);
    }

    #[test]
    fn thread_recommendation_is_capped_at_eight() {
        let mut profile = HardwareProfile {
            cpu_physical: 32,
            ..HardwareProfile::default()
        };
        assert_eq!(profile.recommended_threads(), 8);

        profile.cpu_physical = 0;
        assert_eq!(profile.recommended_threads(), 1);
    }

    #[test]
    fn detect_returns_a_usable_profile() {
        let profile = HardwareProfile::detect();
        assert!(profile.cpu_logical >= 1);
        assert!(profile.cpu_physical >= 1);
        assert!(!profile.summary().is_empty());
    }
}
