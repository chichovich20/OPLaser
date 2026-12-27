// Importing (SVG, DXF, images), exporting SVG, and text-to-outline.
use crate::model::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

// ---------------- SVG ----------------

pub fn nearest_layer(rgb: [u8; 3]) -> usize {
    let mut best = 0;
    let mut bd = i64::MAX;
    for (i, c) in PALETTE.iter().enumerate() {
        let d: i64 = (0..3).map(|k| (c[k] as i64 - rgb[k] as i64).pow(2)).sum();
        if d < bd {
            bd = d;
            best = i;
        }
    }
    best
}

fn flatten_path(path: &usvg::tiny_skia_path::Path, xf: &usvg::Transform, scale: f64, page_h: f64) -> Vec<Poly> {
    use usvg::tiny_skia_path::PathSegment;
    let mut polys: Vec<Poly> = vec![];
    let mut cur: Vec<P> = vec![];
    let mut last = [0.0f64; 2];
    let tp = |x: f32, y: f32| -> P {
        let mut p = usvg::tiny_skia_path::Point::from_xy(x, y);
        xf.map_point(&mut p);
        [p.x as f64 * scale, page_h - p.y as f64 * scale]
    };
    let raw = |x: f32, y: f32| [x as f64, y as f64];
    let mut last_raw = [0.0f64; 2];
    let flush = |cur: &mut Vec<P>, polys: &mut Vec<Poly>, closed: bool| {
        if cur.len() >= 2 {
            let mut pts = std::mem::take(cur);
            let closed = closed || dist(pts[0], *pts.last().unwrap()) < 1e-4;
            if closed && pts.len() > 2 && dist(pts[0], *pts.last().unwrap()) < 1e-4 {
                pts.pop();
            }
            polys.push(Poly { pts, closed });
        } else {
            cur.clear();
        }
    };
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                flush(&mut cur, &mut polys, false);
                last = tp(p.x, p.y);
                last_raw = raw(p.x, p.y);
                cur.push(last);
            }
            PathSegment::LineTo(p) => {
                last = tp(p.x, p.y);
                last_raw = raw(p.x, p.y);
                cur.push(last);
            }
            PathSegment::QuadTo(c, p) => {
                let n = 12;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let mt = 1.0 - t;
                    let x = mt * mt * last_raw[0] as f32 + 2.0 * mt * t * c.x + t * t * p.x;
                    let y = mt * mt * last_raw[1] as f32 + 2.0 * mt * t * c.y + t * t * p.y;
                    cur.push(tp(x, y));
                }
                last_raw = raw(p.x, p.y);
                last = tp(p.x, p.y);
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let n = 16;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let mt = 1.0 - t;
                    let x = mt * mt * mt * last_raw[0] as f32 + 3.0 * mt * mt * t * c1.x + 3.0 * mt * t * t * c2.x + t * t * t * p.x;
                    let y = mt * mt * mt * last_raw[1] as f32 + 3.0 * mt * mt * t * c1.y + 3.0 * mt * t * t * c2.y + t * t * t * p.y;
                    cur.push(tp(x, y));
                }
                last_raw = raw(p.x, p.y);
                last = tp(p.x, p.y);
            }
            PathSegment::Close => {
                flush(&mut cur, &mut polys, true);
            }
        }
    }
    let _ = last;
    flush(&mut cur, &mut polys, false);
    polys
}

/// One imported drawing: its color layer and lines, in mm with y up.
pub struct Item {
    pub layer: usize,
    pub polys: Vec<Poly>,
    /// Painted inside (Some(true)), only lines (Some(false)), or the file does not say (None).
    pub filled: Option<bool>,
}

struct SvgItem {
    rgb: [u8; 3],
    polys: Vec<Poly>,
    filled: bool,
    nonzero: bool,
    bbox: BBox,
}

fn solid(p: &usvg::Paint) -> Option<[u8; 3]> {
    match p {
        usvg::Paint::Color(c) => Some([c.red, c.green, c.blue]),
        _ => None,
    }
}

