//! Per-user logon autostart through Windows Task Scheduler, so Ardor starts at sign-in
//! without Explorer's serialized `Run` startup delay. No administrator rights are needed.
//!
//! The Task Scheduler COM interfaces are not enabled in the `windows` crate features this
//! workspace builds with, so the few objects used here are driven through their `IDispatch`
//! automation face, which every Task Scheduler interface implements.
use crate::util;
use ardor_core::APP;
use std::mem::ManuallyDrop;
use windows::core::{Error, IUnknown, Interface, BSTR, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{E_FAIL, RPC_E_CHANGED_MODE, VARIANT_FALSE, VARIANT_TRUE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT, DISPPARAMS,
};
use windows::Win32::System::Variant::{VariantClear, VARIANT, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_EMPTY, VT_I4, VT_UNKNOWN};

/// `TaskScheduler` coclass, whose default interface is `ITaskService`.
const CLSID_TASK_SCHEDULER: GUID = GUID::from_u128(0x0f87369f_a4e5_4cfc_bd3e_73e6154572dd);

// Values from the Task Scheduler type library.
const TASK_TRIGGER_LOGON: i32 = 9;
const TASK_ACTION_EXEC: i32 = 0;
const TASK_CREATE_OR_UPDATE: i32 = 6;
const TASK_LOGON_INTERACTIVE_TOKEN: i32 = 3;
const TASK_RUNLEVEL_LUA: i32 = 0;
const TASK_INSTANCES_IGNORE_NEW: i32 = 2;
/// `IDispatch::Invoke` property setters name their value argument this way.
const DISPID_PROPERTYPUT: i32 = -3;

/// Unique per-user scheduled task name so standard users on shared machines never collide.
pub fn task_name(sid: Option<&str>) -> String {
    match sid {
        Some(s) if !s.is_empty() => format!("{APP}-{s}"),
        _ => APP.to_string(),
    }
}

/// Wraps an executable path in double quotes once so Task Scheduler never splits paths with spaces.
pub fn quote_path(exe: &str) -> String {
    format!("\"{}\"", exe.trim_matches('"'))
}

struct ComGuard(bool);
impl ComGuard {
    fn new() -> crate::Result<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self(true))
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self(false))
        } else {
            Err(hr.into())
        }
    }
}
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// An automation value that frees what it holds (BSTR, interface pointer) on drop.
#[repr(transparent)]
struct Var(VARIANT);

impl Var {
    fn empty() -> Self {
        Self(VARIANT::default())
    }
    fn i32(value: i32) -> Self {
        let mut var = VARIANT::default();
        unsafe {
            let inner = &mut var.Anonymous.Anonymous;
            inner.vt = VT_I4;
            inner.Anonymous.lVal = value;
        }
        Self(var)
    }
    fn bool(value: bool) -> Self {
        let mut var = VARIANT::default();
        unsafe {
            let inner = &mut var.Anonymous.Anonymous;
            inner.vt = VT_BOOL;
            inner.Anonymous.boolVal = if value { VARIANT_TRUE } else { VARIANT_FALSE };
        }
        Self(var)
    }
    fn bstr(value: &str) -> Self {
        let mut var = VARIANT::default();
        unsafe {
            let inner = &mut var.Anonymous.Anonymous;
            inner.vt = VT_BSTR;
            inner.Anonymous.bstrVal = ManuallyDrop::new(BSTR::from(value));
        }
        Self(var)
    }
    fn object(value: &IDispatch) -> Self {
        let mut var = VARIANT::default();
        unsafe {
            let inner = &mut var.Anonymous.Anonymous;
            inner.vt = VT_DISPATCH;
            inner.Anonymous.pdispVal = ManuallyDrop::new(Some(value.clone()));
        }
        Self(var)
    }
    fn as_bool(&self) -> Option<bool> {
        unsafe {
            let inner = &self.0.Anonymous.Anonymous;
            (inner.vt == VT_BOOL).then_some(inner.Anonymous.boolVal.0 != 0)
        }
    }
    fn as_i32(&self) -> Option<i32> {
        unsafe {
            let inner = &self.0.Anonymous.Anonymous;
            (inner.vt == VT_I4).then_some(inner.Anonymous.lVal)
        }
    }
    fn as_string(&self) -> Option<String> {
        unsafe {
            let inner = &self.0.Anonymous.Anonymous;
            if inner.vt != VT_BSTR {
                return None;
            }
            let text: &BSTR = &inner.Anonymous.bstrVal;
            Some(text.to_string())
        }
    }
    /// Takes the interface out of the value, leaving it empty so dropping the value releases nothing twice.
    fn take_object(&mut self) -> Option<IDispatch> {
        unsafe {
            let inner = &mut self.0.Anonymous.Anonymous;
            if inner.vt == VT_DISPATCH {
                let slot: &mut Option<IDispatch> = &mut inner.Anonymous.pdispVal;
                let object = slot.take();
                inner.vt = VT_EMPTY;
                object
            } else if inner.vt == VT_UNKNOWN {
                let slot: &mut Option<IUnknown> = &mut inner.Anonymous.punkVal;
                let unknown = slot.take();
                inner.vt = VT_EMPTY;
                unknown.and_then(|u| u.cast::<IDispatch>().ok())
            } else {
                None
            }
        }
    }
}
impl Drop for Var {
    fn drop(&mut self) {
        unsafe {
            let _ = VariantClear(&mut self.0);
        }
    }
}

