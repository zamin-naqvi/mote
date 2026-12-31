//! Agent tools: files, commands and computer control, limited to folders the user allows.
//! Commands run in an OS sandbox (an AppContainer on Windows, bubblewrap on Linux) that can
//! only reach those folders and has no network access.
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    time::Duration,
};

const READ_LIMIT: usize = 60_000;
const OUTPUT_LIMIT: usize = 20_000;

pub struct Policy {
    pub folders: Vec<PathBuf>,
    pub write: bool,
}
/// Strip the `\\?\` prefix Windows adds to canonical paths, for display and for tools that dislike it.
pub fn plain(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p.to_owned(),
    }
}
impl Policy {
    pub fn from(v: &Value) -> Policy {
        let folders = v["folders"].as_array().into_iter().flatten().filter_map(|f| f.as_str()).map(PathBuf::from)
            .filter_map(|p| p.canonicalize().ok()).filter(|p| p.is_dir()).collect();
        Policy { folders, write: v["write"] == true }
    }
    /// Resolve a path the model gave and refuse anything outside the allowed folders.
    pub fn resolve(&self, raw: &str, write: bool) -> Result<PathBuf, String> {
        let Some(root) = self.folders.first() else { return Err("No folder is shared with the agent. Add one in Settings > Agent.".into()) };
        if write && !self.write {
            return Err("Editing is turned off. The user can allow edits in Settings > Agent.".into());
        }
        let raw = raw.trim().trim_matches('"');
        let p = Path::new(raw);
        let joined = if p.is_absolute() { p.to_owned() } else { root.join(p) };
        if joined.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err("Paths with .. are not allowed.".into());
        }
        // Canonicalize the deepest existing ancestor, so new files can be created safely.
        let mut existing = joined.clone();
        let mut rest = vec![];
        while !existing.exists() {
            rest.push(existing.file_name().ok_or("Invalid path")?.to_owned());
            existing = existing.parent().ok_or("Invalid path")?.to_owned();
        }
        let mut full = existing.canonicalize().map_err(|e| e.to_string())?;
        for part in rest.into_iter().rev() {
            full.push(part);
        }
        if !self.folders.iter().any(|f| full.starts_with(f)) {
            return Err(format!("{} is outside the folders shared with the agent.", plain(&full).display()));
        }
        Ok(full)
    }
}

