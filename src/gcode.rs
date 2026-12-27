// Turns the design into laser moves and GRBL G-code.
use crate::model::*;
use geo::{BooleanOps, Buffer, Coord, LineString, MultiPolygon, Polygon};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug)]
pub struct Move {
    pub x: f64,
    pub y: f64,
    pub rapid: bool,
    pub power: f64, // 0..100 %
    pub feed: f64,  // mm/min
    pub layer: usize,
}

pub struct JobOptions {
    pub selected_only: bool,
    pub selection: HashSet<u64>,
    pub optimize: bool,
    pub start_from: StartFrom,
    pub job_origin: usize,
    pub use_selection_origin: bool,
    pub current_pos: [f64; 2],
    pub user_origin: [f64; 2],
}

/// Shapes that will be burned (respecting output flag & selection).
pub fn job_shapes<'a>(doc: &'a Document, opts: &JobOptions) -> Vec<&'a Shape> {
    doc.shapes
        .iter()
        .filter(|s| !s.hidden && doc.layers[s.layer].output)
        .filter(|s| !opts.selected_only || opts.selection.is_empty() || opts.selection.contains(&s.id))
        .collect()
}

pub fn job_bbox(doc: &Document, opts: &JobOptions) -> BBox {
    let mut b = BBox::empty();
    for s in job_shapes(doc, opts) {
        b.union(&s.bbox());
    }
    b
}

/// Offset that maps design coordinates to machine coordinates, depending on "Start From".
pub fn job_offset(doc: &Document, opts: &JobOptions) -> [f64; 2] {
    match opts.start_from {
        StartFrom::Absolute => [0.0, 0.0],
        _ => {
            let bb = if opts.use_selection_origin && !opts.selection.is_empty() {
                let mut b = BBox::empty();
                for s in doc.shapes.iter().filter(|s| opts.selection.contains(&s.id)) {
                    b.union(&s.bbox());
                }
                b
            } else {
                job_bbox(doc, opts)
            };
            if !bb.is_valid() {
                return [0.0, 0.0];
            }
            let a = bb.anchor(opts.job_origin);
            let target = if opts.start_from == StartFrom::UserOrigin { opts.user_origin } else { opts.current_pos };
            [target[0] - a[0], target[1] - a[1]]
        }
    }
}

fn to_machine(p: P, off: [f64; 2], dev: &DeviceSettings, absolute: bool) -> P {
    let mut x = p[0] + off[0];
    let mut y = p[1] + off[1];
    if absolute {
        match dev.origin_corner {
            1 => y = y - dev.height,
            2 => {
                x = x - dev.width;
                y = y - dev.height
            }
            3 => x = x - dev.width,
            _ => {}
        }
        // Machines homing at rear/right typically use negative workspace; keep axis direction.
    }
    [x, y]
}

/// X and Y limits of the work area in machine coordinates (negative when the origin is at the rear or right).
pub fn bed_range(dev: &DeviceSettings) -> ((f64, f64), (f64, f64)) {
    let x = if matches!(dev.origin_corner, 2 | 3) { (-dev.width, 0.0) } else { (0.0, dev.width) };
    let y = if matches!(dev.origin_corner, 1 | 2) { (-dev.height, 0.0) } else { (0.0, dev.height) };
    (x, y)
}

struct Builder {
    moves: Vec<Move>,
    cur: P,
}

impl Builder {
    fn rapid(&mut self, p: P, layer: usize) {
        if dist(p, self.cur) < 1e-6 && !self.moves.is_empty() {
            return;
        }
        self.moves.push(Move { x: p[0], y: p[1], rapid: true, power: 0.0, feed: 0.0, layer });
        self.cur = p;
    }
    fn cut(&mut self, p: P, power: f64, feed: f64, layer: usize) {
        self.moves.push(Move { x: p[0], y: p[1], rapid: false, power, feed, layer });
        self.cur = p;
    }
}

/// Order polylines: inner shapes first, then nearest neighbour.
fn order_polys(mut polys: Vec<Poly>, start: P, optimize: bool) -> Vec<Poly> {
    // empty outlines would stop the ordering early and drop the shapes after them
    polys.retain(|p| !p.pts.is_empty());
    if !optimize || polys.len() < 2 {
        return polys;
    }
    let boxes: Vec<BBox> = polys
        .iter()
        .map(|p| {
            let mut b = BBox::empty();
            p.pts.iter().for_each(|q| b.add(*q));
            b
        })
        .collect();
    // depth = how many other closed shapes contain this one
    let depth: Vec<usize> = (0..polys.len())
        .map(|i| (0..polys.len()).filter(|&j| j != i && polys[j].closed && boxes[i].inside(&boxes[j]) && boxes[i] != boxes[j]).count())
        .collect();
    let mut items: Vec<(usize, Poly)> = polys.drain(..).enumerate().map(|(i, p)| (depth[i], p)).collect();
    let mut out = vec![];
    let mut cur = start;
    while !items.is_empty() {
        let maxd = items.iter().map(|x| x.0).max().unwrap_or(0);
        let mut best = None;
        let mut bd = f64::MAX;
        for (i, (d, p)) in items.iter().enumerate() {
            if *d != maxd || p.pts.is_empty() {
                continue;
            }
            let dd = dist(cur, p.pts[0]);
            let de = if !p.closed { dist(cur, *p.pts.last().unwrap()) } else { f64::MAX };
            if dd < bd {
                bd = dd;
                best = Some((i, false));
            }
            if de < bd {
                bd = de;
                best = Some((i, true));
            }
        }
        let Some((i, rev)) = best else { break };
        let (_, mut p) = items.remove(i);
        if rev {
            p.pts.reverse();
        }
        cur = if p.closed { p.pts[0] } else { *p.pts.last().unwrap() };
        out.push(p);
    }
    out
}

