// Updates: looks for a newer release on GitHub, asks, downloads it, checks it and swaps the program file.
use crate::app::App;
use crate::dialogs::open_url;
use crate::i18n::tr;
use eframe::egui::{self, Align2, vec2};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/chichovich20/OPLaser/releases/latest";
/// The program is only ever downloaded from this project's releases.
const DOWNLOADS: &str = "https://github.com/chichovich20/OPLaser/releases/download/";
const FILE: &str = "OPLaser.exe";
const MAX_SIZE: u64 = 200 << 20;

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Clone, Debug, PartialEq)]
struct Release {
    version: String,
    notes: Vec<String>,
    url: String,
    size: u64,
    sha256: String,
}

enum Msg {
    Checked(Result<Option<Release>, String>),
    Progress(u64),
    Installed(Result<PathBuf, String>),
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking,
    Offer(Release),
    Downloading { got: u64, size: u64 },
    /// Already swapped: the new version runs the next time.
    Ready(PathBuf),
    UpToDate,
    Failed(String),
}

#[derive(Default)]
pub struct Update {
    state: State,
    rx: Option<Receiver<Msg>>,
    /// Asked from the menu: also say when there is nothing new or no connection.
    manual: bool,
    restart: Option<PathBuf>,
    /// Swapped during this run: nothing else to download until it restarts.
    installed: Option<PathBuf>,
}

fn test_site() -> Option<String> {
    #[cfg(debug_assertions)]
    return std::env::var("OPLASER_UPDATE").ok();
    #[cfg(not(debug_assertions))]
    None
}

/// Only the Windows program is published.
pub fn available() -> bool {
    cfg!(windows) || test_site().is_some()
}

fn version(s: &str) -> Option<[u32; 3]> {
    let mut p = s.trim().trim_start_matches('v').split('.').map(|x| x.parse().ok());
    let v = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(v)
}

/// "- Text with **bold** and [a link](url)" lines of the release notes, as plain text.
fn notes(body: &str) -> Vec<String> {
    body.lines()
        .filter_map(|l| l.trim().strip_prefix("- "))
        .take(8)
        .map(|l| {
            let mut t = l.replace("**", "").replace('`', "");
            while let Some(m) = t.find("](") {
                let (Some(a), Some(b)) = (t[..m].rfind('['), t[m..].find(')')) else { break };
                t = format!("{}{}{}", &t[..a], &t[a + 1..m], &t[m + b + 1..]);
            }
            t
        })
        .collect()
}

/// The release in the answer, when it is newer than `current` and has a file that can be checked.
fn newer(a: Answer, current: &str, downloads: &str) -> Option<Release> {
    if version(&a.tag_name)? <= version(current)? {
        return None;
    }
    let f = a.assets.into_iter().find(|f| f.name == FILE)?;
    let sha = f.digest?.strip_prefix("sha256:")?.to_lowercase();
    let good = sha.len() == 64 && f.size > 0 && f.size <= MAX_SIZE && f.browser_download_url.starts_with(downloads);
    good.then(|| Release { version: a.tag_name.trim_start_matches('v').to_string(), notes: notes(a.body.as_deref().unwrap_or("")), url: f.browser_download_url, size: f.size, sha256: sha })
}

fn check() -> Result<Option<Release>, String> {
    let fail = |_| tr("Could not check for updates. Check your Internet connection.").to_string();
    let site = test_site();
    let url = site.as_ref().map(|s| format!("{s}/latest")).unwrap_or(LATEST.into());
    let mut r = crate::web::agent().get(&url).config().timeout_global(Some(Duration::from_secs(20))).build().call().map_err(fail)?;
    let data = r.body_mut().with_config().limit(2 << 20).read_to_vec().map_err(fail)?;
    let a: Answer = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    Ok(newer(a, env!("CARGO_PKG_VERSION"), site.as_deref().unwrap_or(DOWNLOADS)))
}

fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut n = exe.file_name().unwrap_or_default().to_os_string();
    n.push(end);
    exe.with_file_name(n)
}

