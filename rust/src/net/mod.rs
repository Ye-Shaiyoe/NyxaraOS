use crate::logln;
use alloc::format;
use alloc::vec::Vec;
use core::cell::UnsafeCell;

pub mod arp;
pub mod dhcp;
pub mod dns;
pub mod ethernet;
pub mod http;
pub mod icmp;
pub mod ipv4;
pub mod tcp;
pub mod udp;

pub use self::dhcp::{request_lease, DhcpLease};
pub use self::dns::resolve as dns_resolve;
pub use self::ethernet::{format_mac, MacAddress, BROADCAST_MAC, ETHERTYPE_ARP, ETHERTYPE_IPV4};
pub use self::http::{fetch, handle_http_request};
pub use self::icmp::send_ping;
pub use self::ipv4::{format_ip, parse_ip, Ipv4Address, PROTO_ICMP, PROTO_TCP, PROTO_UDP};

extern "C" {
    pub fn rtl8139_is_active() -> i32;
    pub fn rtl8139_has_packet() -> i32;
    pub fn rtl8139_get_mac(mac_out: *mut u8) -> i32;
    pub fn rtl8139_send_packet(data: *const u8, len: u32) -> i32;
    pub fn rtl8139_receive_packet(buf: *mut u8, max_len: u32) -> i32;
    pub fn rtl8139_get_stats(
        rx_pkts: *mut u32,
        tx_pkts: *mut u32,
        rx_bytes: *mut u32,
        tx_bytes: *mut u32,
    );
    pub fn timer_get_uptime_ms() -> u32;
}

#[derive(Debug, Clone, Copy)]
pub struct NetConfig {
    pub mac: MacAddress,
    pub ip: Ipv4Address,
    pub netmask: Ipv4Address,
    pub gateway: Ipv4Address,
    pub dns: Ipv4Address,
    pub is_up: bool,
}

struct SafeNet(UnsafeCell<Option<NetConfig>>);
unsafe impl Sync for SafeNet {}

static NET_STATE: SafeNet = SafeNet(UnsafeCell::new(None));

pub fn active_driver_name() -> &'static str {
    if crate::drivers::e1000::is_active() {
        "e1000"
    } else if unsafe { rtl8139_is_active() != 0 } {
        "rtl8139"
    } else {
        "none"
    }
}

pub fn is_card_active() -> bool {
    crate::drivers::e1000::is_active() || unsafe { rtl8139_is_active() != 0 }
}

pub fn get_config() -> Option<NetConfig> {
    unsafe { *NET_STATE.0.get() }
}

pub fn get_stats() -> (u32, u32, u32, u32) {
    if crate::drivers::e1000::is_active() {
        return crate::drivers::e1000::get_stats();
    }
    let mut rx_pkts = 0u32;
    let mut tx_pkts = 0u32;
    let mut rx_bytes = 0u32;
    let mut tx_bytes = 0u32;
    unsafe {
        rtl8139_get_stats(&mut rx_pkts, &mut tx_pkts, &mut rx_bytes, &mut tx_bytes);
    }
    (rx_pkts, tx_pkts, rx_bytes, tx_bytes)
}

pub fn update_config(ip: Ipv4Address, netmask: Ipv4Address, gateway: Ipv4Address) {
    unsafe {
        if let Some(cfg) = (&mut *NET_STATE.0.get()).as_mut() {
            cfg.ip = ip;
            cfg.netmask = netmask;
            cfg.gateway = gateway;
            save_config_to_vfs(cfg);
        }
    }
}

pub fn update_config_all(
    ip: Ipv4Address,
    netmask: Ipv4Address,
    gateway: Ipv4Address,
    dns: Ipv4Address,
) {
    unsafe {
        if let Some(cfg) = (&mut *NET_STATE.0.get()).as_mut() {
            cfg.ip = ip;
            cfg.netmask = netmask;
            cfg.gateway = gateway;
            cfg.dns = dns;
            save_config_to_vfs(cfg);
        }
    }
}