/// The dispatch id of a member of an automation object.
fn dispid(object: &IDispatch, name: &str) -> crate::Result<i32> {
    let wide = HSTRING::from(name);
    let names = [PCWSTR(wide.as_ptr())];
    let mut id = 0;
    unsafe { object.GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, 0, &mut id)? };
    Ok(id)
}

/// Calls a method or reads a property. arguments are given in declaration order.
fn call(object: &IDispatch, name: &str, flags: DISPATCH_FLAGS, mut args: Vec<Var>) -> crate::Result<Var> {
    let id = dispid(object, name)?;
    // `IDispatch` takes the arguments in reverse order.
    args.reverse();
    let params = DISPPARAMS { rgvarg: args.as_mut_ptr().cast(), rgdispidNamedArgs: std::ptr::null_mut(), cArgs: args.len() as u32, cNamedArgs: 0 };
    let mut result = Var::empty();
    unsafe {
        object.Invoke(id, &GUID::zeroed(), 0, flags, &params, Some(&mut result.0), None, None)?;
    }
    Ok(result)
}

/// Sets a property through its automation setter.
fn put(object: &IDispatch, name: &str, mut value: Var) -> crate::Result<()> {
    let id = dispid(object, name)?;
    let mut named = DISPID_PROPERTYPUT;
    let params = DISPPARAMS { rgvarg: std::ptr::from_mut(&mut value.0), rgdispidNamedArgs: &mut named, cArgs: 1, cNamedArgs: 1 };
    let mut result = Var::empty();
    unsafe {
        object.Invoke(id, &GUID::zeroed(), 0, DISPATCH_PROPERTYPUT, &params, Some(&mut result.0), None, None)?;
    }
    Ok(())
}

/// An object from a call that must return one.
fn object_of(mut value: Var) -> crate::Result<IDispatch> {
    value.take_object().ok_or_else(|| Error::from(E_FAIL))
}

fn connect() -> crate::Result<(ComGuard, IDispatch, IDispatch)> {
    let com = ComGuard::new()?;
    let unknown: IUnknown = unsafe { CoCreateInstance(&CLSID_TASK_SCHEDULER, None, CLSCTX_INPROC_SERVER)? };
    let service: IDispatch = unknown.cast()?;
    call(&service, "Connect", DISPATCH_METHOD, vec![Var::empty(), Var::empty(), Var::empty(), Var::empty()])?;
    let folder = object_of(call(&service, "GetFolder", DISPATCH_METHOD, vec![Var::bstr("\\")])?)?;
    Ok((com, service, folder))
}

fn query_named(name: &str) -> Option<(bool, String, String)> {
    let (_com, _service, folder) = connect().ok()?;
    let task = call(&folder, "GetTask", DISPATCH_METHOD, vec![Var::bstr(name)]).ok()?.take_object()?;
    let enabled = call(&task, "Enabled", DISPATCH_PROPERTYGET, vec![]).ok()?.as_bool()?;
    let definition = call(&task, "Definition", DISPATCH_PROPERTYGET, vec![]).ok()?.take_object()?;
    let actions = call(&definition, "Actions", DISPATCH_PROPERTYGET, vec![]).ok()?.take_object()?;
    let count = call(&actions, "Count", DISPATCH_PROPERTYGET, vec![]).ok()?.as_i32()?;
    if count < 1 {
        return None;
    }
    // COM Task Scheduler collections are 1-indexed.
    let action = call(&actions, "Item", DISPATCH_PROPERTYGET, vec![Var::i32(1)]).ok()?.take_object()?;
    let path = call(&action, "Path", DISPATCH_PROPERTYGET, vec![]).ok()?.as_string()?;
    let args = call(&action, "Arguments", DISPATCH_PROPERTYGET, vec![]).ok().and_then(|v| v.as_string()).unwrap_or_default();
    Some((enabled, path.trim_matches('"').to_string(), args))
}

/// Returns `(enabled, executable_path, arguments)` if the logon task exists.
pub fn query_task() -> Option<(bool, String, String)> {
    query_named(&task_name(util::own_sid().as_deref()))
}

