//! FUTAPP network tools: interfaces, DNS, ping, diagnostics, speed test.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct NetInterface {
    pub name: String,
    pub description: String,
    pub mac: String,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub is_up: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PingResult {
    pub target: String,
    pub address: Option<String>,
    pub replies: u32,
    pub loss_percent: f32,
    pub avg_ms: f32,
    pub min_ms: f32,
    pub max_ms: f32,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpeedTestResult {
    pub download_bytes_per_sec: f64,
    pub upload_bytes_per_sec: f64,
    pub latency_ms: f64,
    pub error: Option<String>,
}

/// Lists network interfaces with addresses using sysinfo.
pub fn list_interfaces() -> Vec<NetInterface> {
    let mut nets = sysinfo::Networks::new_with_refreshed_list();
    nets.refresh();
    // Group interfaces by name; sysinfo gives per-interface data.
    let mut map: std::collections::HashMap<String, NetInterface> = std::collections::HashMap::new();
    for (name, data) in nets.list() {
        let entry = map.entry(name.clone()).or_insert_with(|| NetInterface {
            name: name.clone(),
            description: String::new(),
            mac: String::new(),
            ipv4: vec![],
            ipv6: vec![],
            is_up: data.received() > 0 || data.transmitted() > 0,
        });
        for addr in data.mac_address().to_string().split(',') {
            let _ = addr;
        }
        entry.mac = data.mac_address().to_string();
        for ip in data.ip_networks() {
            let s = ip.addr.to_string();
            if s.contains(':') {
                entry.ipv6.push(s);
            } else {
                entry.ipv4.push(s);
            }
        }
    }
    let mut v: Vec<_> = map.into_values().collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// Resolves a hostname to addresses (system resolver).
pub async fn dns_lookup(host: &str) -> Result<Vec<String>, String> {
    let host = host.trim().to_string();
    if host.is_empty() {
        return Err("empty hostname".into());
    }
    tokio::task::spawn_blocking(move || {
        std::net::ToSocketAddrs::to_socket_addrs(&(host.as_str(), 80))
            .map(|iter| {
                let mut ips: Vec<String> = iter.map(|a| a.ip().to_string()).collect();
                ips.sort();
                ips.dedup();
                ips
            })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// TCP connect diagnostic to host:port with timing.
pub async fn tcp_check(host: &str, port: u16, timeout_ms: u64) -> Result<(bool, f64), String> {
    let addr = format!("{}:{}", host, port);
    let start = std::time::Instant::now();
    let res = tokio::time::timeout(
        std::time::Duration::from_millis(timeout_ms),
        tokio::net::TcpStream::connect(&addr),
    )
    .await;
    match res {
        Ok(Ok(_)) => Ok((true, start.elapsed().as_secs_f64() * 1000.0)),
        Ok(Err(_)) => Ok((false, start.elapsed().as_secs_f64() * 1000.0)),
        Err(_) => Ok((false, timeout_ms as f64)),
    }
}

/// ICMP ping via Windows IcmpSendEcho. Falls back to TCP:80 check on non-Windows.
pub async fn ping(host: &str, count: u32) -> PingResult {
    #[cfg(windows)]
    {
        ping_windows(host, count).await
    }
    #[cfg(not(windows))]
    {
        ping_tcp_fallback(host, count).await
    }
}

#[cfg(windows)]
async fn ping_windows(host: &str, count: u32) -> PingResult {
    use windows::Win32::NetworkManagement::IpHelper::{
        IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
    };

    let host = host.to_string();
    let host_for_err = host.clone();
    tokio::task::spawn_blocking(move || {
        let mut result = PingResult {
            target: host.clone(),
            address: None,
            replies: 0,
            loss_percent: 100.0,
            avg_ms: 0.0,
            min_ms: 0.0,
            max_ms: 0.0,
            error: None,
        };
        // IcmpSendEcho only supports IPv4; resolve the host first.
        let dest: Option<u32> = std::net::ToSocketAddrs::to_socket_addrs(&(host.as_str(), 0))
            .ok()
            .and_then(|iter| {
                iter.filter_map(|a| match a.ip() {
                    std::net::IpAddr::V4(v4) => Some(u32::from(v4)),
                    _ => None,
                })
                .next()
            });
        let Some(dest_addr) = dest else {
            result.error = Some("could not resolve an IPv4 address".into());
            return result;
        };
        result.address = Some(std::net::Ipv4Addr::from(dest_addr).to_string());
        unsafe {
            let handle = match IcmpCreateFile() {
                Ok(h) => h,
                Err(e) => {
                    result.error = Some(format!("IcmpCreateFile: {}", e));
                    return result;
                }
            };
            let mut times = Vec::new();
            for _ in 0..count.max(1) {
                let mut reply_buf = vec![0u8; 1024];
                let ret = IcmpSendEcho(
                    handle,
                    dest_addr,
                    std::ptr::null(),
                    0,
                    None,
                    reply_buf.as_mut_ptr() as *mut _,
                    reply_buf.len() as u32,
                    2000,
                );
                if ret == 0 {
                    result.error = Some("IcmpSendEcho failed".into());
                    break;
                }
                // ICMP_ECHO_REPLY: Address(4), Status(4), RoundTripTime(4) -> RTT at offset 8.
                let rtt =
                    u32::from_le_bytes([reply_buf[8], reply_buf[9], reply_buf[10], reply_buf[11]]);
                if rtt > 0 {
                    times.push(rtt as f32);
                }
            }
            let _ = IcmpCloseHandle(handle);
            result.replies = times.len() as u32;
            result.loss_percent = if count == 0 {
                100.0
            } else {
                100.0 * (1.0 - times.len() as f32 / count as f32)
            };
            if !times.is_empty() {
                result.avg_ms = times.iter().sum::<f32>() / times.len() as f32;
                result.min_ms = times.iter().cloned().fold(f32::INFINITY, f32::min);
                result.max_ms = times.iter().cloned().fold(0.0f32, f32::max);
            }
            result
        }
    })
    .await
    .unwrap_or_else(|e| PingResult {
        target: host_for_err,
        address: None,
        replies: 0,
        loss_percent: 100.0,
        avg_ms: 0.0,
        min_ms: 0.0,
        max_ms: 0.0,
        error: Some(e.to_string()),
    })
}

#[cfg(not(windows))]
async fn ping_tcp_fallback(host: &str, count: u32) -> PingResult {
    let mut times = Vec::new();
    for _ in 0..count.max(1) {
        if let Ok((ok, ms)) = tcp_check(host, 80, 2000).await {
            if ok {
                times.push(ms as f32);
            }
        }
    }
    PingResult {
        target: host.to_string(),
        address: None,
        replies: times.len() as u32,
        loss_percent: 100.0 - (times.len() as f32 / count.max(1) as f32) * 100.0,
        avg_ms: if times.is_empty() {
            0.0
        } else {
            times.iter().sum::<f32>() / times.len() as f32
        },
        min_ms: times.iter().cloned().fold(0.0f32, f32::min),
        max_ms: times.iter().cloned().fold(0.0f32, f32::max),
        error: None,
    }
}

/// Simple download speed test against a configurable URL (default: Cloudflare speed test).
pub async fn speed_test(download_url: Option<String>, timeout_secs: u64) -> SpeedTestResult {
    let url =
        download_url.unwrap_or_else(|| "https://speed.cloudflare.com/__down?bytes=25000000".into());
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return SpeedTestResult {
                download_bytes_per_sec: 0.0,
                upload_bytes_per_sec: 0.0,
                latency_ms: 0.0,
                error: Some(e.to_string()),
            }
        }
    };
    let start = std::time::Instant::now();
    match client.get(&url).send().await {
        Ok(resp) => {
            let latency = start.elapsed().as_secs_f64() * 1000.0;
            match resp.bytes().await {
                Ok(bytes) => {
                    let secs = start.elapsed().as_secs_f64().max(0.001);
                    SpeedTestResult {
                        download_bytes_per_sec: bytes.len() as f64 / secs,
                        upload_bytes_per_sec: 0.0, // upload test requires a POST endpoint
                        latency_ms: latency,
                        error: None,
                    }
                }
                Err(e) => SpeedTestResult {
                    download_bytes_per_sec: 0.0,
                    upload_bytes_per_sec: 0.0,
                    latency_ms: latency,
                    error: Some(e.to_string()),
                },
            }
        }
        Err(e) => SpeedTestResult {
            download_bytes_per_sec: 0.0,
            upload_bytes_per_sec: 0.0,
            latency_ms: 0.0,
            error: Some(e.to_string()),
        },
    }
}
