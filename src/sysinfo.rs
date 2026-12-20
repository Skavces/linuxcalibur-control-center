use std::ffi::CString;
use std::fs;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    pub used: u64,
    pub total: u64,
}

impl Usage {
    pub fn percent(&self) -> u8 {
        let scaled = 100 * u128::from(self.used.min(self.total));
        scaled.checked_div(u128::from(self.total)).unwrap_or(0) as u8
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SysInfo {
    pub cpu_percent: Option<u8>,
    pub cpu_ghz: Option<f32>,
    pub ram: Option<Usage>,
    pub disk: Option<Usage>,
}

type CpuTimes = (u64, u64);

#[derive(Default)]
pub struct Sampler {
    previous_cpu: Option<CpuTimes>,
}

impl Sampler {
    pub fn sample(&mut self) -> SysInfo {
        self.sample_from(Path::new("/"))
    }

    pub fn sample_from(&mut self, root: &Path) -> SysInfo {
        let current_cpu = fs::read_to_string(root.join("proc/stat"))
            .ok()
            .and_then(|input| parse_cpu_times(&input));
        let utilization = self
            .previous_cpu
            .zip(current_cpu)
            .and_then(|(previous, current)| cpu_percent(previous, current));
        self.previous_cpu = current_cpu;

        SysInfo {
            cpu_percent: utilization,
            cpu_ghz: read_cpu_ghz(&root.join("sys/devices/system/cpu")),
            ram: fs::read_to_string(root.join("proc/meminfo"))
                .ok()
                .and_then(|input| parse_meminfo(&input)),
            disk: read_disk(root),
        }
    }
}

fn parse_cpu_times(input: &str) -> Option<CpuTimes> {
    let mut fields = input.lines().next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }

    // Guest time is already included in user and nice.
    let mut times = [0_u64; 8];
    for time in &mut times {
        *time = fields.next()?.parse().ok()?;
    }
    let total = times.into_iter().try_fold(0_u64, u64::checked_add)?;
    let idle = times[3].checked_add(times[4])?;
    Some((total, idle))
}

fn cpu_percent((prev_total, prev_idle): CpuTimes, (total, idle): CpuTimes) -> Option<u8> {
    let elapsed = u128::from(total.checked_sub(prev_total)?);
    let idle = u128::from(idle.checked_sub(prev_idle)?);
    let busy = elapsed.saturating_sub(idle);
    let rounded = (100 * busy + elapsed / 2).checked_div(elapsed)?;
    Some(rounded as u8)
}

fn parse_meminfo(input: &str) -> Option<Usage> {
    let mut total = None;
    let mut available = None;
    for line in input.lines() {
        let mut fields = line.split_whitespace();
        let target = match fields.next() {
            Some("MemTotal:") => &mut total,
            Some("MemAvailable:") => &mut available,
            _ => continue,
        };
        let kib = fields.next()?.parse::<u64>().ok()?;
        if fields.next()? != "kB" || fields.next().is_some() || target.is_some() {
            return None;
        }
        *target = Some(kib.checked_mul(1024)?);
    }
    let total = total?;
    let used = total.saturating_sub(available?);
    Some(Usage { used, total })
}

fn parse_freq_khz(input: &str) -> Option<u64> {
    input.trim().parse().ok()
}

fn read_cpu_ghz(path: &Path) -> Option<f32> {
    let max_khz = fs::read_dir(path)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name();
            let index = name.as_bytes().strip_prefix(b"cpu")?;
            if index.is_empty() || !index.iter().all(u8::is_ascii_digit) {
                return None;
            }
            let input = fs::read_to_string(entry.path().join("cpufreq/scaling_cur_freq")).ok()?;
            parse_freq_khz(&input)
        })
        .max()?;
    Some(max_khz as f32 / 1_000_000.0)
}