pub fn save_config_to_vfs(cfg: &NetConfig) {
    logln!("[Nyxara Net] Formatting IP...");
    let ip = format_ip(&cfg.ip);
    logln!("[Nyxara Net] Formatting netmask...");
    let netmask = format_ip(&cfg.netmask);
    logln!("[Nyxara Net] Formatting gateway...");
    let gateway = format_ip(&cfg.gateway);
    logln!("[Nyxara Net] Formatting DNS...");
    let dns = format_ip(&cfg.dns);
    logln!("[Nyxara Net] Formatting MAC...");
    let mac = format_mac(&cfg.mac);
    logln!("[Nyxara Net] Formatting network configuration...");
    let content = format!(
        "INTERFACE=eth0\nIP={}\nNETMASK={}\nGATEWAY={}\nDNS={}\nMAC={}\n",
        ip, netmask, gateway, dns, mac
    );
    logln!("[Nyxara Net] Writing network.conf...");
    let _ = crate::vfs::write_file("/etc/network.conf", content.as_bytes());

    logln!("[Nyxara Net] Formatting resolv.conf...");
    let resolv = format!("nameserver {}\n", format_ip(&cfg.dns));
    logln!("[Nyxara Net] Writing resolv.conf...");
    let _ = crate::vfs::write_file("/etc/resolv.conf", resolv.as_bytes());
    logln!("[Nyxara Net] Network configuration saved.");
}

