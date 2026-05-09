use std::net::Ipv4Addr;
use std::time::Duration;
use tauri::Manager;
use tokio::net::TcpStream;
use tokio::time::interval;

const BROADCAST_PORT: u16 = 34568;
const DISCOVERY_PORT_BASE: u16 = 34570;
const BROADCAST_INTERVAL_SECS: u64 = 3;

pub async fn start(handle: tauri::AppHandle) {
    let device_id = gen_id();
    let device_name = hostname();

    // Start TCP discovery service
    let h = handle.clone();
    let did = device_id.clone();
    let dname = device_name.clone();
    tokio::spawn(async move {
        start_tcp_discovery(h, did, dname).await;
    });

    // Start UDP broadcast
    let h = handle.clone();
    let did = device_id.clone();
    let dname = device_name.clone();
    tokio::spawn(async move {
        start_udp_broadcast(h, did, dname).await;
    });
}

async fn start_tcp_discovery(handle: tauri::AppHandle, device_id: String, device_name: String) {
    let mut port = DISCOVERY_PORT_BASE;
    let listener = loop {
        match tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port)).await {
            Ok(l) => break l,
            Err(_) => {
                port += 1;
                if port > DISCOVERY_PORT_BASE + 10 {
                    tracing::error!("无法启动TCP发现服务");
                    return;
                }
            }
        }
    };

    tracing::info!("TCP 发现服务已启动，端口 {}", port);

    let local_ip = get_local_ip();
    let port_val = {
        let state = handle.state::<crate::AppState>();
        let guard = state.tcp_port.lock().unwrap();
        *guard
    };

    loop {
        match listener.accept().await {
            Ok((socket, _)) => {
                let mut buf = vec![0u8; 1024];
                if let Ok(n) = socket.try_read(&mut buf) {
                    if n > 0 {
                        let response = serde_json::json!({
                            "type": "response",
                            "deviceId": device_id,
                            "deviceName": device_name,
                            "ip": local_ip,
                            "port": port_val,
                            "timestamp": std::time::UNIX_EPOCH.elapsed().unwrap().as_secs()
                        });
                        let _ = socket.try_write(response.to_string().as_bytes());
                    }
                }
            }
            Err(e) => {
                tracing::error!("TCP 发现服务错误: {}", e);
            }
        }
    }
}

async fn start_udp_broadcast(handle: tauri::AppHandle, device_id: String, device_name: String) {
    let socket = match tokio::net::UdpSocket::bind(format!("0.0.0.0:{}", BROADCAST_PORT)).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("UDP 广播绑定失败: {}", e);
            return;
        }
    };
    let _ = socket.set_broadcast(true);

    tracing::info!("UDP 设备发现已启动，端口 {}", BROADCAST_PORT);

    let mut tick = interval(Duration::from_secs(BROADCAST_INTERVAL_SECS));

    loop {
        tick.tick().await;
        let _local_ip = get_local_ip();
    let _port_val = {
        let state = handle.state::<crate::AppState>();
        let guard = state.tcp_port.lock().unwrap();
        *guard
    };
    let msg = serde_json::json!({
            "type": "discover",
            "deviceId": device_id,
            "deviceName": device_name,
            "timestamp": std::time::UNIX_EPOCH.elapsed().unwrap().as_secs()
        });
        let data = msg.to_string();
        let _ = socket.send_to(data.as_bytes(), format!("255.255.255.255:{}", BROADCAST_PORT)).await;
    }
}

pub async fn scan_lan() -> Vec<serde_json::Value> {
    let local_ip = get_local_ip();
    let parts: Vec<u8> = local_ip.octets().to_vec();
    let subnet = (parts[0], parts[1], parts[2]);

    let mut devices = Vec::new();
    let mut tasks = Vec::new();

    for i in 1..=254 {
        let ip = Ipv4Addr::new(subnet.0, subnet.1, subnet.2, i);
        if ip == local_ip {
            continue;
        }
        tasks.push(tokio::spawn(async move {
            scan_single_device(ip).await
        }));
    }

    for task in tasks {
        if let Ok(Some(dev)) = task.await {
            devices.push(dev);
        }
    }

    devices
}

async fn scan_single_device(ip: Ipv4Addr) -> Option<serde_json::Value> {
    for port_offset in 0..3 {
        let port = DISCOVERY_PORT_BASE + port_offset;
        match TcpStream::connect(format!("{}:{}", ip, port)).await {
            Ok(socket) => {
                let request = serde_json::json!({
                    "type": "discover",
                    "deviceId": "scanner",
                    "deviceName": "scanner"
                });
                if socket.try_write(request.to_string().as_bytes()).is_ok() {
                    let mut buf = vec![0u8; 1024];
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    if let Ok(n) = socket.try_read(&mut buf) {
                        if let Ok(response) = serde_json::from_str::<serde_json::Value>(
                            &String::from_utf8_lossy(&buf[..n])
                        ) {
                            if response["type"] == "response" {
                                return Some(serde_json::json!({
                                    "id": response["deviceId"],
                                    "name": format!("{} ({}:{})",
                                        response["deviceName"].as_str().unwrap_or("Unknown"),
                                        ip,
                                        response["port"].as_u64().unwrap_or(34567)
                                    ),
                                    "ip": ip.to_string(),
                                    "port": response["port"].as_u64().unwrap_or(34567),
                                }));
                            }
                        }
                    }
                }
            }
            Err(_) => continue,
        }
    }
    None
}

fn get_local_ip() -> Ipv4Addr {
    use std::net::UdpSocket;
    // Connect to a dummy address to get the local IP
    if let Ok(s) = UdpSocket::bind("0.0.0.0:0") {
        if s.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = s.local_addr() {
                return match addr.ip() {
                    std::net::IpAddr::V4(ip) => ip,
                    _ => Ipv4Addr::LOCALHOST,
                };
            }
        }
    }
    // Fallback: enumerate network interfaces
    for iface in local_ip_address::list_afinet_netifas().unwrap_or_default() {
        if let std::net::IpAddr::V4(ip) = iface.1 {
            if ip != Ipv4Addr::LOCALHOST && !ip.is_loopback() {
                return ip;
            }
        }
    }
    Ipv4Addr::LOCALHOST
}

fn hostname() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .or_else(|_| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .ok_or(std::env::VarError::NotPresent)
        })
        .unwrap_or_else(|_| "unknown".into())
}

fn gen_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos())
}
