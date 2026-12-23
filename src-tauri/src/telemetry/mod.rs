//! Host Profile detection and parallel SSH `exec` telemetry collector (ADR-004).

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::providers::ssh::SshProvider;

pub const TELEMETRY_UPDATE_EVENT: &str = "telemetry-update";

const PROBE_TIMEOUT: Duration = Duration::from_secs(4);
const POLL_TIMEOUT: Duration = Duration::from_secs(4);
const INITIAL_DELTA_INTERVAL: Duration = Duration::from_millis(350);
const POLL_INTERVAL: Duration = Duration::from_millis(2000);

pub const HOST_PROBE_COMMAND: &str =
    "if [ -n \"$TERMUX_VERSION\" ] || [ -d /data/data/com.termux ]; then echo TERMUX; elif [ -r /proc/stat ] && [ -r /proc/meminfo ]; then echo LINUX; elif uname -s 2>/dev/null | grep -qiE 'mingw|msys|cygwin|windows'; then echo WINDOWS; else uname -s 2>/dev/null || echo UNKNOWN; fi";

pub const LINUX_TELEMETRY_COMMAND: &str = concat!(
    "printf '===OS===\\n'; ",
    "(grep -m1 '^PRETTY_NAME=' /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '\"' || uname -sr 2>/dev/null); ",
    "printf '===USER===\\n'; whoami 2>/dev/null; ",
    "printf '===CPU===\\n'; head -n1 /proc/stat 2>/dev/null; ",
    "printf '===MEM===\\n'; grep -E '^(MemTotal|MemAvailable|MemFree|Buffers|Cached):' /proc/meminfo 2>/dev/null; ",
    "printf '===NET===\\n'; cat /proc/net/dev 2>/dev/null; ",
    "printf '===DISK===\\n'; df -Pk / 2>/dev/null | tail -n1"
);

