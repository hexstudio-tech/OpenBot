//! What differs between Linux, macOS and Windows: folders, browser, start at login, downloads.
use crate::{app::App, download::File};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::Command;

pub fn home() -> Result<PathBuf> {
    let home = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    home.map(PathBuf::from).context("cartella dell'utente sconosciuta: imposta RUSTDOT_DATA")
}

pub fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = env::var_os("RUSTDOT_DATA") {
        return Ok(dir.into());
    }
    if cfg!(windows) {
        return Ok(PathBuf::from(env::var_os("LOCALAPPDATA").context("imposta RUSTDOT_DATA")?).join("RustDot"));
    }
    let place = if cfg!(target_os = "macos") { "Library/Application Support/RustDot" } else { ".local/share/rustdot" };
    Ok(home()?.join(place))
}

/// A program without its own window, which ends together with RustDot.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command.kill_on_drop(true).stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

async fn run(program: &str, args: &[&str]) -> Result<()> {
    let output = command(program).args(args).output().await.with_context(|| format!("manca il comando {program}"))?;
    if !output.status.success() {
        bail!("{program}: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(())
}

pub async fn open_browser(url: &str) {
    let opened = if cfg!(windows) {
        run("rundll32", &["url.dll,FileProtocolHandler", url]).await
    } else {
        run(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }, &[url]).await
    };
    if opened.is_err() {
        println!("Apri {url}"); // a server without a desktop
    }
}

fn executable(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}

/// Where helper programs and the copy started at login are kept.
pub fn bin(dir: &Path, name: &str) -> PathBuf {
    dir.join("bin").join(executable(name))
}

/// A program already on this computer. Services start with a short PATH, so the usual places count too.
pub fn find(name: &str) -> Option<PathBuf> {
    let paths = env::var_os("PATH").unwrap_or_default();
    let usual = [home().ok()?.join(".local/bin"), "/opt/homebrew/bin".into(), "/usr/local/bin".into()];
    env::split_paths(&paths).chain(usual).map(|dir| dir.join(executable(name))).find(|path| path.is_file())
}

/// Replaces a program even while it is running.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().context("percorso non valido")?)?;
    let (new, old) = (path.with_extension("new"), path.with_extension("old"));
    fs::write(&new, bytes)?;
    #[cfg(unix)]
    fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    if path.exists() {
        fs::remove_file(&old).ok(); // Windows refuses while the previous version still runs
        fs::rename(path, &old)?;
    }
    Ok(fs::rename(new, path)?)
}

/// A file of a release on GitHub, with its published digest. `release` is "latest" or "tags/…".
pub async fn asset(app: &App, repository: &str, release: &str, name: &str) -> Result<File> {
    let release = self::release(app, repository, release).await?;
    let file = release["assets"].as_array().into_iter().flatten().find(|a| a["name"] == name);
    let file = file.with_context(|| format!("{repository} non pubblica {name}"))?;
    let digest = file["digest"].as_str().and_then(|d| d.strip_prefix("sha256:"));
    Ok(File {
        url: file["browser_download_url"].as_str().context("versione senza indirizzo")?.into(),
        to: PathBuf::new(),
        size: file["size"].as_u64().unwrap_or(0),
        sha256: digest.context("la versione pubblicata non ha un'impronta da verificare")?.into(),
    })
}

/// Downloads a file of the latest release on GitHub and checks it against the published digest.
pub async fn download(app: &App, repository: &str, name: &str) -> Result<Vec<u8>> {
    let file = asset(app, repository, "latest", name).await?;
    let response = app.http.get(file.url).header("user-agent", "rustdot").send().await?;
    let bytes = response.error_for_status()?.bytes().await?;
    if Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>() != file.sha256 {
        bail!("il file scaricato è diverso da quello pubblicato: riprova");
    }
    Ok(bytes.to_vec())
}

/// The program that opens the tunnel: the one already installed, or Cloudflare's latest.
pub async fn cloudflared(app: &App) -> Result<PathBuf> {
    let own = bin(&app.dir, "cloudflared");
    if own.is_file() {
        return Ok(own);
    }
    if let Some(found) = find("cloudflared") {
        return Ok(found);
    }
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" };
    let asset = match env::consts::OS {
        "macos" => format!("cloudflared-darwin-{arch}.tgz"),
        "windows" => "cloudflared-windows-amd64.exe".into(), // Windows on ARM runs it too
        _ => format!("cloudflared-linux-{arch}"),
    };
    let bytes = download(app, "cloudflare/cloudflared", &asset).await.context("non riesco a scaricare cloudflared")?;
    if asset.ends_with(".tgz") {
        unpack(&app.dir, &bytes, 0, &["cloudflared"]).await?;
    } else {
        replace(&own, &bytes)?;
    }
    Ok(own)
}