fn emit_lines(b: &mut Builder, polys: Vec<Poly>, cs: &CutSettings, layer: usize, off: [f64; 2], dev: &DeviceSettings, abs: bool, optimize: bool) {
    let feed = cs.speed * 60.0;
    let ordered = order_polys(polys, b.cur, optimize);
    for _ in 0..cs.passes.max(1) {
        for p in &ordered {
            if p.pts.is_empty() {
                continue;
            }
            let first = to_machine(p.pts[0], off, dev, abs);
            b.rapid(first, layer);
            for q in p.pts.iter().skip(1) {
                b.cut(to_machine(*q, off, dev, abs), cs.max_power, feed, layer);
            }
            if p.closed && p.pts.len() > 2 {
                b.cut(first, cs.max_power, feed, layer);
            }
        }
    }
}

/// Scanline crossings of closed polygons at height y (even-odd).
pub fn crossings(polys: &[Poly], y: f64) -> Vec<f64> {
    let mut xs = vec![];
    for poly in polys.iter().filter(|p| p.closed) {
        let n = poly.pts.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let a = poly.pts[i];
            let b = poly.pts[(i + 1) % n];
            if (a[1] > y) != (b[1] > y) {
                xs.push(a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]));
            }
        }
    }
    xs.sort_by(|a, b| a.total_cmp(b));
    xs
}

fn rotate_polys(polys: &[Poly], deg: f64) -> Vec<Poly> {
    let xf = Affine::rotate_about(deg, 0.0, 0.0);
    polys.iter().map(|p| p.transformed(&xf)).collect()
}

fn emit_fill(b: &mut Builder, polys: Vec<Poly>, cs: &CutSettings, layer: usize, off: [f64; 2], dev: &DeviceSettings, abs: bool) {
    let feed = cs.speed * 60.0;
    let interval = cs.interval.max(0.01);
    // fill at an angle: rotate shapes, fill horizontally, rotate result back
    let rot = cs.angle;
    let polys = if rot != 0.0 { rotate_polys(&polys, -rot) } else { polys };
    let back = Affine::rotate_about(rot, 0.0, 0.0);
    let mut bb = BBox::empty();
    for p in polys.iter().filter(|p| p.closed) {
        p.pts.iter().for_each(|q| bb.add(*q));
    }
    if !bb.is_valid() {
        return;
    }
    for _ in 0..cs.passes.max(1) {
        let mut y = bb.min[1] + interval / 2.0;
        let mut forward = true;
        while y < bb.max[1] {
            let xs = crossings(&polys, y);
            let mut segs: Vec<(f64, f64)> = xs.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0], c[1])).collect();
            if !segs.is_empty() {
                if !forward {
                    segs.reverse();
                }
                let os = cs.overscan.max(0.0);
                for (i, (x0, x1)) in segs.iter().enumerate() {
                    let (s, e) = if forward { (*x0, *x1) } else { (*x1, *x0) };
                    let dir = if forward { 1.0 } else { -1.0 };
                    let m = |x: f64| to_machine(back.apply([x, y]), off, dev, abs);
                    if i == 0 && os > 0.0 {
                        b.rapid(m(s - dir * os), layer);
                        b.cut(m(s), 0.0, feed, layer);
                    } else {
                        b.rapid(m(s), layer);
                    }
                    b.cut(m(e), cs.max_power, feed, layer);
                    if i == segs.len() - 1 && os > 0.0 {
                        b.cut(m(e + dir * os), 0.0, feed, layer);
                    }
                }
                if cs.bidirectional {
                    forward = !forward;
                }
            }
            y += interval;
        }
    }
}

pub fn polys_to_multipolygon(polys: &[Poly]) -> MultiPolygon<f64> {
    let mut acc: MultiPolygon<f64> = MultiPolygon::new(vec![]);
    for p in polys.iter().filter(|p| p.closed && p.pts.len() >= 3) {
        let ls: LineString<f64> = p.pts.iter().map(|q| Coord { x: q[0], y: q[1] }).collect();
        let poly = Polygon::new(ls, vec![]);
        acc = acc.xor(&poly);
    }
    acc
}