pub fn list_files(policy: &Policy, path: &str) -> Result<String, String> {
    let dir = policy.resolve(if path.is_empty() { "." } else { path }, false)?;
    let mut rows: Vec<(bool, String, u64)> = fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| {
        let m = e.metadata().ok();
        (m.as_ref().is_some_and(|m| m.is_dir()), e.file_name().to_string_lossy().into_owned(), m.map_or(0, |m| m.len()))
    }).collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    let total = rows.len();
    let mut out = format!("{}\n", plain(&dir).display());
    for (d, name, size) in rows.into_iter().take(400) {
        out += &if d { format!("  {name}/\n") } else { format!("  {name}  ({size} bytes)\n") };
    }
    if total > 400 {
        out += &format!("  … {} more\n", total - 400);
    }
    Ok(out)
}
pub fn read_file(policy: &Policy, path: &str, start: usize, lines: usize) -> Result<String, String> {
    let file = policy.resolve(path, false)?;
    if file.is_dir() {
        return list_files(policy, path);
    }
    let text = match crate::knowledge::extract(&file) {
        Some(pages) if pages.len() > 1 => pages.iter().enumerate().map(|(i, p)| format!("--- page {} ---\n{}", i + 1, p.trim())).collect::<Vec<_>>().join("\n"),
        Some(pages) => pages.concat(),
        None => return Err("This file is not text, code or PDF.".into()),
    };
    let all: Vec<&str> = text.lines().collect();
    let from = start.saturating_sub(1).min(all.len());
    let to = if lines == 0 { all.len() } else { (from + lines).min(all.len()) };
    let mut out = String::new();
    for (i, l) in all[from..to].iter().enumerate() {
        if out.len() > READ_LIMIT {
            out += &format!("… truncated at line {}. Read again with start_line to see more ({} lines in total).", from + i, all.len());
            break;
        }
        out += &format!("{:>5} {}\n", from + i + 1, l);
    }
    Ok(if out.is_empty() { "(empty file)".into() } else { out })
}
pub fn write_file(policy: &Policy, path: &str, content: &str) -> Result<String, String> {
    let file = policy.resolve(path, true)?;
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&file, content).map_err(|e| e.to_string())?;
    Ok(format!("Wrote {} bytes to {}", content.len(), plain(&file).display()))
}
pub fn edit_file(policy: &Policy, path: &str, old: &str, new: &str) -> Result<String, String> {
    let file = policy.resolve(path, true)?;
    let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
    if old.is_empty() {
        return Err("old_text is empty. Use write_file to create a file.".into());
    }
    let count = text.matches(old).count();
    // Models often get line endings wrong; retry with the file's own.
    let (old, new) = if count == 0 && text.contains("\r\n") { (old.replace('\n', "\r\n"), new.replace('\n', "\r\n")) } else { (old.to_owned(), new.to_owned()) };
    match text.matches(&old).count() {
        0 => Err("old_text was not found. Read the file again and copy the exact text.".into()),
        1 => {
            fs::write(&file, text.replacen(&old, &new, 1)).map_err(|e| e.to_string())?;
            Ok(format!("Edited {}", plain(&file).display()))
        }
        n => Err(format!("old_text appears {n} times. Include more surrounding lines so it is unique.")),
    }
}
pub fn search_files(policy: &Policy, query: &str, path: &str) -> Result<String, String> {
    let root = policy.resolve(if path.is_empty() { "." } else { path }, false)?;
    let needle = query.to_lowercase();
    if needle.trim().is_empty() {
        return Err("Give some text to search for.".into());
    }
    let mut stack = vec![root];
    let (mut out, mut hits, mut files) = (String::new(), 0, 0);
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') || ["node_modules", "target", "__pycache__", "venv"].contains(&name.as_str()) {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            files += 1;
            if files > 20000 || hits >= 100 {
                break;
            }
            if name.contains(&needle) {
                out += &format!("{} (file name)\n", plain(&p).display());
                hits += 1;
            }
            if e.metadata().map_or(true, |m| m.len() > 4 << 20) {
                continue;
            }
            let mut bytes = vec![];
            if fs::File::open(&p).and_then(|f| f.take(4 << 20).read_to_end(&mut bytes)).is_err() || bytes.iter().take(2048).any(|&b| b == 0) {
                continue;
            }
            for (i, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
                if line.to_lowercase().contains(&needle) {
                    out += &format!("{}:{}: {}\n", plain(&p).display(), i + 1, line.trim().chars().take(200).collect::<String>());
                    hits += 1;
                    if hits >= 100 {
                        break;
                    }
                }
            }
        }
    }
    Ok(if out.is_empty() { "No matches.".into() } else { out })
}

/// Open a file in its default app, or a web address in the default browser.
pub fn open(policy: &Policy, target: &str) -> Result<String, String> {
    let t = target.trim();
    let what = if t.starts_with("http://") || t.starts_with("https://") {
        url::Url::parse(t).map_err(|_| "Invalid address")?.to_string()
    } else {
        plain(&policy.resolve(t, false)?).to_string_lossy().into_owned()
    };
    std::process::Command::new(crate::sys::opener()).arg(&what).spawn().map_err(|e| e.to_string())?;
    Ok(format!("Opened {what}"))
}

/// Run a shell command inside the sandbox, in the first shared folder.
pub fn run_command(policy: &Policy, command: &str, timeout: Duration) -> Result<String, String> {
    let Some(cwd) = policy.folders.first() else { return Err("No folder is shared with the agent.".into()) };
    if command.trim().is_empty() || command.len() > 8000 {
        return Err("Give a command to run.".into());
    }
    let (code, mut out) = sandbox::run(command, &policy.folders, policy.write, cwd, timeout)?;
    if out.len() > OUTPUT_LIMIT {
        let cut = out.char_indices().map(|(i, _)| i).take_while(|&i| i <= OUTPUT_LIMIT).last().unwrap_or(0);
        out.truncate(cut);
        out += "\n… output truncated";
    }
    Ok(format!("exit code {code}\n{}", if out.trim().is_empty() { "(no output)" } else { &out }))
}

