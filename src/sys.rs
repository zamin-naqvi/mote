//! Everything that differs between Windows and Linux.
use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// Executable file name for a bundled runtime, e.g. `llama-server` -> `llama-server.exe` on Windows.
pub fn exe(dir: &Path, name: &str) -> PathBuf {
    if cfg!(windows) { dir.join(format!("{name}.exe")) } else { dir.join(name) }
}

/// Prepare a runtime process: no console window on Windows; on Linux, find the
/// runtime's shared libraries next to it and end the process if Mote dies.
pub fn background(cmd: &mut Command, bin: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = bin;
        cmd.creation_flags(0x08000000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        if let Some(lib) = bin.parent() {
            let mut path = lib.as_os_str().to_owned();
            if let Some(old) = std::env::var_os("LD_LIBRARY_PATH") {
                path.push(":");
                path.push(old);
            }
            cmd.env("LD_LIBRARY_PATH", path);
        }
        unsafe {
            cmd.pre_exec(|| {
                // Kill the runtime when Mote exits, even after a crash.
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
    }
}

/// Where chats, settings and generated media are stored.
pub fn data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Mote"))
    }
    #[cfg(unix)]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home().map(|h| h.join(".local/share")))
            .map(|p| p.join("mote"))
    }
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Show a folder in the system file manager.
pub fn reveal(folder: &Path) {
    let opener = if cfg!(windows) { "explorer.exe" } else { "xdg-open" };
    let _ = Command::new(opener).arg(folder).spawn();
}

/// Total and available physical memory in bytes.
pub fn memory() -> (u64, u64) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as _, ..Default::default() };
        GlobalMemoryStatusEx(&mut s);
        (s.ullTotalPhys, s.ullAvailPhys)
    }
    #[cfg(unix)]
    {
        let info = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let field = |name: &str| {
            info.lines()
                .find(|l| l.starts_with(name))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|n| n.parse::<u64>().ok())
                .map_or(0, |kb| kb * 1024)
        };
        (field("MemTotal:"), field("MemAvailable:"))
    }
}

/// Handle that keeps child processes tied to Mote's lifetime on Windows.
#[cfg(windows)]
pub struct Job(std::os::windows::io::OwnedHandle);
#[cfg(unix)]
pub struct Job;

impl Job {
    #[cfg(windows)]
    pub fn new() -> std::io::Result<Self> {
        use std::os::windows::io::{FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::*;
        unsafe {
            let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if raw.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let handle = OwnedHandle::from_raw_handle(raw);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&info) as u32,
            ) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Job(handle))
        }
    }
    #[cfg(unix)]
    pub fn new() -> std::io::Result<Self> {
        Ok(Job)
    }
    #[cfg(windows)]
    pub fn assign(&self, child: &std::process::Child) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        if unsafe { windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(unix)]
    pub fn assign(&self, _child: &std::process::Child) -> std::io::Result<()> {
        Ok(())
    }
}
