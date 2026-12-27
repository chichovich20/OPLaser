// Application state and actions.
use crate::gcode::{self, JobOptions};
use crate::grbl::{self, FromSerial, PortEntry, Status, ToSerial};
use crate::i18n::tr;
use crate::import::{self, Fonts};
use crate::model::*;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Line,
    Rect,
    Ellipse,
    Polygon,
    Nodes,
    Text,
    Position,
}

/// What the middle of the window shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Design,
    Web,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RightTab {
    Cuts,
    Move,
    Console,
    Camera,
    VarText,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BottomTab {
    Laser,
    Library,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handle {
    Scale(usize), // 0..8 positions (corners + edges) using anchor indices
    Rotate,
}

#[derive(Clone, Debug)]
pub enum Drag {
    None,
    Pan,
    Rubber { start: P },
    Move { start: P, last: P },
    Handle { h: Handle, start: P, bbox: BBox, orig: Vec<Shape> },
    Create { start: P },
    Node { shape: u64, poly: usize, idx: usize },
}

#[derive(Clone, Serialize, Deserialize)]
pub struct VarText {
    pub start: i64,
    pub end: i64,
    pub current: i64,
    pub advance: i64,
    pub auto_advance: bool,
}

impl Default for VarText {
    fn default() -> Self {
        VarText { start: 0, end: 999, current: 0, advance: 1, auto_advance: true }
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Settings {
    pub device: DeviceSettings,
    pub library: Vec<LibraryEntry>,
    pub spanish: bool,
    pub var_text: VarText,
    #[serde(default)]
    pub show_grid: bool,
    #[serde(default)]
    pub user_origin: [f64; 2],
    #[serde(default)]
    pub test_grid: Option<TestGrid>,
    #[serde(default)]
    pub last_test: Option<TestGrid>,
}

/// Something that replaces the current design (asks first when there are unsaved changes).
#[derive(Clone, Debug)]
pub enum Replace {
    New,
    Open,
    Load(PathBuf),
    /// A clean page with the material test.
    Test,
}

pub struct Preview {
    pub moves: Vec<gcode::Move>,
    pub time: f64,
    pub cut_len: f64,
    pub travel_len: f64,
    pub progress: f32,
}

pub struct GrblParam {
    pub key: String,
    pub value: String,
    pub orig: String,
}

pub struct App {
    pub doc: Document,
    pub undo: Vec<Document>,
    pub redo: Vec<Document>,
    pub sel: HashSet<u64>,
    pub tool: Tool,
    pub zoom: f32,
    pub view_origin: egui::Vec2, // screen offset of design (0,0) from canvas rect min
    pub view_init: bool,
    /// Fit the view during the next frames, while the bars around it settle to their size.
    pub fit_frames: u8,
    pub canvas_rect: egui::Rect,
    pub drag: Drag,
    pub cur_layer: usize,
    pub clipboard: Vec<Shape>,
    pub file_path: Option<PathBuf>,
    pub dirty: bool,
    pub dev: DeviceSettings,
    pub lock_ratio: bool,
    pub anchor: usize,
    pub rotate_val: f64,
    pub units_mm: bool,
    pub text_defaults: TextData,
    pub right_tab: RightTab,
    pub bottom_tab: BottomTab,
    pub sel_layer_row: Option<usize>,
    pub cut_editor: Option<usize>,
    // laser
    pub ports: Vec<PortEntry>,
    pub last_port_scan: Instant,
    pub connected: bool,
    pub connecting: bool,
    pub conn_port: String,
    pub manual_disconnect: bool,
    pub status: Status,
    pub banner: String,
    pub tx: Sender<ToSerial>,
    pub rx: Receiver<FromSerial>,
    pub console: Vec<String>,
    pub console_input: String,
    pub job_running: bool,
    pub job_paused: bool,
    pub progress: (usize, usize),
    pub job_start: Instant,
    pub start_from: StartFrom,
    pub job_origin: usize,
    pub cut_selected: bool,
    pub use_sel_origin: bool,
    pub optimize: bool,
    pub user_origin: [f64; 2],
    pub show_last_pos: bool,
    pub last_alarm: Option<String>,
    // windows
    pub show_devices: bool,
    pub show_machine: bool,
    pub show_preview: bool,
    pub show_about: bool,
    pub show_opt: bool,
    pub show_settings: bool,
    pub show_array: bool,
    pub show_circ_array: bool,
    pub show_offset: bool,
    pub show_image: bool,
    pub show_driver: bool,
    pub show_jobdone: Option<String>,
    pub confirm_close: bool,
    pub allow_close: bool,
    pub confirm_replace: Option<Replace>,
    pub text_edit: Option<u64>,
    pub text_edit_focus: bool,
    pub grbl_params: Vec<GrblParam>,
    pub collecting_params: bool,
    pub preview: Option<Preview>,
    pub library: Vec<LibraryEntry>,
    pub lib_sel: Option<usize>,
    pub lib_material: String,
    pub lib_thickness: String,
    pub spanish: bool,
    pub fonts: Fonts,
    pub font_families: Vec<String>,
    pub textures: HashMap<u64, (u64, usize, egui::TextureHandle)>,
    pub message: Option<(String, Instant)>,
    pub mouse_mm: Option<P>,
    pub polygon_sides: usize,
    pub corner_radius: f64,
    pub pen_points: Vec<P>,
    pub var_text: VarText,
    pub arr_cols: usize,
    pub arr_rows: usize,
    pub arr_dx: f64,
    pub arr_dy: f64,
    pub circ_count: usize,
    pub circ_radius: f64,
    pub circ_rotate: bool,
    pub offset_dist: f64,
    pub offset_outward: bool,
    pub offset_delete: bool,
    /// What an imported file has that could not be imported.
    pub import_note: Option<String>,
    pub view: View,
    pub web: crate::web::Web,
    pub update: crate::update::Update,
    pub autosave: crate::autosave::Autosave,
    pub material: crate::material::MaterialTest,
    pub test_grid: TestGrid,
    /// The test that was created last, to choose its best square.
    pub last_test: Option<TestGrid>,
    pub usb_scan: Option<Arc<Mutex<Option<Vec<grbl::UsbDevice>>>>>,
    pub usb_result: Option<Vec<grbl::UsbDevice>>,
    pub probe: Option<Arc<Mutex<Option<Vec<(String, Option<String>)>>>>>,
    pub probe_result: Option<Vec<(String, Option<String>)>>,
    pub show_grid: bool,
    pub screenshot_mode: bool,
    pub settings_dirty: bool,
    pub fire_on: bool,
    pub fire_power: f64,
    pub hover_node: Option<(u64, usize, usize)>,
    pub sel_node: Option<(u64, usize, usize)>,
    // rotary
    pub show_rotary: bool,
    pub rotary_edit: Option<RotarySettings>,
    pub rotary_status: String,
    pub rotary_reading: bool,
    pub rotary_steps_mm: Option<f64>,
    /// Width the numeric toolbar needed last frame (to wrap it when the window is narrow).
    pub numeric_needed_w: f32,
    pub reconnect: Option<Reconnect>,
    /// Why the connection failed or was lost (shown in the Laser window until it works again).
    pub conn_problem: Option<String>,
}

/// Automatic reconnection after the connection was lost.
pub struct Reconnect {
    pub port: String,
    pub next: Instant,
    pub attempts: u32,
}

/// Reconnect tries (one every 2 seconds) before giving up.
pub const RECONNECT_ATTEMPTS: u32 = 15;

/// A plain explanation of a serial-port error message (Windows messages may be in Spanish or English).
pub fn explain_serial_error(e: &str) -> &'static str {
    let l = e.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| l.contains(w));
    if has(&["denied", "denegado", "in use", "en uso"]) {
        tr("Reason: another program is using the port (for example other laser software). Close it and connect again.")
    } else if has(&["timed out", "timeout", "tiempo de espera", "semaphore", "semáforo"]) {
        tr("Reason: the USB adapter stopped answering in time. Usual causes: electrical noise when the laser or motors start, a long or poor USB cable, or Windows saving power on the USB port.")
    } else if has(&["not functioning", "no funciona", "not exist", "no existe", "cannot find", "no se puede encontrar", "no se reconoce", "not recognized", "no such", "device", "dispositivo"]) {
        tr("Reason: the USB connection was cut (cable unplugged, laser switched off, or the board restarted). Check the cable and the laser's power.")
    } else {
        tr("Reason unknown: copy this Console text to get help.")
    }
}

fn settings_in(folder: &str) -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join(folder).join("settings.json")
}

pub fn settings_path() -> PathBuf {
    settings_in("OPLaser")
}

/// Settings text; the first run after the rename reads the ones saved by OpenBeam Laser.
fn read_settings() -> Option<String> {
    std::fs::read_to_string(settings_path()).or_else(|_| std::fs::read_to_string(settings_in("OpenBeamLaser"))).ok()
}

impl App {
    pub fn new(cc: &eframe::CreationContext, screenshot_mode: bool) -> Self {
        setup_style(&cc.egui_ctx);
        let (tx, rx) = grbl::spawn(cc.egui_ctx.clone());
        let settings: Settings = read_settings().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut app = App {
            doc: Document::default(),
            undo: vec![],
            redo: vec![],
            sel: HashSet::new(),
            tool: Tool::Select,
            zoom: 4.0,
            view_origin: egui::vec2(80.0, 600.0),
            view_init: false,
            fit_frames: 0,
            canvas_rect: egui::Rect::NOTHING,
            drag: Drag::None,
            cur_layer: 0,
            clipboard: vec![],
            file_path: None,
            dirty: false,
            dev: settings.device,
            lock_ratio: true,
            anchor: 4,
            rotate_val: 0.0,
            units_mm: true,
            text_defaults: TextData::default(),
            right_tab: RightTab::Cuts,
            bottom_tab: BottomTab::Laser,
            sel_layer_row: None,
            cut_editor: None,
            ports: if screenshot_mode { vec![] } else { grbl::list_ports() },
            last_port_scan: Instant::now(),
            connected: false,
            connecting: false,
            conn_port: String::new(),
            manual_disconnect: false,
            status: Status::default(),
            banner: String::new(),
            tx,
            rx,
            console: vec![],
            console_input: String::new(),
            job_running: false,
            job_paused: false,
            progress: (0, 0),
            job_start: Instant::now(),
            start_from: StartFrom::Absolute,
            job_origin: 2,
            cut_selected: true,
            use_sel_origin: false,
            optimize: true,
            user_origin: settings.user_origin,
            show_last_pos: false,
            last_alarm: None,
            show_devices: false,
            show_machine: false,
            show_preview: false,
            show_about: false,
            show_opt: false,
            show_settings: false,
            show_array: false,
            show_circ_array: false,
            show_offset: false,
            show_image: false,
            show_driver: false,
            show_jobdone: None,
            confirm_close: false,
            allow_close: false,
            confirm_replace: None,
            text_edit: None,
            text_edit_focus: false,
            grbl_params: vec![],
            collecting_params: false,
            preview: None,
            library: settings.library,
            lib_sel: None,
            lib_material: String::new(),
            lib_thickness: String::new(),
            spanish: settings.spanish,
            fonts: Fonts::new(),
            font_families: vec!["Arial".into()],
            textures: HashMap::new(),
            message: None,
            mouse_mm: None,
            polygon_sides: 6,
            corner_radius: 10.0,
            pen_points: vec![],
            var_text: settings.var_text,
            arr_cols: 3,
            arr_rows: 2,
            arr_dx: 5.0,
            arr_dy: 5.0,
            circ_count: 6,
            circ_radius: 30.0,
            circ_rotate: true,
            offset_dist: 2.0,
            offset_outward: true,
            offset_delete: false,
            import_note: None,
            view: View::Design,
            web: Default::default(),
            update: Default::default(),
            autosave: Default::default(),
            material: Default::default(),
            test_grid: settings.test_grid.unwrap_or_else(TestGrid::engrave),
            last_test: settings.last_test,
            usb_scan: None,
            usb_result: None,
            probe: None,
            probe_result: None,
            show_grid: !settings.show_grid || true,
            screenshot_mode,
            settings_dirty: false,
            fire_on: false,
            fire_power: 1.0,
            hover_node: None,
            sel_node: None,
            show_rotary: false,
            rotary_edit: None,
            rotary_status: String::new(),
            rotary_reading: false,
            rotary_steps_mm: None,
            numeric_needed_w: 0.0,
            reconnect: None,
            conn_problem: None,
        };
        app.log(&format!("{} - GRBL", app.t("Welcome to OPLaser")));
        if !screenshot_mode {
            app.auto_connect();
        }
        app
    }

    pub fn t(&self, s: &'static str) -> &'static str {
        if self.spanish { crate::i18n::es(s) } else { s }
    }

    pub fn log(&mut self, s: &str) {
        self.console.push(s.to_string());
        if self.console.len() > 2000 {
            self.console.drain(..500);
        }
    }

    pub fn flash(&mut self, s: impl Into<String>) {
        self.message = Some((s.into(), Instant::now()));
    }

    pub fn save_settings(&self) {
        // picture-taking runs (checks) never change the person's saved settings
        if self.screenshot_mode {
            return;
        }
        let s = Settings {
            device: self.dev.clone(),
            library: self.library.clone(),
            spanish: self.spanish,
            var_text: self.var_text.clone(),
            show_grid: false,
            user_origin: self.user_origin,
            test_grid: Some(self.test_grid.clone()),
            last_test: self.last_test.clone(),
        };
        let p = settings_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(j) = serde_json::to_string_pretty(&s) {
            let _ = std::fs::write(p, j);
        }
    }

    // ---------------- undo ----------------
    pub fn checkpoint(&mut self) {
        self.undo.push(self.doc.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        self.preview = None;
    }
    pub fn do_undo(&mut self) {
        if let Some(d) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.doc, d));
            self.clean_selection();
        }
    }
    pub fn do_redo(&mut self) {
        if let Some(d) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.doc, d));
            self.clean_selection();
        }
    }
    fn clean_selection(&mut self) {
        let ids: HashSet<u64> = self.doc.shapes.iter().map(|s| s.id).collect();
        self.sel.retain(|i| ids.contains(i));
        self.dirty = true;
    }

    // ---------------- selection ----------------
    pub fn sel_bbox(&self) -> BBox {
        let mut b = BBox::empty();
        for s in self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)) {
            b.union(&s.bbox());
        }
        b
    }
    pub fn expand_groups(&mut self) {
        let groups: HashSet<u64> = self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id) && s.group != 0).map(|s| s.group).collect();
        for s in &self.doc.shapes {
            if s.group != 0 && groups.contains(&s.group) {
                self.sel.insert(s.id);
            }
        }
    }
    pub fn select_all(&mut self) {
        self.sel = self.doc.shapes.iter().filter(|s| self.doc.layers[s.layer].show).map(|s| s.id).collect();
    }

    pub fn transform_selection(&mut self, xf: &Affine) {
        for s in self.doc.shapes.iter_mut().filter(|s| self.sel.contains(&s.id)) {
            s.xf = s.xf.then(xf);
        }
        self.dirty = true;
        self.preview = None;
    }

    pub fn delete_selection(&mut self) {
        if self.sel.is_empty() {
            return;
        }
        self.checkpoint();
        let sel = self.sel.clone();
        self.doc.shapes.retain(|s| !sel.contains(&s.id));
        self.sel.clear();
    }

    pub fn copy(&mut self) {
        self.clipboard = self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)).cloned().collect();
    }
    pub fn cut(&mut self) {
        self.copy();
        self.delete_selection();
    }
    pub fn paste(&mut self, offset: f64) {
        if self.clipboard.is_empty() {
            return;
        }
        self.checkpoint();
        self.sel.clear();
        let mut gmap: HashMap<u64, u64> = HashMap::new();
        let clip = self.clipboard.clone();
        for mut s in clip {
            s.id = self.doc.new_id();
            if s.group != 0 {
                let ng = *gmap.entry(s.group).or_insert_with(|| {
                    self.doc.next_group += 1;
                    self.doc.next_group
                });
                s.group = ng;
            }
            s.xf = s.xf.then(&Affine::translate(offset, -offset));
            self.sel.insert(s.id);
            self.doc.shapes.push(s);
        }
        // next paste is offset again
        for s in self.clipboard.iter_mut() {
            s.xf = s.xf.then(&Affine::translate(offset, -offset));
        }
    }
    pub fn duplicate(&mut self) {
        let keep = self.clipboard.clone();
        self.copy();
        self.paste(0.0);
        self.clipboard = keep;
    }

    pub fn add_shape(&mut self, kind: Kind, xf: Affine) -> u64 {
        let id = self.doc.new_id();
        self.doc.shapes.push(Shape { id, layer: self.cur_layer, xf, kind, group: 0, hidden: false, test: None });
        id
    }

    pub fn set_layer_of_selection(&mut self, layer: usize) {
        self.cur_layer = layer;
        if self.sel.is_empty() {
            return;
        }
        self.checkpoint();
        for s in self.doc.shapes.iter_mut().filter(|s| self.sel.contains(&s.id)) {
            s.layer = layer;
        }
        if self.doc.layers[layer].mode == Mode::Line && self.doc.shapes.iter().filter(|s| s.layer == layer).all(|s| s.is_image()) {
            self.doc.layers[layer].mode = Mode::Image;
        }
    }

    pub fn group(&mut self) {
        if self.sel.len() < 2 {
            return;
        }
        self.checkpoint();
        self.doc.next_group += 1;
        let g = self.doc.next_group;
        for s in self.doc.shapes.iter_mut().filter(|s| self.sel.contains(&s.id)) {
            s.group = g;
        }
    }
    pub fn ungroup(&mut self) {
        self.checkpoint();
        for s in self.doc.shapes.iter_mut().filter(|s| self.sel.contains(&s.id)) {
            s.group = 0;
        }
    }

    pub fn mirror(&mut self, horizontal: bool) {
        let b = self.sel_bbox();
        if !b.is_valid() {
            return;
        }
        self.checkpoint();
        let c = b.center();
        let xf = if horizontal { Affine::scale_about(-1.0, 1.0, c[0], c[1]) } else { Affine::scale_about(1.0, -1.0, c[0], c[1]) };
        self.transform_selection(&xf);
    }

    pub fn rotate_sel(&mut self, deg: f64) {
        let b = self.sel_bbox();
        if !b.is_valid() {
            return;
        }
        self.checkpoint();
        let c = b.center();
        // positive = clockwise as seen on screen
        self.transform_selection(&Affine::rotate_about(-deg, c[0], c[1]));
    }

    /// kind: 0 left 1 hcenter 2 right 3 top 4 vcenter 5 bottom 6 centers 7 page center
    pub fn align(&mut self, kind: u8) {
        if self.sel.is_empty() {
            return;
        }
        self.checkpoint();
        let all = self.sel_bbox();
        let page = BBox { min: [0.0, 0.0], max: [self.dev.width, self.dev.height] };
        let target = if self.sel.len() == 1 || kind == 7 { page } else { all };
        // move per group/shape unit
        let units = self.selection_units();
        for unit in units {
            let mut b = BBox::empty();
            for s in self.doc.shapes.iter().filter(|s| unit.contains(&s.id)) {
                b.union(&s.bbox());
            }
            let (dx, dy) = match kind {
                0 => (target.min[0] - b.min[0], 0.0),
                1 => (target.center()[0] - b.center()[0], 0.0),
                2 => (target.max[0] - b.max[0], 0.0),
                3 => (0.0, target.max[1] - b.max[1]),
                4 => (0.0, target.center()[1] - b.center()[1]),
                5 => (0.0, target.min[1] - b.min[1]),
                _ => (target.center()[0] - b.center()[0], target.center()[1] - b.center()[1]),
            };
            let xf = Affine::translate(dx, dy);
            for s in self.doc.shapes.iter_mut().filter(|s| unit.contains(&s.id)) {
                s.xf = s.xf.then(&xf);
            }
        }
    }

    fn selection_units(&self) -> Vec<HashSet<u64>> {
        let mut units: Vec<HashSet<u64>> = vec![];
        let mut groups: HashMap<u64, usize> = HashMap::new();
        for s in self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)) {
            if s.group != 0 {
                if let Some(i) = groups.get(&s.group) {
                    units[*i].insert(s.id);
                    continue;
                }
                groups.insert(s.group, units.len());
            }
            units.push([s.id].into_iter().collect());
        }
        units
    }

    pub fn distribute(&mut self, horizontal: bool) {
        let units = self.selection_units();
        if units.len() < 3 {
            return;
        }
        self.checkpoint();
        let mut items: Vec<(HashSet<u64>, BBox)> = units
            .into_iter()
            .map(|u| {
                let mut b = BBox::empty();
                for s in self.doc.shapes.iter().filter(|s| u.contains(&s.id)) {
                    b.union(&s.bbox());
                }
                (u, b)
            })
            .collect();
        let k = if horizontal { 0 } else { 1 };
        items.sort_by(|a, b| a.1.center()[k].total_cmp(&b.1.center()[k]));
        let first = items[0].1.center()[k];
        let last = items[items.len() - 1].1.center()[k];
        let n = items.len();
        for (i, (u, b)) in items.into_iter().enumerate() {
            let target = first + (last - first) * i as f64 / (n - 1) as f64;
            let d = target - b.center()[k];
            let xf = if horizontal { Affine::translate(d, 0.0) } else { Affine::translate(0.0, d) };
            for s in self.doc.shapes.iter_mut().filter(|s| u.contains(&s.id)) {
                s.xf = s.xf.then(&xf);
            }
        }
    }

    /// Convert selected text/shapes to plain paths in world coordinates.
    pub fn convert_to_path(&mut self) {
        if self.selected_paths().is_empty() {
            return;
        }
        self.checkpoint();
        for s in self.doc.shapes.iter_mut().filter(|s| self.sel.contains(&s.id) && !s.is_image()) {
            let w = s.world_polys();
            s.kind = Kind::Path(w);
            s.xf = Affine::IDENTITY;
        }
    }

    pub fn selected_paths(&self) -> Vec<&Shape> {
        self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id) && !s.is_image()).collect()
    }

    /// op: 0 weld(all) 1 union 2 subtract 3 intersect
    pub fn boolean(&mut self, op: u8) {
        use geo::BooleanOps;
        let shapes: Vec<Shape> = self.selected_paths().into_iter().cloned().collect();
        if shapes.len() < 2 && op != 0 {
            self.flash(tr("Select two shapes"));
            return;
        }
        if shapes.is_empty() {
            return;
        }
        let result = if op == 0 {
            let all: Vec<Poly> = shapes.iter().flat_map(|s| s.world_polys()).collect();
            import::weld(&all)
        } else {
            let a = gcode::polys_to_multipolygon(&shapes[0].world_polys());
            let mut acc = a;
            for s in shapes.iter().skip(1) {
                let b = gcode::polys_to_multipolygon(&s.world_polys());
                acc = match op {
                    1 => acc.union(&b),
                    2 => acc.difference(&b),
                    _ => acc.intersection(&b),
                };
            }
            gcode::multipolygon_to_polys(&acc)
        };
        self.checkpoint();
        let layer = shapes[0].layer;
        let ids: HashSet<u64> = shapes.iter().map(|s| s.id).collect();
        self.doc.shapes.retain(|s| !ids.contains(&s.id));
        self.sel.clear();
        if !result.is_empty() {
            let id = self.doc.new_id();
            self.doc.shapes.push(Shape { id, layer, xf: Affine::IDENTITY, kind: Kind::Path(result), group: 0, hidden: false, test: None });
            self.sel.insert(id);
        }
    }

    pub fn offset_selection(&mut self) {
        let shapes: Vec<Shape> = self.selected_paths().into_iter().cloned().collect();
        if shapes.is_empty() {
            return;
        }
        let all: Vec<Poly> = shapes.iter().flat_map(|s| s.world_polys()).collect();
        let d = if self.offset_outward { self.offset_dist } else { -self.offset_dist };
        let res = gcode::offset_polys(&all, d);
        self.checkpoint();
        if self.offset_delete {
            let ids: HashSet<u64> = shapes.iter().map(|s| s.id).collect();
            self.doc.shapes.retain(|s| !ids.contains(&s.id));
        }
        self.sel.clear();
        if !res.is_empty() {
            let id = self.doc.new_id();
            self.doc.shapes.push(Shape { id, layer: shapes[0].layer, xf: Affine::IDENTITY, kind: Kind::Path(res), group: 0, hidden: false, test: None });
            self.sel.insert(id);
        }
    }

    pub fn round_corners(&mut self) {
        let r = self.corner_radius.max(0.01);
        let shapes: Vec<Shape> = self.selected_paths().into_iter().cloned().collect();
        if shapes.is_empty() {
            return;
        }
        self.checkpoint();
        for sh in shapes {
            let w = sh.world_polys();
            let opened = gcode::offset_polys(&gcode::offset_polys(&w, -r), r);
            let closed = gcode::offset_polys(&gcode::offset_polys(&opened, r), -r);
            if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == sh.id) {
                if !closed.is_empty() {
                    s.kind = Kind::Path(closed);
                    s.xf = Affine::IDENTITY;
                }
            }
        }
    }

    pub fn grid_array(&mut self) {
        let b = self.sel_bbox();
        if !b.is_valid() {
            return;
        }
        self.checkpoint();
        let base: Vec<Shape> = self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)).cloned().collect();
        for r in 0..self.arr_rows.max(1) {
            for c in 0..self.arr_cols.max(1) {
                if r == 0 && c == 0 {
                    continue;
                }
                let dx = c as f64 * (b.w() + self.arr_dx);
                let dy = -(r as f64) * (b.h() + self.arr_dy);
                for s in &base {
                    let mut n = s.clone();
                    n.id = self.doc.new_id();
                    n.xf = n.xf.then(&Affine::translate(dx, dy));
                    self.sel.insert(n.id);
                    self.doc.shapes.push(n);
                }
            }
        }
    }

    pub fn circular_array(&mut self) {
        let b = self.sel_bbox();
        if !b.is_valid() {
            return;
        }
        self.checkpoint();
        let base: Vec<Shape> = self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)).cloned().collect();
        let c = b.center();
        let center = [c[0], c[1] - self.circ_radius];
        let n = self.circ_count.max(2);
        for i in 1..n {
            let ang = -360.0 * i as f64 / n as f64;
            for s in &base {
                let mut ns = s.clone();
                ns.id = self.doc.new_id();
                if self.circ_rotate {
                    ns.xf = ns.xf.then(&Affine::rotate_about(ang, center[0], center[1]));
                } else {
                    let p = Affine::rotate_about(ang, center[0], center[1]).apply(c);
                    ns.xf = ns.xf.then(&Affine::translate(p[0] - c[0], p[1] - c[1]));
                }
                self.sel.insert(ns.id);
                self.doc.shapes.push(ns);
            }
        }
    }

    // ---------------- text ----------------
    pub fn substitute(&self, s: &str) -> String {
        let mut out = s.replace("%n", &self.var_text.current.to_string());
        if out.contains("%d") {
            out = out.replace("%d", &today());
        }
        out
    }
    pub fn render_text(&mut self, td: &TextData) -> Vec<Poly> {
        let mut t = td.clone();
        t.text = self.substitute(&td.text);
        self.fonts.text_polys(&t)
    }
    pub fn rerender_texts(&mut self) {
        let ids: Vec<(u64, TextData)> = self
            .doc
            .shapes
            .iter()
            .filter_map(|s| if let Kind::Text(td, _) = &s.kind { Some((s.id, td.clone())) } else { None })
            .collect();
        for (id, td) in ids {
            let polys = self.render_text(&td);
            if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == id) {
                s.kind = Kind::Text(td, polys);
            }
        }
    }
    pub fn apply_text_defaults_to_selection(&mut self) {
        let td0 = self.text_defaults.clone();
        let ids: Vec<(u64, TextData)> = self
            .doc
            .shapes
            .iter()
            .filter(|s| self.sel.contains(&s.id))
            .filter_map(|s| if let Kind::Text(td, _) = &s.kind { Some((s.id, td.clone())) } else { None })
            .collect();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for (id, td) in ids {
            let nt = TextData { text: td.text.clone(), ..td0.clone() };
            let polys = self.render_text(&nt);
            if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == id) {
                s.kind = Kind::Text(nt, polys);
            }
        }
    }

    // ---------------- files ----------------
    /// New / Open / dropped project: asks before throwing away unsaved changes.
    pub fn replace_doc(&mut self, what: Replace) {
        if self.dirty {
            self.confirm_replace = Some(what);
        } else {
            self.replace_doc_now(what);
        }
    }
    pub fn replace_doc_now(&mut self, what: Replace) {
        self.confirm_replace = None;
        match what {
            Replace::New => self.new_doc(),
            Replace::Open => self.open_project(),
            Replace::Load(p) => self.load_project(p),
            Replace::Test => {
                self.new_doc();
                self.create_material_test();
            }
        }
    }

    fn new_doc(&mut self) {
        self.checkpoint();
        self.doc = Document::default();
        self.sel.clear();
        self.file_path = None;
        self.dirty = false;
    }

    fn open_project(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter(tr("OPLaser project"), &["obl", "json"]).pick_file() {
            self.load_project(p);
        }
    }
    fn load_project(&mut self, p: PathBuf) {
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Document>(&s).map_err(|e| e.to_string())) {
            Ok(d) => {
                self.checkpoint();
                self.doc = d;
                self.fill_missing_layers();
                self.sel.clear();
                self.file_path = Some(p);
                self.dirty = false;
                self.rerender_texts();
            }
            Err(e) => self.flash(format!("{}: {}", tr("Could not open file"), e)),
        }
    }
    pub fn fill_missing_layers(&mut self) {
        while self.doc.layers.len() < 30 {
            let n = self.doc.layers.len();
            self.doc.layers.push(CutSettings::new(n));
        }
    }
    pub fn save_project(&mut self, save_as: bool) {
        let path = if save_as || self.file_path.is_none() {
            rfd::FileDialog::new().add_filter(tr("OPLaser project"), &["obl"]).set_file_name("untitled.obl").save_file()
        } else {
            self.file_path.clone()
        };
        if let Some(p) = path {
            match serde_json::to_string(&self.doc) {
                Ok(j) => match std::fs::write(&p, j) {
                    Ok(_) => {
                        self.file_path = Some(p);
                        self.dirty = false;
                        self.flash(tr("Saved"));
                    }
                    Err(e) => self.flash(e.to_string()),
                },
                Err(e) => self.flash(e.to_string()),
            }
        }
    }

    pub fn import_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter(tr("All supported"), &["svg", "dxf", "cdr", "png", "jpg", "jpeg", "bmp", "gif", "obl"])
            .add_filter("SVG", &["svg"])
            .add_filter("DXF", &["dxf"])
            .add_filter("CorelDRAW", &["cdr"])
            .add_filter(tr("Images"), &["png", "jpg", "jpeg", "bmp", "gif"])
            .pick_file()
        {
            self.import_file(p);
        }
    }

    pub fn import_file(&mut self, p: PathBuf) {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        match ext.as_str() {
            "obl" => self.replace_doc(Replace::Load(p)),
            "svg" | "dxf" | "cdr" => {
                let mut note = None;
                let res = if ext == "svg" {
                    std::fs::read(&p).map_err(|e| e.to_string()).and_then(|d| import::import_svg(&d))
                } else if ext == "cdr" {
                    std::fs::read(&p).map_err(|e| e.to_string()).and_then(|d| crate::cdr::import_cdr(&d).map_err(|e| tr(e).to_string())).and_then(|d| {
                        note = cdr_note(&d);
                        if d.shapes.is_empty() {
                            return Err(note.take().unwrap_or_else(|| tr("the drawing is empty").into()));
                        }
                        Ok(d.shapes.into_iter().zip(d.filled).map(|((c, polys), f)| import::Item { layer: import::nearest_layer(c), polys, filled: f.then_some(true) }).collect())
                    })
                } else {
                    std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|d| import::import_dxf(&d)).map(|v| v.into_iter().map(|(layer, polys)| import::Item { layer, polys, filled: None }).collect())
                };
                match res {
                    Ok(items) => {
                        self.checkpoint();
                        self.sel.clear();
                        self.doc.next_group += 1;
                        let g = self.doc.next_group;
                        let multi = items.len() > 1;
                        let before = self.doc.used_layers();
                        let mut chosen: HashMap<(usize, Option<bool>), usize> = HashMap::new();
                        for import::Item { layer, polys, filled } in items {
                            let layer = *chosen.entry((layer, filled)).or_insert_with(|| self.layer_for(layer, filled));
                            let id = self.doc.new_id();
                            self.doc.shapes.push(Shape { id, layer, xf: Affine::IDENTITY, kind: Kind::Path(polys), group: if multi { g } else { 0 }, hidden: false, test: None });
                            self.sel.insert(id);
                        }
                        let new: Vec<usize> = self.doc.used_layers().into_iter().filter(|l| !before.contains(l)).collect();
                        self.doc.place_new_layers(&new);
                        self.place_selection_in_view();
                        if chosen.keys().any(|k| k.1 == Some(true)) {
                            self.flash(tr("The painted shapes were set to Fill. To cut their outline, change the layer to Line."));
                        }
                        if let Some(n) = note {
                            self.log(&n);
                            self.import_note = Some(n);
                        }
                    }
                    Err(e) => self.flash(format!("{}: {}", tr("Import failed"), e)),
                }
            }
            "png" | "jpg" | "jpeg" | "bmp" | "gif" => match import::import_image(&p) {
                Ok(img) => {
                    self.checkpoint();
                    self.sel.clear();
                    let h = img.size_mm[1];
                    let id = self.doc.new_id();
                    let layer = self.image_layer();
                    self.doc.shapes.push(Shape { id, layer, xf: Affine::translate(0.0, 0.0), kind: Kind::Image(img), group: 0, hidden: false, test: None });
                    let _ = h;
                    self.sel.insert(id);
                    self.place_selection_in_view();
                }
                Err(e) => self.flash(format!("{}: {}", tr("Import failed"), e)),
            },
            _ => self.flash(tr("Unsupported file type")),
        }
    }

    /// Layer for an imported drawing: painted shapes go to a Fill layer and lines to a Line one,
    /// without changing the layers that already have something.
    fn layer_for(&mut self, layer: usize, filled: Option<bool>) -> usize {
        // red is for cutting, however it was drawn
        let Some(filled) = filled.map(|f| f && layer != RED) else { return layer };
        let used = self.doc.used_layers();
        let fits = |m: Mode| if filled { matches!(m, Mode::Fill | Mode::OffsetFill) } else { m == Mode::Line };
        let l = if !used.contains(&layer) || fits(self.doc.layers[layer].mode) {
            layer
        } else {
            let free = |l: &usize| *l != RED && !used.contains(l);
            (0..30).find(free).unwrap_or(layer)
        };
        let cs = &mut self.doc.layers[l];
        if !used.contains(&l) && !fits(cs.mode) {
            cs.mode = if filled { Mode::Fill } else { Mode::Line };
            if filled && cs.speed == CutSettings::new(l).speed {
                cs.speed = 100.0; // the normal speed of a line would take hours
            }
        }
        l
    }

    fn image_layer(&mut self) -> usize {
        // use an unused layer for images and set it to Image mode
        let used = self.doc.used_layers();
        let l = (0..30).find(|l| !used.contains(l) || self.doc.layers[*l].mode == Mode::Image).unwrap_or(self.cur_layer);
        if !used.contains(&l) {
            self.doc.layers[l].mode = Mode::Image;
            self.doc.layers[l].speed = 100.0;
            self.doc.layers[l].interval = 0.1;
        }
        l
    }

    /// Center imported things on the work area if they are outside it.
    pub fn place_selection_in_view(&mut self) {
        let b = self.sel_bbox();
        if !b.is_valid() {
            return;
        }
        let page = BBox { min: [0.0, 0.0], max: [self.dev.width, self.dev.height] };
        if !b.inside(&page) {
            let c = b.center();
            let xf = Affine::translate(self.dev.width / 2.0 - c[0], self.dev.height / 2.0 - c[1]);
            self.transform_selection(&xf);
        }
    }

    pub fn export_svg(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).set_file_name("design.svg").save_file() {
            let s = import::export_svg(&self.doc, self.dev.width, self.dev.height);
            if let Err(e) = std::fs::write(p, s) {
                self.flash(e.to_string());
            }
        }
    }

    // ---------------- job ----------------
    pub fn job_options(&self) -> JobOptions {
        let mut o = JobOptions {
            selected_only: self.cut_selected,
            selection: self.sel.clone(),
            optimize: self.optimize,
            start_from: self.start_from,
            job_origin: self.job_origin,
            use_selection_origin: self.use_sel_origin,
            current_pos: [self.status.wpos[0], self.status.wpos[1]],
            user_origin: self.user_origin,
        };
        // rotary on with a marked position: the job's origin point goes to the mark
        if let Some(m) = self.rotary_mark_design() {
            if self.dev.rotary.active() && self.dev.rotary.start_at_mark {
                o.start_from = StartFrom::UserOrigin;
                o.user_origin = m;
            }
        }
        o
    }

    /// The marked rotary position on the bed (design mm), when there is one.
    pub fn rotary_mark_design(&self) -> Option<P> {
        self.dev.rotary_mark.map(|m| self.dev.rotary.mark_to_design(m))
    }

    /// True when rotary jobs are being placed at the mark instead of "Start From".
    pub fn rotary_uses_mark(&self) -> bool {
        self.dev.rotary.active() && self.dev.rotary.start_at_mark && self.dev.rotary_mark.is_some()
    }

    /// The job's G-code, or None when nothing would be burned.
    /// (Before, "nothing to burn" was guessed from the line count, which header lines could fool.)
    pub fn build_gcode(&mut self) -> Option<Vec<String>> {
        let opts = self.job_options();
        let moves = gcode::build_moves(&self.doc, &self.dev, &opts);
        if !moves.iter().any(|m| !m.rapid && m.power > 0.0) {
            return None;
        }
        self.warn_outside_bed(&moves);
        Some(gcode::moves_to_gcode(&moves, &self.doc, &self.dev, opts.start_from == StartFrom::Absolute))
    }

    /// Warn when the job reaches past the machine's work area (GRBL would stop with a limit alarm).
    fn warn_outside_bed(&mut self, moves: &[gcode::Move]) {
        let tol = 0.01;
        let rotary = self.dev.rotary.active();
        let (x, y) = gcode::bed_range(&self.dev);
        let out = moves.iter().any(|m| m.x < x.0 - tol || m.x > x.1 + tol || (!rotary && (m.y < y.0 - tol || m.y > y.1 + tol)));
        if out {
            let msg = tr("Warning: the job goes outside the work area");
            self.log(msg);
            self.flash(msg);
        }
    }

    pub fn make_preview(&mut self) {
        let opts = self.job_options();
        let moves = gcode::build_moves(&self.doc, &self.dev, &opts);
        let time = gcode::estimate_time(&moves, &self.dev);
        let mut cut = 0.0;
        let mut trav = 0.0;
        let mut cur = [0.0, 0.0];
        for m in &moves {
            let d = dist(cur, [m.x, m.y]);
            if m.rapid || m.power <= 0.0 {
                trav += d;
            } else {
                cut += d;
            }
            cur = [m.x, m.y];
        }
        self.preview = Some(Preview { moves, time, cut_len: cut, travel_len: trav, progress: 1.0 });
        self.show_preview = true;
    }

    pub fn save_gcode(&mut self) {
        let Some(g) = self.build_gcode() else {
            self.flash(tr("Nothing to burn"));
            return;
        };
        if let Some(p) = rfd::FileDialog::new().add_filter("G-code", &["gc", "nc", "gcode", "txt"]).set_file_name("job.gc").save_file() {
            if let Err(e) = std::fs::write(p, g.join("\n")) {
                self.flash(e.to_string());
            } else {
                self.flash(tr("G-code saved"));
            }
        }
    }

    pub fn run_gcode_file(&mut self) {
        if !self.connected {
            self.flash(tr("Laser not connected"));
            return;
        }
        if let Some(p) = rfd::FileDialog::new().add_filter("G-code", &["gc", "nc", "gcode", "ngc", "txt", "tap"]).pick_file() {
            match std::fs::read_to_string(p) {
                Ok(s) => self.send_job(s.lines().map(|l| l.to_string()).collect()),
                Err(e) => self.flash(e.to_string()),
            }
        }
    }

    pub fn start_job(&mut self) {
        if !self.connected {
            self.flash(tr("Laser not connected"));
            return;
        }
        if self.job_running {
            return;
        }
        let Some(g) = self.build_gcode() else {
            self.flash(tr("Nothing to burn"));
            return;
        };
        self.send_job(g);
    }

    pub fn send_job(&mut self, lines: Vec<String>) {
        self.job_running = true;
        self.job_paused = false;
        self.job_start = Instant::now();
        self.progress = (0, lines.len());
        self.log(&format!("{} ({} {})", tr("Starting job"), lines.len(), tr("lines")));
        let _ = self.tx.send(ToSerial::Job(lines));
    }

    pub fn frame(&mut self, rubber: bool) {
        if !self.connected {
            self.flash(tr("Laser not connected"));
            return;
        }
        let opts = self.job_options();
        let g = gcode::frame_gcode(&self.doc, &self.dev, &opts, rubber);
        if g.is_empty() {
            self.flash(tr("Nothing to frame"));
            return;
        }
        for l in g {
            self.send_line(&l);
        }
    }

    pub fn send_line(&mut self, l: &str) {
        if !self.connected {
            self.flash(tr("Laser not connected"));
            return;
        }
        let _ = self.tx.send(ToSerial::Line(l.to_string()));
    }
    pub fn realtime(&mut self, b: u8) {
        if b == 0x18 {
            // a soft reset turns the laser off and drops the job
            self.fire_on = false;
            self.job_paused = false;
        }
        let _ = self.tx.send(ToSerial::Realtime(b));
    }
    pub fn pause_resume(&mut self) {
        if !self.connected {
            return;
        }
        if self.job_paused || self.status.state.starts_with("Hold") {
            self.realtime(b'~');
            self.job_paused = false;
        } else {
            self.realtime(b'!');
            self.job_paused = true;
        }
    }
    pub fn stop(&mut self) {
        let _ = self.tx.send(ToSerial::Stop);
        self.job_running = false;
        self.job_paused = false;
        self.fire_on = false;
        self.log(tr("Stopped (feed hold + reset)"));
    }
    pub fn jog(&mut self, dx: f64, dy: f64) {
        let f = self.dev.jog_speed * 60.0;
        self.send_line(&format!("$J=G91 G21 X{:.3} Y{:.3} F{:.0}", dx, dy, f));
    }
    pub fn go_to(&mut self, x: f64, y: f64) {
        let f = self.dev.jog_speed * 60.0;
        self.send_line(&format!("$J=G90 G21 X{:.3} Y{:.3} F{:.0}", x, y, f));
    }

    pub fn connect(&mut self, port: &str) {
        self.manual_disconnect = false;
        self.connecting = true;
        self.conn_port = port.to_string();
        self.log(&format!("{} {} @ {}", tr("Connecting to"), port, self.dev.baud));
        let _ = self.tx.send(ToSerial::Connect { port: port.to_string(), baud: self.dev.baud });
    }
    pub fn disconnect(&mut self) {
        self.manual_disconnect = true;
        self.reconnect = None;
        self.conn_problem = None;
        self.fire_on = false;
        let _ = self.tx.send(ToSerial::Disconnect);
    }

    /// On exit: turn the laser off, close the port and wait until that is really done.
    pub fn shutdown(&mut self) {
        let _ = self.tx.send(ToSerial::Disconnect);
        let end = Instant::now() + std::time::Duration::from_secs(3);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.rx.recv_timeout(left) {
                Ok(FromSerial::Disconnected(None)) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }

    fn schedule_reconnect(&mut self) {
        if let Some(r) = self.reconnect.as_mut() {
            r.next = Instant::now() + std::time::Duration::from_secs(2);
        }
    }

    pub fn refresh_ports(&mut self) {
        self.ports = grbl::list_ports();
        self.last_port_scan = Instant::now();
    }

    pub fn auto_connect(&mut self) {
        if self.connected || self.connecting || self.manual_disconnect || !self.dev.auto_connect {
            return;
        }
        if let Some(p) = grbl::pick_port(&self.ports, &self.dev.last_port) {
            self.connect(&p);
        }
    }

    pub fn start_usb_scan(&mut self) {
        let slot = Arc::new(Mutex::new(None));
        let s2 = slot.clone();
        std::thread::spawn(move || {
            let r = grbl::find_usb_devices();
            *s2.lock().unwrap() = Some(r);
        });
        self.usb_scan = Some(slot);
        self.usb_result = None;
    }

    pub fn start_probe(&mut self) {
        if self.connected {
            self.disconnect();
        }
        let ports: Vec<String> = self.ports.iter().map(|p| p.name.clone()).collect();
        let baud = self.dev.baud;
        let slot = Arc::new(Mutex::new(None));
        let s2 = slot.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(700));
            let mut res = vec![];
            for p in ports {
                let b = grbl::probe_grbl(&p, baud);
                res.push((p, b));
            }
            *s2.lock().unwrap() = Some(res);
        });
        self.probe = Some(slot);
        self.probe_result = None;
    }

    /// Process events from the serial thread and background tasks.
    pub fn poll(&mut self) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                FromSerial::Connected(p) => {
                    self.connected = true;
                    self.connecting = false;
                    self.conn_port = p.clone();
                    self.dev.last_port = p.clone();
                    self.settings_dirty = true;
                    self.log(&format!("{} {}", tr("Port opened:"), p));
                    if self.reconnect.take().is_some() {
                        self.log(tr("Reconnected. The interrupted job was stopped: check the piece before starting again."));
                        self.flash(tr("Reconnected"));
                    }
                    self.conn_problem = None;
                }
                FromSerial::Disconnected(err) => {
                    let was = self.connected || self.connecting;
                    self.connected = false;
                    self.connecting = false;
                    self.job_running = false;
                    self.job_paused = false;
                    self.fire_on = false;
                    self.banner.clear();
                    self.status = Status::default();
                    if let Some(e) = err {
                        self.log(&format!("{} {}", tr("Connection error:"), e));
                        if self.reconnect.is_some() {
                            // a reconnect attempt failed: try again a bit later
                            self.schedule_reconnect();
                        } else {
                            self.log(explain_serial_error(&e));
                            self.conn_problem = Some(format!("{} {}", tr("Could not open the port:"), e));
                            self.manual_disconnect = true;
                        }
                    } else if was {
                        self.log(tr("Disconnected"));
                    }
                }
                FromSerial::Lost(e) => {
                    // the connection broke by itself: say why and reconnect automatically
                    self.connected = false;
                    self.connecting = false;
                    self.job_running = false;
                    self.job_paused = false;
                    self.fire_on = false;
                    self.banner.clear();
                    self.status = Status::default();
                    let hint = explain_serial_error(&e);
                    self.log(&format!("{} {}", tr("Connection lost:"), e));
                    self.log(hint);
                    self.conn_problem = Some(format!("{} {} — {}", tr("Connection lost:"), e, hint));
                    self.flash(format!("{} {}", tr("Connection lost:"), e));
                    let port = self.conn_port.clone();
                    if !port.is_empty() {
                        self.reconnect = Some(Reconnect { port, next: Instant::now() + std::time::Duration::from_secs(2), attempts: 0 });
                        self.log(tr("Reconnecting automatically..."));
                    }
                }
                FromSerial::Rx(l) => {
                    if self.collecting_params {
                        if let Some(rest) = l.strip_prefix('$') {
                            if let Some((k, v)) = rest.split_once('=') {
                                let v = v.split_whitespace().next().unwrap_or("").to_string();
                                if let Some(p) = self.grbl_params.iter_mut().find(|p| p.key == k) {
                                    p.value = v.clone();
                                    p.orig = v;
                                } else {
                                    self.grbl_params.push(GrblParam { key: k.to_string(), value: v.clone(), orig: v });
                                }
                                self.grbl_params.sort_by_key(|p| p.key.parse::<u32>().unwrap_or(9999));
                            }
                        }
                        if l == "ok" {
                            self.collecting_params = false;
                            // pick up machine size from $130/$131
                            let get = |k: &str, ps: &Vec<GrblParam>| ps.iter().find(|p| p.key == k).and_then(|p| p.value.parse::<f64>().ok());
                            if let Some(s) = get("30", &self.grbl_params) {
                                self.dev.s_max = s;
                            }
                            self.rotary_params_read();
                        }
                    }
                    if l != "ok" || !self.job_running {
                        self.log(&l);
                    }
                }
                FromSerial::Tx(l) => self.log(&format!("> {}", l)),
                FromSerial::Status(s) => self.status = s,
                FromSerial::Progress { acked, total } => self.progress = (acked, total),
                FromSerial::JobFinished { ok, msg } => {
                    self.job_running = false;
                    self.job_paused = false;
                    let secs = self.job_start.elapsed().as_secs();
                    let m = format!("{} ({}:{:02})", if self.spanish { crate::i18n::es_dyn(&msg) } else { msg.clone() }, secs / 60, secs % 60);
                    self.log(&m);
                    if ok {
                        if self.var_text.auto_advance && self.doc.shapes.iter().any(|s| matches!(&s.kind, Kind::Text(t, _) if t.text.contains("%n"))) {
                            self.var_text.current += self.var_text.advance;
                            if self.var_text.current > self.var_text.end {
                                self.var_text.current = self.var_text.start;
                            }
                            self.rerender_texts();
                        }
                    }
                    self.show_jobdone = Some(m);
                }
                FromSerial::Banner(b) => {
                    self.banner = b;
                    self.fire_on = false; // a board that just started has the laser off
                    if self.dev.home_on_connect {
                        let _ = self.tx.send(ToSerial::Line("$H".into()));
                    }
                }
                FromSerial::Alarm(a) => {
                    self.last_alarm = Some(a);
                }
            }
        }
        let scan = self.usb_scan.as_ref().and_then(|slot| slot.lock().unwrap().take());
        if let Some(r) = scan {
            self.usb_result = Some(r);
            self.usb_scan = None;
        }
        let probe = self.probe.as_ref().and_then(|slot| slot.lock().unwrap().take());
        {
            if let Some(r) = probe {
                let found = r.iter().find(|(_, b)| b.is_some()).map(|(p, _)| p.clone());
                self.probe_result = Some(r);
                self.probe = None;
                if let Some(p) = found {
                    self.connect(&p);
                }
            }
        }
        // automatic reconnection after a lost connection
        if let Some(r) = &self.reconnect {
            if !self.connected && !self.connecting && Instant::now() >= r.next {
                let port = r.port.clone();
                let n = r.attempts + 1;
                if n > RECONNECT_ATTEMPTS {
                    self.reconnect = None;
                    let m = tr("Could not reconnect. Check the USB cable and the laser's power, then choose the port again.");
                    self.log(m);
                    self.conn_problem = Some(m.to_string());
                    self.manual_disconnect = true;
                } else {
                    self.refresh_ports();
                    self.log(&format!("{} {}/{}", tr("Reconnect attempt"), n, RECONNECT_ATTEMPTS));
                    if let Some(r) = self.reconnect.as_mut() {
                        r.attempts = n;
                    }
                    if self.ports.iter().any(|p| p.name == port) {
                        self.connect(&port);
                    } else {
                        self.schedule_reconnect();
                    }
                }
            }
        }
        if !self.screenshot_mode && !self.connected && self.reconnect.is_none() && self.last_port_scan.elapsed().as_secs_f32() > 2.0 {
            self.refresh_ports();
            self.auto_connect();
        }
        if self.font_families.len() <= 1 {
            let f = self.fonts.families();
            if f.len() > 1 {
                self.font_families = f;
            }
        }
        if self.settings_dirty {
            self.save_settings();
            self.settings_dirty = false;
        }
    }

    pub fn title(&self) -> String {
        match self.file_path.as_ref().and_then(|p| p.file_name()) {
            Some(name) => format!("{}{} - OPLaser", name.to_string_lossy(), if self.dirty { "*" } else { "" }),
            None => "OPLaser".into(),
        }
    }
}

