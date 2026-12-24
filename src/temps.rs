//! CPU temperature from LibreHardwareMonitor.
//!
//! Windows has no user-mode API for real CPU temperature: the ACPI thermal zone
//! many laptops expose is a fixed placeholder (25 °C on this machine).
//! LibreHardwareMonitor reads the CPU's digital thermal sensor through its
//! driver and serves every sensor as JSON on http://127.0.0.1:8085/data.json
//! (install.ps1 turns that on). We poll it with a tiny HTTP/1.0 request.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::Value;

const ADDR: ([u8; 4], u16) = ([127, 0, 0, 1], 8085);
const REQUEST: &[u8] = b"GET /data.json HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n";

pub struct TempSource;

impl TempSource {
    pub fn new() -> Self {
        Self
    }

    /// CPU package temperature in °C (or a short note for the UI explaining why
    /// not), and the GPU temperature when LHM has one.
    pub fn read(&mut self) -> (Result<f32, &'static str>, Option<f32>) {
        let Ok(body) = fetch() else { return (Err("start LibreHardwareMonitor"), None) };
        let Ok(root) = serde_json::from_str::<Value>(&body) else { return (Err("unreadable sensor data"), None) };
        let mut cpu = Vec::new();
        let mut gpu = Vec::new();
        collect_temps(&root, &mut cpu, &mut gpu);
        let gpu_temp = gpu
            .iter()
            .find(|(n, _)| n == "GPU Core")
            .map(|(_, v)| *v)
            .or_else(|| gpu.iter().map(|(_, v)| *v).reduce(f32::max));
        (pick(&cpu).ok_or("no CPU sensor"), gpu_temp)
    }
}

fn fetch() -> std::io::Result<String> {
    let addr = SocketAddr::from(ADDR);
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(300))?;
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    s.set_write_timeout(Some(Duration::from_secs(1)))?;
    s.write_all(REQUEST)?;
    let mut buf = Vec::with_capacity(64 * 1024);
    s.read_to_end(&mut buf)?;

    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| std::io::Error::other("bad response"))?;
    if !head.lines().next().is_some_and(|l| l.contains(" 200")) {
        return Err(std::io::Error::other("http error"));
    }
    Ok(body.to_string())
}

/// Walks LHM's sensor tree collecting (name, °C) for CPU and GPU temperature sensors.
fn collect_temps(node: &Value, out: &mut Vec<(String, f32)>, gpu: &mut Vec<(String, f32)>) {
    let str_of = |k: &str| node.get(k).and_then(Value::as_str).unwrap_or("");
    let id = str_of("SensorId");
    let name = str_of("Text");
    if str_of("Type") == "Temperature"
        && (id.contains("cpu/") || id.starts_with("/amdcpu") || id.starts_with("/intelcpu"))
        // "Distance to TjMax" is headroom below the limit, not a temperature.
        && !name.contains("Distance")
    {
        if let Some(v) = parse_number(str_of("Value")) {
            out.push((name.to_string(), v));
        }
    } else if str_of("Type") == "Temperature" && id.contains("gpu") {
        if let Some(v) = parse_number(str_of("Value")) {
            gpu.push((name.to_string(), v));
        }
    }
    if let Some(children) = node.get("Children").and_then(Value::as_array) {
        for c in children {
            collect_temps(c, out, gpu);
        }
    }
}

/// "58.0 °C" or "58,0 °C" -> 58.0
fn parse_number(s: &str) -> Option<f32> {
    let num: String = s
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    num.parse().ok().filter(|v: &f32| v.is_finite() && *v > 0.0 && *v < 130.0)
}

/// Prefers the package sensor (Intel) / Tctl-Tdie (AMD), else the hottest CPU sensor.
fn pick(temps: &[(String, f32)]) -> Option<f32> {
    ["CPU Package", "Core (Tctl/Tdie)", "Core (Tctl)", "Core Max"]
        .iter()
        .find_map(|want| temps.iter().find(|(n, _)| n == want).map(|(_, v)| *v))
        .or_else(|| temps.iter().map(|(_, v)| *v).reduce(f32::max))
}