fn walk_group(g: &usvg::Group, scale: f64, page_h: f64, out: &mut Vec<SvgItem>) {
    for node in g.children() {
        match node {
            usvg::Node::Group(gg) => walk_group(gg, scale, page_h, out),
            usvg::Node::Path(p) => {
                let polys = flatten_path(p.data(), &p.abs_transform(), scale, page_h);
                if polys.is_empty() {
                    continue;
                }
                let mut bbox = BBox::empty();
                polys.iter().flat_map(|p| &p.pts).for_each(|q| bbox.add(*q));
                let line = p.stroke().map(|s| solid(s.paint()).unwrap_or([0; 3]));
                if let Some(f) = p.fill().filter(|f| f.opacity().get() > 0.0) {
                    let rgb = solid(f.paint()).unwrap_or([0; 3]);
                    // SVG paints open shapes as if they were closed
                    let inside: Vec<Poly> = polys.iter().filter(|p| p.pts.len() > 2).map(|p| Poly { pts: p.pts.clone(), closed: true }).collect();
                    if !inside.is_empty() {
                        out.push(SvgItem { rgb, polys: inside, filled: true, nonzero: f.rule() == usvg::FillRule::NonZero, bbox });
                    }
                    // an outline of the same color is part of the painted shape
                    if line.is_none_or(|l| nearest_layer(l) == nearest_layer(rgb)) {
                        continue;
                    }
                }
                out.push(SvgItem { rgb: line.unwrap_or([0; 3]), polys, filled: false, nonzero: false, bbox });
            }
            _ => {}
        }
    }
}

fn area(polys: &[Poly], nonzero: bool) -> geo::MultiPolygon<f64> {
    use geo::algorithm::bool_ops::{BooleanOps, FillRule, OpType};
    let rings = polys.iter().map(|p| geo::Polygon::new(p.pts.iter().map(|q| geo::Coord { x: q[0], y: q[1] }).collect(), vec![])).collect();
    let none = geo::MultiPolygon::<f64>::new(vec![]);
    geo::MultiPolygon::new(rings).boolean_op_with_fill_rule(&none, OpType::Union, if nonzero { FillRule::NonZero } else { FillRule::EvenOdd })
}

/// What is painted on top hides what is below, and white hides without burning: the result is what is seen.
fn visible(items: &mut Vec<SvgItem>) {
    use geo::BooleanOps;
    let white = |i: &SvgItem| i.filled && i.rgb.iter().all(|c| *c >= 245);
    if items.iter().all(white) {
        // white drawing made for a dark background
        items.iter_mut().for_each(|i| i.rgb = [0; 3]);
    }
    let points: usize = items.iter().filter(|i| i.filled).map(|i| i.polys.iter().map(|p| p.pts.len()).sum::<usize>()).sum();
    if points < 1_500_000 {
        let touch = |a: &BBox, b: &BBox| a.min[0] < b.max[0] && b.min[0] < a.max[0] && a.min[1] < b.max[1] && b.min[1] < a.max[1];
        let mut work = 0;
        for k in 0..items.len() {
            if !items[k].filled {
                continue;
            }
            // Fill mode counts crossings (even-odd): files that use the other rule are rewritten
            if items[k].nonzero && items[k].polys.len() > 1 {
                items[k].polys = crate::gcode::multipolygon_to_polys(&area(&items[k].polys, true));
            }
            let below: Vec<usize> = (0..k).filter(|&j| items[j].filled && !items[j].polys.is_empty() && !white(&items[j]) && touch(&items[j].bbox, &items[k].bbox)).collect();
            if below.is_empty() || work > 4_000_000 {
                continue;
            }
            let top = area(&items[k].polys, false);
            for j in below {
                work += items[j].polys.iter().map(|p| p.pts.len()).sum::<usize>();
                let left = area(&items[j].polys, false).difference(&top);
                items[j].polys = crate::gcode::multipolygon_to_polys(&left);
            }
        }
    }
    items.retain(|i| !white(i) && !i.polys.is_empty());
}

