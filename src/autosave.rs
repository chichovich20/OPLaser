// Safety copy of a design with unsaved changes, offered the next time if the program did not close normally.
use crate::app::App;
use crate::i18n::tr;
use crate::model::Document;
use eframe::egui::{self, Align2, vec2};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const EVERY: Duration = Duration::from_secs(15);

#[derive(Serialize, Deserialize)]
struct Copy {
    path: Option<PathBuf>,
    /// Seconds since 1970.
    time: u64,
    doc: Document,
}

struct Found {
    file: PathBuf,
    copy: Copy,
}

#[derive(Default)]
pub struct Autosave {
    dir: PathBuf,
    /// This run's copy; its lock tells other windows of the program that it is not abandoned.
    file: Option<PathBuf>,
    _lock: Option<File>,
    found: Vec<Found>,
    touched: bool,
    last: Option<Instant>,
    busy: Arc<AtomicBool>,
    hash: Arc<AtomicU64>,
}

fn lock_of(copy: &Path) -> PathBuf {
    copy.with_extension("lock")
}

fn write_copy(file: &Path, copy: &Copy, last: &AtomicU64) -> std::io::Result<()> {
    let data = serde_json::to_vec(copy)?;
    let mut h = std::hash::DefaultHasher::new();
    // the time is not a change
    serde_json::to_vec(&copy.doc)?.hash(&mut h);
    let h = h.finish();
    if last.swap(h, Ordering::Relaxed) == h && file.exists() {
        return Ok(());
    }
    // the previous copy stays until the new one is complete
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, file)
}

/// Copies left by a run that is no longer open, newest first.
fn abandoned(dir: &Path) -> Vec<Found> {
    let mut v = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = e.path();
        if file.extension().is_none_or(|x| x != "obl") {
            continue;
        }
        let lock = lock_of(&file);
        if let Ok(f) = File::open(&lock) {
            if f.try_lock().is_err() {
                continue; // another window is using it
            }
        }
        match std::fs::read(&file).ok().and_then(|d| serde_json::from_slice::<Copy>(&d).ok()) {
            Some(copy) if !copy.doc.shapes.is_empty() => v.push(Found { file, copy }),
            _ => forget(&file),
        }
    }
    v.sort_by_key(|f| std::cmp::Reverse(f.copy.time));
    v
}

fn forget(file: &Path) {
    let _ = std::fs::remove_file(file);
    let _ = std::fs::remove_file(file.with_extension("tmp"));
    let _ = std::fs::remove_file(lock_of(file));
}

fn ago(time: u64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let m = now.saturating_sub(time) / 60;
    match m {
        0 => tr("less than a minute ago").into(),
        1..60 => format!("{} {m} min", tr("ago:")),
        60..2880 => format!("{} {} h", tr("ago:"), m / 60),
        _ => format!("{} {} {}", tr("ago:"), m / 1440, tr("days")),
    }
}

impl Autosave {
    pub fn start(dir: PathBuf) -> Self {
        let mut a = Autosave { found: abandoned(&dir), ..Default::default() };
        let _ = std::fs::create_dir_all(&dir);
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        static RUN: AtomicU64 = AtomicU64::new(0);
        let file = dir.join(format!("{}-{t}-{}.obl", std::process::id(), RUN.fetch_add(1, Ordering::Relaxed)));
        if let Ok(l) = File::create(lock_of(&file)) {
            if l.try_lock().is_ok() {
                a._lock = Some(l);
                a.file = Some(file);
            }
        }
        a.dir = dir;
        a
    }

    pub fn asking(&self) -> bool {
        !self.found.is_empty()
    }

    fn save(&mut self, ctx: Option<&egui::Context>, doc: &Document, path: &Option<PathBuf>) {
        let Some(file) = self.file.clone() else { return };
        if self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        self.touched = false;
        self.last = Some(Instant::now());
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let copy = Copy { path: path.clone(), time, doc: doc.clone() };
        let (busy, hash) = (self.busy.clone(), self.hash.clone());
        let job = move || {
            let _ = write_copy(&file, &copy, &hash);
            busy.store(false, Ordering::Release);
        };
        if ctx.is_some() { drop(std::thread::spawn(job)) } else { job() }
    }

