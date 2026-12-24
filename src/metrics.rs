//! Background sampler. Reads system stats once a second on its own thread so the
//! UI never stalls on a slow query (process enumeration can take tens of ms).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use sysinfo::{
    Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System,
    MINIMUM_CPU_UPDATE_INTERVAL,
};

/// Number of one-second samples kept for the sparkline and thermal strip.
pub const HISTORY: usize = 60;

/// Set while a GPU tile is shown, so the GPU counters are only read when needed.
pub static WANT_GPU: AtomicBool = AtomicBool::new(false);

/// Temperatures mapped onto the heat scale: COOL_C is the coolest colour, HOT_C the hottest.
const COOL_C: f32 = 30.0;
const HOT_C: f32 = 95.0;

#[derive(Clone, Default)]
pub struct Snapshot {
    pub ready: bool,

    pub cpu: f32,           // 0..100
    pub per_core: Vec<f32>, // 0..100 for each logical core
    pub cpu_mhz: u64,

    pub mem_used: u64,
    pub mem_total: u64,

    pub disk_used: u64,
    pub disk_total: u64,
    pub disk_label: String,

    pub net_down: f64, // bytes/s
    pub net_up: f64,
    pub uptime_s: u64,
    pub processes: usize,

    /// CPU package temperature from LibreHardwareMonitor, when it's running.
    pub temp_c: Option<f32>,
    /// Why there's no temperature, shown in place of it.
    pub temp_note: String,

    pub cpu_hist: VecDeque<f32>, // 0..1
    pub mem_hist: VecDeque<f32>, // 0..1
    /// 0..1 heat per second: temperature when a sensor is readable, CPU load otherwise.
    pub heat_hist: VecDeque<f32>,

    pub gpu_info: Option<crate::gpu::GpuInfo>,
    pub gpu: Option<crate::gpu::GpuSample>,
    /// From LibreHardwareMonitor, when it has a GPU sensor.
    pub gpu_temp: Option<f32>,
    pub gpu_hist: VecDeque<f32>, // 0..1
}

impl Snapshot {
    /// Plausible numbers for previews in the Customize window.
    pub fn demo() -> Self {
        let wave = |k: f32, base: f32, amp: f32| (0..HISTORY).map(|i| (base + amp * (i as f32 * k).sin()).clamp(0.0, 1.0)).collect::<VecDeque<f32>>();
        let gib = 1024 * 1024 * 1024;
        Snapshot {
            ready: true,
            cpu: 23.0,
            per_core: vec![30.0, 12.0, 41.0, 18.0],
            cpu_mhz: 2400,
            mem_used: 9 * gib,
            mem_total: 16 * gib,
            disk_used: 310 * gib,
            disk_total: 476 * gib,
            disk_label: "C:".into(),
            net_down: 1.4e6,
            net_up: 2.1e5,
            uptime_s: 3 * 3600 + 25 * 60,
            processes: 214,
            temp_c: Some(54.0),
            temp_note: String::new(),
            cpu_hist: wave(0.35, 0.25, 0.12),
            mem_hist: wave(0.08, 0.55, 0.03),
            heat_hist: wave(0.2, 0.4, 0.15),
            gpu_info: Some(crate::gpu::GpuInfo { name: "Graphics card".into(), dedicated_total: 4 * gib }),
            gpu: Some(crate::gpu::GpuSample { util: 31.0, dedicated_used: gib + gib / 2, shared_used: 0 }),
            gpu_temp: None,
            gpu_hist: wave(0.3, 0.3, 0.15),
        }
    }

    pub fn mem_frac(&self) -> f32 {
        ratio(self.mem_used, self.mem_total)
    }
    pub fn disk_frac(&self) -> f32 {
        ratio(self.disk_used, self.disk_total)
    }
}

fn ratio(a: u64, b: u64) -> f32 {
    if b == 0 {
        0.0
    } else {
        (a as f64 / b as f64) as f32
    }
}

pub fn temp_to_heat(c: f32) -> f32 {
    ((c - COOL_C) / (HOT_C - COOL_C)).clamp(0.0, 1.0)
}

fn push(q: &mut VecDeque<f32>, v: f32) {
    if q.len() == HISTORY {
        q.pop_front();
    }
    q.push_back(v);
}