pub fn import_svg(data: &[u8]) -> Result<Vec<Item>, String> {
    let tree = usvg::Tree::from_data(data, &usvg::Options::default()).map_err(|e| e.to_string())?;
    let scale = 25.4 / 96.0; // usvg units are CSS px
    let page_h = tree.size().height() as f64 * scale;
    let mut out = vec![];
    walk_group(tree.root(), scale, page_h, &mut out);
    visible(&mut out);
    Ok(out.into_iter().map(|i| Item { layer: nearest_layer(i.rgb), polys: i.polys, filled: Some(i.filled) }).collect())
}

// ---------------- DXF (basic entities) ----------------

pub fn import_dxf(text: &str) -> Result<Vec<(usize, Vec<Poly>)>, String> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).collect();
    let mut pairs: Vec<(i32, &str)> = vec![];
    let mut i = 0;
    while i + 1 < lines.len() {
        if let Ok(c) = lines[i].parse::<i32>() {
            pairs.push((c, lines[i + 1]));
        }
        i += 2;
    }
    let mut polys: Vec<Poly> = vec![];
    let mut in_entities = false;
    let mut idx = 0;
    while idx < pairs.len() {
        let (c, v) = pairs[idx];
        if c == 2 && v == "ENTITIES" {
            in_entities = true;
        }
        if c == 0 && v == "ENDSEC" {
            in_entities = false;
        }
        if in_entities && c == 0 && matches!(v, "LINE" | "LWPOLYLINE" | "CIRCLE" | "ARC" | "POLYLINE") {
            let kind = v;
            let mut j = idx + 1;
            let mut f: HashMap<i32, f64> = HashMap::new();
            let mut verts: Vec<P> = vec![];
            let mut flags = 0;
            let mut px: Option<f64> = None;
            while j < pairs.len() && pairs[j].0 != 0 {
                let (cc, vv) = pairs[j];
                let num = vv.parse::<f64>().unwrap_or(0.0);
                if kind == "LWPOLYLINE" && cc == 10 {
                    px = Some(num);
                } else if kind == "LWPOLYLINE" && cc == 20 {
                    if let Some(x) = px.take() {
                        verts.push([x, num]);
                    }
                } else if cc == 70 {
                    flags = num as i32;
                } else {
                    f.insert(cc, num);
                }
                j += 1;
            }
            if kind == "POLYLINE" {
                // VERTEX entities follow until SEQEND
                while j < pairs.len() {
                    if pairs[j].0 == 0 && pairs[j].1 == "SEQEND" {
                        j += 1;
                        break;
                    }
                    if pairs[j].0 == 0 && pairs[j].1 == "VERTEX" {
                        let mut k = j + 1;
                        let (mut x, mut y) = (0.0, 0.0);
                        while k < pairs.len() && pairs[k].0 != 0 {
                            if pairs[k].0 == 10 {
                                x = pairs[k].1.parse().unwrap_or(0.0);
                            }
                            if pairs[k].0 == 20 {
                                y = pairs[k].1.parse().unwrap_or(0.0);
                            }
                            k += 1;
                        }
                        verts.push([x, y]);
                        j = k;
                    } else {
                        j += 1;
                    }
                }
            }
            let g = |k: i32| *f.get(&k).unwrap_or(&0.0);
            match kind {
                "LINE" => polys.push(Poly { pts: vec![[g(10), g(20)], [g(11), g(21)]], closed: false }),
                "LWPOLYLINE" | "POLYLINE" => {
                    if verts.len() >= 2 {
                        polys.push(Poly { pts: verts, closed: flags & 1 == 1 })
                    }
                }
                "CIRCLE" => polys.push(ellipse_poly(g(10), g(20), g(40), g(40))),
                "ARC" => {
                    let (cx, cy, r, a0, mut a1) = (g(10), g(20), g(40), g(50), g(51));
                    if a1 < a0 {
                        a1 += 360.0;
                    }
                    let n = (((a1 - a0) / 5.0).ceil() as usize).max(2);
                    let pts = (0..=n)
                        .map(|i| {
                            let a = (a0 + (a1 - a0) * i as f64 / n as f64).to_radians();
                            [cx + r * a.cos(), cy + r * a.sin()]
                        })
                        .collect();
                    polys.push(Poly { pts, closed: false });
                }
                _ => {}
            }
            idx = j;
            continue;
        }
        idx += 1;
    }
    if polys.is_empty() {
        return Err("No supported entities (LINE, LWPOLYLINE, POLYLINE, CIRCLE, ARC) found".into());
    }
    Ok(vec![(0, polys)])
}