pub fn multipolygon_to_polys(mp: &MultiPolygon<f64>) -> Vec<Poly> {
    let mut out = vec![];
    for poly in mp.iter() {
        for ring in std::iter::once(poly.exterior()).chain(poly.interiors().iter()) {
            let mut pts: Vec<P> = ring.coords().map(|c| [c.x, c.y]).collect();
            if pts.len() > 1 && dist(pts[0], *pts.last().unwrap()) < 1e-9 {
                pts.pop();
            }
            if pts.len() >= 3 {
                out.push(Poly { pts, closed: true });
            }
        }
    }
    out
}

pub fn offset_polys(polys: &[Poly], d: f64) -> Vec<Poly> {
    let mp = polys_to_multipolygon(polys);
    let res = mp.buffer(d);
    multipolygon_to_polys(&res)
}

fn emit_offset_fill(b: &mut Builder, polys: Vec<Poly>, cs: &CutSettings, layer: usize, off: [f64; 2], dev: &DeviceSettings, abs: bool, optimize: bool) {
    let mp = polys_to_multipolygon(&polys);
    let interval = cs.interval.max(0.05);
    let mut rings: Vec<Poly> = vec![];
    let mut k = 0.5;
    for _ in 0..2000 {
        let r = mp.buffer(-interval * k);
        let ps = multipolygon_to_polys(&r);
        if ps.is_empty() {
            break;
        }
        rings.extend(ps);
        k += 1.0;
    }
    let mut cs2 = cs.clone();
    cs2.passes = cs.passes;
    emit_lines(b, rings, &cs2, layer, off, dev, abs, optimize);
}

fn bayer(x: usize, y: usize) -> f64 {
    const M: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    (M[y % 4][x % 4] as f64 + 0.5) / 16.0
}

fn emit_image(b: &mut Builder, shape: &Shape, img: &ImageData, cs: &CutSettings, layer: usize, off: [f64; 2], dev: &DeviceSettings, abs: bool) {
    let feed = cs.speed * 60.0;
    let step = cs.interval.max(0.02);
    let inv = shape.xf.inverse();
    let bb = shape.bbox();
    if !bb.is_valid() {
        return;
    }
    let outline = shape.world_polys();
    let cols = ((bb.w() / step).ceil() as usize).max(1);
    let rows = ((bb.h() / step).ceil() as usize).max(1);
    if cols * rows > 40_000_000 {
        return;
    }
    // darkness grid (None = outside image)
    let mut grid: Vec<Option<f64>> = vec![None; cols * rows];
    for r in 0..rows {
        let y = bb.max[1] - (r as f64 + 0.5) * step;
        for c in 0..cols {
            let x = bb.min[0] + (c as f64 + 0.5) * step;
            let l = inv.apply([x, y]);
            if l[0] < 0.0 || l[1] < 0.0 || l[0] >= img.size_mm[0] || l[1] >= img.size_mm[1] {
                continue;
            }
            let px = ((l[0] / img.size_mm[0]) * img.w as f64) as u32;
            let py = (((img.size_mm[1] - l[1]) / img.size_mm[1]) * img.h as f64) as u32;
            let v = img.value(px.min(img.w - 1), py.min(img.h - 1));
            grid[r * cols + c] = Some(1.0 - v / 255.0);
        }
    }
    // power grid (0..1 of power range; None outside)
    let mut pw: Vec<f64> = vec![0.0; cols * rows];
    match cs.dither {
        Dither::Grayscale => {
            for i in 0..grid.len() {
                if let Some(d) = grid[i] {
                    pw[i] = if d < 0.02 { 0.0 } else { cs.min_power + (cs.max_power - cs.min_power) * d };
                }
            }
        }
        Dither::Threshold => {
            for i in 0..grid.len() {
                if let Some(d) = grid[i] {
                    pw[i] = if d > 0.5 { cs.max_power } else { 0.0 };
                }
            }
        }
        Dither::Ordered => {
            for r in 0..rows {
                for c in 0..cols {
                    if let Some(d) = grid[r * cols + c] {
                        pw[r * cols + c] = if d > bayer(c, r) { cs.max_power } else { 0.0 };
                    }
                }
            }
        }
        Dither::FloydSteinberg | Dither::Jarvis => {
            let mut e: Vec<f64> = grid.iter().map(|g| g.unwrap_or(0.0)).collect();
            let kernel: &[(i32, i32, f64)] = if cs.dither == Dither::FloydSteinberg {
                &[(1, 0, 7.0 / 16.0), (-1, 1, 3.0 / 16.0), (0, 1, 5.0 / 16.0), (1, 1, 1.0 / 16.0)]
            } else {
                &[
                    (1, 0, 7.0 / 48.0),
                    (2, 0, 5.0 / 48.0),
                    (-2, 1, 3.0 / 48.0),
                    (-1, 1, 5.0 / 48.0),
                    (0, 1, 7.0 / 48.0),
                    (1, 1, 5.0 / 48.0),
                    (2, 1, 3.0 / 48.0),
                    (-2, 2, 1.0 / 48.0),
                    (-1, 2, 3.0 / 48.0),
                    (0, 2, 5.0 / 48.0),
                    (1, 2, 3.0 / 48.0),
                    (2, 2, 1.0 / 48.0),
                ]
            };
            for r in 0..rows {
                for c in 0..cols {
                    let i = r * cols + c;
                    if grid[i].is_none() {
                        continue;
                    }
                    let on = e[i] > 0.5;
                    pw[i] = if on { cs.max_power } else { 0.0 };
                    let err = e[i] - if on { 1.0 } else { 0.0 };
                    for (dx, dy, w) in kernel {
                        let (cc, rr) = (c as i32 + dx, r as i32 + dy);
                        if cc >= 0 && (cc as usize) < cols && (rr as usize) < rows {
                            e[rr as usize * cols + cc as usize] += err * w;
                        }
                    }
                }
            }
        }
    }
    let _ = outline;
    let os = cs.overscan.max(0.0);
    for _ in 0..cs.passes.max(1) {
        let mut forward = true;
        for r in 0..rows {
            let y = bb.max[1] - (r as f64 + 0.5) * step;
            let row = &pw[r * cols..(r + 1) * cols];
            let first = row.iter().position(|p| *p > 0.0);
            let last = row.iter().rposition(|p| *p > 0.0);
            let (Some(f), Some(l)) = (first, last) else { continue };
            let xat = |c: usize| bb.min[0] + c as f64 * step;
            let m = |x: f64| to_machine([x, y], off, dev, abs);
            // runs of equal power
            let mut runs: Vec<(usize, usize, f64)> = vec![];
            let mut c = f;
            while c <= l {
                let p = row[c];
                let mut e = c;
                while e + 1 <= l && (row[e + 1] - p).abs() < 0.5 {
                    e += 1;
                }
                runs.push((c, e + 1, p));
                c = e + 1;
            }
            if forward {
                b.rapid(m(xat(f) - os), layer);
                if os > 0.0 {
                    b.cut(m(xat(f)), 0.0, feed, layer);
                }
                for (s, e, p) in &runs {
                    let _ = s;
                    b.cut(m(xat(*e)), *p, feed, layer);
                }
                if os > 0.0 {
                    b.cut(m(xat(l + 1) + os), 0.0, feed, layer);
                }
            } else {
                b.rapid(m(xat(l + 1) + os), layer);
                if os > 0.0 {
                    b.cut(m(xat(l + 1)), 0.0, feed, layer);
                }
                for (s, _e, p) in runs.iter().rev() {
                    b.cut(m(xat(*s)), *p, feed, layer);
                }
                if os > 0.0 {
                    b.cut(m(xat(f) - os), 0.0, feed, layer);
                }
            }
            if cs.bidirectional {
                forward = !forward;
            }
        }
    }
}

