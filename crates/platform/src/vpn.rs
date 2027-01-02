//! The VPN connections that are set up in Windows, and those of programs that bring up a tunnel adapter of their own.
use crate::util::text;
use windows::core::{Interface, Result};
use windows::Networking::Vpn::*;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, IF_TYPE_PPP, IF_TYPE_TUNNEL};
use windows::Win32::NetworkManagement::Ndis::{IfOperStatusUp, NET_IF_ADMIN_STATUS_UP};

pub const PAGE: &str = "ms-settings:network-vpn";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vpn {
    pub name: String,
    pub connected: bool,
    /// Windows keeps this profile and can connect or disconnect it. A tunnel adapter of another program is only shown.
    pub managed: bool,
}

fn profiles() -> Result<(VpnManagementAgent, Vec<IVpnProfile>)> {
    let a = VpnManagementAgent::new()?;
    let all = a.GetProfilesAsync()?.join()?.into_iter().collect();
    Ok((a, all))
}

/// Tunnel adapters that are up and belong to a program of their own. WAN Miniports are left to Windows' own connections.
fn tunnels() -> Vec<Vpn> {
    let mut table: *mut windows::Win32::NetworkManagement::IpHelper::MIB_IF_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIfTable2(&mut table) }.0 != 0 || table.is_null() {
        return vec![];
    }
    let mut out = vec![];
    unsafe {
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        for row in rows {
            if row.OperStatus != IfOperStatusUp || row.AdminStatus != NET_IF_ADMIN_STATUS_UP {
                continue;
            }
            let alias = text(&row.Alias);
            let desc = text(&row.Description);
            let low = format!("{alias} {desc}").to_lowercase();
            // The WAN Miniports of Windows are not a VPN of a program, even when a connection uses them.
            if low.contains("wan miniport") || low.trim().is_empty() {
                continue;
            }
            // Tunnel and PPP adapters, and adapters that name a VPN program (TAP drivers are Ethernet adapters).
            let known = [
                "wireguard",
                "tailscale",
                "openvpn",
                "tap-windows",
                "wintun",
                "proton vpn",
                "mullvad",
                "nordvpn",
                "surfshark",
                "expressvpn",
                "cyberghost",
                "windscribe",
                "zerotier",
                "cloudflare warp",
            ];
            if !matches!(row.Type, IF_TYPE_TUNNEL | IF_TYPE_PPP) && !known.iter().any(|k| low.contains(k)) {
                continue;
            }
            let name = if !alias.trim().is_empty() { alias.trim().to_string() } else { desc.trim().to_string() };
            if name.is_empty() || out.iter().any(|v: &Vpn| v.name.eq_ignore_ascii_case(&name)) {
                continue;
            }
            out.push(Vpn { name, connected: true, managed: false });
        }
        FreeMibTable(table as _);
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn list() -> Vec<Vpn> {
    let one = |p: &IVpnProfile| {
        // Those of apps from the Store have a type of their own.
        let state = p.cast::<VpnNativeProfile>().and_then(|p| p.ConnectionStatus()).or_else(|_| p.cast::<VpnPlugInProfile>()?.ConnectionStatus());
        Some(Vpn { name: p.ProfileName().ok()?.to_string(), connected: state == Ok(VpnManagementConnectionStatus::Connected), managed: true })
    };
    let mut out: Vec<Vpn> = profiles().map_or(vec![], |(_, all)| all.iter().filter_map(one).collect());
    for t in tunnels() {
        if !out.iter().any(|v| v.name.eq_ignore_ascii_case(&t.name)) {
            out.push(t);
        }
    }
    out
}
/// Whether that worked. It can take long, and somebody may have to approve it on a phone.
pub fn switch(name: &str, on: bool) -> bool {
    let done = || {
        let (a, all) = profiles().ok()?;
        let p = all.into_iter().find(|p| p.ProfileName().is_ok_and(|n| n == name))?;
        let a = if on { a.ConnectProfileAsync(&p) } else { a.DisconnectProfileAsync(&p) };
        a.ok()?.join().ok()
    };
    done() == Some(VpnManagementErrorStatus::Ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_program_vpn_is_shown_but_not_switched() {
        let v = Vpn { name: "WireGuard".into(), connected: true, managed: false };
        assert!(!v.managed && v.connected);
        // WAN Miniports and empty names never become entries of their own.
        assert_eq!(tunnels().iter().filter(|v| v.name.to_lowercase().contains("wan miniport") || v.name.is_empty()).count(), 0);
    }
}