pub const TERMUX_TELEMETRY_COMMAND: &str = concat!(
    "printf '===OS===\\n'; echo \"Termux $(uname -r 2>/dev/null)\"; ",
    "printf '===USER===\\n'; whoami 2>/dev/null; ",
    "printf '===CPU===\\n'; head -n1 /proc/stat 2>/dev/null || true; ",
    "printf '===MEM===\\n'; grep -E '^(MemTotal|MemAvailable|MemFree|Buffers|Cached):' /proc/meminfo 2>/dev/null || free -k 2>/dev/null || true; ",
    "printf '===NET===\\n'; cat /proc/net/dev 2>/dev/null || true; ",
    "printf '===DISK===\\n'; (df -Pk \"$HOME\" 2>/dev/null || df -Pk / 2>/dev/null) | tail -n1"
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostProfile {
    LinuxStandard,
    TermuxAndroid,
    WindowsSsh,
    NetworkDevice,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub session_id: String,
    pub host_profile: HostProfile,
    pub degraded: bool,
    pub os_name: Option<String>,
    pub username: Option<String>,
    pub cpu_percent: Option<f32>,
    pub ram_used_bytes: Option<u64>,
    pub ram_total_bytes: Option<u64>,
    pub net_rx_bytes_per_sec: Option<u64>,
    pub net_tx_bytes_per_sec: Option<u64>,
    pub disk_used_bytes: Option<u64>,
    pub disk_total_bytes: Option<u64>,
    pub disk_percent: Option<f32>,
    pub notice: Option<String>,
}

impl TelemetrySnapshot {
    pub fn degraded(session_id: String, host_profile: HostProfile, notice: &str) -> Self {
        Self {
            session_id,
            host_profile,
            degraded: true,
            os_name: None,
            username: None,
            cpu_percent: None,
            ram_used_bytes: None,
            ram_total_bytes: None,
            net_rx_bytes_per_sec: None,
            net_tx_bytes_per_sec: None,
            disk_used_bytes: None,
            disk_total_bytes: None,
            disk_percent: None,
            notice: Some(notice.to_string()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuSample {
    pub idle: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetSample {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Default)]
pub struct TelemetryDeltaState {
    pub last_cpu: Option<CpuSample>,
    pub last_net: Option<(NetSample, Instant)>,
}

pub type TelemetryCallback = Arc<dyn Fn(TelemetrySnapshot) + Send + Sync>;

pub struct TelemetryHandle {
    stop_tx: watch::Sender<bool>,
}

impl TelemetryHandle {
    pub fn stop(&self) {
        let _ = self.stop_tx.send(true);
    }
}

impl Drop for TelemetryHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Spawns an async background telemetry collector over parallel SSH `exec` channels.
pub fn spawn_telemetry_collector(
    session_id: String,
    ssh: Arc<SshProvider>,
    on_snapshot: TelemetryCallback,
) -> TelemetryHandle {
    let (stop_tx, mut stop_rx) = watch::channel(false);

    tokio::spawn(async move {
        let profile = detect_host_profile(&ssh).await;
        match profile {
            HostProfile::LinuxStandard | HostProfile::TermuxAndroid => {
                let cmd = if profile == HostProfile::LinuxStandard {
                    LINUX_TELEMETRY_COMMAND
                } else {
                    TERMUX_TELEMETRY_COMMAND
                };
                let mut delta = TelemetryDeltaState::default();
                let mut consecutive_failures: u8 = 0;
                let mut is_first_sample = true;

                loop {
                    if *stop_rx.borrow() {
                        break;
                    }

                    match ssh.exec_command(cmd, POLL_TIMEOUT).await {
                        Ok(output) => {
                            consecutive_failures = 0;
                            let snapshot = parse_telemetry_output(
                                &session_id,
                                profile,
                                &output.stdout,
                                &mut delta,
                                Instant::now(),
                            );
                            on_snapshot(snapshot);
                        }
                        Err(err) => {
                            consecutive_failures = consecutive_failures.saturating_add(1);
                            tracing::debug!(
                                session_id = %session_id,
                                "Telemetry poll failed ({consecutive_failures}): {err}"
                            );
                            if consecutive_failures >= 3 {
                                on_snapshot(TelemetrySnapshot::degraded(
                                    session_id.clone(),
                                    profile,
                                    "Telemetry unavailable for this host",
                                ));
                                break;
                            }
                        }
                    }

                    let sleep_duration = if is_first_sample {
                        is_first_sample = false;
                        INITIAL_DELTA_INTERVAL
                    } else {
                        POLL_INTERVAL
                    };

                    tokio::select! {
                        _ = tokio::time::sleep(sleep_duration) => {}
                        _ = stop_rx.changed() => {
                            if *stop_rx.borrow() {
                                break;
                            }
                        }
                    }
                }
            }
            HostProfile::WindowsSsh | HostProfile::NetworkDevice | HostProfile::Unknown => {
                on_snapshot(TelemetrySnapshot::degraded(
                    session_id,
                    profile,
                    "Telemetry unavailable for this host",
                ));
            }
        }
    });

    TelemetryHandle { stop_tx }
}

async fn detect_host_profile(ssh: &SshProvider) -> HostProfile {
    match ssh.exec_command(HOST_PROBE_COMMAND, PROBE_TIMEOUT).await {
        Ok(out) => classify_host_probe(&out.stdout, &out.stderr, out.exit_code),
        Err(_) => HostProfile::Unknown,
    }
}

pub fn classify_host_probe(stdout: &str, stderr: &str, exit_code: Option<u32>) -> HostProfile {
    let combined = format!("{stdout}\n{stderr}");
    let lower = combined.to_lowercase();

    if lower.contains("termux") {
        return HostProfile::TermuxAndroid;
    }
    if stdout.trim().eq_ignore_ascii_case("LINUX") {
        return HostProfile::LinuxStandard;
    }
    if lower.contains("windows")
        || lower.contains("powershell")
        || lower.contains("cmd.exe")
        || lower.contains("'if' is not recognized")
    {
        return HostProfile::WindowsSsh;
    }
    if lower.contains("mikrotik")
        || lower.contains("routeros")
        || lower.contains("cisco")
        || lower.contains("invalid input detected")
        || lower.contains("bad command name")
        || lower.contains("unknown command")
        || lower.contains("syntax error")
    {
        return HostProfile::NetworkDevice;
    }
    if exit_code.is_some_and(|c| c != 0) && stdout.trim().is_empty() {
        return HostProfile::NetworkDevice;
    }
    HostProfile::Unknown
}

pub fn parse_telemetry_output(
    session_id: &str,
    profile: HostProfile,
    raw: &str,
    delta: &mut TelemetryDeltaState,
    now: Instant,
) -> TelemetrySnapshot {
    let os_name = extract_section(raw, "OS").and_then(|s| non_empty_first_line(&s));
    let username = extract_section(raw, "USER").and_then(|s| non_empty_first_line(&s));

    let cpu_sample = extract_section(raw, "CPU").and_then(|s| parse_proc_stat_cpu(&s));
    let cpu_percent = match (delta.last_cpu, cpu_sample) {
        (Some(prev), Some(curr)) => compute_cpu_percent(prev, curr),
        _ => None,
    };
    if let Some(curr) = cpu_sample {
        delta.last_cpu = Some(curr);
    }

    let (ram_used_bytes, ram_total_bytes) = extract_section(raw, "MEM")
        .and_then(|s| parse_proc_meminfo(&s).or_else(|| parse_free_mem(&s)))
        .map_or((None, None), |(used, total)| (Some(used), Some(total)));

    let net_sample = extract_section(raw, "NET").and_then(|s| parse_proc_net_dev(&s));
    let (net_rx_bytes_per_sec, net_tx_bytes_per_sec) = match (delta.last_net, net_sample) {
        (Some((prev, prev_time)), Some(curr)) => {
            let elapsed = now.saturating_duration_since(prev_time).as_secs_f64();
            if elapsed > 0.05 {
                let rx_diff = curr.rx_bytes.saturating_sub(prev.rx_bytes);
                let tx_diff = curr.tx_bytes.saturating_sub(prev.tx_bytes);
                (
                    Some((rx_diff as f64 / elapsed).round() as u64),
                    Some((tx_diff as f64 / elapsed).round() as u64),
                )
            } else {
                (None, None)
            }
        }
        _ => (None, None),
    };
    if let Some(curr) = net_sample {
        delta.last_net = Some((curr, now));
    }

    let (disk_used_bytes, disk_total_bytes, disk_percent) = extract_section(raw, "DISK")
        .and_then(|s| parse_df_line(&s))
        .map_or((None, None, None), |(used, total, pct)| {
            (Some(used), Some(total), Some(pct))
        });

    let has_any_metric = os_name.is_some()
        || username.is_some()
        || cpu_percent.is_some()
        || ram_total_bytes.is_some()
        || disk_total_bytes.is_some();

    TelemetrySnapshot {
        session_id: session_id.to_string(),
        host_profile: profile,
        degraded: !has_any_metric,
        os_name,
        username,
        cpu_percent,
        ram_used_bytes,
        ram_total_bytes,
        net_rx_bytes_per_sec,
        net_tx_bytes_per_sec,
        disk_used_bytes,
        disk_total_bytes,
        disk_percent,
        notice: if has_any_metric {
            None
        } else {
            Some("Telemetry unavailable for this host".to_string())
        },
    }
}

fn extract_section(raw: &str, name: &str) -> Option<String> {
    let marker = format!("==={name}===");
    let start_idx = raw.find(&marker)? + marker.len();
    let rest = &raw[start_idx..];
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))
        .unwrap_or(rest);
    let end_idx = rest.find("\n===").unwrap_or(rest.len());
    Some(rest[..end_idx].trim().to_string())
}

fn non_empty_first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(ToString::to_string)
}

pub fn parse_proc_stat_cpu(text: &str) -> Option<CpuSample> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let values: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|tok| tok.parse::<u64>().ok())
        .collect();
    if values.len() < 4 {
        return None;
    }
    let idle = values[3].saturating_add(*values.get(4).unwrap_or(&0));
    let total: u64 = values.iter().copied().sum();
    Some(CpuSample { idle, total })
}

