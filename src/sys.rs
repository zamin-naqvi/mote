//! Everything that differs between Windows, Linux and macOS.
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
        #[cfg(target_os = "macos")]
        {
            let mut path = bin.parent().map(|p| p.as_os_str().to_owned()).unwrap_or_default();
            if let Some(old) = std::env::var_os("DYLD_LIBRARY_PATH") {
                path.push(":");
                path.push(old);
            }
            cmd.env("DYLD_LIBRARY_PATH", path);
            // Own process group, so Mote can end the runtime and anything it started.
            cmd.process_group(0);
        }
        #[cfg(target_os = "linux")]
        unsafe {
            cmd.pre_exec(|| {
                // Kill the runtime when Mote exits, even after a crash.
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
    }
}

/// On macOS the app bundle is read-only, so Mote keeps its models next to its data and links
/// the bundled runtime in. Returns the folder that plays the role of the install folder.
#[cfg(target_os = "macos")]
pub fn mac_home(resources: &Path) -> std::io::Result<PathBuf> {
    let home = data_dir().ok_or_else(|| std::io::Error::other("No home folder"))?.join("app");
    std::fs::create_dir_all(home.join("models/whisper"))?;
    let link = home.join("runtime");
    let target = resources.join("runtime");
    if std::fs::read_link(&link).ok().as_deref() != Some(target.as_path()) {
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&target, &link)?;
    }
    for e in std::fs::read_dir(resources.join("models/whisper")).into_iter().flatten().flatten() {
        let to = home.join("models/whisper").join(e.file_name());
        if !to.exists() {
            let _ = std::fs::copy(e.path(), to);
        }
    }
    // Apps downloaded from the internet are quarantined; their helper tools need it cleared once.
    let _ = Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(&target).status();
    Ok(home)
}

/// Where chats, settings and generated media are stored.
pub fn data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Mote"))
    }
    #[cfg(target_os = "macos")]
    {
        home().map(|h| h.join("Library/Application Support/Mote"))
    }
    #[cfg(target_os = "linux")]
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
    let _ = Command::new(opener()).arg(folder).spawn();
}
pub fn opener() -> &'static str {
    if cfg!(windows) { "explorer.exe" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" }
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
    #[cfg(target_os = "macos")]
    {
        use std::sync::OnceLock;
        static TOTAL: OnceLock<u64> = OnceLock::new();
        let total = *TOTAL.get_or_init(|| {
            let out = Command::new("sysctl").args(["-n", "hw.memsize"]).output().ok();
            out.and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0)
        });
        // Free, inactive, speculative and purgeable pages can be reused right away.
        let stat = Command::new("vm_stat").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        let page = stat.split("page size of ").nth(1).and_then(|s| s.split_whitespace().next()).and_then(|n| n.parse::<u64>().ok()).unwrap_or(16384);
        let pages = |name: &str| stat.lines().find(|l| l.starts_with(name)).and_then(|l| l.split(':').nth(1)).and_then(|n| n.trim().trim_end_matches('.').parse::<u64>().ok()).unwrap_or(0);
        let free = (pages("Pages free") + pages("Pages inactive") + pages("Pages speculative") + pages("Pages purgeable")) * page;
        (total, free.min(total))
    }
    #[cfg(target_os = "linux")]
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
#[cfg(target_os = "linux")]
pub struct Job;
/// On macOS, runtimes start in their own process group; dropping the job ends that group.
#[cfg(target_os = "macos")]
pub struct Job(std::sync::Mutex<Vec<i32>>);
#[cfg(target_os = "macos")]
impl Drop for Job {
    fn drop(&mut self) {
        for pg in self.0.lock().unwrap().drain(..) {
            unsafe { libc::killpg(pg, libc::SIGKILL) };
        }
    }
}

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
    #[cfg(target_os = "linux")]
    pub fn new() -> std::io::Result<Self> {
        Ok(Job)
    }
    #[cfg(target_os = "macos")]
    pub fn new() -> std::io::Result<Self> {
        Ok(Job(std::sync::Mutex::new(vec![])))
    }
    #[cfg(target_os = "macos")]
    pub fn assign(&self, child: &std::process::Child) -> std::io::Result<()> {
        self.0.lock().unwrap().push(child.id() as i32);
        Ok(())
    }
    #[cfg(windows)]
    pub fn assign(&self, child: &std::process::Child) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        if unsafe { windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    pub fn assign(&self, _child: &std::process::Child) -> std::io::Result<()> {
        Ok(())
    }
}