fn download(r: &Release, progress: impl Fn(u64)) -> Result<Vec<u8>, String> {
    let cut = || tr("The download was interrupted. Check your Internet connection.").to_string();
    let mut answer = crate::web::agent().get(&r.url).config().timeout_global(Some(Duration::from_secs(30 * 60))).build().call().map_err(|_| cut())?;
    let mut body = answer.body_mut().with_config().limit(r.size + 1).reader();
    let mut data = Vec::with_capacity(r.size as usize);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = body.read(&mut buf).map_err(|_| cut())?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        progress(data.len() as u64);
    }
    if (data.len() as u64) < r.size {
        return Err(cut());
    }
    let sha: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if data.len() as u64 != r.size || sha != r.sha256 {
        return Err(tr("The downloaded file is damaged. Try again.").into());
    }
    Ok(data)
}

/// Puts the new program in place of `exe`. Windows lets a running program be renamed, not overwritten.
fn swap(exe: &Path, data: &[u8]) -> Result<(), String> {
    let (new, old) = (beside(exe, ".new"), beside(exe, ".old"));
    let no_write = || tr("OPLaser cannot write in its own folder. Move it to another one, such as the Desktop, or download the new version.").to_string();
    if std::fs::write(&new, data).is_err() {
        let _ = std::fs::remove_file(&new);
        return Err(no_write());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755));
    }
    let _ = std::fs::remove_file(&old);
    if std::fs::rename(exe, &old).is_err() {
        let _ = std::fs::remove_file(&new);
        return Err(no_write());
    }
    if std::fs::rename(&new, exe).is_err() {
        let _ = std::fs::rename(&old, exe); // back to how it was
        let _ = std::fs::remove_file(&new);
        return Err(tr("The update could not be installed. OPLaser was not changed.").into());
    }
    Ok(())
}

fn send(tx: &Sender<Msg>, ctx: &egui::Context, m: Msg) {
    let _ = tx.send(m);
    ctx.request_repaint();
}

impl Update {
    pub fn start(&mut self, ctx: &egui::Context, manual: bool) {
        if !available() {
            return;
        }
        self.manual = manual;
        if !matches!(self.state, State::Idle | State::UpToDate | State::Failed(_)) {
            return;
        }
        if let Some(p) = &self.installed {
            self.state = State::Ready(p.clone());
            return;
        }
        self.state = State::Checking;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            send(&tx, &ctx, Msg::Checked(check()));
            if manual {
                return;
            }
            // what an earlier update left behind; the old program may still be closing
            if let Ok(exe) = std::env::current_exe() {
                let old = beside(&exe, ".old");
                for _ in 0..10 {
                    if !old.exists() || std::fs::remove_file(&old).is_ok() {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        });
    }

    fn install(&mut self, ctx: &egui::Context, r: Release) {
        self.state = State::Downloading { got: 0, size: r.size };
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| {
                let data = download(&r, |n| send(&tx, &ctx, Msg::Progress(n)))?;
                swap(&exe, &data)?;
                Ok(exe)
            });
            send(&tx, &ctx, Msg::Installed(res));
        });
    }

    pub fn cancel_restart(&mut self) {
        self.restart = None;
    }

    /// Called when the program has finished closing.
    pub fn reopen(&mut self) {
        if let Some(p) = self.restart.take() {
            let _ = std::process::Command::new(p).spawn();
        }
    }
}

impl App {
    pub fn update_poll(&mut self, ctx: &egui::Context) {
        while let Some(m) = self.update.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            let manual = self.update.manual;
            self.update.state = match m {
                Msg::Checked(Ok(Some(r))) => State::Offer(r),
                Msg::Checked(Ok(None)) if manual => State::UpToDate,
                Msg::Checked(Err(e)) if manual => State::Failed(e),
                Msg::Checked(_) => State::Idle, // at start, no connection is not worth a message
                Msg::Progress(got) => match self.update.state {
                    State::Downloading { size, .. } => State::Downloading { got, size },
                    _ => continue,
                },
                Msg::Installed(Ok(p)) => {
                    self.update.installed = Some(p.clone());
                    if !self.dirty && !self.job_running {
                        self.update.restart = Some(p.clone());
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    State::Ready(p)
                }
                Msg::Installed(Err(e)) => State::Failed(e),
            };
        }
    }

