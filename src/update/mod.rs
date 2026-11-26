//! This fork has no automatic updates: nothing is downloaded or replaced behind the user's back. Installing or updating a
//! plugin removes the WinRust-update task of an official build and puts this copy over the official WinRust.exe.
//! The installer window still looks whether a newer official release exists; that only shows a notice.
use crate::*;
mod manifest;
use manifest::{verify, ver};

/// The owner's ed25519 public key (`winrust-sign keygen`). The private half never enters the repository.
const KEY: &str = include_str!("../../update-key.pub");
pub(crate) const BASE: &str = "https://github.com/Lemxy/WinRust/releases";
const TASK: &str = "WinRust-update";
/// The "Installed apps" entry: WinRust can be removed from Windows Settings even when the downloaded exe is gone (#178).
const ARP: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinRust";

fn home() -> PathBuf {
    program_files().join("WinRust")
}

fn self_exe() -> PathBuf {
    home().join("WinRust.exe")
}

/// curl.exe ships with Windows 10 1803+ and Windows 11 (schannel TLS, the system's certificates).
/// shortcut: no proxy from the user's settings (the task runs as SYSTEM); switch to WinHTTP if someone needs one.
fn fetch(url: &str, dst: &Path) -> Result<(), String> {
    let curl = PathBuf::from(env::var("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\curl.exe");
    run(&curl.to_string_lossy(), &["-fsSL", "--retry", "2", "--max-time", "600", "-o", &dst.to_string_lossy(), url])
}

/// `autoupdate` (an official build's task may still call it): updates nothing, takes the task away.
pub(crate) fn autoupdate() -> Result<String, String> {
    remove_task()?;
    Ok(t!("автообновление отключено в этой сборке", "automatic updates are off in this build", ja: "このビルドでは自動更新は無効です", pt: "as atualizações automáticas estão desligadas nesta versão", zh: "此版本已关闭自动更新").into())
}

/// Deletes the update task of an official build. Err when it is still there afterwards.
fn remove_task() -> Result<(), String> {
    let _ = run("schtasks", &["/delete", "/tn", TASK, "/f"]); // fails when there is none
    if run("schtasks", &["/query", "/tn", TASK]).is_ok() { Err(format!("{TASK}: schtasks /delete")) } else { Ok(()) }
}

/// A newer signed release than this one, found by the installer window (None until found, or when up to date).
pub(crate) static NEWER: Mutex<Option<String>> = Mutex::new(None);

/// This build's version, or the installed one when the auto-updater has put a newer one in (`v0.5.0`).
pub(crate) fn current() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        let own = format!("v{}", env!("CARGO_PKG_VERSION"));
        match fs::read_to_string(home().join("version.txt")).map(|s| s.trim().to_string()) {
            Ok(inst) if ver(&inst) > ver(&own) => inst,
            _ => own,
        }
    })
}

/// Asks GitHub for the latest signed manifest (only to compare versions, nothing is installed); remembers a newer one in `NEWER`.
pub(crate) fn look_for_update() -> Option<String> {
    let work = env::temp_dir().join(format!("winrust-vercheck-{}", std::process::id()));
    fs::create_dir_all(&work).ok()?;
    let r = (|| {
        let (mt, ms) = (work.join("manifest.txt"), work.join("manifest.sig"));
        fetch(&format!("{BASE}/latest/download/manifest.txt"), &mt).ok()?;
        fetch(&format!("{BASE}/latest/download/manifest.sig"), &ms).ok()?;
        let m = verify(&fs::read(&mt).ok()?, &fs::read_to_string(&ms).ok()?, KEY).ok()?;
        (ver(&m.version)? > ver(current())?).then_some(m.version)
    })();
    let _ = fs::remove_dir_all(&work);
    *NEWER.lock().unwrap() = r.clone();
    r
}

/// After install / uninstall: no update task, and WinRust.exe is this copy while at least one plugin is installed.
pub(crate) fn updater_sync() {
    soft(t!("задача автообновления не удалена", "the automatic update task was not removed", ja: "自動更新タスクを削除できませんでした", pt: "a tarefa de atualização automática não foi removida", zh: "未能删除自动更新任务"), remove_task());
    if PLUGINS.iter().any(|p| (p.installed)()) {
        soft(t!("WinRust.exe не заменён", "WinRust.exe was not replaced", ja: "WinRust.exe を置き換えられませんでした", pt: "o WinRust.exe não foi substituído", zh: "未能替换 WinRust.exe"), keep_copy());
    } else {
        let _ = run("reg", &["delete", ARP, "/f"]);
        let _ = fs::remove_dir_all(home()); // fails harmlessly if this very copy is running
    }
}

/// Puts this installer over the one in Program Files (an official one could update itself).
fn keep_copy() -> Result<(), String> {
    let me = env::current_exe().map_err(|e| e.to_string())?;
    fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let same = me.canonicalize().ok().zip(self_exe().canonicalize().ok()).is_some_and(|(a, b)| a == b);
    if !same {
        put(&me, &self_exe())?;
    }
    let exe = self_exe().display().to_string();
    let uninstall = format!("\"{exe}\" rollback --yes");
    let vals = [("DisplayName", "REG_SZ", "WinRust"), ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION")), ("Publisher", "REG_SZ", "Lemxy"), ("DisplayIcon", "REG_SZ", &exe), ("UninstallString", "REG_SZ", &uninstall), ("NoModify", "REG_DWORD", "1"), ("NoRepair", "REG_DWORD", "1")];
    for (name, kind, data) in vals {
        soft(t!("нет записи в «Установленных приложениях»", "no entry in Installed apps", ja: "インストール済みアプリに登録されませんでした", pt: "sem entrada em Aplicativos instalados", zh: "未添加到“已安装的应用”"), run("reg", &["add", ARP, "/v", name, "/t", kind, "/d", data, "/f"]));
    }
    Ok(())
}
