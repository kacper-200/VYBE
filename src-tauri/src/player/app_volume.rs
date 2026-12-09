//! Per-application volume through the Windows audio mixer (WASAPI audio
//! sessions) — the same control as "Volume mixer" in Windows settings.
//! Used for the Spotify source, whose desktop app exposes no volume over the
//! media-session API. Must be called on a COM-initialised thread.

use windows::core::Interface;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::{
    eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
    MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

fn exe_name(pid: u32) -> Option<String> {
    // SAFETY: query-only handle, closed before returning.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().map(|s| s.to_ascii_lowercase())
    }
}

/// All mixer volume controls belonging to processes named `exe`
/// (case-insensitive, e.g. "spotify.exe"), across every active output device.
fn sessions(exe: &str) -> Vec<ISimpleAudioVolume> {
    let exe = exe.to_ascii_lowercase();
    let mut out = Vec::new();
    // SAFETY: standard WASAPI enumeration on a COM thread.
    unsafe {
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return out;
        };
        let Ok(devices) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        let count = devices.GetCount().unwrap_or(0);
        for d in 0..count {
            let Ok(dev) = devices.Item(d) else { continue };
            let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(list) = mgr.GetSessionEnumerator() else { continue };
            let n = list.GetCount().unwrap_or(0);
            for i in 0..n {
                let Ok(ctl) = list.GetSession(i) else { continue };
                let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                let Ok(pid) = ctl2.GetProcessId() else { continue };
                if pid == 0 || exe_name(pid).as_deref() != Some(exe.as_str()) {
                    continue;
                }
                if let Ok(vol) = ctl.cast::<ISimpleAudioVolume>() {
                    out.push(vol);
                }
            }
        }
    }
    out
}

/// Current (volume 0–100, muted) of the app, if it has an audio session.
pub fn get(exe: &str) -> Option<(f64, bool)> {
    let s = sessions(exe);
    let v = s.first()?;
    // SAFETY: valid COM interface from `sessions`.
    unsafe {
        let level = v.GetMasterVolume().ok()?;
        let muted = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        Some(((level as f64 * 100.0).round(), muted))
    }
}

/// Set the app's volume (0–100). Returns false if the app has no audio session.
pub fn set(exe: &str, volume: f64) -> bool {
    let s = sessions(exe);
    let level = (volume.clamp(0.0, 100.0) / 100.0) as f32;
    for v in &s {
        // SAFETY: valid COM interface from `sessions`.
        unsafe {
            let _ = v.SetMasterVolume(level, std::ptr::null());
            if level > 0.0 {
                let _ = v.SetMute(false, std::ptr::null());
            }
        }
    }
    !s.is_empty()
}

pub fn toggle_mute(exe: &str) -> bool {
    let s = sessions(exe);
    let Some(first) = s.first() else { return false };
    // SAFETY: valid COM interfaces from `sessions`.
    unsafe {
        let muted = first.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        for v in &s {
            let _ = v.SetMute(!muted, std::ptr::null());
        }
    }
    true
}

#[cfg(test)]
mod tests {
    /// Manual check against a running app (read-only):
    /// `$env:VYBE_TEST_EXE="opera.exe"; cargo test app_volume -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_app_volume() {
        let exe = std::env::var("VYBE_TEST_EXE").unwrap_or_else(|_| "spotify.exe".into());
        // SAFETY: COM init for the test thread.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let v = super::get(&exe);
        println!("{exe}: {v:?}");
        assert!(v.is_some(), "{exe} has no audio session");
        // Write back the same value to exercise the setter without changing anything.
        assert!(super::set(&exe, v.unwrap().0));
        assert_eq!(super::get(&exe).map(|x| x.0), Some(v.unwrap().0));
    }
}