#[cfg(windows)]
pub mod sandbox {
    use super::plain;
    use std::{
        ffi::c_void,
        io::Read,
        os::windows::io::{FromRawHandle, OwnedHandle},
        path::{Path, PathBuf},
        ptr::{null, null_mut},
        time::Duration,
    };
    use windows_sys::Win32::{
        Foundation::*,
        Security::{Authorization::*, Isolation::*, *},
        System::{JobObjects::*, Pipes::CreatePipe, Threading::*},
    };
    const NAME: &str = "Mote.Sandbox";
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    struct Sid(PSID);
    impl Drop for Sid {
        fn drop(&mut self) {
            unsafe { FreeSid(self.0) };
        }
    }
    fn sid() -> Result<Sid, String> {
        let name = wide(NAME);
        let mut sid: PSID = null_mut();
        unsafe {
            let hr = CreateAppContainerProfile(name.as_ptr(), wide("Mote sandbox").as_ptr(), wide("Runs commands for Mote's agent").as_ptr(), null(), 0, &mut sid);
            if hr < 0 {
                sid = null_mut();
                if DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) < 0 {
                    return Err(format!("Could not create the sandbox ({hr:#x})."));
                }
            }
        }
        Ok(Sid(sid))
    }
    /// Give (or take back) the sandbox access to one folder and everything inside it.
    pub fn grant(folder: &Path, write: bool, revoke: bool) -> Result<(), String> {
        let sid = sid()?;
        let path = wide(&plain(folder).to_string_lossy());
        unsafe {
            let mut dacl: *mut ACL = null_mut();
            let mut sd: PSECURITY_DESCRIPTOR = null_mut();
            let e = GetNamedSecurityInfoW(path.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), &mut dacl, null_mut(), &mut sd);
            if e != 0 {
                return Err(format!("Could not read folder permissions ({e})."));
            }
            let access = EXPLICIT_ACCESS_W {
                // Full control, or read and execute.
                grfAccessPermissions: if write { 0x1F01FF } else { 0x1200A9 },
                grfAccessMode: if revoke { REVOKE_ACCESS } else { SET_ACCESS },
                grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
                Trustee: TRUSTEE_W {
                    pMultipleTrustee: null_mut(),
                    MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                    TrusteeForm: TRUSTEE_IS_SID,
                    TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                    ptstrName: sid.0 as *mut u16,
                },
            };
            let mut new: *mut ACL = null_mut();
            let e = SetEntriesInAclW(1, &access, dacl, &mut new);
            if e != 0 {
                LocalFree(sd);
                return Err(format!("Could not prepare folder permissions ({e})."));
            }
            let e = SetNamedSecurityInfoW(path.as_ptr() as *mut u16, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), new, null());
            LocalFree(new as *mut c_void);
            LocalFree(sd);
            if e != 0 {
                return Err(format!("Could not share the folder with the sandbox ({e})."));
            }
        }
        Ok(())
    }
    pub fn run(command: &str, folders: &[PathBuf], write: bool, cwd: &Path, timeout: Duration) -> Result<(i64, String), String> {
        let quoted = plain(cwd).to_string_lossy().replace('\'', "''");
        // PowerShell's Set-Location checks parent folders the sandbox cannot list,
        // so the shared folder is mapped as a drive instead.
        run_raw(&format!("$ProgressPreference='SilentlyContinue';$null=New-PSDrive -Name Work -PSProvider FileSystem -Root '{quoted}';Set-Location Work:\\;& {{\n{command}\n}} 2>&1 | Out-String -Width 160"), folders, write, cwd, timeout)
    }
    pub fn run_raw(script: &str, folders: &[PathBuf], write: bool, cwd: &Path, timeout: Duration) -> Result<(i64, String), String> {
        // Folder permissions only need setting once per folder and mode.
        static GRANTED: std::sync::Mutex<Vec<(PathBuf, bool)>> = std::sync::Mutex::new(vec![]);
        for f in folders {
            let key = (f.clone(), write);
            if !GRANTED.lock().unwrap().contains(&key) {
                grant(f, write, false)?;
                GRANTED.lock().unwrap().push(key);
            }
        }
        let sid = sid()?;
        let cwd_plain = plain(cwd);
        let shell = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()) + r"\System32\WindowsPowerShell\v1.0\powershell.exe";
        let encoded: String = {
            use base64::Engine as _;
            let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
            base64::engine::general_purpose::STANDARD.encode(utf16)
        };
        let mut line = wide(&format!("\"{shell}\" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand {encoded}"));
        let dir = wide(&cwd_plain.to_string_lossy());
        // The sandbox cannot see the user's temp folder, so point TEMP at the shared folder.
        let mut env: Vec<u16> = vec![];
        for (k, v) in std::env::vars_os() {
            let k = k.to_string_lossy().into_owned();
            if ["TEMP", "TMP"].contains(&k.to_ascii_uppercase().as_str()) {
                continue;
            }
            env.extend(format!("{k}={}", v.to_string_lossy()).encode_utf16().chain([0]));
        }
        for k in ["TEMP", "TMP"] {
            env.extend(format!("{k}={}", cwd_plain.display()).encode_utf16().chain([0]));
        }
        env.push(0);
        unsafe {
            let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: null_mut(), bInheritHandle: 1 };
            let (mut out_r, mut out_w, mut in_r, mut in_w): (HANDLE, HANDLE, HANDLE, HANDLE) = (null_mut(), null_mut(), null_mut(), null_mut());
            if CreatePipe(&mut out_r, &mut out_w, &sa, 0) == 0 || CreatePipe(&mut in_r, &mut in_w, &sa, 0) == 0 {
                return Err("Could not create pipes.".into());
            }
            SetHandleInformation(out_r, HANDLE_FLAG_INHERIT, 0);
            SetHandleInformation(in_w, HANDLE_FLAG_INHERIT, 0);
            CloseHandle(in_w);
            let reader = OwnedHandle::from_raw_handle(out_r);
            let caps = SECURITY_CAPABILITIES { AppContainerSid: sid.0, Capabilities: null_mut(), CapabilityCount: 0, Reserved: 0 };
            let mut size = 0usize;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
            let mut list = vec![0u8; size];
            let attrs = list.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
            if InitializeProcThreadAttributeList(attrs, 1, 0, &mut size) == 0
                || UpdateProcThreadAttribute(attrs, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize, &caps as *const _ as *const c_void, size_of::<SECURITY_CAPABILITIES>(), null_mut(), null()) == 0
            {
                CloseHandle(out_w);
                CloseHandle(in_r);
                return Err("Could not configure the sandbox.".into());
            }
            let mut si: STARTUPINFOEXW = std::mem::zeroed();
            si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            si.StartupInfo.hStdInput = in_r;
            si.StartupInfo.hStdOutput = out_w;
            si.StartupInfo.hStdError = out_w;
            si.lpAttributeList = attrs;
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let ok = CreateProcessW(null(), line.as_mut_ptr(), null(), null(), 1,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED,
                env.as_ptr() as *const c_void, dir.as_ptr(), &si.StartupInfo, &mut pi);
            let err = std::io::Error::last_os_error();
            DeleteProcThreadAttributeList(attrs);
            CloseHandle(out_w);
            CloseHandle(in_r);
            if ok == 0 {
                return Err(format!("Could not start the sandboxed shell. {err}"));
            }
            // A job ends the command and everything it started when it times out.
            let job = CreateJobObjectW(null(), null());
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), size_of_val(&info) as u32);
            AssignProcessToJobObject(job, pi.hProcess);
            ResumeThread(pi.hThread);
            CloseHandle(pi.hThread);
            let read = std::thread::spawn(move || {
                let mut f = std::fs::File::from(reader);
                let mut buf = vec![];
                let _ = f.by_ref().take(4 << 20).read_to_end(&mut buf);
                buf
            });
            let waited = WaitForSingleObject(pi.hProcess, timeout.as_millis().min(u32::MAX as u128 - 1) as u32);
            let mut code = 0u32;
            GetExitCodeProcess(pi.hProcess, &mut code);
            CloseHandle(pi.hProcess);
            CloseHandle(job);
            let bytes = read.join().unwrap_or_default();
            let mut text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
            if waited == WAIT_TIMEOUT {
                text += &format!("\n(stopped after {} seconds)", timeout.as_secs());
                return Ok((-1, text));
            }
            Ok((code as i32 as i64, text))
        }
    }
}