// ---------------- Images ----------------

pub fn import_image(path: &Path) -> Result<ImageData, String> {
    let img = image::open(path).map_err(|e| e.to_string())?;
    let mut img = img;
    // keep images at a sensible resolution
    if img.width() > 3000 || img.height() > 3000 {
        img = img.resize(3000, 3000, image::imageops::FilterType::Triangle);
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut gray = Vec::with_capacity((w * h) as usize);
    for p in rgba.pixels() {
        let [r, g, b, a] = p.0;
        let l = 0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64;
        // transparent counts as white
        let a = a as f64 / 255.0;
        gray.push((l * a + 255.0 * (1.0 - a)).round() as u8);
    }
    // default 254 DPI-ish size: 0.1 mm per pixel, capped to 100 mm wide
    let mut px_mm = 0.1;
    if w as f64 * px_mm > 100.0 {
        px_mm = 100.0 / w as f64;
    }
    Ok(ImageData { w, h, gray: Arc::new(gray), size_mm: [w as f64 * px_mm, h as f64 * px_mm], invert: false, brightness: 0.0, contrast: 0.0, version: 0 })
}

// ---------------- SVG export ----------------

pub fn export_svg(doc: &Document, w: f64, h: f64) -> String {
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n"
    );
    for sh in &doc.shapes {
        let c = PALETTE[sh.layer];
        let col = format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        let mut d = String::new();
        for p in sh.world_polys() {
            for (i, q) in p.pts.iter().enumerate() {
                d.push_str(&format!("{}{:.3},{:.3} ", if i == 0 { "M" } else { "L" }, q[0], h - q[1]));
            }
            if p.closed {
                d.push_str("Z ");
            }
        }
        s.push_str(&format!("  <path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"0.1\"/>\n", d.trim(), col));
    }
    s.push_str("</svg>\n");
    s
}

// ---------------- Fonts & text ----------------

#[derive(Clone, Debug)]
pub struct FontFile {
    pub family: String,
    pub path: PathBuf,
    pub bold: bool,
    pub italic: bool,
}

pub struct Fonts {
    pub list: Arc<Mutex<Vec<FontFile>>>,
    cache: HashMap<PathBuf, Arc<Vec<u8>>>,
}

fn font_dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(w) = std::env::var("WINDIR") {
        v.push(PathBuf::from(w).join("Fonts"));
    }
    if let Ok(l) = std::env::var("LOCALAPPDATA") {
        v.push(PathBuf::from(l).join("Microsoft").join("Windows").join("Fonts"));
    }
    v.push(PathBuf::from("/usr/share/fonts"));
    v.push(PathBuf::from("/Library/Fonts"));
    v.push(PathBuf::from("/System/Library/Fonts"));
    v
}