    pub fn update_window(&mut self, ctx: &egui::Context) {
        // never in the way of a job, nor on top of the question about unsaved changes
        if matches!(self.update.state, State::Idle | State::Checking) || self.job_running || self.confirm_close || self.autosave.asking() || self.update.restart.is_some() {
            return;
        }
        let mut install = None;
        let mut close = false;
        let mut restart = None;
        egui::Window::new(tr("Update")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).default_width(400.0).show(ctx, |ui| match &self.update.state {
            State::Offer(r) => {
                ui.heading(format!("{}: {}", tr("There is a new version of OPLaser"), r.version));
                ui.label(format!("{} {}. {:.0} MB.", tr("You have"), env!("CARGO_PKG_VERSION"), r.size as f64 / 1e6));
                ui.add_space(6.0);
                for n in &r.notes {
                    ui.label(format!("• {n}"));
                }
                ui.add_space(6.0);
                ui.label(tr("OPLaser will close and open again when it is ready."));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("Update now")).clicked() {
                        install = Some(r.clone());
                    }
                    close = ui.button(tr("Later")).clicked();
                });
            }
            State::Downloading { got, size } => {
                ui.label(tr("Downloading the update..."));
                ui.add(egui::ProgressBar::new(*got as f32 / (*size).max(1) as f32).desired_width(360.0).show_percentage());
            }
            State::Ready(p) => {
                ui.label(tr("The update is ready. It will be used the next time you open OPLaser."));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("Restart now")).clicked() {
                        restart = Some(p.clone());
                    }
                    close = ui.button(tr("Later")).clicked();
                });
            }
            State::UpToDate => {
                ui.label(format!("{} ({})", tr("You already have the latest version."), env!("CARGO_PKG_VERSION")));
                close = ui.button(tr("OK")).clicked();
            }
            State::Failed(e) => {
                ui.label(e);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    close = ui.button(tr("OK")).clicked();
                    if ui.button(tr("Download from the web")).clicked() {
                        open_url("https://op-laser.com/programa");
                        close = true;
                    }
                });
            }
            State::Idle | State::Checking => {}
        });
        if let Some(r) = install {
            self.update.install(ctx, r);
        } else if restart.is_some() {
            // the usual question about unsaved changes appears when needed
            self.update.restart = restart;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if close {
            self.update.state = State::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, url: &str, digest: &str) -> Answer {
        serde_json::from_value(serde_json::json!({"tag_name": tag, "body": "x\n\n- New **tab**: see [the site](https://a.b), `ok`\n- Two\n",
            "assets": [{"name": "OPLaser.exe.sha256", "size": 1, "digest": null, "browser_download_url": "u"}, {"name": "OPLaser.exe", "size": 5, "digest": digest, "browser_download_url": url}]}))
        .unwrap()
    }

    #[test]
    fn offers_only_newer_and_checkable_releases() {
        let sha = format!("sha256:{}", "a".repeat(64));
        let url = format!("{DOWNLOADS}v1.0.10/OPLaser.exe");
        let get = |tag: &str, cur: &str| newer(answer(tag, &url, &sha), cur, DOWNLOADS);
        let r = get("v1.0.10", "1.0.9").unwrap();
        assert_eq!((r.version.as_str(), r.notes), ("1.0.10", vec!["New tab: see the site, ok".to_string(), "Two".to_string()]));
        assert!(get("v1.0.10", "1.0.10").is_none() && get("v1.0.10", "1.1.0").is_none() && get("nightly", "1.0.0").is_none());
        assert!(newer(answer("v2.0.0", "https://example.com/OPLaser.exe", &sha), "1.0.0", DOWNLOADS).is_none());
        assert!(newer(answer("v2.0.0", &url, "md5:1"), "1.0.0", DOWNLOADS).is_none());
    }

    #[test]
    fn swaps_the_program() {
        let d = std::env::temp_dir().join(format!("oplaser-swap-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("My laser.exe");
        std::fs::write(&exe, "old").unwrap();
        swap(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(d.join("My laser.exe.old")).unwrap(), b"old");
        assert!(!d.join("My laser.exe.new").exists());
        assert!(swap(&d.join("missing").join("x.exe"), b"new").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