fn register_named(name: &str, exe: &str, args: &str, sid: &str) -> crate::Result<()> {
    let (_com, service, folder) = connect()?;
    let definition = object_of(call(&service, "NewTask", DISPATCH_METHOD, vec![Var::i32(0)])?)?;

    let principal = object_of(call(&definition, "Principal", DISPATCH_PROPERTYGET, vec![])?)?;
    put(&principal, "UserId", Var::bstr(sid))?;
    put(&principal, "LogonType", Var::i32(TASK_LOGON_INTERACTIVE_TOKEN))?;
    put(&principal, "RunLevel", Var::i32(TASK_RUNLEVEL_LUA))?;

    let triggers = object_of(call(&definition, "Triggers", DISPATCH_PROPERTYGET, vec![])?)?;
    let trigger = object_of(call(&triggers, "Create", DISPATCH_METHOD, vec![Var::i32(TASK_TRIGGER_LOGON)])?)?;
    put(&trigger, "UserId", Var::bstr(sid))?;
    put(&trigger, "Delay", Var::bstr("PT0S"))?;
    put(&trigger, "Enabled", Var::bool(true))?;

    let actions = object_of(call(&definition, "Actions", DISPATCH_PROPERTYGET, vec![])?)?;
    let action = object_of(call(&actions, "Create", DISPATCH_METHOD, vec![Var::i32(TASK_ACTION_EXEC)])?)?;
    put(&action, "Path", Var::bstr(&quote_path(exe)))?;
    if !args.is_empty() {
        put(&action, "Arguments", Var::bstr(args))?;
    }

    let settings = object_of(call(&definition, "Settings", DISPATCH_PROPERTYGET, vec![])?)?;
    put(&settings, "DisallowStartIfOnBatteries", Var::bool(false))?;
    put(&settings, "StopIfGoingOnBatteries", Var::bool(false))?;
    // No 72-hour limit: Ardor is meant to stay until the user ends it.
    put(&settings, "ExecutionTimeLimit", Var::bstr("PT0S"))?;
    put(&settings, "MultipleInstances", Var::i32(TASK_INSTANCES_IGNORE_NEW))?;
    put(&settings, "Enabled", Var::bool(true))?;
    put(&settings, "StartWhenAvailable", Var::bool(true))?;
    put(&settings, "Priority", Var::i32(4))?;

    let registered = call(
        &folder,
        "RegisterTaskDefinition",
        DISPATCH_METHOD,
        vec![Var::bstr(name), Var::object(&definition), Var::i32(TASK_CREATE_OR_UPDATE), Var::empty(), Var::empty(), Var::i32(TASK_LOGON_INTERACTIVE_TOKEN), Var::empty()],
    )?;
    drop(registered);
    Ok(())
}

/// Creates or updates a zero-delay per-user logon task for `exe` with optional `args`.
pub fn register_task(exe: &str, args: &str) -> crate::Result<()> {
    let sid = util::own_sid().ok_or_else(|| Error::from(E_FAIL))?;
    register_named(&task_name(Some(&sid)), exe, args, &sid)
}

fn remove_named(name: &str) {
    let Ok((_com, _service, folder)) = connect() else { return };
    let _ = call(&folder, "DeleteTask", DISPATCH_METHOD, vec![Var::bstr(name), Var::i32(0)]);
}

/// Deletes the logon task if present.
pub fn remove_task() {
    let sid = util::own_sid();
    remove_named(&task_name(sid.as_deref()));
    if sid.is_some() {
        remove_named(APP);
    }
}

#[cfg(test)]
mod tests {
    use super::{quote_path, task_name};

    #[test]
    fn task_name_includes_user_sid_when_present() {
        assert_eq!(task_name(Some("S-1-5-21-100-200-300-1001")), "Ardor-S-1-5-21-100-200-300-1001");
        assert_eq!(task_name(Some("")), "Ardor");
        assert_eq!(task_name(None), "Ardor");
    }

    #[test]
    fn quote_path_wraps_once_without_doubling_quotes() {
        assert_eq!(quote_path(r"C:\My Apps\Ardor\ardor.exe"), r#""C:\My Apps\Ardor\ardor.exe""#);
        assert_eq!(quote_path(r#""C:\My Apps\Ardor\ardor.exe""#), r#""C:\My Apps\Ardor\ardor.exe""#);
    }

    #[test]
    #[ignore = "creates and removes a short-lived task in the current user's Task Scheduler"]
    fn registers_queries_and_removes_a_per_user_task() {
        use std::path::Path;
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                super::remove_named(&self.0);
            }
        }
        let sid = crate::util::own_sid().expect("the current user has a SID");
        let name = format!("{}-Test-{}", ardor_core::APP, std::process::id());
        let _cleanup = Cleanup(name.clone());
        let exe = r"C:\Windows\System32\cmd.exe";
        let args = "/c exit";
        super::remove_named(&name);
        assert!(super::query_named(&name).is_none());
        super::register_named(&name, exe, args, &sid).expect("register");
        let (enabled, path, found_args) = super::query_named(&name).expect("task found");
        assert!(enabled);
        assert_eq!(Path::new(&path), Path::new(exe));
        assert_eq!(found_args, args);
        super::remove_named(&name);
        assert!(super::query_named(&name).is_none(), "task removed");
    }
}