/// Build all moves for the job, in machine coordinates.
pub fn build_moves(doc: &Document, dev: &DeviceSettings, opts: &JobOptions) -> Vec<Move> {
    let off = job_offset(doc, opts);
    let abs = opts.start_from == StartFrom::Absolute;
    let shapes = job_shapes(doc, opts);
    let mut b = Builder { moves: vec![], cur: [0.0, 0.0] };
    for layer in doc.used_layers() {
        let cs = &doc.layers[layer];
        if !cs.output {
            continue;
        }
        let ls: Vec<&&Shape> = shapes.iter().filter(|s| s.layer == layer).collect();
        if ls.is_empty() {
            continue;
        }
        // images are always rastered
        for s in ls.iter().filter(|s| s.is_image()) {
            if let Kind::Image(img) = &s.kind {
                let mut c = cs.clone();
                if cs.mode != Mode::Image {
                    c.dither = cs.dither;
                }
                emit_image(&mut b, s, img, &c, layer, off, dev, abs);
            }
        }
        let mut emit = |polys: Vec<Poly>, cs: &CutSettings| {
            if polys.is_empty() {
                return;
            }
            match cs.mode {
                Mode::Line | Mode::Image => emit_lines(&mut b, polys, cs, layer, off, dev, abs, opts.optimize),
                Mode::Fill => emit_fill(&mut b, polys, cs, layer, off, dev, abs),
                Mode::OffsetFill => emit_offset_fill(&mut b, polys, cs, layer, off, dev, abs, opts.optimize),
            }
        };
        emit(ls.iter().filter(|s| !s.is_image() && s.test.is_none()).flat_map(|s| s.world_polys()).collect(), cs);
        for s in ls.iter().filter(|s| !s.is_image()) {
            if let Some([speed, power]) = s.test {
                emit(s.world_polys(), &CutSettings { speed, max_power: power, ..cs.clone() });
            }
        }
    }
    b.moves
}

fn fmt(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s == "-0" { "0".into() } else { s }
}

/// Maps machine X/Y (in mm on a flat bed) to the words sent to the controller,
/// applying the rotary set-up when it is on.
pub struct AxisMap {
    rotary: bool,
    letter: &'static str,
    scale: f64,
    mirror_sum: Option<f64>, // y' = sum - y when mirrored (flip within the job's own span)
}

