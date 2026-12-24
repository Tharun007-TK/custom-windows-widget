//! GPU usage via Windows performance counters (the same ones Task Manager
//! uses; Windows 10 1709+, any WDDM 2 GPU, no admin). Name and dedicated
//! memory size come from the display adapter's registry key.

#[derive(Clone, Debug, Default)]
pub struct GpuInfo {
    pub name: String,
    /// Dedicated video memory in bytes (0 when unknown, e.g. some integrated GPUs).
    pub dedicated_total: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GpuSample {
    /// 0..100: the busiest engine type (3D, copy, video…), like Task Manager.
    pub util: f32,
    pub dedicated_used: u64,
    pub shared_used: u64,
}

#[cfg(windows)]
mod imp {
    use super::{GpuInfo, GpuSample};
    use std::collections::HashMap;
    use windows_sys::Win32::System::Performance::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// First real display adapter in the registry (skips Microsoft's basic driver).
    pub fn detect() -> Option<GpuInfo> {
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_ANY};
        const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
        let read = |sub: &str, value: &str| -> Option<Vec<u8>> {
            let (k, v) = (wide(sub), wide(value));
            let mut size = 0u32;
            unsafe {
                if RegGetValueW(HKEY_LOCAL_MACHINE, k.as_ptr(), v.as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), std::ptr::null_mut(), &mut size) != 0 {
                    return None;
                }
                let mut buf = vec![0u8; size as usize];
                if RegGetValueW(HKEY_LOCAL_MACHINE, k.as_ptr(), v.as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) != 0 {
                    return None;
                }
                buf.truncate(size as usize);
                Some(buf)
            }
        };
        for i in 0..8 {
            let sub = format!(r"{CLASS}\{i:04}");
            let Some(raw) = read(&sub, "DriverDesc") else { continue };
            let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
            let name = String::from_utf16_lossy(&units).trim().to_string();
            if name.is_empty() || name.contains("Basic Display") || name.contains("Basic Render") {
                continue;
            }
            let mem = |v: &str| {
                read(&sub, v).map(|b| match b.len() {
                    8 => u64::from_le_bytes(b[..8].try_into().unwrap()),
                    4 => u32::from_le_bytes(b[..4].try_into().unwrap()) as u64,
                    _ => 0,
                })
            };
            let dedicated_total = mem("HardwareInformation.qwMemorySize").or_else(|| mem("HardwareInformation.MemorySize")).unwrap_or(0);
            return Some(GpuInfo { name, dedicated_total });
        }
        None
    }

    pub struct Sampler {
        query: isize,
        engine: isize,
        dedicated: isize,
        shared: isize,
        primed: bool,
    }

    // PDH handles are plain integers used from the metrics thread only.
    unsafe impl Send for Sampler {}

    impl Sampler {
        pub fn new() -> Option<Self> {
            unsafe {
                let mut query = 0isize;
                if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                    return None;
                }
                let add = |path: &str| {
                    let mut c = 0isize;
                    (PdhAddEnglishCounterW(query, wide(path).as_ptr(), 0, &mut c) == 0).then_some(c)
                };
                let (Some(engine), Some(dedicated), Some(shared)) = (
                    add(r"\GPU Engine(*)\Utilization Percentage"),
                    add(r"\GPU Adapter Memory(*)\Dedicated Usage"),
                    add(r"\GPU Adapter Memory(*)\Shared Usage"),
                ) else {
                    PdhCloseQuery(query);
                    return None;
                };
                Some(Self { query, engine, dedicated, shared, primed: false })
            }
        }

        fn items(counter: isize) -> Vec<(String, f64)> {
            unsafe {
                let (mut size, mut count) = (0u32, 0u32);
                let r = PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
                if r != PDH_MORE_DATA || size == 0 {
                    return Vec::new();
                }
                // The buffer holds the items followed by their name strings.
                let words = (size as usize).div_ceil(8);
                let mut buf = vec![0u64; words];
                let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
                if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
                    return Vec::new();
                }
                (0..count as usize)
                    .filter_map(|i| {
                        let it = &*items.add(i);
                        if it.FmtValue.CStatus != PDH_CSTATUS_VALID_DATA && it.FmtValue.CStatus != 1 {
                            return None;
                        }
                        let mut n = 0;
                        while *it.szName.add(n) != 0 {
                            n += 1;
                        }
                        let name = String::from_utf16_lossy(std::slice::from_raw_parts(it.szName, n));
                        Some((name, it.FmtValue.Anonymous.doubleValue))
                    })
                    .collect()
            }
        }

        pub fn sample(&mut self) -> Option<GpuSample> {
            unsafe {
                if PdhCollectQueryData(self.query) != 0 {
                    return None;
                }
            }
            if !self.primed {
                // Rate counters need two samples.
                self.primed = true;
                return None;
            }
            // Sum each engine type across processes, then take the busiest type.
            let mut by_type: HashMap<String, f64> = HashMap::new();
            for (name, v) in Self::items(self.engine) {
                let ty = name.split("engtype_").nth(1).unwrap_or("other").to_string();
                *by_type.entry(ty).or_default() += v;
            }
            let util = by_type.values().cloned().fold(0.0, f64::max).clamp(0.0, 100.0) as f32;
            let sum = |c| Self::items(c).iter().map(|(_, v)| *v).sum::<f64>().max(0.0) as u64;
            Some(GpuSample { util, dedicated_used: sum(self.dedicated), shared_used: sum(self.shared) })
        }
    }

    impl Drop for Sampler {
        fn drop(&mut self) {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{GpuInfo, GpuSample};
    pub fn detect() -> Option<GpuInfo> {
        None
    }
    pub struct Sampler;
    impl Sampler {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn sample(&mut self) -> Option<GpuSample> {
            None
        }
    }
}

pub use imp::{detect, Sampler};

/// Whether this PC has a GPU we can monitor (cached for the process).
pub fn available() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| detect().is_some() && Sampler::new().is_some())
}

#[cfg(test)]
mod tests {
    #[test]
    fn detect_and_sample_do_not_crash() {
        let info = super::detect();
        println!("gpu: {info:?}");
        if let Some(mut s) = super::Sampler::new() {
            let _ = s.sample();
            std::thread::sleep(std::time::Duration::from_millis(300));
            let got = s.sample();
            println!("sample: {got:?}");
            if let Some(g) = got {
                assert!((0.0..=100.0).contains(&g.util));
            }
        }
    }
}