/// Puts some programs of a .tgz, found `depth` folders inside it, next to RustDot's own.
pub async fn unpack(dir: &Path, archive: &[u8], depth: usize, names: &[&str]) -> Result<()> {
    let folder = dir.join("bin/unpacked");
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir_all(&folder)?;
    let file = folder.join("archive.tgz");
    fs::write(&file, archive)?;
    let strip = format!("--strip-components={depth}");
    run("tar", &["-xzf", &file.to_string_lossy(), "-C", &folder.to_string_lossy(), &strip]).await?;
    for name in names {
        replace(&bin(dir, name), &fs::read(folder.join(name))?)?;
    }
    Ok(fs::remove_dir_all(folder)?)
}

/// Any archive into a folder. Every system has a `tar`; the one of Windows opens .zip too.
pub async fn extract(archive: &Path, folder: &Path) -> Result<()> {
    run("tar", &["-xf", &archive.to_string_lossy(), "-C", &folder.to_string_lossy()]).await
}

/// The program that prepares Python environments: the one already installed, or the latest.
pub async fn uv(app: &App) -> Result<PathBuf> {
    let own = bin(&app.dir, "uv");
    if own.is_file() {
        return Ok(own);
    }
    if let Some(found) = find("uv") {
        return Ok(found);
    }
    let system = if cfg!(windows) { "pc-windows-msvc.zip" } else { "unknown-linux-gnu.tar.gz" };
    let asset = format!("uv-{}-{system}", env::consts::ARCH);
    let bytes = download(app, "astral-sh/uv", &asset).await.context("non riesco a scaricare uv")?;
    let folder = app.dir.join("bin/unpacked");
    fs::remove_dir_all(&folder).ok(); // there only after an interruption
    fs::create_dir_all(&folder)?;
    let archive = folder.join("archive");
    fs::write(&archive, bytes)?;
    extract(&archive, &folder).await?;
    let name = executable("uv");
    let inside = folder.join(asset.trim_end_matches(".tar.gz")).join(&name);
    replace(&own, &fs::read(if inside.exists() { inside } else { folder.join(name) })?)?;
    fs::remove_dir_all(folder)?;
    Ok(own)
}

const WINDOWS_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// The file that makes the system start RustDot. Windows uses the registry instead.
fn autostart_file() -> Result<PathBuf> {
    let place = if cfg!(target_os = "macos") {
        "Library/LaunchAgents/io.github.hexstudio-tech.rustdot.plist"
    } else {
        ".config/systemd/user/rustdot.service"
    };
    Ok(home()?.join(place))
}

pub async fn autostart(dir: &Path) -> bool {
    if cfg!(windows) {
        return run("reg", &["query", WINDOWS_KEY, "/v", "RustDot"]).await.is_ok();
    }
    // another instance, with other data, may be the one that starts
    let file = autostart_file().and_then(|file| Ok(fs::read_to_string(file)?));
    file.is_ok_and(|text| text.contains(&*bin(dir, "rustdot").to_string_lossy()))
}

/// Starts a copy kept with the data: the original may be in the downloads, and get deleted.
pub async fn set_autostart(dir: &Path, on: bool) -> Result<()> {
    let program = bin(dir, "rustdot");
    if on {
        install(dir)?;
    }
    let path = program.to_string_lossy();
    if cfg!(windows) {
        return if on {
            let line = format!("\"{path}\" --background");
            run("reg", &["add", WINDOWS_KEY, "/v", "RustDot", "/t", "REG_SZ", "/d", &line, "/f"]).await
        } else {
            run("reg", &["delete", WINDOWS_KEY, "/v", "RustDot", "/f"]).await
        };
    }
    let file = autostart_file()?;
    let linux = cfg!(target_os = "linux");
    if !on {
        if linux {
            run("systemctl", &["--user", "disable", "rustdot"]).await?;
        }
        return Ok(fs::remove_file(file)?);
    }
    fs::create_dir_all(file.parent().context("percorso non valido")?)?;
    if !linux {
        let path = path.replace('&', "&amp;").replace('<', "&lt;");
        fs::write(&file, include_str!("../packaging/launchagent.plist").replace("PROGRAM", &path))?;
        return Ok(()); // loaded at the next login
    }
    let path = path.replace('%', "%%").replace('"', "\\\"");
    fs::write(&file, include_str!("../packaging/rustdot.service").replace("PROGRAM", &path))?;
    run("systemctl", &["--user", "daemon-reload"]).await?;
    run("systemctl", &["--user", "enable", "rustdot"]).await?;
    // without it the server would start only after someone logs in
    run("loginctl", &["enable-linger"]).await.context("si avvierà quando accedi al computer, non all'accensione")
}