/// Tells what a CorelDRAW file has that was not imported.
fn cdr_note(d: &crate::cdr::CdrDrawing) -> Option<String> {
    let mut n = vec![];
    if d.texts > 0 {
        n.push(format!("{} {}", tr("Texts that were not imported:"), d.texts));
        n.push(tr("In CorelDRAW, select everything, convert it to curves (Ctrl+Q), save and import again.").to_string());
    }
    if d.images > 0 {
        n.push(format!("{} {}", tr("Images that were not imported:"), d.images));
    }
    if d.others > 0 {
        n.push(format!("{} {}", tr("Other objects that were not imported:"), d.others));
    }
    if d.pages > 1 {
        n.push(format!("{} {}", tr("Only the first page was imported. Pages in the file:"), d.pages));
    }
    (!n.is_empty()).then(|| n.join("\n"))
}

fn today() -> String {
    // days since epoch -> y-m-d (civil from days)
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let z = secs / 86400 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

fn setup_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let seg = std::path::Path::new(&windir).join("Fonts").join("segoeui.ttf");
    if let Ok(d) = std::fs::read(seg) {
        fonts.font_data.insert("segoe".into(), Arc::new(egui::FontData::from_owned(d)));
        fonts.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "segoe".into());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|style| {
        use egui::{FontFamily, FontId, TextStyle};
        style.text_styles = [
            (TextStyle::Heading, FontId::new(15.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(12.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(12.5, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(10.5, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(4.0, 3.0);
        style.spacing.button_padding = egui::vec2(5.0, 2.0);
        style.spacing.interact_size.y = 20.0;
        let v = &mut style.visuals;
        v.panel_fill = egui::Color32::from_gray(240);
        v.window_fill = egui::Color32::from_gray(245);
        v.extreme_bg_color = egui::Color32::WHITE;
        v.widgets.inactive.weak_bg_fill = egui::Color32::from_gray(225);
        v.widgets.inactive.bg_fill = egui::Color32::from_gray(225);
        v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(173));
        v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(20));
        v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(30));
        v.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(229, 241, 251);
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0, 120, 215));
        v.selection.bg_fill = egui::Color32::from_rgb(204, 232, 255);
        v.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0, 84, 153));
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = egui::CornerRadius::same(1);
        }
    });
}