    /// The design was saved or discarded on purpose: no copy to offer.
    fn clear(&mut self) {
        if let Some(f) = &self.file {
            if !self.busy.load(Ordering::Acquire) && f.exists() {
                let _ = std::fs::remove_file(f);
            }
        }
    }

    pub fn finish(&mut self) {
        // a copy still being written would come back after deleting it
        for _ in 0..200 {
            if !self.busy.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        self._lock = None;
        if let Some(f) = self.file.take() {
            forget(&f);
        }
    }
}

impl App {
    pub fn autosave_poll(&mut self, ctx: &egui::Context) {
        if self.autosave.file.is_none() {
            return;
        }
        if !self.dirty || self.doc.shapes.is_empty() {
            self.autosave.clear();
            return;
        }
        // only after using the mouse or the keyboard: nothing changes by itself
        if ctx.input(|i| !i.events.is_empty()) {
            self.autosave.touched = true;
        }
        if !self.autosave.touched {
            return;
        }
        let since = *self.autosave.last.get_or_insert_with(Instant::now);
        match EVERY.checked_sub(since.elapsed()) {
            Some(left) if !left.is_zero() => ctx.request_repaint_after(left),
            // never in the middle of a drag
            _ if ctx.input(|i| i.pointer.any_down()) => ctx.request_repaint_after(Duration::from_secs(1)),
            _ => self.autosave.save(Some(ctx), &self.doc, &self.file_path),
        }
    }

    pub fn recover_window(&mut self, ctx: &egui::Context) {
        let Some(f) = self.autosave.found.first() else { return };
        let name = f.copy.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| tr("Design without a name").into());
        let (when, n) = (ago(f.copy.time), f.copy.doc.shapes.len());
        let (mut yes, mut no) = (false, false);
        egui::Window::new(tr("Recover your design")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).default_width(400.0).show(ctx, |ui| {
            ui.label(tr("OPLaser closed before you could save. This copy was kept:"));
            ui.add_space(6.0);
            ui.strong(name);
            ui.label(format!("{when} · {n} {}", tr("shapes")));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                yes = ui.button(tr("Recover")).clicked();
                no = ui.button(tr("Delete the copy")).clicked();
            });
        });
        if yes || no {
            let f = self.autosave.found.remove(0);
            if yes {
                self.checkpoint();
                self.doc = f.copy.doc;
                self.fill_missing_layers();
                self.sel.clear();
                self.file_path = f.copy.path;
                self.dirty = true;
                self.fit_frames = 4;
                // this run's copy takes over before the old one goes away
                self.autosave.save(None, &self.doc, &self.file_path);
                // other copies wait for the next time, so they do not replace this one
                self.autosave.found.clear();
            }
            forget(&f.file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    #[test]
    fn a_copy_is_offered_only_when_its_run_ended_badly() {
        let dir = std::env::temp_dir().join(format!("oplaser-auto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut doc = Document::default();
        doc.shapes.push(Shape { id: 1, layer: 0, xf: Affine::IDENTITY, kind: Kind::Path(vec![rect_poly(0.0, 0.0, 5.0, 5.0, 0.0)]), group: 0, hidden: false, test: Some([10.0, 20.0]) });
        let mut a = Autosave::start(dir.clone());
        assert!(!a.asking());
        a.save(None, &doc, &Some("x.obl".into()));
        // still open: another window must not take it
        assert!(!Autosave::start(dir.clone()).asking());
        // ended without finish(), like a power cut
        drop(a);
        let mut b = Autosave::start(dir.clone());
        assert!(b.asking());
        assert_eq!((b.found[0].copy.path.clone(), b.found[0].copy.doc.shapes[0].test), (Some("x.obl".into()), Some([10.0, 20.0])));
        // a damaged copy is not offered
        std::fs::write(dir.join("1-1.obl"), "{\"path\":").unwrap();
        assert_eq!(abandoned(&dir).len(), 1);
        b.found.clear();
        b.save(None, &doc, &None);
        let f = b.file.clone().unwrap();
        assert!(f.exists());
        b.finish();
        assert!(!f.exists() && !lock_of(&f).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