pub fn compute_cpu_percent(prev: CpuSample, curr: CpuSample) -> Option<f32> {
    let total_delta = curr.total.saturating_sub(prev.total);
    if total_delta == 0 {
        return None;
    }
    let idle_delta = curr.idle.saturating_sub(prev.idle);
    let busy = total_delta.saturating_sub(idle_delta);
    let pct = (busy as f64 / total_delta as f64) * 100.0;
    Some(((pct * 10.0).round() / 10.0) as f32)
}

pub fn parse_proc_meminfo(text: &str) -> Option<(u64, u64)> {
    let mut mem_total_kb: Option<u64> = None;
    let mut mem_available_kb: Option<u64> = None;
    let mut mem_free_kb: Option<u64> = None;
    let mut buffers_kb: u64 = 0;
    let mut cached_kb: u64 = 0;

    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        let Some(val) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        match key {
            "MemTotal:" => mem_total_kb = Some(val),
            "MemAvailable:" => mem_available_kb = Some(val),
            "MemFree:" => mem_free_kb = Some(val),
            "Buffers:" => buffers_kb = val,
            "Cached:" => cached_kb = val,
            _ => {}
        }
    }

    let total_kb = mem_total_kb?;
    if total_kb == 0 {
        return None;
    }
    let avail_kb = mem_available_kb
        .or_else(|| mem_free_kb.map(|f| f.saturating_add(buffers_kb).saturating_add(cached_kb)))?;
    let used_kb = total_kb.saturating_sub(avail_kb);
    Some((used_kb.saturating_mul(1024), total_kb.saturating_mul(1024)))
}