fn read_disk(path: &Path) -> Option<Usage> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stats = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: path is NUL-terminated and statvfs initializes the writable buffer on success.
    let stats = unsafe {
        if libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) != 0 {
            return None;
        }
        stats.assume_init()
    };

    let bytes = |blocks| {
        let size = u128::from(blocks) * u128::from(stats.f_frsize);
        u64::try_from(size).unwrap_or(u64::MAX)
    };
    Some(Usage {
        total: bytes(stats.f_blocks),
        used: bytes(stats.f_blocks.saturating_sub(stats.f_bfree)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::TempDir;

    const PROC_STAT: &str = "cpu  370477 555 55453 8007112 16297 37019 6323 0 12 3\n\
                            cpu0 30661 45 5289 664356 1193 3157 2033 0 0 0\n";
    const MEMINFO: &str = "MemTotal:       16102064 kB\n\
                           MemFree:          669296 kB\n\
                           MemAvailable:    9848240 kB\n\
                           Buffers:            2464 kB\n";

    #[test]
    fn parses_aggregate_cpu_counters_without_guest_time() {
        assert_eq!(parse_cpu_times(PROC_STAT), Some((8_493_236, 8_023_409)));
    }

    #[test]
    fn rejects_bad_cpu_counters() {
        for input in [
            "",
            "cpu0 1 2 3 4 5 6 7 8",
            "cpu 1 2 3 4 5 6 7",
            "cpu 1 2 broken 4 5 6 7 8",
            "cpu 18446744073709551615 1 0 0 0 0 0 0",
        ] {
            assert_eq!(parse_cpu_times(input), None, "{input:?}");
        }
    }

    #[test]
    fn calculates_rounded_cpu_percent_from_deltas() {
        assert_eq!(cpu_percent((100, 50), (108, 55)), Some(38));
        assert_eq!(cpu_percent((100, 50), (110, 61)), Some(0));
        assert_eq!(cpu_percent((100, 50), (110, 50)), Some(100));
        assert_eq!(cpu_percent((0, 0), (u64::MAX, 0)), Some(100));
    }

    #[test]
    fn rejects_zero_elapsed_time_and_regressing_counters() {
        assert_eq!(cpu_percent((100, 50), (100, 50)), None);
        assert_eq!(cpu_percent((100, 50), (99, 50)), None);
        assert_eq!(cpu_percent((100, 50), (110, 49)), None);
    }

    #[test]
    fn parses_memory_in_bytes_and_clamps_available_space() {
        assert_eq!(
            parse_meminfo(MEMINFO),
            Some(Usage {
                used: 6_253_824 * 1024,
                total: 16_102_064 * 1024,
            })
        );
        assert_eq!(
            parse_meminfo("MemTotal: 1 kB\nMemAvailable: 2 kB\n"),
            Some(Usage {
                used: 0,
                total: 1024,
            })
        );
    }

    #[test]
    fn rejects_missing_or_malformed_memory_fields() {
        for input in [
            "",
            "MemTotal: 100 kB",
            "MemTotal: 100 kB\nMemAvailable:",
            "MemTotal: 100 kB\nMemAvailable: bad kB",
            "MemTotal: 100 MB\nMemAvailable: 90 kB",
            "MemTotal: 18446744073709551615 kB\nMemAvailable: 0 kB",
        ] {
            assert_eq!(parse_meminfo(input), None, "{input:?}");
        }
    }

    #[test]
    fn calculates_usage_percent_without_overflow() {
        assert_eq!(Usage { used: 8, total: 0 }.percent(), 0);
        assert_eq!(Usage { used: 8, total: 5 }.percent(), 100);
        assert_eq!(
            Usage {
                used: u64::MAX,
                total: u64::MAX,
            }
            .percent(),
            100
        );
        assert_eq!(
            Usage {
                used: u64::MAX - 1,
                total: u64::MAX,
            }
            .percent(),
            99
        );
    }

    #[test]
    fn parses_frequency_in_khz() {
        assert_eq!(parse_freq_khz(" 4200000\n"), Some(4_200_000));
        for input in ["", "-1", "4 MHz", "18446744073709551616"] {
            assert_eq!(parse_freq_khz(input), None);
        }
    }

    #[test]
    fn samples_from_a_temporary_root() {
        let temp = TempDir::new();
        let root = &temp.0;
        fs::create_dir(root.join("proc")).unwrap();
        let stat = root.join("proc/stat");
        fs::write(&stat, "cpu 100 0 0 200 0 0 0 0\n").unwrap();
        fs::write(root.join("proc/meminfo"), MEMINFO).unwrap();
        let cpus = root.join("sys/devices/system/cpu");
        fs::create_dir_all(cpus.join("cpu0")).unwrap();
        fs::create_dir_all(cpus.join("cpu1")).unwrap();

        let mut sampler = Sampler::default();
        let first = sampler.sample_from(root);
        assert_eq!(first.cpu_percent, None);
        assert_eq!(first.cpu_ghz, None);
        assert_eq!(first.ram, parse_meminfo(MEMINFO));

        for (cpu, frequency) in [("cpu0", "4100000\n"), ("cpu1", "2400000\n")] {
            let cpufreq = cpus.join(cpu).join("cpufreq");
            fs::create_dir(&cpufreq).unwrap();
            fs::write(cpufreq.join("scaling_cur_freq"), frequency).unwrap();
        }
        fs::write(&stat, "cpu 105 0 0 215 0 0 0 0\n").unwrap();
        let second = sampler.sample_from(root);
        assert_eq!(second.cpu_percent, Some(25));
        assert_eq!(second.cpu_ghz, Some(4.1));

        fs::write(&stat, "bad").unwrap();
        assert_eq!(sampler.sample_from(root).cpu_percent, None);
        fs::write(&stat, "cpu 110 0 0 230 0 0 0 0\n").unwrap();
        assert_eq!(sampler.sample_from(root).cpu_percent, None);
    }

    #[test]
    fn reads_root_filesystem_capacity() {
        let disk = read_disk(Path::new("/")).unwrap();
        assert!(disk.total > 0);
        assert!(disk.used <= disk.total);
    }
}