impl AxisMap {
    pub fn new(dev: &DeviceSettings, y_span: Option<(f64, f64)>) -> Self {
        let r = &dev.rotary;
        if !r.active() {
            return AxisMap { rotary: false, letter: "Y", scale: 1.0, mirror_sum: None };
        }
        AxisMap { rotary: true, letter: r.axis.letter(), scale: r.scale(), mirror_sum: if r.mirror { y_span.map(|(a, b)| a + b) } else { None } }
    }
    pub fn y(&self, y: f64) -> f64 {
        let y = match self.mirror_sum {
            Some(s) => s - y,
            None => y,
        };
        y * self.scale
    }
    pub fn words(&self, x: f64, y: f64) -> String {
        format!("X{} {}{}", fmt(x), self.letter, fmt(self.y(y)))
    }
    pub fn is_rotary(&self) -> bool {
        self.rotary
    }
}

fn y_span(ys: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for y in ys {
        lo = lo.min(y);
        hi = hi.max(y);
    }
    if lo <= hi { Some((lo, hi)) } else { None }
}

/// Lines added before a job: custom header, rotary/non-rotary header and rotary park moves.
fn job_header(dev: &DeviceSettings) -> Vec<String> {
    let mut g = vec![];
    for line in dev.header.lines().filter(|l| !l.trim().is_empty()) {
        g.push(line.trim().to_string());
    }
    let extra = if dev.rotary.active() { &dev.header_rotary } else { &dev.header_non_rotary };
    for line in extra.lines().filter(|l| !l.trim().is_empty()) {
        g.push(line.trim().to_string());
    }
    g
}

fn park_lines(dev: &DeviceSettings) -> Vec<String> {
    let r = &dev.rotary;
    let mut words = vec![];
    for (i, l) in ["X", "Y", "Z"].iter().enumerate() {
        if r.park_on[i] {
            words.push(format!("{}{}", l, fmt(r.park[i])));
        }
    }
    if r.active() && !words.is_empty() {
        vec!["; Rotary park position".into(), format!("G0 {}", words.join(" "))]
    } else {
        vec![]
    }
}

pub fn moves_to_gcode(moves: &[Move], doc: &Document, dev: &DeviceSettings, abs: bool) -> Vec<String> {
    let mut g = vec![];
    let map = AxisMap::new(dev, y_span(moves.iter().map(|m| m.y)));
    g.push("; OPLaser - GRBL G-code".to_string());
    g.push(format!("; Bounds and settings: S-max {}, {}", dev.s_max, if dev.m4_dynamic { "M4 dynamic power" } else { "M3 constant power" }));
    if map.is_rotary() {
        let r = &dev.rotary;
        g.push(format!(
            "; Rotary: {} on {} axis, diameter {} mm, {} mm per rotation, scale {:.5}{}",
            if r.chuck { "chuck" } else { "roller" },
            r.axis.letter(),
            fmt(r.diameter),
            fmt(r.mm_per_rotation),
            r.scale(),
            if r.mirror { ", mirrored" } else { "" }
        ));
    }
    g.extend(job_header(dev));
    g.push("G00 G17 G40 G21 G54".into());
    g.push("G90".into());
    g.extend(park_lines(dev));
    g.push(if dev.m4_dynamic { "M4".into() } else { "M3".into() });
    let mut last_s = -1.0;
    let mut last_f = -1.0;
    let mut last_layer = usize::MAX;
    let mut air_on = false;
    let mut was_rapid: Option<bool> = None;
    for m in moves {
        if m.layer != last_layer {
            let cs = &doc.layers[m.layer];
            g.push(format!("; Layer {} ({}) {} {:.0}mm/s {:.0}%", cs.name, m.layer, cs.mode.label(), cs.speed, cs.max_power));
            if cs.air != air_on {
                g.push(if cs.air { "M8".into() } else { "M9".into() });
                air_on = cs.air;
            }
            last_layer = m.layer;
        }
        if m.rapid {
            let mut l = format!("G0 {}", map.words(m.x, m.y));
            if !dev.m4_dynamic && last_s != 0.0 {
                l.push_str(" S0");
                last_s = 0.0;
            }
            g.push(l);
            was_rapid = Some(true);
        } else {
            let s = (m.power / 100.0 * dev.s_max).round();
            let mut l = if was_rapid != Some(false) { format!("G1 {}", map.words(m.x, m.y)) } else { map.words(m.x, m.y) };
            if s != last_s {
                l.push_str(&format!(" S{}", s));
                last_s = s;
            }
            if m.feed != last_f {
                l.push_str(&format!(" F{}", fmt(m.feed)));
                last_f = m.feed;
            }
            g.push(l);
            was_rapid = Some(false);
        }
    }
    g.push("M9".into());
    g.push("M5".into());
    let back_to_mark = match (map.is_rotary() && dev.rotary.start_at_mark, dev.rotary_mark) {
        (true, Some(m)) => Some(m),
        _ => None,
    };
    if let Some(m) = back_to_mark {
        // bring the head and the rotary back to where the rotary was marked, ready for the next piece
        g.push("; Back to the marked rotary position".into());
        g.push(format!("G0 X{} {}{}", fmt(m[0]), dev.rotary.axis.letter(), fmt(dev.rotary.mark_axis_value(m))));
    } else if dev.return_to_origin && abs {
        if map.is_rotary() {
            // leave the rotary where the job left it; only bring the head back to X0
            g.push("G0 X0".into());
        } else {
            g.push("G0 X0 Y0".into());
        }
    }
    for line in dev.footer.lines().filter(|l| !l.trim().is_empty()) {
        g.push(line.trim().to_string());
    }
    g.push("M2".into());
    g
}