impl Fonts {
    pub fn new() -> Self {
        let list = Arc::new(Mutex::new(vec![]));
        let l2 = list.clone();
        std::thread::spawn(move || {
            let mut out = vec![];
            for d in font_dirs() {
                scan_dir(&d, &mut out, 0);
            }
            out.sort_by(|a: &FontFile, b: &FontFile| a.family.to_lowercase().cmp(&b.family.to_lowercase()));
            *l2.lock().unwrap() = out;
        });
        Fonts { list, cache: HashMap::new() }
    }
    pub fn families(&self) -> Vec<String> {
        let l = self.list.lock().unwrap();
        let mut v: Vec<String> = l.iter().map(|f| f.family.clone()).collect();
        v.dedup();
        if v.is_empty() {
            v.push("Arial".into());
        }
        v
    }
    fn find(&self, family: &str, bold: bool, italic: bool) -> Option<PathBuf> {
        let l = self.list.lock().unwrap();
        let fam: Vec<&FontFile> = l.iter().filter(|f| f.family.eq_ignore_ascii_case(family)).collect();
        if let Some(f) = fam.iter().find(|f| f.bold == bold && f.italic == italic) {
            return Some(f.path.clone());
        }
        if let Some(f) = fam.iter().find(|f| !f.bold && !f.italic) {
            return Some(f.path.clone());
        }
        if let Some(f) = fam.first() {
            return Some(f.path.clone());
        }
        drop(l);
        // list not ready yet: guess the Windows file name
        let guess = match (family.to_lowercase().as_str(), bold, italic) {
            ("arial", false, false) => "arial.ttf",
            ("arial", true, false) => "arialbd.ttf",
            ("arial", false, true) => "ariali.ttf",
            ("arial", true, true) => "arialbi.ttf",
            _ => "arial.ttf",
        };
        for d in font_dirs() {
            let p = d.join(guess);
            if p.exists() {
                return Some(p);
            }
        }
        None
    }
    fn data(&mut self, family: &str, bold: bool, italic: bool) -> (Arc<Vec<u8>>, bool, bool) {
        if let Some(p) = self.find(family, bold, italic) {
            let (fb, fi) = {
                let l = self.list.lock().unwrap();
                l.iter().find(|f| f.path == p).map(|f| (f.bold, f.italic)).unwrap_or((bold, italic))
            };
            if let Some(d) = self.cache.get(&p) {
                return (d.clone(), fb, fi);
            }
            if let Ok(d) = std::fs::read(&p) {
                let d = Arc::new(d);
                self.cache.insert(p, d.clone());
                return (d, fb, fi);
            }
        }
        (Arc::new(epaint_default_fonts::UBUNTU_LIGHT.to_vec()), false, false)
    }

    /// Text outlines in local coordinates (mm, y up) around the anchor.
    pub fn text_polys(&mut self, t: &TextData) -> Vec<Poly> {
        let (data, got_bold, got_italic) = self.data(&t.font, t.bold, t.italic);
        let Ok(face) = ttf_parser::Face::parse(&data, 0) else { return vec![] };
        let cap = face.capital_height().map(|c| c as f64).unwrap_or(face.units_per_em() as f64 * 0.7);
        let scale = t.height / cap.max(1.0);
        let line_h = (face.ascender() as f64 - face.descender() as f64 + face.line_gap() as f64) * scale + t.vspace;
        let shear = if t.italic && !got_italic { 0.2 } else { 0.0 };
        let mut lines_polys: Vec<(Vec<Poly>, f64)> = vec![];
        for line in t.text.split('\n') {
            let mut x = 0.0;
            let mut polys = vec![];
            for ch in line.chars() {
                let Some(gid) = face.glyph_index(ch) else {
                    x += t.height * 0.5 + t.hspace;
                    continue;
                };
                let mut b = OutlineB { polys: vec![], cur: vec![], last: [0.0, 0.0], scale, ox: x, shear };
                face.outline_glyph(gid, &mut b);
                b.finish();
                polys.extend(b.polys);
                x += face.glyph_hor_advance(gid).unwrap_or(0) as f64 * scale + t.hspace;
            }
            lines_polys.push((polys, (x - t.hspace).max(0.0)));
        }
        let n = lines_polys.len();
        let total_h = t.height + (n.saturating_sub(1)) as f64 * line_h;
        let mut out = vec![];
        for (i, (polys, w)) in lines_polys.into_iter().enumerate() {
            let dx = match t.align_x {
                0 => 0.0,
                2 => -w,
                _ => -w / 2.0,
            };
            let base = -(i as f64) * line_h;
            let dy = match t.align_y {
                0 => -t.height,
                1 => -t.height + total_h / 2.0,
                2 => total_h - t.height,
                _ => 0.0,
            };
            for p in polys {
                out.push(Poly { pts: p.pts.iter().map(|q| [q[0] + dx, q[1] + base + dy]).collect(), closed: true });
            }
        }
        if t.bold && !got_bold {
            out = crate::gcode::offset_polys(&out, t.height * 0.03);
        }
        if t.welded {
            let mp = crate::gcode::polys_to_multipolygon(&[]);
            let _ = mp;
            out = weld(&out);
        }
        out
    }
}

