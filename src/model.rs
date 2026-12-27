// Design document: shapes, layers (cut settings), geometry helpers.
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub type P = [f64; 2];

/// 2D affine transform: x' = a*x + c*y + e ; y' = b*x + d*y + f
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct Affine {
    pub m: [f64; 6],
}

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    pub const IDENTITY: Affine = Affine { m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
    pub fn translate(dx: f64, dy: f64) -> Self {
        Affine { m: [1.0, 0.0, 0.0, 1.0, dx, dy] }
    }
    pub fn scale_about(sx: f64, sy: f64, cx: f64, cy: f64) -> Self {
        Affine { m: [sx, 0.0, 0.0, sy, cx - sx * cx, cy - sy * cy] }
    }
    pub fn rotate_about(deg: f64, cx: f64, cy: f64) -> Self {
        let r = deg.to_radians();
        let (s, c) = r.sin_cos();
        // rotate counter-clockwise (y up)
        Affine { m: [c, s, -s, c, cx - c * cx + s * cy, cy - s * cx - c * cy] }
    }
    pub fn shear_x(k: f64) -> Self {
        Affine { m: [1.0, 0.0, k, 1.0, 0.0, 0.0] }
    }
    /// Apply self first, then `o`.
    pub fn then(&self, o: &Affine) -> Affine {
        let [a, b, c, d, e, f] = self.m;
        let [a2, b2, c2, d2, e2, f2] = o.m;
        Affine {
            m: [
                a2 * a + c2 * b,
                b2 * a + d2 * b,
                a2 * c + c2 * d,
                b2 * c + d2 * d,
                a2 * e + c2 * f + e2,
                b2 * e + d2 * f + f2,
            ],
        }
    }
    pub fn apply(&self, p: P) -> P {
        let [a, b, c, d, e, f] = self.m;
        [a * p[0] + c * p[1] + e, b * p[0] + d * p[1] + f]
    }
    pub fn inverse(&self) -> Affine {
        let [a, b, c, d, e, f] = self.m;
        let det = a * d - b * c;
        if det.abs() < 1e-12 {
            return Affine::IDENTITY;
        }
        let ia = d / det;
        let ib = -b / det;
        let ic = -c / det;
        let id = a / det;
        Affine { m: [ia, ib, ic, id, -(ia * e + ic * f), -(ib * e + id * f)] }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Poly {
    pub pts: Vec<P>,
    pub closed: bool,
}

impl Poly {
    pub fn transformed(&self, xf: &Affine) -> Poly {
        Poly { pts: self.pts.iter().map(|p| xf.apply(*p)).collect(), closed: self.closed }
    }
    pub fn length(&self) -> f64 {
        let mut l = 0.0;
        for w in self.pts.windows(2) {
            l += dist(w[0], w[1]);
        }
        if self.closed && self.pts.len() > 2 {
            l += dist(self.pts[self.pts.len() - 1], self.pts[0]);
        }
        l
    }
}

pub fn dist(a: P, b: P) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct BBox {
    pub min: P,
    pub max: P,
}

impl BBox {
    pub fn empty() -> Self {
        BBox { min: [f64::MAX, f64::MAX], max: [f64::MIN, f64::MIN] }
    }
    pub fn add(&mut self, p: P) {
        self.min[0] = self.min[0].min(p[0]);
        self.min[1] = self.min[1].min(p[1]);
        self.max[0] = self.max[0].max(p[0]);
        self.max[1] = self.max[1].max(p[1]);
    }
    pub fn union(&mut self, o: &BBox) {
        if o.is_valid() {
            self.add(o.min);
            self.add(o.max);
        }
    }
    pub fn is_valid(&self) -> bool {
        self.min[0] <= self.max[0] && self.min[1] <= self.max[1]
    }
    pub fn w(&self) -> f64 {
        self.max[0] - self.min[0]
    }
    pub fn h(&self) -> f64 {
        self.max[1] - self.min[1]
    }
    pub fn center(&self) -> P {
        [(self.min[0] + self.max[0]) / 2.0, (self.min[1] + self.max[1]) / 2.0]
    }
    /// Anchor point 0..9 (row-major, top-left first, y up).
    pub fn anchor(&self, idx: usize) -> P {
        let col = idx % 3;
        let row = idx / 3;
        let x = self.min[0] + self.w() * col as f64 / 2.0;
        let y = self.max[1] - self.h() * row as f64 / 2.0;
        [x, y]
    }
    pub fn contains(&self, p: P) -> bool {
        p[0] >= self.min[0] && p[0] <= self.max[0] && p[1] >= self.min[1] && p[1] <= self.max[1]
    }
    pub fn inside(&self, o: &BBox) -> bool {
        self.min[0] >= o.min[0] && self.max[0] <= o.max[0] && self.min[1] >= o.min[1] && self.max[1] <= o.max[1]
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct TextData {
    pub text: String,
    pub font: String,
    pub height: f64,
    pub hspace: f64,
    pub vspace: f64,
    pub bold: bool,
    pub italic: bool,
    pub welded: bool,
    pub align_x: u8, // 0 left 1 middle 2 right
    pub align_y: u8, // 0 top 1 middle 2 bottom 3 baseline
}

impl Default for TextData {
    fn default() -> Self {
        TextData {
            text: String::new(),
            font: "Arial".into(),
            height: 25.0,
            hspace: 0.0,
            vspace: 0.0,
            bold: false,
            italic: false,
            welded: false,
            align_x: 1,
            align_y: 1,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct ImageData {
    pub w: u32,
    pub h: u32,
    #[serde(with = "b64")]
    pub gray: Arc<Vec<u8>>,
    pub size_mm: [f64; 2],
    #[serde(default)]
    pub invert: bool,
    #[serde(default)]
    pub brightness: f64, // -100..100
    #[serde(default)]
    pub contrast: f64, // -100..100
    #[serde(default)]
    pub version: u64,
}

impl ImageData {
    /// Adjusted gray value (0 black .. 255 white) at pixel.
    pub fn value(&self, px: u32, py: u32) -> f64 {
        let v = self.gray[(py * self.w + px) as usize] as f64;
        let mut v = v + self.brightness * 1.28;
        let c = (100.0 + self.contrast).max(0.0) / 100.0;
        v = (v - 128.0) * c + 128.0;
        let v = v.clamp(0.0, 255.0);
        if self.invert { 255.0 - v } else { v }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub enum Kind {
    Path(Vec<Poly>),
    Text(TextData, Vec<Poly>),
    Image(ImageData),
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Shape {
    pub id: u64,
    pub layer: usize,
    pub xf: Affine,
    pub kind: Kind,
    #[serde(default)]
    pub group: u64,
    #[serde(default)]
    pub hidden: bool,
    /// Square of a material test: its own [speed mm/s, power %] instead of the layer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<[f64; 2]>,
}

impl Shape {
    pub fn local_polys(&self) -> Vec<Poly> {
        match &self.kind {
            Kind::Path(p) => p.clone(),
            Kind::Text(_, p) => p.clone(),
            Kind::Image(img) => vec![Poly {
                pts: vec![[0.0, 0.0], [img.size_mm[0], 0.0], [img.size_mm[0], img.size_mm[1]], [0.0, img.size_mm[1]]],
                closed: true,
            }],
        }
    }
    pub fn world_polys(&self) -> Vec<Poly> {
        match &self.kind {
            Kind::Path(p) | Kind::Text(_, p) => p.iter().map(|p| p.transformed(&self.xf)).collect(),
            Kind::Image(_) => self.local_polys().iter().map(|p| p.transformed(&self.xf)).collect(),
        }
    }
    pub fn bbox(&self) -> BBox {
        let mut b = BBox::empty();
        match &self.kind {
            Kind::Path(polys) | Kind::Text(_, polys) => polys.iter().flat_map(|p| &p.pts).for_each(|q| b.add(self.xf.apply(*q))),
            Kind::Image(_) => self.world_polys().iter().flat_map(|p| &p.pts).for_each(|q| b.add(*q)),
        }
        b
    }
    pub fn is_image(&self) -> bool {
        matches!(self.kind, Kind::Image(_))
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Mode {
    Line,
    Fill,
    OffsetFill,
    Image,
}

impl Mode {
    pub fn label(&self) -> &'static str {
        match self {
            Mode::Line => "Line",
            Mode::Fill => "Fill",
            Mode::OffsetFill => "Offset Fill",
            Mode::Image => "Image",
        }
    }
    pub const ALL: [Mode; 4] = [Mode::Line, Mode::Fill, Mode::OffsetFill, Mode::Image];
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Dither {
    Threshold,
    Ordered,
    FloydSteinberg,
    Jarvis,
    Grayscale,
}

impl Dither {
    pub fn label(&self) -> &'static str {
        match self {
            Dither::Threshold => "Threshold",
            Dither::Ordered => "Ordered",
            Dither::FloydSteinberg => "Dither",
            Dither::Jarvis => "Jarvis",
            Dither::Grayscale => "Grayscale",
        }
    }
    pub const ALL: [Dither; 5] = [Dither::Threshold, Dither::Ordered, Dither::FloydSteinberg, Dither::Jarvis, Dither::Grayscale];
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct CutSettings {
    pub name: String,
    pub mode: Mode,
    pub speed: f64,     // mm/s
    pub max_power: f64, // %
    pub min_power: f64, // %
    pub passes: u32,
    pub interval: f64, // mm
    pub output: bool,
    pub show: bool,
    pub bidirectional: bool,
    pub overscan: f64, // mm
    pub dither: Dither,
    pub air: bool,
    #[serde(default)]
    pub angle: f64, // fill angle (0 or 90)
    #[serde(default)]
    pub z_offset: f64,
}

impl CutSettings {
    pub fn new(i: usize) -> Self {
        CutSettings {
            name: format!("C{:02}", i),
            mode: Mode::Line,
            speed: 10.0,
            max_power: 20.0,
            min_power: 0.0,
            passes: 1,
            interval: 0.1,
            output: true,
            show: true,
            bidirectional: true,
            overscan: 2.5,
            dither: Dither::Grayscale,
            air: false,
            angle: 0.0,
            z_offset: 0.0,
        }
    }
}

/// The layer of red lines: by custom, the ones that are cut.
pub const RED: usize = 2;

pub const PALETTE: [[u8; 3]; 30] = [
    [0, 0, 0],
    [0, 0, 255],
    [255, 0, 0],
    [0, 224, 0],
    [208, 208, 0],
    [255, 128, 0],
    [0, 224, 224],
    [255, 0, 255],
    [180, 180, 180],
    [0, 0, 160],
    [160, 0, 0],
    [0, 160, 0],
    [160, 160, 0],
    [192, 128, 0],
    [0, 160, 255],
    [160, 0, 160],
    [128, 128, 128],
    [125, 135, 185],
    [187, 119, 132],
    [74, 111, 227],
    [211, 63, 106],
    [140, 215, 140],
    [240, 185, 141],
    [246, 196, 225],
    [250, 158, 212],
    [80, 10, 120],
    [180, 90, 0],
    [0, 71, 84],
    [134, 250, 136],
    [255, 219, 102],
];

#[derive(Clone, Serialize, Deserialize)]
pub struct Document {
    pub shapes: Vec<Shape>,
    pub layers: Vec<CutSettings>,
    pub next_id: u64,
    #[serde(default)]
    pub next_group: u64,
    #[serde(default)]
    pub order: Vec<usize>,
}

impl Default for Document {
    fn default() -> Self {
        Document { shapes: vec![], layers: (0..30).map(CutSettings::new).collect(), next_id: 1, next_group: 1, order: vec![] }
    }
}

impl Document {
    pub fn new_id(&mut self) -> u64 {
        let i = self.next_id;
        self.next_id += 1;
        i
    }
    /// Layers that have shapes, in output order.
    pub fn used_layers(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.shapes.iter().map(|s| s.layer).collect();
        v.sort();
        v.dedup();
        let mut out: Vec<usize> = self.order.iter().copied().filter(|l| v.contains(l)).collect();
        for l in v {
            if !out.contains(&l) {
                out.push(l);
            }
        }
        out
    }
    /// Places layers that just got their first shapes: engraving first, red (cutting) lines last.
    pub fn place_new_layers(&mut self, new: &[usize]) {
        let rank = |l: usize| match self.layers[l].mode {
            Mode::Line => 1 + (l == RED) as u8,
            _ => 0,
        };
        let mut order: Vec<usize> = self.used_layers();
        order.retain(|l| !new.contains(l));
        let mut new: Vec<usize> = new.to_vec();
        new.sort_by_key(|l| (rank(*l), *l));
        for l in new {
            let at = order.iter().position(|o| rank(*o) > rank(l)).unwrap_or(order.len());
            order.insert(at, l);
        }
        self.order = order;
    }
    pub fn move_layer(&mut self, layer: usize, up: bool) {
        let mut o = self.used_layers();
        if let Some(i) = o.iter().position(|l| *l == layer) {
            if up && i > 0 {
                o.swap(i, i - 1);
            } else if !up && i + 1 < o.len() {
                o.swap(i, i + 1);
            }
        }
        self.order = o;
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum StartFrom {
    Absolute,
    UserOrigin,
    CurrentPosition,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct DeviceSettings {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub origin_corner: u8, // 0 front-left(bottom-left) 1 rear-left 2 rear-right 3 front-right
    pub baud: u32,
    pub s_max: f64,
    pub m4_dynamic: bool,
    pub rapid_speed: f64, // mm/min for time estimate
    pub frame_power: f64, // % ; 0 = laser off while framing
    pub frame_speed: f64, // mm/s
    pub home_on_connect: bool,
    pub return_to_origin: bool,
    pub jog_step: f64,
    pub jog_speed: f64, // mm/s
    pub auto_connect: bool,
    pub last_port: String,
    pub header: String,
    pub footer: String,
    #[serde(default)]
    pub rotary: RotarySettings,
    /// Added to the job header only when rotary mode is on / off.
    #[serde(default)]
    pub header_rotary: String,
    #[serde(default)]
    pub header_non_rotary: String,
    /// Show the "Rotary" switch in the Laser window.
    #[serde(default = "yes")]
    pub show_rotary_on_main: bool,
    /// Laser position (as the controller reports it) marked when the rotary was turned on.
    #[serde(default)]
    pub rotary_mark: Option<[f64; 2]>,
}

fn yes() -> bool {
    true
}

/// Which motor turns the object.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum RotaryAxis {
    Y,
    Z,
    A,
    B,
}

impl RotaryAxis {
    pub fn letter(self) -> &'static str {
        match self {
            RotaryAxis::Y => "Y",
            RotaryAxis::Z => "Z",
            RotaryAxis::A => "A",
            RotaryAxis::B => "B",
        }
    }
}

/// Rotary attachment set-up (see MECHANICS.md, "Rotary").
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct RotarySettings {
    pub enabled: bool,
    /// true = chuck (grips the object), false = roller (object sits on rollers)
    pub chuck: bool,
    pub axis: RotaryAxis,
    /// GRBL: how many "mm" the controller thinks it moved for one full turn of the rotary.
    pub mm_per_rotation: f64,
    /// Roller diameter (roller type) or object diameter (chuck type), mm.
    pub diameter: f64,
    /// Roller type only: the object's diameter, used by the circumference calculator.
    pub object_diameter: f64,
    /// Flip everything sent to the rotary (reverse turning direction without rewiring).
    pub mirror: bool,
    /// Move these axes to a park position before a rotary job (X, Y, Z).
    pub park_on: [bool; 3],
    pub park: [f64; 3],
    /// Motor steps for one turn of the rotary (calculator helper for GRBL).
    pub motor_steps: f64,
    /// Place rotary jobs at the marked position (and go back there afterwards).
    pub start_at_mark: bool,
}

impl Default for RotarySettings {
    fn default() -> Self {
        RotarySettings {
            enabled: false,
            chuck: false,
            axis: RotaryAxis::Y,
            mm_per_rotation: 360.0,
            diameter: 50.0,
            object_diameter: 50.0,
            mirror: false,
            park_on: [false; 3],
            park: [0.0; 3],
            motor_steps: 3200.0,
            start_at_mark: true,
        }
    }
}

impl RotarySettings {
    /// Surface distance the object travels for one turn of the rotary, mm.
    pub fn surface_per_rotation(&self) -> f64 {
        std::f64::consts::PI * self.diameter.max(0.01)
    }
    /// Circumference shown in the calculator.
    pub fn circumference(&self) -> f64 {
        std::f64::consts::PI * if self.chuck { self.diameter } else { self.object_diameter }
    }
    /// Factor applied to design distances along the rotary direction.
    pub fn scale(&self) -> f64 {
        self.mm_per_rotation / self.surface_per_rotation()
    }
    /// True when the rotary replaces the normal Y movement.
    pub fn active(&self) -> bool {
        self.enabled && self.mm_per_rotation > 0.0 && self.diameter > 0.0
    }
    /// A controller position (X, rotary axis) turned into design millimetres on the bed.
    /// Only the Y-axis rotary shows up in the controller's Y; other axes start from 0.
    pub fn mark_to_design(&self, m: [f64; 2]) -> [f64; 2] {
        let y = if self.axis == RotaryAxis::Y { m[1] / self.scale().max(1e-9) } else { 0.0 };
        [m[0], y]
    }
    /// Where to send the rotary axis to come back to the mark, in controller units.
    pub fn mark_axis_value(&self, m: [f64; 2]) -> f64 {
        if self.axis == RotaryAxis::Y { m[1] } else { 0.0 }
    }
}

impl Default for DeviceSettings {
    fn default() -> Self {
        DeviceSettings {
            name: "GRBL".into(),
            width: 160.0,
            height: 150.0,
            origin_corner: 0,
            baud: 115200,
            s_max: 1000.0,
            m4_dynamic: true,
            rapid_speed: 3000.0,
            frame_power: 0.0,
            frame_speed: 50.0,
            home_on_connect: false,
            return_to_origin: true,
            jog_step: 10.0,
            jog_speed: 50.0,
            auto_connect: true,
            last_port: String::new(),
            header: String::new(),
            footer: String::new(),
            rotary: RotarySettings::default(),
            header_rotary: String::new(),
            header_non_rotary: String::new(),
            show_rotary_on_main: true,
            rotary_mark: None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct LibraryEntry {
    pub material: String,
    pub thickness: String,
    pub settings: CutSettings,
}

/// Grid of squares burned with different speeds and powers, to find the best one for a material.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct TestGrid {
    pub fill: bool,
    pub power: [f64; 2],
    pub cols: usize,
    pub speed: [f64; 2],
    pub rows: usize,
    pub size: f64,
    pub gap: f64,
    pub interval: f64,
    pub passes: u32,
    pub text_speed: f64,
    pub text_power: f64,
}

impl TestGrid {
    pub fn engrave() -> Self {
        TestGrid { fill: true, power: [20.0, 100.0], cols: 5, speed: [50.0, 250.0], rows: 5, size: 10.0, gap: 3.0, interval: 0.1, passes: 1, text_speed: 30.0, text_power: 30.0 }
    }
    pub fn cut() -> Self {
        TestGrid { fill: false, power: [60.0, 100.0], cols: 5, speed: [2.0, 10.0], rows: 5, ..Self::engrave() }
    }
    fn step(range: [f64; 2], n: usize, i: usize) -> f64 {
        let v = if n < 2 { range[0] } else { range[0] + (range[1] - range[0]) * i as f64 / (n - 1) as f64 };
        (v * 10.0).round() / 10.0
    }
    pub fn power_at(&self, col: usize) -> f64 {
        Self::step(self.power, self.cols, col)
    }
    pub fn speed_at(&self, row: usize) -> f64 {
        Self::step(self.speed, self.rows, row)
    }
    /// Room for the numbers at the left and on top, mm.
    pub const LEFT: f64 = 15.0;
    pub const TOP: f64 = 11.0;
    pub fn total(&self) -> [f64; 2] {
        let c = self.size + self.gap;
        [Self::LEFT + self.cols as f64 * c - self.gap, Self::TOP + self.rows as f64 * c - self.gap]
    }
    /// Left bottom corner of a square, from the left bottom of the whole test (first row on top).
    pub fn corner(&self, row: usize, col: usize) -> P {
        let c = self.size + self.gap;
        [Self::LEFT + col as f64 * c, self.total()[1] - Self::TOP - row as f64 * c - self.size]
    }
}

// ---------- basic shapes ----------

pub fn rect_poly(x0: f64, y0: f64, x1: f64, y1: f64, radius: f64) -> Poly {
    let (xa, xb) = (x0.min(x1), x0.max(x1));
    let (ya, yb) = (y0.min(y1), y0.max(y1));
    let r = radius.min((xb - xa) / 2.0).min((yb - ya) / 2.0).max(0.0);
    if r <= 1e-6 {
        return Poly { pts: vec![[xa, ya], [xb, ya], [xb, yb], [xa, yb]], closed: true };
    }
    let mut pts = vec![];
    let corners = [([xb - r, ya + r], -90.0), ([xb - r, yb - r], 0.0), ([xa + r, yb - r], 90.0), ([xa + r, ya + r], 180.0)];
    for (c, start) in corners {
        for i in 0..=8 {
            let a = (start + 90.0 * i as f64 / 8.0_f64).to_radians();
            pts.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
        }
    }
    Poly { pts, closed: true }
}

pub fn ellipse_poly(cx: f64, cy: f64, rx: f64, ry: f64) -> Poly {
    let n = 96;
    let pts = (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            [cx + rx * a.cos(), cy + ry * a.sin()]
        })
        .collect();
    Poly { pts, closed: true }
}

pub fn polygon_poly(cx: f64, cy: f64, r: f64, sides: usize, start_deg: f64, star: bool) -> Poly {
    let sides = sides.max(3);
    let mut pts = vec![];
    if star {
        for i in 0..sides * 2 {
            let a = (start_deg + 180.0 * i as f64 / sides as f64).to_radians();
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            pts.push([cx + rr * a.cos(), cy + rr * a.sin()]);
        }
    } else {
        for i in 0..sides {
            let a = (start_deg + 360.0 * i as f64 / sides as f64).to_radians();
            pts.push([cx + r * a.cos(), cy + r * a.sin()]);
        }
    }
    Poly { pts, closed: true }
}

/// Point-in-polygon test using even-odd rule over many rings.
pub fn point_in_polys(p: P, polys: &[Poly]) -> bool {
    let mut inside = false;
    for poly in polys.iter().filter(|q| q.closed) {
        let n = poly.pts.len();
        if n < 3 {
            continue;
        }
        let mut j = n - 1;
        for i in 0..n {
            let (a, b) = (poly.pts[i], poly.pts[j]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

pub fn dist_to_segment(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    if l2 < 1e-12 {
        return dist(p, a);
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
    dist(p, [a[0] + t * dx, a[1] + t * dy])
}

pub fn dist_to_polys(p: P, polys: &[Poly]) -> f64 {
    let mut best = f64::MAX;
    for poly in polys {
        let n = poly.pts.len();
        for i in 0..n {
            if i + 1 < n {
                best = best.min(dist_to_segment(p, poly.pts[i], poly.pts[i + 1]));
            } else if poly.closed && n > 1 {
                best = best.min(dist_to_segment(p, poly.pts[i], poly.pts[0]));
            }
        }
        if n == 1 {
            best = best.min(dist(p, poly.pts[0]));
        }
    }
    best
}

// ---------- base64 for image data in project files ----------
pub mod b64 {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::sync::Arc;
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(data: &[u8]) -> String {
        let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
        for c in data.chunks(3) {
            let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
            let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
            out.push(T[(n >> 18) as usize & 63] as char);
            out.push(T[(n >> 12) as usize & 63] as char);
            out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
            out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
        }
        out
    }
    pub fn decode(s: &str) -> Vec<u8> {
        let mut map = [255u8; 256];
        for (i, c) in T.iter().enumerate() {
            map[*c as usize] = i as u8;
        }
        let mut out = Vec::with_capacity(s.len() * 3 / 4);
        let mut buf = 0u32;
        let mut bits = 0;
        for c in s.bytes() {
            let v = map[c as usize];
            if v == 255 {
                continue;
            }
            buf = (buf << 6) | v as u32;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((buf >> bits) as u8);
            }
        }
        out
    }
    pub fn serialize<S: Serializer>(v: &Arc<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode(v))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<u8>>, D::Error> {
        let s = String::deserialize(d)?;
        Ok(Arc::new(decode(&s)))
    }
}