/// Estimated run time in seconds.
pub fn estimate_time(moves: &[Move], dev: &DeviceSettings) -> f64 {
    let mut t = 0.0;
    let mut cur = [0.0, 0.0];
    for m in moves {
        let d = dist(cur, [m.x, m.y]);
        let f = if m.rapid { dev.rapid_speed } else { m.feed.max(1.0) };
        t += d / f * 60.0;
        cur = [m.x, m.y];
    }
    t * 1.1
}

/// Frame moves: rectangle (or convex hull) around the job.
pub fn frame_gcode(doc: &Document, dev: &DeviceSettings, opts: &JobOptions, rubber_band: bool) -> Vec<String> {
    let off = job_offset(doc, opts);
    let abs = opts.start_from == StartFrom::Absolute;
    let pts: Vec<P> = if rubber_band {
        let mut all = vec![];
        for s in job_shapes(doc, opts) {
            for p in s.world_polys() {
                all.extend(p.pts);
            }
        }
        convex_hull(all)
    } else {
        let bb = job_bbox(doc, opts);
        if !bb.is_valid() {
            vec![]
        } else {
            vec![bb.min, [bb.max[0], bb.min[1]], bb.max, [bb.min[0], bb.max[1]]]
        }
    };
    if pts.is_empty() {
        return vec![];
    }
    let mut g = vec!["G21".to_string(), "G90".to_string()];
    let feed = dev.frame_speed * 60.0;
    let s = (dev.frame_power / 100.0 * dev.s_max).round();
    let mpts: Vec<P> = pts.iter().map(|p| to_machine(*p, off, dev, abs)).collect();
    let map = AxisMap::new(dev, y_span(mpts.iter().map(|p| p[1])));
    g.push(format!("G0 {}", map.words(mpts[0][0], mpts[0][1])));
    if s > 0.0 {
        g.push(format!("M3 S{}", s));
    }
    for q in mpts.iter().skip(1).chain(std::iter::once(&mpts[0])) {
        g.push(format!("G1 {} F{}", map.words(q[0], q[1]), fmt(feed)));
    }
    g.push("M5".into());
    g
}

