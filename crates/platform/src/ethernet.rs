//! The wired network adapters, switched off and on as a whole, which Windows only lets an administrator do.
use crate::util::{reg_keys, reg_text, reg_u32};
use windows::core::{GUID, HSTRING};
use windows::Win32::Devices::DeviceAndDriverInstallation::{CM_Locate_DevNodeW, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS};
use windows::Win32::NetworkManagement::IpHelper::{ConvertInterfaceGuidToLuid, GetIfEntry2, MIB_IF_ROW2};
use windows::Win32::NetworkManagement::Ndis::{IfOperStatusNotPresent, NET_IF_ADMIN_STATUS_UP};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

pub const PAGE: &str = "ms-settings:network-ethernet";

/// Where the network adapters are listed, also those that are switched off and missing everywhere else.
const ADAPTERS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}";

/// The identifier of the adapter under this key, if it is a wired one that is in this computer.
fn wired(key: &str) -> Option<u128> {
    let path = format!(r"{ADAPTERS}\{key}");
    let number = |name| reg_u32(HKEY_LOCAL_MACHINE, &path, name);
    let text = |name| reg_text(HKEY_LOCAL_MACHINE, &path, name);
    // Ethernet on a cable (6 and 14), and hardware rather than something a program made up (4).
    if number("*IfType") != Some(6) || number("*PhysicalMediaType") != Some(14) || number("Characteristics")? & 4 == 0 {
        return None;
    }
    // Windows remembers adapters that have been pulled out.
    let mut node = 0;
    if unsafe { CM_Locate_DevNodeW(&mut node, &HSTRING::from(text("DeviceInstanceID")?), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
        return None;
    }
    u128::from_str_radix(&text("NetCfgInstanceId")?.replace(['{', '}', '-'], ""), 16).ok()
}

fn enabled(id: u128) -> bool {
    let mut row = MIB_IF_ROW2::default();
    unsafe {
        ConvertInterfaceGuidToLuid(&GUID::from_u128(id), &mut row.InterfaceLuid).is_ok()
            && GetIfEntry2(&mut row).is_ok()
            && row.OperStatus != IfOperStatusNotPresent
            && row.AdminStatus == NET_IF_ADMIN_STATUS_UP
    }
}

/// The adapters that are wired ones in this computer.
fn wired_ids() -> Vec<u128> {
    reg_keys(HKEY_LOCAL_MACHINE, ADAPTERS).iter().filter_map(|k| wired(k)).collect()
}

/// Whether any wired adapter is switched on. `None`: there is none.
pub fn get() -> Option<bool> {
    let ids = wired_ids();
    (!ids.is_empty()).then(|| ids.into_iter().map(enabled).reduce(|a, b| a || b).unwrap_or(false))
}

/// An interface identifier without the braces PowerShell puts around it: `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`.
fn canon(id: u128) -> String {
    let g = GUID::from_u128(id);
    let d = g.data4;
    format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}", g.data1, g.data2, g.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7])
}

/// The PowerShell command that switches exactly these adapters.
fn command(ids: &[u128], on: bool) -> String {
    let verb = if on { "Enable" } else { "Disable" };
    let list = ids.iter().map(|id| format!("'{}'", canon(*id))).collect::<Vec<_>>().join(",");
    format!(
        "$ids = @({list}); $a = @(Get-NetAdapter -IncludeHidden | Where-Object {{ $_.InterfaceGuid -and $_.InterfaceGuid.ToString().Trim('{{','}}') -in $ids }}); if ($a.Count -eq 0) {{ exit 2 }}; $a | {verb}-NetAdapter -Confirm:$false -ErrorAction Stop"
    )
}

/// Ask to switch all of them. Waits until Windows has its answer about the rights and the command has finished;
/// `false` if either did not work.
pub fn switch(on: bool) -> bool {
    let ids = wired_ids();
    if ids.is_empty() {
        return false;
    }
    // Nothing of this computer goes into what is run with more rights.
    let args = format!("-NoProfile -NonInteractive -Command \"{}\"", command(&ids, on));
    crate::util::run_unseen_wait(&crate::util::system(r"WindowsPowerShell\v1.0\powershell.exe"), &args, 20_000)
}

#[test]
fn identifiers_keep_their_shape() {
    let id = 0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00;
    assert_eq!(canon(id), "11223344-5566-7788-99aa-bbccddeeff00");
    let script = command(&[id], false);
    assert!(script.contains("$ids = @('11223344-5566-7788-99aa-bbccddeeff00')"), "{script}");
    assert!(script.contains("Trim('{','}') -in $ids"), "{script}");
    assert!(script.contains("Disable-NetAdapter -Confirm:$false -ErrorAction Stop"), "{script}");
}

#[test]
#[ignore = "reads the adapters of this computer"]
fn show_ethernet() {
    println!("{:?}", get());
}