pub fn init() {
    logln!("[Nyxara Net] Selecting active network driver...");
    let mut mac = [0x52, 0x54, 0x00, 0x12, 0x34, 0x56];
    let use_e1000 = crate::drivers::e1000::is_active();
    let active = use_e1000 || unsafe { rtl8139_is_active() != 0 };

    if use_e1000 {
        logln!("[Nyxara Net] Using pure-Rust Intel E1000 backend.");
        mac = crate::drivers::e1000::get_mac();
    } else if active {
        logln!("[Nyxara Net] Using RTL8139 backend.");
        unsafe {
            rtl8139_get_mac(mac.as_mut_ptr());
        }
    }
    logln!("[Nyxara Net] Building default configuration...");

    let mut cfg = NetConfig {
        mac,
        ip: [10, 0, 2, 15],
        netmask: [255, 255, 255, 0],
        gateway: [10, 0, 2, 2],
        dns: [10, 0, 2, 3],
        is_up: active,
    };

    logln!("[Nyxara Net] Loading network configuration...");
    if let Some(data) = crate::vfs::read_file("/etc/network.conf") {
        if let Ok(text) = core::str::from_utf8(&data) {
            for line in text.lines() {
                let parts: Vec<&str> = line.splitn(2, '=').collect();
                if parts.len() == 2 {
                    let key = parts[0].trim();
                    let val = parts[1].trim();
                    match key {
                        "IP" => {
                            if let Some(ip) = parse_ip(val) {
                                cfg.ip = ip;
                            }
                        }
                        "NETMASK" => {
                            if let Some(m) = parse_ip(val) {
                                cfg.netmask = m;
                            }
                        }
                        "GATEWAY" => {
                            if let Some(gw) = parse_ip(val) {
                                cfg.gateway = gw;
                            }
                        }
                        "DNS" => {
                            if let Some(dns) = parse_ip(val) {
                                cfg.dns = dns;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    } else {
        logln!("[Nyxara Net] Saving default configuration...");
        save_config_to_vfs(&cfg);
    }

    logln!(
        "[Nyxara Net] Initialized modern network stack on eth0 (MAC: {}, IP: {})",
        format_mac(&cfg.mac),
        format_ip(&cfg.ip)
    );

    unsafe {
        *NET_STATE.0.get() = Some(cfg);
    }
}

pub fn send_raw(bytes: &[u8]) -> Result<(), &'static str> {
    if crate::drivers::e1000::is_active() {
        return crate::drivers::e1000::send_packet(bytes);
    }
    if !is_card_active() {
        return Err("Network card inactive");
    }
    let res = unsafe { rtl8139_send_packet(bytes.as_ptr(), bytes.len() as u32) };
    if res < 0 {
        Err("Failed to send frame")
    } else {
        Ok(())
    }
}

pub fn ipv4_send(dst_ip: Ipv4Address, proto: u8, payload: Vec<u8>) -> Result<(), &'static str> {
    let cfg = match get_config() {
        Some(c) => c,
        None => return Err("Network uninitialized"),
    };

    let next_hop = ipv4::route_destination(dst_ip, cfg.ip, cfg.netmask, cfg.gateway);
    let dest_mac = if dst_ip == [255, 255, 255, 255] || next_hop == [255, 255, 255, 255] {
        BROADCAST_MAC
    } else {
        match arp::resolve(next_hop, 1000) {
            Ok(m) => m,
            Err(_) => BROADCAST_MAC,
        }
    };

    let id = ipv4::next_packet_id();
    let max_payload = ipv4::MTU - 20;
    let mut off = 0usize;
    loop {
        let end = core::cmp::min(off + max_payload, payload.len());
        let more = end < payload.len();
        let flags_frag = 0x4000u16 | if more { 0x2000 } else { 0 } | ((off / 8) as u16 & 0x1FFF);

        let ip_pkt = ipv4::Ipv4Packet {
            tos: 0,
            id,
            flags_frag,
            ttl: 64,
            proto,
            src: cfg.ip,
            dst: dst_ip,
            payload: payload[off..end].to_vec(),
        };

        let frame = ethernet::EthernetFrame {
            dest: dest_mac,
            src: cfg.mac,
            ethertype: ETHERTYPE_IPV4,
            payload: ip_pkt.to_bytes(),
        };

        send_raw(&frame.to_bytes())?;
        off = end;
        if !more {
            return Ok(());
        }
    }
}

pub fn poll() {
    if !is_card_active() {
        return;
    }

    let cfg = match get_config() {
        Some(c) => c,
        None => return,
    };

    let mut rx_buf = [0u8; 2048];
    let use_e1000 = crate::drivers::e1000::is_active();

    while if use_e1000 {
        crate::drivers::e1000::has_packet()
    } else {
        unsafe { rtl8139_has_packet() != 0 }
    } {
        let n = if use_e1000 {
            crate::drivers::e1000::receive_packet(&mut rx_buf) as i32
        } else {
            unsafe { rtl8139_receive_packet(rx_buf.as_mut_ptr(), 1536) }
        };
        if n <= 0 {
            break;
        }

        let frame = match ethernet::EthernetFrame::parse(&rx_buf[..n as usize]) {
            Some(f) => f,
            None => continue,
        };

        match frame.ethertype {
            ETHERTYPE_ARP => {
                if let Some(arp_pkt) = arp::ArpPacket::parse(&frame.payload) {
                    if let Some(reply_bytes) = arp::handle_packet(&arp_pkt, &cfg.mac, &cfg.ip) {
                        let _ = send_raw(&reply_bytes);
                    }
                }
            }
            ETHERTYPE_IPV4 => {
                if let Some(ip_pkt) = ipv4::receive(&frame.payload) {
                    let is_for_us = ip_pkt.dst == cfg.ip
                        || ip_pkt.dst == [255, 255, 255, 255]
                        || (ip_pkt.dst[3] == 255 && ip_pkt.dst[0..3] == cfg.ip[0..3]);

                    if is_for_us {
                        match ip_pkt.proto {
                            PROTO_ICMP => icmp::handle_packet(&ip_pkt, &cfg.ip),
                            PROTO_UDP => udp::handle_packet(&ip_pkt),
                            PROTO_TCP => tcp::handle_packet(&ip_pkt),
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }

    tcp::retransmit_tick();
}