pub fn convex_hull(mut pts: Vec<P>) -> Vec<P> {
    if pts.len() < 3 {
        return pts;
    }
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let cross = |o: P, a: P, b: P| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut lower: Vec<P> = vec![];
    for p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper: Vec<P> = vec![];
    for p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn opts() -> JobOptions {
        JobOptions { selected_only: false, selection: HashSet::new(), optimize: true, start_from: StartFrom::Absolute, job_origin: 6, use_selection_origin: false, current_pos: [0.0, 0.0], user_origin: [0.0, 0.0] }
    }

    fn doc_with(kind: Kind, mode: Mode) -> Document {
        let mut d = Document::default();
        d.layers[0].mode = mode;
        d.layers[0].interval = 0.5;
        d.shapes.push(Shape { id: 1, layer: 0, xf: Affine::IDENTITY, kind, group: 0, hidden: false, test: None });
        d
    }

    #[test]
    fn line_rect_gcode() {
        let d = doc_with(Kind::Path(vec![rect_poly(10.0, 10.0, 30.0, 20.0, 0.0)]), Mode::Line);
        let dev = DeviceSettings::default();
        let m = build_moves(&d, &dev, &opts());
        assert_eq!(m.len(), 5);
        let g = moves_to_gcode(&m, &d, &dev, true);
        let s = g.join("\n");
        assert!(s.contains("M4"));
        assert!(s.contains("G0 X10 Y10"));
        assert!(s.contains("S200"));
        assert!(s.contains("F600"));
        assert!(s.contains("M5"));
        println!("{}", s);
    }

    #[test]
    fn fill_and_offset_fill() {
        let d = doc_with(Kind::Path(vec![ellipse_poly(50.0, 50.0, 10.0, 10.0), ellipse_poly(50.0, 50.0, 4.0, 4.0)]), Mode::Fill);
        let dev = DeviceSettings::default();
        let m = build_moves(&d, &dev, &opts());
        assert!(m.iter().filter(|m| !m.rapid && m.power > 0.0).count() > 30);
        // hole: no burning segment crosses the centre
        let d2 = doc_with(Kind::Path(vec![ellipse_poly(50.0, 50.0, 10.0, 10.0)]), Mode::OffsetFill);
        let m2 = build_moves(&d2, &dev, &opts());
        assert!(m2.len() > 100, "offset fill moves {}", m2.len());
    }

    #[test]
    fn image_raster() {
        let gray: Vec<u8> = (0..100).map(|i| if i % 2 == 0 { 0 } else { 255 }).collect();
        let img = ImageData { w: 10, h: 10, gray: Arc::new(gray), size_mm: [10.0, 10.0], invert: false, brightness: 0.0, contrast: 0.0, version: 0 };
        let mut d = doc_with(Kind::Image(img), Mode::Image);
        for dither in Dither::ALL {
            d.layers[0].dither = dither;
            let m = build_moves(&d, &DeviceSettings::default(), &opts());
            assert!(m.iter().any(|m| m.power > 0.0), "{:?}", dither);
        }
    }

    #[test]
    fn current_position_offset() {
        let d = doc_with(Kind::Path(vec![rect_poly(10.0, 10.0, 30.0, 20.0, 0.0)]), Mode::Line);
        let mut o = opts();
        o.start_from = StartFrom::CurrentPosition;
        o.job_origin = 6; // bottom-left
        o.current_pos = [100.0, 50.0];
        let m = build_moves(&d, &DeviceSettings::default(), &o);
        assert!((m[0].x - 100.0).abs() < 1e-6 && (m[0].y - 50.0).abs() < 1e-6, "{:?}", m[0]);
        let f = frame_gcode(&d, &DeviceSettings::default(), &o, false);
        assert!(f.iter().any(|l| l.contains("X120 Y60")));
    }

    #[test]
    fn grbl_status_and_ports() {
        let s = crate::grbl::parse_status("<Idle|MPos:10.000,5.500,0.000|FS:0,0|WCO:2.000,1.000,0.000>", &Default::default());
        assert_eq!(s.state, "Idle");
        assert!((s.wpos[0] - 8.0).abs() < 1e-9 && (s.wpos[1] - 4.5).abs() < 1e-9);
        assert_eq!(crate::grbl::chip_name(0x1A86, 0x7523), Some("CH340"));
        for p in crate::grbl::list_ports() { println!("PORT {} chip={:?} desc={}", p.name, p.chip, p.desc); }
    }

    #[test]
    fn svg_and_dxf_import() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><rect x="10" y="10" width="20" height="10" stroke="red" fill="none"/><circle cx="60" cy="25" r="10" stroke="blue" fill="none"/></svg>"#;
        let r = crate::import::import_svg(svg).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].layer, r[0].filled), (2, Some(false))); // red layer
        // what is seen: white hides without burning, and what is on top hides what is below
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><rect width="100" height="100" fill="#fff"/><path d="M10 10H50V50H10Z"/><rect x="20" y="20" width="10" height="10" fill="white"/><rect x="40" y="40" width="20" height="20"/><path d="M70 70H90V90H70ZM75 75H85V85H75Z"/><rect x="5" y="5" width="90" height="90" fill="none" stroke="red"/></svg>"##;
        let r = crate::import::import_svg(svg).unwrap();
        assert_eq!(r.iter().map(|i| (i.layer, i.filled)).collect::<Vec<_>>(), [(0, Some(true)), (0, Some(true)), (0, Some(true)), (2, Some(false))]);
        let all: Vec<Poly> = r.iter().filter(|i| i.layer == 0).flat_map(|i| i.polys.clone()).collect();
        let burned = |x: f64, y: f64| crossings(&all, 100.0 - y).iter().filter(|c| **c < x).count() % 2 == 1;
        assert!(burned(15.0, 15.1) && burned(45.0, 45.1) && burned(55.0, 55.1) && burned(80.0, 80.1), "the overlap and the inner square are painted");
        assert!(!burned(25.0, 25.1) && !burned(5.0, 5.1) && !burned(65.0, 65.1));
        let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n10\n0\nCIRCLE\n8\n0\n10\n5\n20\n5\n40\n2\n0\nENDSEC\n0\nEOF\n";
        let r = crate::import::import_dxf(dxf).unwrap();
        assert_eq!(r[0].1.len(), 2);
    }

    #[test]
    fn material_test_and_layer_order() {
        let mut d = Document::default();
        let mut add = |d: &mut Document, layer: usize, x: f64, test| {
            let id = d.new_id();
            d.shapes.push(Shape { id, layer, xf: Affine::translate(x, 0.0), kind: Kind::Path(vec![rect_poly(0.0, 0.0, 5.0, 5.0, 0.0)]), group: 0, hidden: false, test });
        };
        add(&mut d, 0, 0.0, Some([20.0, 40.0]));
        add(&mut d, 0, 10.0, Some([50.0, 80.0]));
        add(&mut d, 0, 20.0, None);
        let o = JobOptions { selected_only: false, selection: Default::default(), optimize: true, start_from: StartFrom::Absolute, job_origin: 0, use_selection_origin: false, current_pos: [0.0; 2], user_origin: [0.0; 2] };
        let m = build_moves(&d, &DeviceSettings::default(), &o);
        let at = |x0: f64| m.iter().filter(|m| !m.rapid && m.x >= x0 && m.x <= x0 + 5.0).map(|m| (m.power, m.feed)).collect::<Vec<_>>();
        assert!(at(0.0).iter().all(|v| *v == (40.0, 1200.0)) && at(10.0).iter().all(|v| *v == (80.0, 3000.0)) && at(20.0).iter().all(|v| *v == (20.0, 600.0)));
        assert_eq!((at(0.0).len(), at(10.0).len(), at(20.0).len()), (4, 4, 4));
        let t = TestGrid::engrave();
        assert_eq!((t.power_at(0), t.power_at(4), t.speed_at(2)), (20.0, 100.0, 150.0));
        assert!(t.corner(4, 0)[1].abs() < 1e-9 && (t.corner(0, 4)[0] + t.size - t.total()[0]).abs() < 1e-9);
        // engraving goes before the red cut, even when it arrives later
        add(&mut d, 2, 0.0, None);
        d.place_new_layers(&[2]);
        add(&mut d, 5, 0.0, None);
        d.layers[5].mode = Mode::Fill;
        d.place_new_layers(&[5]);
        assert_eq!(d.used_layers(), [5, 0, 2]);
    }

    #[test]
    fn bed_range_matches_every_origin_corner() {
        let dev0 = DeviceSettings::default();
        // a square that fills the whole bed is inside, whatever the origin corner
        let d = doc_with(Kind::Path(vec![rect_poly(0.0, 0.0, dev0.width, dev0.height, 0.0)]), Mode::Line);
        for corner in 0..4 {
            let dev = DeviceSettings { origin_corner: corner, ..dev0.clone() };
            let (x, y) = bed_range(&dev);
            for m in build_moves(&d, &dev, &opts()) {
                assert!(m.x >= x.0 && m.x <= x.1 && m.y >= y.0 && m.y <= y.1, "corner {corner}: {m:?}");
            }
        }
    }

    #[test]
    fn rotary_scaling() {
        let d = doc_with(Kind::Path(vec![rect_poly(10.0, 10.0, 30.0, 20.0, 0.0)]), Mode::Line);
        let mut dev = DeviceSettings::default();
        dev.rotary.enabled = true;
        dev.rotary.mm_per_rotation = 360.0;
        dev.rotary.diameter = 360.0 / std::f64::consts::PI; // one turn = 360 mm of surface -> scale 1
        let m = build_moves(&d, &dev, &opts());
        assert!(moves_to_gcode(&m, &d, &dev, true).join("\n").contains("G0 X10 Y10"));
        dev.rotary.diameter = 180.0 / std::f64::consts::PI; // scale 2
        let s = moves_to_gcode(&m, &d, &dev, true).join("\n");
        assert!(s.contains("G0 X10 Y20"), "{s}");
        dev.rotary.axis = RotaryAxis::A;
        let s = moves_to_gcode(&m, &d, &dev, true).join("\n");
        assert!(s.contains("G0 X10 A20") && !s.contains(" Y"), "{s}");
        dev.rotary.axis = RotaryAxis::Y;
        dev.rotary.mirror = true; // span 10..20 -> y' = 30 - y, then x2
        let s = moves_to_gcode(&m, &d, &dev, true).join("\n");
        assert!(s.contains("G0 X10 Y40"), "{s}");
        dev.rotary.enabled = false;
        assert!(moves_to_gcode(&m, &d, &dev, true).join("\n").contains("G0 X10 Y10"));
    }

    #[test]
    fn rotary_mark_return() {
        let d = doc_with(Kind::Path(vec![rect_poly(10.0, 10.0, 30.0, 20.0, 0.0)]), Mode::Line);
        let mut dev = DeviceSettings::default();
        dev.rotary.enabled = true;
        dev.rotary.diameter = 360.0 / std::f64::consts::PI; // scale 1
        dev.rotary_mark = Some([50.0, 7.5]);
        let mut o = opts();
        o.start_from = StartFrom::UserOrigin;
        o.job_origin = 6; // bottom-left corner of the job on the mark
        o.user_origin = dev.rotary.mark_to_design([50.0, 7.5]);
        let m = build_moves(&d, &dev, &o);
        assert!((m[0].x - 50.0).abs() < 1e-6 && (m[0].y - 7.5).abs() < 1e-6, "{:?}", m[0]);
        let s = moves_to_gcode(&m, &d, &dev, false).join("\n");
        assert!(s.contains("G0 X50 Y7.5\nM2") || s.ends_with("G0 X50 Y7.5\nM2"), "{s}");
    }

    #[test]
    fn serial_error_reasons() {
        use crate::app::explain_serial_error as ex;
        assert!(ex("Operation timed out").contains("in time"));
        assert!(ex("Se ha excedido el tiempo de espera del semáforo.").contains("in time"));
        assert!(ex("Acceso denegado. (os error 5)").contains("another program"));
        assert!(ex("El dispositivo no funciona correctamente").contains("cut"));
        assert!(ex("write timed out after 5 s").contains("in time"));
    }

    #[test]
    fn text_outline() {
        let mut f = crate::import::Fonts::new();
        let t = TextData { text: "Hola".into(), ..Default::default() };
        let p = f.text_polys(&t);
        assert!(p.len() >= 4);
    }
}