#[cfg(target_os = "linux")]
pub mod sandbox {
    use std::{
        io::Read,
        path::{Path, PathBuf},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    pub fn grant(_folder: &Path, _write: bool, _revoke: bool) -> Result<(), String> {
        Ok(())
    }
    /// bubblewrap: a read-only system, the shared folders, no network, no home folder.
    pub fn run(command: &str, folders: &[PathBuf], write: bool, cwd: &Path, timeout: Duration) -> Result<(i64, String), String> {
        let mut cmd = Command::new("bwrap");
        cmd.args(["--die-with-parent", "--unshare-all", "--new-session", "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"]);
        for d in ["/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/opt"] {
            cmd.args(["--ro-bind-try", d, d]);
        }
        for f in folders {
            cmd.arg(if write { "--bind" } else { "--ro-bind" }).arg(f).arg(f);
        }
        cmd.arg("--chdir").arg(cwd).arg("--setenv").arg("HOME").arg(cwd).args(["/bin/sh", "-c", command]);
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
            .map_err(|_| "Running commands needs bubblewrap. Install it with: sudo apt install bubblewrap".to_string())?;
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let a = std::thread::spawn(move || { let mut b = vec![]; let _ = out.by_ref().take(4 << 20).read_to_end(&mut b); b });
        let b = std::thread::spawn(move || { let mut b = vec![]; let _ = err.by_ref().take(1 << 20).read_to_end(&mut b); b });
        let start = Instant::now();
        let code = loop {
            if let Ok(Some(s)) = child.try_wait() {
                break s.code().unwrap_or(-1) as i64;
            }
            if start.elapsed() > timeout {
                let _ = child.kill();
                let _ = child.wait();
                break -1;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut text = String::from_utf8_lossy(&a.join().unwrap_or_default()).into_owned();
        text += &String::from_utf8_lossy(&b.join().unwrap_or_default());
        if code == -1 && start.elapsed() > timeout {
            text += &format!("\n(stopped after {} seconds)", timeout.as_secs());
        }
        Ok((code, text))
    }
}

#[cfg(target_os = "macos")]
pub mod sandbox {
    use std::{
        io::Read,
        path::{Path, PathBuf},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    pub fn grant(_folder: &Path, _write: bool, _revoke: bool) -> Result<(), String> {
        Ok(())
    }
    fn quote(p: &Path) -> String {
        format!("\"{}\"", p.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""))
    }
    /// macOS Seatbelt: no network, no home folder except the shared folders.
    pub fn run(command: &str, folders: &[PathBuf], write: bool, cwd: &Path, timeout: Duration) -> Result<(i64, String), String> {
        let home = crate::sys::home().unwrap_or_default();
        let shared: String = folders.iter().map(|f| format!(" (subpath {})", quote(f))).collect();
        let profile = format!(
            "(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath {}))(allow file-read*{shared})(deny file-write*)(allow file-write* (subpath \"/private/tmp\") (subpath \"/private/var/folders\") (literal \"/dev/null\"){})",
            quote(&home), if write { shared.clone() } else { String::new() });
        let mut child = Command::new("/usr/bin/sandbox-exec").arg("-p").arg(profile).args(["/bin/sh", "-c", command])
            .current_dir(cwd).env("HOME", cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
            .map_err(|e| format!("Could not start the sandbox. {e}"))?;
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let a = std::thread::spawn(move || { let mut b = vec![]; let _ = out.by_ref().take(4 << 20).read_to_end(&mut b); b });
        let b = std::thread::spawn(move || { let mut b = vec![]; let _ = err.by_ref().take(1 << 20).read_to_end(&mut b); b });
        let start = Instant::now();
        let code = loop {
            if let Ok(Some(s)) = child.try_wait() {
                break s.code().unwrap_or(-1) as i64;
            }
            if start.elapsed() > timeout {
                let _ = child.kill();
                let _ = child.wait();
                break -1;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut text = String::from_utf8_lossy(&a.join().unwrap_or_default()).into_owned();
        text += &String::from_utf8_lossy(&b.join().unwrap_or_default());
        if code == -1 && start.elapsed() > timeout {
            text += &format!("\n(stopped after {} seconds)", timeout.as_secs());
        }
        Ok((code, text))
    }
}

/// Screen control for computer use. Coordinates are in screenshot pixels.
pub mod screen {
    #[cfg(target_os = "macos")]
    const MAC: &str = "Computer use is not available on macOS yet.";
    #[cfg(target_os = "macos")]
    fn size() -> Result<(u32, u32), String> { Err(MAC.into()) }
    #[cfg(target_os = "macos")]
    fn grab() -> Result<(Vec<u8>, u32, u32, bool), String> { Err(MAC.into()) }
    #[cfg(target_os = "macos")]
    pub fn click(_x: u32, _y: u32, _button: &str, _double: bool) -> Result<(), String> { Err(MAC.into()) }
    #[cfg(target_os = "macos")]
    pub fn scroll(_x: u32, _y: u32, _amount: i32) -> Result<(), String> { Err(MAC.into()) }
    #[cfg(target_os = "macos")]
    pub fn type_text(_text: &str) -> Result<(), String> { Err(MAC.into()) }
    #[cfg(target_os = "macos")]
    pub fn press(_keys: &str) -> Result<(), String> { Err(MAC.into()) }
    use super::*;
    pub const WIDTH: u32 = 1280;
    fn encode(rgb: &[u8], w: u32, h: u32) -> Result<String, String> {
        use base64::Engine as _;
        let mut jpg = vec![];
        jpeg_encoder::Encoder::new(&mut jpg, 82).encode(rgb, w as u16, h as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| e.to_string())?;
        Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpg)))
    }
    /// Scale a BGRA/RGBA frame down to WIDTH with area averaging so text stays readable.
    fn shrink(px: &[u8], w: u32, h: u32, bgr: bool) -> (Vec<u8>, u32, u32) {
        let tw = w.min(WIDTH);
        let th = ((h as u64 * tw as u64) / w as u64).max(1) as u32;
        let mut out = vec![0u8; (tw * th * 3) as usize];
        for y in 0..th {
            let (y0, y1) = (y * h / th, ((y + 1) * h / th).max(y * h / th + 1));
            for x in 0..tw {
                let (x0, x1) = (x * w / tw, ((x + 1) * w / tw).max(x * w / tw + 1));
                let mut s = [0u32; 3];
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        let i = ((sy * w + sx) * 4) as usize;
                        s[0] += px[i] as u32;
                        s[1] += px[i + 1] as u32;
                        s[2] += px[i + 2] as u32;
                    }
                }
                let n = (y1 - y0) * (x1 - x0);
                let o = ((y * tw + x) * 3) as usize;
                let (r, b) = if bgr { (2, 0) } else { (0, 2) };
                out[o] = (s[r] / n) as u8;
                out[o + 1] = (s[1] / n) as u8;
                out[o + 2] = (s[b] / n) as u8;
            }
        }
        (out, tw, th)
    }
    /// Returns a JPEG data URL, its size, and the real screen size.
    pub fn capture() -> Result<(String, u32, u32, u32, u32), String> {
        let (px, w, h, bgr) = grab()?;
        let (rgb, tw, th) = shrink(&px, w, h, bgr);
        Ok((encode(&rgb, tw, th)?, tw, th, w, h))
    }
    pub fn real_size() -> Result<(u32, u32), String> {
        size()
    }

    #[cfg(windows)]
    fn size() -> Result<(u32, u32), String> {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        if w <= 0 || h <= 0 { Err("No screen found.".into()) } else { Ok((w as u32, h as u32)) }
    }
    #[cfg(windows)]
    fn grab() -> Result<(Vec<u8>, u32, u32, bool), String> {
        use windows_sys::Win32::Graphics::Gdi::*;
        let (w, h) = size()?;
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
            let old = SelectObject(mem, bmp as HGDIOBJ);
            BitBlt(mem, 0, 0, w as i32, h as i32, screen, 0, 0, SRCCOPY | CAPTUREBLT);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w as i32;
            info.bmiHeader.biHeight = -(h as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut px = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(mem, bmp, 0, h, px.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
            SelectObject(mem, old);
            DeleteObject(bmp as HGDIOBJ);
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            if lines == 0 {
                return Err("Could not capture the screen.".into());
            }
            Ok((px, w, h, true))
        }
    }
    #[cfg(windows)]
    fn send(inputs: &[windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT]) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    }
    #[cfg(windows)]
    fn mouse(flags: u32, data: i32) -> windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
    }
    #[cfg(windows)]
    fn key(vk: u16, scan: u16, flags: u32) -> windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
    }
    #[cfg(windows)]
    pub fn click(x: u32, y: u32, button: &str, double: bool) -> Result<(), String> {
        use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::SetCursorPos};
        unsafe { SetCursorPos(x as i32, y as i32) };
        std::thread::sleep(Duration::from_millis(60));
        let (down, up) = match button {
            "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        };
        for _ in 0..if double { 2 } else { 1 } {
            send(&[mouse(down, 0), mouse(up, 0)]);
            std::thread::sleep(Duration::from_millis(40));
        }
        Ok(())
    }
    #[cfg(windows)]
    pub fn scroll(x: u32, y: u32, amount: i32) -> Result<(), String> {
        use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::SetCursorPos};
        unsafe { SetCursorPos(x as i32, y as i32) };
        send(&[mouse(MOUSEEVENTF_WHEEL, -amount * 120)]);
        Ok(())
    }
    #[cfg(windows)]
    pub fn type_text(text: &str) -> Result<(), String> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        for u in text.replace("\r\n", "\n").encode_utf16() {
            if u == '\n' as u16 {
                send(&[key(0x0D, 0, 0), key(0x0D, 0, KEYEVENTF_KEYUP)]);
            } else {
                send(&[key(0, u, KEYEVENTF_UNICODE), key(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        Ok(())
    }
    #[cfg(windows)]
    pub fn press(keys: &str) -> Result<(), String> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        let mut codes = vec![];
        for k in keys.split(['+', ' ']).filter(|k| !k.is_empty()) {
            let k = k.to_ascii_lowercase();
            let (vk, ext) = match k.as_str() {
                "ctrl" | "control" => (0x11, false),
                "shift" => (0x10, false),
                "alt" => (0x12, false),
                "win" | "super" | "meta" | "cmd" => (0x5B, true),
                "enter" | "return" => (0x0D, false),
                "tab" => (0x09, false),
                "esc" | "escape" => (0x1B, false),
                "backspace" => (0x08, false),
                "delete" | "del" => (0x2E, true),
                "space" => (0x20, false),
                "up" => (0x26, true),
                "down" => (0x28, true),
                "left" => (0x25, true),
                "right" => (0x27, true),
                "home" => (0x24, true),
                "end" => (0x23, true),
                "pageup" => (0x21, true),
                "pagedown" => (0x22, true),
                f if f.len() <= 3 && f.starts_with('f') && f[1..].parse::<u16>().is_ok_and(|n| (1..=12).contains(&n)) => (0x6F + f[1..].parse::<u16>().unwrap(), false),
                c if c.len() == 1 && c.chars().all(|c| c.is_ascii_alphanumeric()) => (c.to_ascii_uppercase().as_bytes()[0] as u16, false),
                other => return Err(format!("Unknown key: {other}")),
            };
            codes.push((vk, if ext { KEYEVENTF_EXTENDEDKEY } else { 0 }));
        }
        let mut seq: Vec<_> = codes.iter().map(|&(v, f)| key(v, 0, f)).collect();
        seq.extend(codes.iter().rev().map(|&(v, f)| key(v, 0, f | KEYEVENTF_KEYUP)));
        send(&seq);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn xdotool(args: &[&str]) -> Result<String, String> {
        let out = std::process::Command::new("xdotool").args(args).output().map_err(|_| "Computer use needs xdotool. Install it with: sudo apt install xdotool imagemagick".to_string())?;
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
    #[cfg(target_os = "linux")]
    fn size() -> Result<(u32, u32), String> {
        let s = xdotool(&["getdisplaygeometry"])?;
        let mut it = s.split_whitespace().filter_map(|n| n.parse().ok());
        Ok((it.next().ok_or("No screen found.")?, it.next().ok_or("No screen found.")?))
    }
    #[cfg(target_os = "linux")]
    fn grab() -> Result<(Vec<u8>, u32, u32, bool), String> {
        let (w, h) = size()?;
        let out = std::process::Command::new("import").args(["-window", "root", "-depth", "8", "rgba:-"]).output()
            .map_err(|_| "Screenshots need ImageMagick. Install it with: sudo apt install imagemagick".to_string())?;
        if out.stdout.len() < (w * h * 4) as usize {
            return Err("Could not capture the screen.".into());
        }
        Ok((out.stdout, w, h, false))
    }
    #[cfg(target_os = "linux")]
    pub fn click(x: u32, y: u32, button: &str, double: bool) -> Result<(), String> {
        let b = match button { "right" => "3", "middle" => "2", _ => "1" };
        let (xs, ys) = (x.to_string(), y.to_string());
        let mut a = vec!["mousemove", &xs, &ys, "click"];
        if double {
            a.extend(["--repeat", "2"]);
        }
        a.push(b);
        xdotool(&a).map(|_| ())
    }
    #[cfg(target_os = "linux")]
    pub fn scroll(x: u32, y: u32, amount: i32) -> Result<(), String> {
        let (xs, ys, n) = (x.to_string(), y.to_string(), amount.unsigned_abs().max(1).to_string());
        xdotool(&["mousemove", &xs, &ys, "click", "--repeat", &n, if amount > 0 { "5" } else { "4" }]).map(|_| ())
    }
    #[cfg(target_os = "linux")]
    pub fn type_text(text: &str) -> Result<(), String> {
        xdotool(&["type", "--delay", "8", "--", text]).map(|_| ())
    }
    #[cfg(target_os = "linux")]
    pub fn press(keys: &str) -> Result<(), String> {
        let map = |k: &str| match k.to_ascii_lowercase().as_str() {
            "enter" | "return" => "Return".to_string(),
            "esc" | "escape" => "Escape".into(),
            "backspace" => "BackSpace".into(),
            "del" | "delete" => "Delete".into(),
            "pageup" => "Prior".into(),
            "pagedown" => "Next".into(),
            "win" | "super" | "meta" | "cmd" => "super".into(),
            "up" => "Up".into(), "down" => "Down".into(), "left" => "Left".into(), "right" => "Right".into(),
            "home" => "Home".into(), "end" => "End".into(), "tab" => "Tab".into(), "space" => "space".into(),
            other => other.to_string(),
        };
        let combo = keys.split(['+', ' ']).filter(|k| !k.is_empty()).map(map).collect::<Vec<_>>().join("+");
        xdotool(&["key", &combo]).map(|_| ())
    }
}

/// Run one tool call. Computer tools take coordinates in screenshot pixels.
pub fn call(policy: &Policy, name: &str, args: &Value) -> Result<String, String> {
    let s = |k: &str| args[k].as_str().unwrap_or_default().to_owned();
    let n = |k: &str| args[k].as_u64().or_else(|| args[k].as_f64().map(|f| f.max(0.0) as u64)).or_else(|| args[k].as_str().and_then(|v| v.trim().parse().ok()));
    match name {
        "list_files" => list_files(policy, &s("path")),
        "read_file" => read_file(policy, &s("path"), n("start_line").unwrap_or(1) as usize, n("max_lines").unwrap_or(0) as usize),
        "write_file" => write_file(policy, &s("path"), &s("content")),
        "edit_file" => edit_file(policy, &s("path"), &s("old_text"), &s("new_text")),
        "search_files" => search_files(policy, &s("query"), &s("path")),
        "run_command" => run_command(policy, &s("command"), Duration::from_secs(n("timeout").unwrap_or(120).clamp(5, 900))),
        "open" => open(policy, &s("target")),
        "click" | "scroll" => {
            let (rw, rh) = screen::real_size()?;
            let tw = rw.min(screen::WIDTH);
            let th = (rh as u64 * tw as u64 / rw as u64) as u32;
            let (x, y) = (n("x").ok_or("Give x and y from the screenshot.")? as u32, n("y").ok_or("Give x and y from the screenshot.")? as u32);
            if x >= tw || y >= th {
                return Err(format!("x and y must be inside the {tw}x{th} screenshot."));
            }
            let (rx, ry) = (x * rw / tw, y * rh / th);
            if name == "click" {
                screen::click(rx, ry, &s("button"), args["double"] == true)?;
                Ok(format!("Clicked at {x},{y}"))
            } else {
                let amount = args["amount"].as_i64().unwrap_or(3).clamp(-30, 30) as i32;
                screen::scroll(rx, ry, amount)?;
                Ok(format!("Scrolled {amount} at {x},{y}"))
            }
        }
        "type_text" => screen::type_text(&s("text").chars().take(4000).collect::<String>()).map(|_| "Typed the text".into()),
        "press_keys" => screen::press(&s("keys")).map(|_| format!("Pressed {}", s("keys"))),
        "screenshot" => Ok(String::new()),
        other => Err(format!("Unknown tool: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> (PathBuf, Policy) {
        let dir = std::env::temp_dir().join(format!("mote-tools-{}", std::process::id()));
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("sub/a.txt"), "hello world\nsecond line\n").unwrap();
        let p = Policy { folders: vec![dir.canonicalize().unwrap()], write: true };
        (dir, p)
    }
    #[test]
    fn files_stay_inside_the_folder() {
        let (dir, p) = policy();
        assert!(read_file(&p, "sub/a.txt", 1, 0).unwrap().contains("hello world"));
        assert!(p.resolve("../x.txt", false).is_err());
        assert!(p.resolve(if cfg!(windows) { r"C:\Windows\win.ini" } else { "/etc/passwd" }, false).is_err());
        write_file(&p, "new/b.md", "one two").unwrap();
        edit_file(&p, "new/b.md", "two", "three").unwrap();
        assert_eq!(fs::read_to_string(dir.join("new/b.md")).unwrap(), "one three");
        assert!(search_files(&p, "second", "").unwrap().contains("a.txt:2"));
        let ro = Policy { folders: p.folders.clone(), write: false };
        assert!(write_file(&ro, "c.txt", "x").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    #[ignore = "set MOTE_PROBE to a raw PowerShell script"]
    fn sandbox_probe() {
        let (_dir, p) = policy();
        let sid_cmd = std::env::var("MOTE_PROBE").unwrap();
        let (code, out) = sandbox::run_raw(&sid_cmd, &p.folders, true, &p.folders[0], Duration::from_secs(60)).unwrap();
        println!("code {code}\n{out}");
    }
    #[test]
    #[ignore = "creates an AppContainer profile and changes a temp folder's permissions"]
    fn sandbox_is_confined() {
        let (dir, p) = policy();
        let out = run_command(&p, "Get-Content sub/a.txt; 'made' | Set-Content made.txt; try { Get-ChildItem $env:USERPROFILE\\Documents -ErrorAction Stop | Out-Null; 'HOME-OPEN' } catch { 'HOME-BLOCKED' }; try { $c = New-Object Net.Sockets.TcpClient; $c.Connect('1.1.1.1', 443); 'NET-OPEN' } catch { 'NET-BLOCKED' }", Duration::from_secs(60)).unwrap();
        println!("{out}");
        assert!(out.contains("hello world"));
        assert!(dir.join("made.txt").exists());
        assert!(out.contains("HOME-BLOCKED") && out.contains("NET-BLOCKED"));
        let _ = sandbox::grant(&p.folders[0], true, true);
        fs::remove_dir_all(dir).unwrap();
    }
}