/// Union of all closed outlines (glyph outlines with holes kept).
pub fn weld(polys: &[Poly]) -> Vec<Poly> {
    use geo::BooleanOps;
    // group: each outer ring with its holes via xor per glyph is hard to know; union by xor-ing nested and union of separate
    let mut acc: geo::MultiPolygon<f64> = geo::MultiPolygon::new(vec![]);
    let mp = crate::gcode::polys_to_multipolygon(polys);
    for p in mp.into_iter() {
        acc = acc.union(&p);
    }
    crate::gcode::multipolygon_to_polys(&acc)
}

fn scan_dir(d: &Path, out: &mut Vec<FontFile>, depth: usize) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 3 {
                scan_dir(&p, out, depth + 1);
            }
            continue;
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext != "ttf" && ext != "otf" {
            continue;
        }
        let Ok(data) = std::fs::read(&p) else { continue };
        let Ok(face) = ttf_parser::Face::parse(&data, 0) else { continue };
        let mut family = None;
        for n in face.names() {
            if n.name_id == ttf_parser::name_id::TYPOGRAPHIC_FAMILY || (n.name_id == ttf_parser::name_id::FAMILY && family.is_none()) {
                if let Some(s) = n.to_string() {
                    if n.name_id == ttf_parser::name_id::TYPOGRAPHIC_FAMILY || family.is_none() {
                        family = Some(s);
                    }
                }
            }
        }
        if let Some(family) = family {
            out.push(FontFile { family, path: p, bold: face.is_bold(), italic: face.is_italic() });
        }
    }
}

struct OutlineB {
    polys: Vec<Poly>,
    cur: Vec<P>,
    last: [f64; 2],
    scale: f64,
    ox: f64,
    shear: f64,
}

impl OutlineB {
    fn tp(&self, x: f32, y: f32) -> P {
        let y = y as f64 * self.scale;
        [x as f64 * self.scale + self.ox + y * self.shear, y]
    }
    fn finish(&mut self) {
        if self.cur.len() >= 3 {
            let mut pts = std::mem::take(&mut self.cur);
            if dist(pts[0], *pts.last().unwrap()) < 1e-6 {
                pts.pop();
            }
            self.polys.push(Poly { pts, closed: true });
        }
        self.cur.clear();
    }
}

impl ttf_parser::OutlineBuilder for OutlineB {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish();
        self.last = [x as f64, y as f64];
        let p = self.tp(x, y);
        self.cur.push(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.last = [x as f64, y as f64];
        let p = self.tp(x, y);
        self.cur.push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x0, y0) = (self.last[0] as f32, self.last[1] as f32);
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let mt = 1.0 - t;
            let px = mt * mt * x0 + 2.0 * mt * t * x1 + t * t * x;
            let py = mt * mt * y0 + 2.0 * mt * t * y1 + t * t * y;
            let p = self.tp(px, py);
            self.cur.push(p);
        }
        self.last = [x as f64, y as f64];
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (x0, y0) = (self.last[0] as f32, self.last[1] as f32);
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            let mt = 1.0 - t;
            let px = mt * mt * mt * x0 + 3.0 * mt * mt * t * x1 + 3.0 * mt * t * t * x2 + t * t * t * x;
            let py = mt * mt * mt * y0 + 3.0 * mt * mt * t * y1 + 3.0 * mt * t * t * y2 + t * t * t * y;
            let p = self.tp(px, py);
            self.cur.push(p);
        }
        self.last = [x as f64, y as f64];
    }
    fn close(&mut self) {
        self.finish();
    }
}
