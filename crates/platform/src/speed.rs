//! On-demand connection speed test against Cloudflare's public speed endpoint. Only run when the user asks for it.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use windows::core::*;
use windows::Win32::Networking::WinHttp::*;

const HOST: &str = "speed.cloudflare.com";
pub const DOWN_BYTES: usize = 10_000_000;
pub const UP_BYTES: usize = 5_000_000;
const PING_ROUNDS: usize = 5;

type R<T> = std::result::Result<T, String>;
fn err(e: Error) -> String {
    if e.message() == "cancelled" {
        "cancelled".to_string()
    } else {
        e.message()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    pub ping_ms: f32,
    pub jitter_ms: f32,
    pub down_mbps: f32,
    pub up_mbps: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Ping,
    Down,
    Up,
}

struct Handle(*mut std::ffi::c_void);
impl Handle {
    fn new(p: *mut std::ffi::c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

fn session() -> R<Handle> {
    unsafe {
        let agent = HSTRING::from(concat!("Ardor/", env!("CARGO_PKG_VERSION")));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0)).map_err(err)?;
        // A slow or absent answer ends the test instead of holding the worker forever.
        WinHttpSetTimeouts(s.0, 4000, 5000, 8000, 10000).map_err(err)?;
        Ok(s)
    }
}

/// The request and the connection it belongs to. The request is first so that it is closed before its parent.
fn request(s: &Handle, verb: PCWSTR, path: &str) -> R<(Handle, Handle)> {
    unsafe {
        let c = Handle::new(WinHttpConnect(s.0, &HSTRING::from(HOST), 443, 0)).map_err(err)?;
        let r = Handle::new(WinHttpOpenRequest(c.0, verb, &HSTRING::from(path), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE)).map_err(err)?;
        Ok((r, c))
    }
}

fn check_status(r: &Handle) -> R<()> {
    unsafe {
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut()).map_err(err)?;
        if code != 200 {
            return Err(format!("HTTP {code}"));
        }
        Ok(())
    }
}

fn cancelled(cancel: &AtomicBool) -> R<()> {
    if cancel.load(Ordering::Relaxed) {
        Err("cancelled".into())
    } else {
        Ok(())
    }
}

/// Median of the round trips and the mean absolute difference between successive ones.
fn summarize(ms: &mut [f32]) -> (f32, f32) {
    if ms.is_empty() {
        return (0.0, 0.0);
    }
    let jitter = ms.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / (ms.len() - 1).max(1) as f32;
    ms.sort_by(|a, b| a.total_cmp(b));
    (ms[ms.len() / 2], jitter)
}

fn ping(s: &Handle, cancel: &AtomicBool) -> R<(f32, f32)> {
    let mut times = Vec::with_capacity(PING_ROUNDS);
    for i in 0..PING_ROUNDS {
        cancelled(cancel)?;
        let (r, _conn) = request(s, w!("GET"), "/__down?bytes=0")?;
        let started = Instant::now();
        unsafe {
            WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(err)?;
            WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(err)?;
        }
        check_status(&r)?;
        let mut buf = [0u8; 64];
        loop {
            let mut n = 0u32;
            unsafe { WinHttpReadData(r.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n).map_err(err)? };
            if n == 0 {
                break;
            }
        }
        if i > 0 {
            // The first round includes name resolution and the connection; the warm ones measure the path.
            times.push(started.elapsed().as_secs_f32() * 1000.0);
        }
    }
    Ok(summarize(&mut times))
}

fn download(s: &Handle, cancel: &AtomicBool, progress: &mut dyn FnMut(Stage, f32)) -> R<f32> {
    let (r, _conn) = request(s, w!("GET"), &format!("/__down?bytes={DOWN_BYTES}"))?;
    unsafe {
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(err)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(err)?;
    }
    check_status(&r)?;
    let started = Instant::now();
    let mut buf = [0u8; 32768];
    let mut total = 0usize;
    loop {
        cancelled(cancel)?;
        let mut n = 0u32;
        unsafe { WinHttpReadData(r.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n).map_err(err)? };
        if n == 0 {
            break;
        }
        total += n as usize;
        progress(Stage::Down, (total as f32 / DOWN_BYTES as f32).min(1.0));
    }
    let secs = started.elapsed().as_secs_f32().max(0.001);
    if total == 0 {
        return Err("empty response".into());
    }
    Ok(total as f32 * 8.0 / secs / 1_000_000.0)
}

fn upload(s: &Handle, cancel: &AtomicBool, progress: &mut dyn FnMut(Stage, f32)) -> R<f32> {
    let (r, _conn) = request(s, w!("POST"), "/__up")?;
    let chunk = vec![0xA5u8; 65536];
    let headers: Vec<u16> = format!("Content-Length: {UP_BYTES}\r\n").encode_utf16().collect();
    unsafe {
        WinHttpAddRequestHeaders(r.0, &headers, WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE).map_err(err)?;
        WinHttpSendRequest(r.0, None, None, 0, UP_BYTES as u32, 0).map_err(err)?;
    }
    let started = Instant::now();
    let mut sent = 0usize;
    while sent < UP_BYTES {
        cancelled(cancel)?;
        let n = (UP_BYTES - sent).min(chunk.len()) as u32;
        let mut wrote = 0u32;
        unsafe { WinHttpWriteData(r.0, Some(chunk.as_ptr() as _), n, &mut wrote).map_err(err)? };
        sent += wrote as usize;
        if wrote == 0 {
            break;
        }
        progress(Stage::Up, (sent as f32 / UP_BYTES as f32).min(1.0));
    }
    cancelled(cancel)?;
    unsafe { WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(err)? };
    check_status(&r)?;
    let mut buf = [0u8; 1024];
    loop {
        let mut n = 0u32;
        unsafe { WinHttpReadData(r.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n).map_err(err)? };
        if n == 0 {
            break;
        }
    }
    let secs = started.elapsed().as_secs_f32().max(0.001);
    Ok(sent as f32 * 8.0 / secs / 1_000_000.0)
}

/// Run the whole test: warm round trips, download and upload. `progress` hears the stage and how far it is.
pub fn run(cancel: &AtomicBool, progress: &mut dyn FnMut(Stage, f32)) -> R<Report> {
    let s = session()?;
    cancelled(cancel)?;
    progress(Stage::Ping, 0.0);
    let (ping_ms, jitter_ms) = ping(&s, cancel)?;
    progress(Stage::Ping, 1.0);
    cancelled(cancel)?;
    progress(Stage::Down, 0.0);
    let down_mbps = download(&s, cancel, progress)?;
    cancelled(cancel)?;
    progress(Stage::Up, 0.0);
    let up_mbps = upload(&s, cancel, progress)?;
    progress(Stage::Up, 1.0);
    Ok(Report { ping_ms, jitter_ms, down_mbps, up_mbps })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jitter_and_median_come_from_warm_rounds() {
        let (median, jitter) = summarize(&mut [30.0, 10.0, 20.0, 14.0]);
        assert_eq!(median, 20.0);
        assert!((jitter - (20.0 + 10.0 + 6.0) / 3.0).abs() < 0.001);
        assert_eq!(summarize(&mut []), (0.0, 0.0));
    }
    #[test]
    fn a_cancelled_test_stops_before_any_request() {
        let cancel = AtomicBool::new(true);
        assert_eq!(run(&cancel, &mut |_, _| {}), Err("cancelled".into()));
    }
}