pub fn parse_free_mem(text: &str) -> Option<(u64, u64)> {
    for line in text.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 3 && cols[0].eq_ignore_ascii_case("Mem:") {
            let total_kb = cols[1].parse::<u64>().ok()?;
            let used_kb = cols[2].parse::<u64>().ok()?;
            if total_kb == 0 {
                return None;
            }
            return Some((used_kb.saturating_mul(1024), total_kb.saturating_mul(1024)));
        }
    }
    None
}

pub fn parse_proc_net_dev(text: &str) -> Option<NetSample> {
    let mut total_rx: u64 = 0;
    let mut total_tx: u64 = 0;
    let mut found_iface = false;

    for line in text.lines() {
        let Some((iface, stats)) = line.split_once(':') else {
            continue;
        };
        let iface_name = iface.trim();
        if iface_name == "lo" || iface_name.is_empty() {
            continue;
        }
        let cols: Vec<u64> = stats
            .split_whitespace()
            .filter_map(|tok| tok.parse::<u64>().ok())
            .collect();
        if cols.len() >= 9 {
            total_rx = total_rx.saturating_add(cols[0]);
            total_tx = total_tx.saturating_add(cols[8]);
            found_iface = true;
        }
    }

    found_iface.then_some(NetSample {
        rx_bytes: total_rx,
        tx_bytes: total_tx,
    })
}

