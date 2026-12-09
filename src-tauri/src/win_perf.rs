//! Keep VYBE's own WebView2 processes out of Windows "Efficiency mode".
//!
//! When a game is in the foreground, Windows/Chromium may put the (hidden)
//! YouTube Music renderer into EcoQoS with low priority. Under heavy game load
//! the page then can't refill the audio buffer in time and playback stutters
//! until something (like opening Start) wakes it. We only touch processes that
//! VYBE itself started: the WebView2 browser process (child of VYBE) and its
//! children. Nothing else on the system is modified.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetPriorityClass, OpenProcess, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation,
    IDLE_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
};

static LAST: Mutex<Option<Instant>> = Mutex::new(None);

/// All descendants of the current process (pid -> exe name).
fn descendants() -> Vec<(u32, String)> {
    let me = std::process::id();
    let mut parent_of: HashMap<u32, (u32, String)> = HashMap::new();
    // SAFETY: standard Toolhelp snapshot walk; the handle is closed below.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return vec![];
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                let name = String::from_utf16_lossy(&e.szExeFile[..len]);
                parent_of.insert(e.th32ProcessID, (e.th32ParentProcessID, name));
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    let mut ours: HashSet<u32> = HashSet::from([me]);
    // Expand until stable (process trees here are 2–3 levels deep).
    loop {
        let before = ours.len();
        for (pid, (ppid, _)) in &parent_of {
            if ours.contains(ppid) && *pid != *ppid {
                ours.insert(*pid);
            }
        }
        if ours.len() == before {
            break;
        }
    }
    ours.remove(&me);
    ours.into_iter()
        .filter_map(|pid| parent_of.get(&pid).map(|(_, n)| (pid, n.clone())))
        .collect()
}

fn unthrottle(pid: u32) -> bool {
    // SAFETY: we open a process we started, adjust two documented settings
    // and close the handle.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        // ControlMask = execution speed, StateMask = 0  => never EcoQoS.
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: 0,
        };
        let ok = SetProcessInformation(
            h,
            ProcessPowerThrottling,
            &state as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok();
        // Raise only if something lowered it; never above normal (the game
        // keeps priority).
        let pc = GetPriorityClass(h);
        if pc == IDLE_PRIORITY_CLASS.0 || pc == BELOW_NORMAL_PRIORITY_CLASS.0 {
            let _ = SetPriorityClass(h, NORMAL_PRIORITY_CLASS);
        }
        let _ = CloseHandle(h);
        ok
    }
}

/// Apply to all of VYBE's WebView2 processes. Cheap (one process snapshot);
/// rate-limited so frequent playback events don't repeat it.
pub fn keep_webview_responsive(force: bool) {
    {
        let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
        if !force && last.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return;
        }
        *last = Some(Instant::now());
    }
    let procs = descendants();
    let mut n = 0;
    for (pid, name) in &procs {
        if name.eq_ignore_ascii_case("msedgewebview2.exe") && unthrottle(*pid) {
            n += 1;
        }
    }
    #[cfg(debug_assertions)]
    eprintln!("[vybe] un-throttled {n}/{} WebView2 processes", procs.len());
    let _ = n;
}