/// Adds the copy kept with the data to the Start menu or to the desktop's list of apps. On macOS the
/// app the owner downloaded already appears there.
pub async fn add_to_menu(dir: &Path) -> Result<()> {
    let program = bin(dir, "rustdot");
    if cfg!(target_os = "macos") || !program.exists() {
        return Ok(());
    }
    if cfg!(windows) {
        let menu = PathBuf::from(env::var_os("APPDATA").context("manca APPDATA")?);
        let link = menu.join(r"Microsoft\Windows\Start Menu\Programs\RustDot.lnk");
        if link.exists() {
            return Ok(());
        }
        // the paths travel outside the script, so no character in them can change it
        let script = "$ErrorActionPreference = 'Stop'; \
            $s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:RUSTDOT_LINK); \
            $s.TargetPath = $env:RUSTDOT_PROGRAM; $s.Save()";
        let mut powershell = command("powershell");
        powershell.args(["-NoProfile", "-NonInteractive", "-Command", script]);
        let output = powershell.env("RUSTDOT_LINK", &link).env("RUSTDOT_PROGRAM", program).output().await?;
        if !output.status.success() {
            bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
        }
        return Ok(());
    }
    let data = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    let menu = data.map_or_else(|| Ok(home()?.join(".local/share")), anyhow::Ok)?.join("applications");
    let (file, icon) = (menu.join("rustdot.desktop"), dir.join("icon.png"));
    let entry = menu_entry(&program, &icon);
    let line = entry.lines().find(|line| line.starts_with("Exec=")).unwrap_or_default();
    // an entry that works may have been changed by the owner
    if icon.exists() && fs::read_to_string(&file).is_ok_and(|text| text.lines().any(|l| l == line)) {
        return Ok(());
    }
    fs::create_dir_all(menu)?;
    fs::write(icon, include_bytes!("../web/public/icon-512.png"))?;
    Ok(fs::write(file, entry)?)
}

pub fn menu_entry(program: &Path, icon: &Path) -> String {
    let mut quoted = String::new();
    for c in program.to_string_lossy().chars() {
        // quoted once for the command and once for the file
        match c {
            '%' => quoted.push_str("%%"),
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => quoted.extend(['\\', '\\', c]),
            _ => quoted.push(c),
        }
    }
    let icon = icon.to_string_lossy().replace('\\', r"\\");
    include_str!("../packaging/rustdot.desktop")
        .replace("PROGRAM", &quoted)
        .replace("Icon=ICON", &format!("Icon={icon}"))
}

/// Copies this program next to the data, unless what is there is newer.
pub fn install(dir: &Path) -> Result<PathBuf> {
    let (current, own) = (env::current_exe()?, bin(dir, "rustdot"));
    let installed = fs::read_to_string(dir.join("bin/version")).unwrap_or_default();
    if !own.exists() || !newer(&installed, env!("CARGO_PKG_VERSION")) {
        let bytes = fs::read(current)?;
        if fs::read(&own).ok().as_ref() != Some(&bytes) {
            install_bytes(dir, &bytes, env!("CARGO_PKG_VERSION"))?;
        }
    }
    Ok(own)
}

fn install_bytes(dir: &Path, bytes: &[u8], version: &str) -> Result<()> {
    replace(&bin(dir, "rustdot"), bytes)?;
    Ok(fs::write(dir.join("bin/version"), version)?)
}

fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| v.trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>();
    parts(a) > parts(b)
}

const REPOSITORY: &str = "hexstudio-tech/RustDot";

/// The latest published version, if newer than this one.
pub async fn update_available(app: &App) -> Result<Option<String>> {
    let latest = release(app, REPOSITORY, "latest").await?["tag_name"].as_str().unwrap_or("").to_string();
    Ok(newer(&latest, env!("CARGO_PKG_VERSION")).then_some(latest))
}

pub async fn update(app: &App) -> Result<()> {
    let version = update_available(app).await?.context("hai già l'ultima versione")?;
    let asset = match env::consts::OS {
        "macos" => "rustdot-macos-universal".to_string(),
        "windows" => "rustdot-windows-x86_64.exe".to_string(),
        os => format!("rustdot-{os}-{}", env::consts::ARCH),
    };
    let bytes = download(app, REPOSITORY, &asset).await?;
    install_bytes(&app.dir, &bytes, version.trim_start_matches('v'))
}

async fn release(app: &App, repository: &str, which: &str) -> Result<Value> {
    let url = format!("{}/repos/{repository}/releases/{which}", app.endpoints.github);
    let response = app.http.get(url).header("user-agent", "rustdot").timeout(Duration::from_secs(20)).send().await?;
    Ok(response.error_for_status()?.json().await?)
}

/// Ctrl+C, or the system asking to stop.
pub async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = terminate.recv() => return,
                _ = tokio::signal::ctrl_c() => return,
            }
        }
    }
    tokio::signal::ctrl_c().await.ok();
}