fn net_totals() -> (u64, u64) {
    let nets = Networks::new_with_refreshed_list();
    nets.iter().fold((0, 0), |(rx, tx), (_, d)| {
        (rx + d.total_received(), tx + d.total_transmitted())
    })
}

/// Used/total bytes for the system drive (C:), or all drives combined if C: isn't found.
fn disk_usage() -> (u64, u64, String) {
    let disks = Disks::new_with_refreshed_list();
    let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let want = format!("{sys_drive}\\");

    if let Some(d) = disks
        .iter()
        .find(|d| d.mount_point().to_string_lossy().eq_ignore_ascii_case(&want))
    {
        let total = d.total_space();
        return (total.saturating_sub(d.available_space()), total, sys_drive);
    }

    let (used, total) = disks.iter().fold((0, 0), |(u, t), d| {
        (u + d.total_space().saturating_sub(d.available_space()), t + d.total_space())
    });
    (used, total, "ALL".into())
}

pub fn spawn_sampler(ctx: egui::Context) -> Arc<Mutex<Snapshot>> {
    let shared = Arc::new(Mutex::new(Snapshot::default()));
    let out = Arc::clone(&shared);

    thread::Builder::new()
        .name("metrics".into())
        .spawn(move || sampler_loop(out, ctx))
        .expect("failed to start metrics thread");

    shared
}

fn sampler_loop(out: Arc<Mutex<Snapshot>>, ctx: egui::Context) {
    let mut temps = crate::temps::TempSource::new();
    let mut sys = System::new();
    sys.refresh_cpu_all();
    thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL.max(Duration::from_millis(250)));

    let mut snap = Snapshot::default();

    let (mut last_rx, mut last_tx) = net_totals();
    let mut last_t = Instant::now();
    let mut tick: u64 = 0;
    let mut gpu: Option<crate::gpu::Sampler> = None;

    loop {
        let started = Instant::now();

        sys.refresh_cpu_all();
        sys.refresh_memory();

        snap.cpu = sys.global_cpu_usage();
        snap.per_core = sys.cpus().iter().map(|c| c.cpu_usage()).collect();
        snap.cpu_mhz = sys.cpus().iter().map(|c| c.frequency()).max().unwrap_or(0);
        snap.mem_used = sys.used_memory();
        snap.mem_total = sys.total_memory();
        snap.uptime_s = System::uptime();

        let (rx, tx) = net_totals();
        let dt = last_t.elapsed().as_secs_f64().max(0.001);
        snap.net_down = rx.saturating_sub(last_rx) as f64 / dt;
        snap.net_up = tx.saturating_sub(last_tx) as f64 / dt;
        (last_rx, last_tx, last_t) = (rx, tx, Instant::now());

        // Slower-moving data: refresh every few seconds.
        if tick % 5 == 0 {
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing(),
            );
            snap.processes = sys.processes().len();
        }
        if tick % 2 == 0 {
            let (cpu_t, gpu_t) = temps.read();
            match cpu_t {
                Ok(t) => (snap.temp_c, snap.temp_note) = (Some(t), String::new()),
                Err(note) => (snap.temp_c, snap.temp_note) = (None, note.to_string()),
            }
            snap.gpu_temp = gpu_t;
        }
        if WANT_GPU.load(Ordering::Relaxed) {
            if gpu.is_none() {
                gpu = crate::gpu::Sampler::new();
                snap.gpu_info = crate::gpu::detect();
            }
            if let Some(g) = gpu.as_mut() {
                snap.gpu = g.sample().or(snap.gpu);
                if let Some(s) = snap.gpu {
                    push(&mut snap.gpu_hist, s.util / 100.0);
                }
            }
        } else if gpu.is_some() {
            gpu = None; // release the counters while no GPU tile is shown
        }
        if tick % 15 == 0 {
            (snap.disk_used, snap.disk_total, snap.disk_label) = disk_usage();
        }

        push(&mut snap.cpu_hist, snap.cpu / 100.0);
        let mem = snap.mem_frac();
        push(&mut snap.mem_hist, mem);
        let heat = match snap.temp_c {
            Some(t) => temp_to_heat(t),
            None => snap.cpu / 100.0,
        };
        push(&mut snap.heat_hist, heat);
        snap.ready = true;

        if let Ok(mut s) = out.lock() {
            *s = snap.clone();
        }
        ctx.request_repaint();

        tick += 1;
        thread::sleep(Duration::from_secs(1).saturating_sub(started.elapsed()));
    }
}