pub fn parse_df_line(text: &str) -> Option<(u64, u64, f32)> {
    let line = text.lines().map(str::trim).rfind(|l| !l.is_empty())?;
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 5 {
        return None;
    }
    let total_kb = cols[1].parse::<u64>().ok()?;
    let used_kb = cols[2].parse::<u64>().ok()?;
    if total_kb == 0 {
        return None;
    }
    let pct = cols[4]
        .trim_end_matches('%')
        .parse::<f32>()
        .unwrap_or_else(|_| ((used_kb as f64 / total_kb as f64) * 100.0) as f32);
    Some((
        used_kb.saturating_mul(1024),
        total_kb.saturating_mul(1024),
        pct,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_host_profiles_accurately() {
        assert_eq!(
            classify_host_probe("LINUX\n", "", Some(0)),
            HostProfile::LinuxStandard
        );
        assert_eq!(
            classify_host_probe("TERMUX\n", "", Some(0)),
            HostProfile::TermuxAndroid
        );
        assert_eq!(
            classify_host_probe("", "'if' is not recognized as an internal command", Some(1)),
            HostProfile::WindowsSsh
        );
        assert_eq!(
            classify_host_probe("", "bad command name if (line 1 column 1)", Some(1)),
            HostProfile::NetworkDevice
        );
        assert_eq!(
            classify_host_probe("UNKNOWN\n", "", Some(0)),
            HostProfile::Unknown
        );
    }

    #[test]
    fn parses_linux_telemetry_and_computes_cpu_and_network_deltas() {
        let sample1 = concat!(
            "===OS===\nArch Linux\n",
            "===USER===\naldn\n",
            "===CPU===\ncpu  1000 0 500 8500 0 0 0 0 0 0\n",
            "===MEM===\nMemTotal:       16384000 kB\nMemAvailable:    8192000 kB\n",
            "===NET===\nInter-|   Receive\n face |bytes\n",
            "  lo: 100 0 0 0 0 0 0 0 100 0 0 0 0 0 0 0\n",
            "  eth0: 10000 0 0 0 0 0 0 0 5000 0 0 0 0 0 0 0\n",
            "===DISK===\n/dev/nvme0n1p2  100000000  45000000  55000000  45% /\n"
        );
        let sample2 = concat!(
            "===OS===\nArch Linux\n",
            "===USER===\naldn\n",
            "===CPU===\ncpu  1200 0 600 9200 0 0 0 0 0 0\n",
            "===MEM===\nMemTotal:       16384000 kB\nMemAvailable:    8192000 kB\n",
            "===NET===\nInter-|   Receive\n face |bytes\n",
            "  eth0: 30000 0 0 0 0 0 0 0 15000 0 0 0 0 0 0 0\n",
            "===DISK===\n/dev/nvme0n1p2  100000000  45000000  55000000  45% /\n"
        );

        let mut delta = TelemetryDeltaState::default();
        let t0 = Instant::now();
        let snap1 =
            parse_telemetry_output("s-1", HostProfile::LinuxStandard, sample1, &mut delta, t0);
        assert!(!snap1.degraded);
        assert_eq!(snap1.os_name.as_deref(), Some("Arch Linux"));
        assert_eq!(snap1.username.as_deref(), Some("aldn"));
        assert_eq!(snap1.cpu_percent, None);
        assert_eq!(snap1.ram_used_bytes, Some(8_192_000 * 1024));
        assert_eq!(snap1.ram_total_bytes, Some(16_384_000 * 1024));
        assert_eq!(snap1.disk_percent, Some(45.0));

        let t1 = t0 + Duration::from_secs(2);
        let snap2 =
            parse_telemetry_output("s-1", HostProfile::LinuxStandard, sample2, &mut delta, t1);
        // CPU delta: busy +300, idle +700 => total +1000 => 30.0%
        assert_eq!(snap2.cpu_percent, Some(30.0));
        // Net delta over 2s: rx +20000 => 10000 B/s, tx +10000 => 5000 B/s
        assert_eq!(snap2.net_rx_bytes_per_sec, Some(10_000));
        assert_eq!(snap2.net_tx_bytes_per_sec, Some(5_000));
    }

    #[test]
    fn handles_termux_partial_metrics_without_errors() {
        // Android SELinux often blocks /proc/stat and /proc/net/dev
        let termux_out = concat!(
            "===OS===\nTermux 5.15.74-android13\n",
            "===USER===\nu0_a241\n",
            "===CPU===\n",
            "===MEM===\nMemTotal:        8000000 kB\nMemAvailable:    3000000 kB\n",
            "===NET===\n",
            "===DISK===\n/data/data/com.termux 120000000 60000000 60000000 50% /data\n"
        );
        let mut delta = TelemetryDeltaState::default();
        let snap = parse_telemetry_output(
            "s-termux",
            HostProfile::TermuxAndroid,
            termux_out,
            &mut delta,
            Instant::now(),
        );
        assert!(!snap.degraded);
        assert_eq!(snap.os_name.as_deref(), Some("Termux 5.15.74-android13"));
        assert_eq!(snap.username.as_deref(), Some("u0_a241"));
        assert_eq!(snap.cpu_percent, None);
        assert_eq!(snap.net_rx_bytes_per_sec, None);
        assert_eq!(snap.ram_total_bytes, Some(8_000_000 * 1024));
        assert_eq!(snap.disk_percent, Some(50.0));
    }

    #[test]
    fn handles_termux_free_fallback_when_proc_meminfo_is_restricted() {
        let termux_free_out = concat!(
            "===OS===\nTermux 6.1.25-android14\n",
            "===USER===\nu0_a310\n",
            "===CPU===\n",
            "===MEM===\n",
            "               total        used        free      shared  buff/cache   available\n",
            "Mem:         8000000     4500000     1000000       50000     2500000     3200000\n",
            "Swap:        2097148           0     2097148\n",
            "===NET===\n",
            "===DISK===\n/data/data/com.termux 120000000 60000000 60000000 50% /data\n"
        );
        let mut delta = TelemetryDeltaState::default();
        let snap = parse_telemetry_output(
            "s-termux-free",
            HostProfile::TermuxAndroid,
            termux_free_out,
            &mut delta,
            Instant::now(),
        );
        assert!(!snap.degraded);
        assert_eq!(snap.ram_used_bytes, Some(4_500_000 * 1024));
        assert_eq!(snap.ram_total_bytes, Some(8_000_000 * 1024));
    }

    #[test]
    fn degrades_gracefully_on_malformed_or_empty_output() {
        let mut delta = TelemetryDeltaState::default();
        let snap = parse_telemetry_output(
            "s-bad",
            HostProfile::Unknown,
            "garbage output without markers\x00\u{fffd}",
            &mut delta,
            Instant::now(),
        );
        assert!(snap.degraded);
        assert!(snap.notice.is_some());
        assert_eq!(snap.cpu_percent, None);
        assert_eq!(snap.ram_total_bytes, None);
    }
}
