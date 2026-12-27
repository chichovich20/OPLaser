// CorelDRAW (.cdr) import: shapes and curves, from version 4 up to the current ones.
//
// CDR is an undocumented format. The layout of its records was worked out by the libcdr project
// (https://wiki.documentfoundation.org/DLP/Libraries/libcdr) and this reader is based on its code, so
// this file, unlike the rest of the program, is under the Mozilla Public License 2.0:
// https://mozilla.org/MPL/2.0/
//
// A CDR is a tree of records (RIFF). Until X3 it is the file itself; from X4 on it is inside a zip, and
// from X6 on the tree only points to where each record's data is in other files of that zip.
// Records that can't be understood are skipped, so one odd object does not lose the whole drawing.
use crate::model::*;
use std::collections::HashMap;

/// What was found in a CDR file.
#[derive(Default)]
pub struct CdrDrawing {
    /// Outline (or else fill) color and lines, in mm with y up, from the bottom left of the page.
    pub shapes: Vec<([u8; 3], Vec<Poly>)>,
    /// For each shape: it only has a fill, without an outline.
    pub filled: Vec<bool>,
    /// Things this reader does not import.
    pub texts: usize,
    pub images: usize,
    pub others: usize,
    /// Pages with something drawn. Only the first one is imported.
    pub pages: usize,
}

const MAX_UNPACKED: usize = 400 << 20;
const MAX_DEPTH: usize = 60;
/// How far, in mm, the lines may be from the true curve.
const TOLERANCE: f64 = 0.005;

pub fn import_cdr(data: &[u8]) -> Result<CdrDrawing, &'static str> {
    let bad = || "not a CorelDRAW file, or it is protected";
    let mut root = std::borrow::Cow::Borrowed(data);
    let mut streams = vec![];
    if data.starts_with(b"PK") {
        let zip = Zip::open(data).ok_or_else(bad)?;
        if let Some(d) = zip.read("content/riffData.cdr") {
            root = d.into();
        } else {
            root = zip.read("content/root.dat").ok_or_else(bad)?.into();
            let list = zip.read("content/dataFileList.dat").unwrap_or_default();
            for name in String::from_utf8_lossy(&list).split('\n').filter(|n| !n.is_empty()) {
                streams.push(zip.read(&format!("content/data/{}", name.trim_end_matches('\r'))).unwrap_or_default());
            }
        }
    }
    if !root.starts_with(b"RIFF") || root.len() < 12 || !root[8..11].eq_ignore_ascii_case(b"cdr") {
        return Err(bad());
    }
    let mut rd = Reader { streams, version: 0, page: [0.0; 2], fills: HashMap::new(), outlines: HashMap::new(), palette: HashMap::new(), out: CdrDrawing::default(), page_on: false, page_start: false, page_used: false, first_page_done: false };
    rd.walk(&root, &[], 0, None);
    if rd.version < 400 {
        return Err("this CorelDRAW version is too old (save it as version 5 or later)");
    }
    let [w, h] = rd.page;
    let mut out = rd.out;
    // in the file, the center of the page is the origin
    for (_, polys) in &mut out.shapes {
        for q in polys.iter_mut().flat_map(|p| p.pts.iter_mut()) {
            *q = [q[0] + w / 2.0, q[1] + h / 2.0];
        }
    }
    Ok(out)
}

// ---------------- zip ----------------

struct Zip<'a> {
    data: &'a [u8],
    /// name -> (method, packed size, unpacked size, local header position)
    files: HashMap<String, (u16, usize, usize, usize)>,
}

impl<'a> Zip<'a> {
    fn open(data: &'a [u8]) -> Option<Self> {
        let from = data.len().saturating_sub(66_000);
        let end = from + data[from..].windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let mut c = Cur { b: data, p: end + 10 };
        let n = c.u16()?;
        c.skip(4)?;
        c.p = c.u32()? as usize;
        let mut files = HashMap::new();
        for _ in 0..n {
            let h = c.p;
            if data.get(h..h + 4)? != b"PK\x01\x02" {
                break;
            }
            let mut e = Cur { b: data, p: h + 10 };
            let method = e.u16()?;
            e.skip(8)?;
            let (packed, size) = (e.u32()? as usize, e.u32()? as usize);
            let (nl, xl, cl) = (e.u16()? as usize, e.u16()? as usize, e.u16()? as usize);
            e.skip(8)?;
            let local = e.u32()? as usize;
            let name = String::from_utf8_lossy(data.get(h + 46..h + 46 + nl)?).into_owned();
            files.insert(name, (method, packed, size, local));
            c.p = h + 46 + nl + xl + cl;
        }
        Some(Zip { data, files })
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        let &(method, packed, size, local) = self.files.get(name)?;
        let mut c = Cur { b: self.data, p: local.checked_add(26)? };
        let start = local + 30 + c.u16()? as usize + c.u16()? as usize;
        let raw = self.data.get(start..start.checked_add(packed)?)?;
        match method {
            0 => Some(raw.to_vec()),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, size.min(MAX_UNPACKED)).ok(),
            _ => None,
        }
    }
}

// ---------------- reading numbers ----------------

#[derive(Clone, Copy)]
struct Cur<'a> {
    b: &'a [u8],
    p: usize,
}

impl Cur<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let r = self.b.get(self.p..self.p.checked_add(N)?)?.try_into().ok()?;
        self.p += N;
        Some(r)
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        self.p = self.p.checked_add(n)?;
        (self.p <= self.b.len()).then_some(())
    }
    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    fn f64(&mut self) -> Option<f64> {
        self.take().map(f64::from_le_bytes).filter(|v| v.is_finite())
    }
    /// A count, offset or id: 16 bits before version 6.
    fn uint(&mut self, v: u32) -> Option<usize> {
        if v < 600 { self.u16().map(|x| x as usize) } else { self.u32().map(|x| x as usize) }
    }
    /// A length in mm.
    fn coord(&mut self, v: u32) -> Option<f64> {
        if v < 600 { self.u16().map(|x| x as i16 as f64 * 0.0254) } else { self.u32().map(|x| x as i32 as f64 / 10_000.0) }
    }
    /// Radians.
    fn angle(&mut self, v: u32) -> Option<f64> {
        let deg = if v < 600 { self.u16()? as i16 as f64 / 10.0 } else { self.u32()? as i32 as f64 / 1e6 };
        Some(deg.to_radians())
    }
}

// ---------------- records ----------------

struct Outline {
    visible: bool,
    color: Color,
}

#[derive(Clone, Copy)]
struct Color {
    model: u16,
    value: u32,
}

/// The object being read.
#[derive(Default)]
struct Obj {
    path: Vec<Seg>,
    polygon: Option<Polygon>,
    xf: Vec<[f64; 6]>,
    fill: Option<u32>,
    outline: Option<u32>,
    kind: Option<usize>,
}

#[derive(Clone, Copy)]
enum Seg {
    Move(P),
    Line(P),
    Cubic(P, P, P),
    /// center, radii, start and end angle (counterclockwise)
    Arc(P, P, f64, f64),
    Close,
}

/// A polygon or star: one side, repeated around the center.
struct Polygon {
    sides: usize,
    next: usize,
    r: P,
    c: P,
}

struct Reader {
    streams: Vec<Vec<u8>>,
    version: u32,
    page: [f64; 2],
    fills: HashMap<u32, Color>,
    outlines: HashMap<u32, Outline>,
    palette: HashMap<u32, Color>,
    out: CdrDrawing,
    /// inside a page that is visible (not the master page)
    page_on: bool,
    page_start: bool,
    page_used: bool,
    first_page_done: bool,
}

impl Reader {
    fn walk(&mut self, b: &[u8], sizes: &[u32], depth: usize, mut obj: Option<&mut Obj>) {
        if depth > MAX_DEPTH {
            return;
        }
        let mut p = 0;
        loop {
            while p < b.len() && b[p] == 0 {
                p += 1;
            }
            if p + 8 > b.len() {
                return;
            }
            let id: [u8; 4] = b[p..p + 4].try_into().unwrap();
            let mut len = u32::from_le_bytes(b[p + 4..p + 8].try_into().unwrap());
            if let Some(l) = sizes.get(len as usize) {
                len = *l;
            }
            p += 8;
            let end = (p + len as usize).min(b.len());
            let rec = &b[p..end];
            if (&id == b"RIFF" || &id == b"LIST") && rec.len() >= 4 {
                self.list(rec[..4].try_into().unwrap(), &rec[4..], sizes, depth, obj.as_deref_mut());
            } else if let Some((data, start)) = self.locate(rec) {
                let c = Cur { b: &data, p: start };
                let _ = self.record(&id, c, obj.as_deref_mut());
            }
            p = end.max(p);
        }
    }

    /// The record's data: inside the record, or in another file of the zip from X6 on.
    fn locate<'a>(&self, rec: &'a [u8]) -> Option<(std::borrow::Cow<'a, [u8]>, usize)> {
        if self.version >= 1600 && rec.len() == 16 {
            let mut c = Cur { b: rec, p: 0 };
            let (file, len, pos) = (c.u32()?, c.u32()? as usize, c.u32()? as usize);
            if file == u32::MAX {
                return Some((rec.into(), 8));
            }
            let s = self.streams.get(file as usize)?;
            return Some((s.get(pos..pos.checked_add(len)?)?.to_vec().into(), 0));
        }
        Some((rec.into(), 0))
    }

    fn list(&mut self, kind: [u8; 4], body: &[u8], sizes: &[u32], depth: usize, obj: Option<&mut Obj>) {
        match &kind {
            b"cmpr" => {
                // packed records, followed by the packed table of their sizes
                let unpack = || -> Option<(Vec<u8>, Vec<u32>)> {
                    let mut c = Cur { b: body, p: 0 };
                    let n = c.u32()? as usize;
                    c.skip(12)?;
                    if &c.take::<4>()? != b"CPng" {
                        return None;
                    }
                    c.skip(4)?;
                    let z = |d: &[u8]| miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(d, MAX_UNPACKED).ok();
                    let data = z(body.get(c.p..c.p.checked_add(n)?)?)?;
                    let table = z(&body[c.p + n..])?;
                    Some((data, table.chunks_exact(4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).collect()))
                };
                if let Some((data, table)) = unpack() {
                    self.walk(&data, &table, depth + 1, obj);
                }
            }
            b"page" => {
                self.page_on = false;
                self.page_used = false;
                self.page_start = true;
                self.walk(body, sizes, depth + 1, None);
                self.page_on = false;
                if self.page_used {
                    self.first_page_done = true;
                }
            }
            b"obj " => {
                let mut o = Obj::default();
                self.walk(body, sizes, depth + 1, Some(&mut o));
                self.finish(o);
            }
            // fill patterns and the contents of PowerClips; names and styles
            b"vect" | b"clpt" | b"stlt" => {}
            k => {
                if depth == 0 && k[..3].eq_ignore_ascii_case(b"cdr") {
                    self.version = match k[3] {
                        b' ' => 300,
                        c @ b'1'..=b'9' => 100 * (c - b'0') as u32,
                        c @ b'A'..=b'Z' => 100 * (c - 0x37) as u32,
                        _ => 0,
                    };
                }
                self.walk(body, sizes, depth + 1, obj);
            }
        }
    }

    fn record(&mut self, id: &[u8; 4], mut c: Cur, obj: Option<&mut Obj>) -> Option<()> {
        let v = self.version;
        match id {
            b"vrsn" => self.version = c.u16()? as u32,
            b"mcfg" => {
                c.skip(match v {
                    1300.. => 12,
                    900.. => 4,
                    600..700 => 0x1c,
                    _ => 0,
                })?;
                let size = [c.coord(v)?.abs(), c.coord(v)?.abs()];
                if self.page == [0.0; 2] && size.iter().all(|s| *s < 100_000.0) {
                    self.page = size;
                }
            }
            b"flgs" => {
                // the first flags of a page say if it is the hidden master page
                if self.page_start {
                    self.page_start = false;
                    self.page_on = c.u32()? & 0x00ff_0000 == 0;
                }
            }
            b"fild" | b"fill" => {
                let id = c.u32()?;
                if v >= 1300 {
                    c.skip(8)?;
                }
                if c.u16()? == 1 {
                    c.skip(if v >= 1300 { 13 } else { 2 })?;
                    self.fills.insert(id, color(&mut c, v)?);
                }
            }
            b"outl" => {
                let id = c.u32()?;
                if v >= 1300 {
                    let mut n = 0;
                    loop {
                        c.skip(n)?;
                        let k = c.u32()?;
                        n = c.u32()? as usize;
                        if k == 1 {
                            break;
                        }
                    }
                }
                let kind = c.u16()?;
                c.skip(4)?;
                if (600..1300).contains(&v) {
                    c.skip(2)?;
                }
                c.coord(v)?;
                c.skip(if v >= 600 { 4 } else { 2 })?;
                c.angle(v)?;
                c.skip(match v {
                    1300.. => 46,
                    600.. => 52,
                    _ => 0,
                })?;
                let color = color(&mut c, v)?;
                self.outlines.insert(id, Outline { visible: kind & 1 == 0, color });
            }
            b"uidr" => {
                c.skip(4)?;
                let id = c.u32()?;
                c.skip(36)?;
                self.palette.insert(id, color(&mut c, v)?);
            }
            b"loda" | b"lobj" => object_data(obj?, c, v)?,
            b"trfd" => {
                let t = transforms(c, v)?;
                if !t.is_empty() {
                    obj?.xf = t;
                }
            }
            _ => {}
        }
        Some(())
    }

    /// The object is complete: add its lines to the drawing.
    fn finish(&mut self, mut o: Obj) {
        if !self.page_on {
            return;
        }
        if !self.page_used && (!o.path.is_empty() || o.kind.is_some()) {
            self.page_used = true;
            self.out.pages += 1;
        }
        if self.first_page_done {
            return;
        }
        if o.path.is_empty() {
            match o.kind {
                Some(4 | 6) => self.out.texts += 1,
                Some(5) => self.out.images += 1,
                Some(_) => self.out.others += 1,
                None => {}
            }
            return;
        }
        if let Some(g) = &o.polygon {
            o.path = g.build(&o.path);
        }
        let mut polys = flatten(&o.path);
        for q in polys.iter_mut().flat_map(|p| p.pts.iter_mut()) {
            for t in &o.xf {
                *q = [t[0] * q[0] + t[1] * q[1] + t[2], t[3] * q[0] + t[4] * q[1] + t[5]];
            }
        }
        polys.retain(|p| p.pts.iter().flatten().all(|x| x.is_finite() && x.abs() < 1e6));
        if polys.is_empty() {
            return;
        }
        let line = o.outline.and_then(|i| self.outlines.get(&i)).filter(|l| l.visible).map(|l| l.color);
        let c = line.or_else(|| o.fill.and_then(|i| self.fills.get(&i)).copied());
        let rgb = c.map(|c| self.rgb(c)).unwrap_or([0, 0, 0]);
        self.out.filled.push(line.is_none() && c.is_some());
        self.out.shapes.push((rgb, polys));
    }

    fn rgb(&self, c: Color) -> [u8; 3] {
        let c = if c.model == 0x19 { self.palette.get(&(c.value & 0xffff)).copied().unwrap_or(c) } else { c };
        let [a, b, d, e] = c.value.to_le_bytes();
        let cmyk = |max: f64| {
            let k = 1.0 - (e as f64 / max).min(1.0);
            [a, b, d].map(|x| (255.0 * (1.0 - (x as f64 / max).min(1.0)) * k).round() as u8)
        };
        // hue as pure color, then the function that applies the rest
        let hue = || {
            let h = (u16::from_le_bytes([a, b]) % 360) as f64;
            let ramp = |center: f64| {
                let t = ((h - center).rem_euclid(360.0)).min((center - h).rem_euclid(360.0));
                ((120.0 - t) / 60.0).clamp(0.0, 1.0)
            };
            [ramp(0.0), ramp(120.0), ramp(240.0)]
        };
        match c.model {
            1 | 2 | 0x15 => cmyk(100.0),
            3 | 0x11 => cmyk(255.0),
            4 => [255 - a, 255 - b, 255 - d],
            5 => [d, b, a],
            6 => {
                let (s, v) = (d as f64 / 255.0, e as f64 / 255.0);
                hue().map(|x| (255.0 * (1.0 - s + s * x) * v).round() as u8)
            }
            7 => {
                let (l, s) = (d as f64 / 255.0, e as f64 / 255.0);
                hue().map(|x| (255.0 * (l + s * (2.0 * x - 1.0) * l.min(1.0 - l))).round().clamp(0.0, 255.0) as u8)
            }
            8 => [if a != 0 { 0 } else { 255 }; 3],
            9 => [a; 3],
            // Lab and others: only light or dark
            0x0c | 0x12 => [a; 3],
            _ => [0; 3],
        }
    }
}

fn color(c: &mut Cur, v: u32) -> Option<Color> {
    let mut model = c.u16()?;
    if v < 500 {
        let part = [c.u16()? as u8, c.u16()? as u8, c.u16()? as u8, c.u16()? as u8];
        return Some(Color { model, value: u32::from_le_bytes(part) });
    }
    if model == 1 && v >= 1300 {
        model = 0x19;
    }
    if model == 0x1e {
        model = 0x19; // files damaged by a bug of version X7
    } else {
        c.skip(6)?;
    }
    Some(Color { model, value: c.u32()? })
}

fn transforms(c: Cur, v: u32) -> Option<Vec<[f64; 6]>> {
    let at = |off: usize| Cur { b: c.b, p: c.p.saturating_add(off) };
    let mut h = c;
    h.uint(v)?;
    let n = h.uint(v)?;
    let mut offs = at(h.uint(v)?);
    let mut out = vec![];
    for _ in 0..n.min(c.b.len()) {
        let mut a = at(offs.uint(v)?);
        if v >= 1300 {
            a.skip(8)?;
        }
        if a.u16()? != 8 {
            continue;
        }
        let mut t = [0.0; 6];
        if v >= 500 {
            if v >= 600 {
                a.skip(6)?;
            }
            for x in &mut t {
                *x = a.f64()?;
            }
            let mm = if v < 600 { 0.0254 } else { 1.0 / 10_000.0 };
            t[2] *= mm;
            t[5] *= mm;
        } else {
            for (i, x) in t.iter_mut().enumerate() {
                let n = a.u32()? as i32 as f64;
                *x = if i % 3 == 2 { n * 0.0254 } else { n / 65536.0 };
            }
        }
        out.push(t);
    }
    Some(out)
}

fn object_data(o: &mut Obj, c: Cur, v: u32) -> Option<()> {
    let at = |off: usize| Cur { b: c.b, p: c.p.saturating_add(off) };
    let mut h = c;
    h.uint(v)?;
    let n = h.uint(v)?.min(c.b.len());
    let (mut offs, mut kinds) = (at(h.uint(v)?), at(h.uint(v)?));
    let kind = h.uint(v)?;
    o.kind = Some(kind);
    let offs: Vec<usize> = (0..n).map_while(|_| offs.uint(v)).collect();
    let mut kinds: Vec<usize> = (0..n).map_while(|_| kinds.uint(v)).collect();
    kinds.reverse(); // stored backwards
    if offs.len() != kinds.len() {
        return None;
    }
    for (off, what) in offs.into_iter().zip(kinds) {
        let mut a = at(off);
        match what {
            0x1e => {
                let path = match kind {
                    1 => rectangle(&mut a, v),
                    2 => ellipse(&mut a, v),
                    3 | 0x14 => {
                        let n = a.u16();
                        n.and_then(|n| {
                            a.skip(2)?;
                            points(&mut a, v, n as usize)
                        })
                    }
                    0x25 => (|| {
                        a.skip(4)?;
                        let n = a.u16()? as usize + a.u16()? as usize;
                        a.skip(16)?;
                        points(&mut a, v, n)
                    })(),
                    _ => None,
                };
                o.path.extend(path.unwrap_or_default());
            }
            0x14 => o.fill = a.u32().filter(|x| *x != 0),
            0x0a => o.outline = a.u32().filter(|x| *x != 0),
            0x2af8 if kind == 0x14 => o.polygon = polygon(&mut a, v),
            _ => {}
        }
    }
    Some(())
}

// ---------------- shapes ----------------

fn points(c: &mut Cur, v: u32, n: usize) -> Option<Vec<Seg>> {
    let each = if v < 600 { 5 } else { 9 };
    let n = n.min(c.b.len().saturating_sub(c.p) / each);
    let mut pts = Vec::with_capacity(n);
    for _ in 0..n {
        pts.push([c.coord(v)?, c.coord(v)?]);
    }
    let mut out = vec![];
    let mut ctrl: Vec<P> = vec![];
    for p in pts {
        let t = c.u8()?;
        match t & 0xc0 {
            0 => out.push(Seg::Move(p)),
            0x40 => out.push(Seg::Line(p)),
            0x80 if ctrl.len() >= 2 => out.push(Seg::Cubic(ctrl[0], ctrl[1], p)),
            0x80 => out.push(Seg::Line(p)),
            _ => {
                ctrl.push(p);
                continue;
            }
        }
        ctrl.clear();
        if t & 8 != 0 && t & 0xc0 != 0 {
            out.push(Seg::Close);
        }
    }
    Some(out)
}

fn rectangle(c: &mut Cur, v: u32) -> Option<Vec<Seg>> {
    // corner radii, in the order of the file: from the one at (x, 0) on
    let mut r = [0.0; 4];
    let (mut sx, mut sy, mut corner) = (1.0, 1.0, 0);
    let (x, y);
    if v < 1500 {
        x = c.coord(v)?;
        y = c.coord(v)?;
        r[0] = c.coord(v)?;
        for i in 1..4 {
            r[i] = if v < 900 { r[0] } else { c.coord(v)? };
        }
    } else {
        x = c.f64()? / 10_000.0;
        y = c.f64()? / 10_000.0;
        let one = |s: f64| if s == 0.0 { 1.0 } else { s };
        sx = one(c.f64()?);
        sy = one(c.f64()?);
        let in_mm = c.u8()? != 0;
        c.skip(7)?;
        let unit = if in_mm { 1.0 / 10_000.0 } else { (x * sx).abs().min((y * sy).abs()) / 2.0 };
        for i in 0..4 {
            r[i] = c.f64()? * unit;
            if i == 0 {
                corner = c.u8()?;
                c.skip(15)?;
            } else if i < 3 {
                c.skip(16)?;
            }
        }
    }
    // the corners, going around, with the radius of each one
    let pts = [([0.0, 0.0], r[3]), ([0.0, y], r[2]), ([x, y], r[1]), ([x, 0.0], r[0])];
    let mut out = vec![];
    for i in 0..4 {
        let (p, r) = pts[i];
        let (prev, next) = (pts[(i + 3) % 4].0, pts[(i + 1) % 4].0);
        let toward = |q: P, d: f64| -> P { [p[0] + (q[0] - p[0]).signum() * if q[0] == p[0] { 0.0 } else { d / sx.abs() }, p[1] + (q[1] - p[1]).signum() * if q[1] == p[1] { 0.0 } else { d / sy.abs() }] };
        let add = |out: &mut Vec<Seg>, q: P| out.push(if out.is_empty() { Seg::Move(q) } else { Seg::Line(q) });
        if r <= 0.0 {
            add(&mut out, p);
            continue;
        }
        let (a, b) = (toward(prev, r), toward(next, r));
        add(&mut out, a);
        const K: f64 = 0.5522847498;
        let inner = [a[0] + b[0] - p[0], a[1] + b[1] - p[1]];
        let mix = |u: P, w: P| [u[0] + (w[0] - u[0]) * K, u[1] + (w[1] - u[1]) * K];
        match corner {
            0 => out.push(Seg::Cubic(mix(a, p), mix(b, p), b)),
            1 => out.push(Seg::Cubic(mix(a, inner), mix(b, inner), b)),
            _ => out.push(Seg::Line(b)),
        }
    }
    out.push(Seg::Close);
    Some(out)
}

fn ellipse(c: &mut Cur, v: u32) -> Option<Vec<Seg>> {
    use std::f64::consts::TAU;
    let (x, y) = (c.coord(v)?, c.coord(v)?);
    let (a, mut b) = (c.angle(v)?.rem_euclid(TAU), c.angle(v)?.rem_euclid(TAU));
    let pie = c.uint(v)? != 0;
    let center = [x / 2.0, y / 2.0];
    let r = [(x / 2.0).abs(), -(y / 2.0).abs()];
    let full = (a - b).abs() < 1e-9;
    if b <= a {
        b += TAU;
    }
    let start = [center[0] + r[0] * a.cos(), center[1] + r[1] * a.sin()];
    let mut out = vec![Seg::Move(start), Seg::Arc(center, r, a, b)];
    if pie && !full {
        out.push(Seg::Line(center));
    }
    if pie || full {
        out.push(Seg::Close);
    }
    Some(out)
}

fn polygon(c: &mut Cur, v: u32) -> Option<Polygon> {
    if v < 1300 {
        c.skip(4)?;
    }
    let sides = c.u32()? as usize;
    let mut next = c.u32()? as usize;
    let other = c.u32()? as usize;
    if next <= 1 {
        next = other;
    }
    if v >= 1300 {
        c.skip(4)?;
    }
    Some(Polygon { sides, next, r: [c.f64()?, c.f64()?], c: [c.coord(v)?, c.coord(v)?] })
}

impl Polygon {
    fn build(&self, side: &[Seg]) -> Vec<Seg> {
        if self.sides == 0 || self.sides > 1000 || self.next > self.sides {
            return side.to_vec();
        }
        let step = std::f64::consts::TAU / self.sides as f64;
        let place = |turn: usize| {
            let (s, c) = (turn as f64 * step).sin_cos();
            move |p: P| -> P { [(c * p[0] + s * p[1]) * self.r[0] + self.c[0], (c * p[1] - s * p[0]) * self.r[1] + self.c[1]] }
        };
        // a star can be several closed figures
        let rings = if self.next > 0 && self.sides % self.next == 0 { self.next } else { 1 };
        let mut out = vec![];
        for ring in 0..rings {
            for i in 0..self.sides / rings {
                let f = place(ring + i * self.next);
                for (k, s) in side.iter().enumerate() {
                    match *s {
                        // each side starts where the previous one ended
                        Seg::Move(_) if i > 0 && k == 0 => {}
                        Seg::Move(p) => out.push(Seg::Move(f(p))),
                        Seg::Line(p) => out.push(Seg::Line(f(p))),
                        Seg::Cubic(a, b, p) => out.push(Seg::Cubic(f(a), f(b), f(p))),
                        Seg::Arc(..) | Seg::Close => {}
                    }
                }
            }
            out.push(Seg::Close);
        }
        out
    }
}

fn flatten(path: &[Seg]) -> Vec<Poly> {
    fn end(cur: &mut Vec<P>, out: &mut Vec<Poly>, closed: bool) {
        let mut pts = std::mem::take(cur);
        pts.dedup_by(|a, b| dist(*a, *b) < 1e-6);
        if pts.len() < 2 {
            return;
        }
        let joined = pts.len() > 2 && dist(pts[0], pts[pts.len() - 1]) < 1e-3;
        if joined {
            pts.pop();
        }
        out.push(Poly { closed: closed || joined, pts });
    }
    let mut out = vec![];
    let mut cur: Vec<P> = vec![];
    for s in path {
        match *s {
            Seg::Move(p) => {
                end(&mut cur, &mut out, false);
                cur.push(p);
            }
            Seg::Line(p) => cur.push(p),
            Seg::Cubic(a, b, p) => {
                let o = *cur.last().unwrap_or(&a);
                // steps needed to stay within TOLERANCE of the curve
                let bend = |u: P, v: P, w: P| (u[0] - 2.0 * v[0] + w[0]).hypot(u[1] - 2.0 * v[1] + w[1]);
                let n = (0.75 * bend(o, a, b).max(bend(a, b, p)) / TOLERANCE).sqrt().ceil().clamp(1.0, 1000.0) as usize;
                for i in 1..=n {
                    let t = i as f64 / n as f64;
                    let m = 1.0 - t;
                    let w = [m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t];
                    cur.push([0, 1].map(|k| w[0] * o[k] + w[1] * a[k] + w[2] * b[k] + w[3] * p[k]));
                }
            }
            Seg::Arc(c, r, a, b) => {
                let big = r[0].abs().max(r[1].abs()).max(1e-3);
                let step = 2.0 * (1.0 - (TOLERANCE / big).min(0.1)).acos();
                // a multiple of 4, so that a whole ellipse reaches its exact width and height
                let n = 4 * ((b - a) / step / 4.0).ceil().clamp(2.0, 500.0) as usize;
                for i in 1..=n {
                    let t = a + (b - a) * i as f64 / n as f64;
                    cur.push([c[0] + r[0] * t.cos(), c[1] + r[1] * t.sin()]);
                }
            }
            Seg::Close => {
                let start = cur.first().copied();
                end(&mut cur, &mut out, true);
                cur.extend(start);
            }
        }
    }
    end(&mut cur, &mut out, false);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: &[u8], data: &[u8]) -> Vec<u8> {
        let mut r = id.to_vec();
        r.extend((data.len() as u32).to_le_bytes());
        r.extend(data);
        r
    }
    fn list(kind: &[u8], items: &[Vec<u8>]) -> Vec<u8> {
        rec(if kind.starts_with(b"CDR") { b"RIFF" } else { b"LIST" }, &[kind.to_vec(), items.concat()].concat())
    }
    fn ints(v: &[i32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }
    fn mm(v: &[f64]) -> Vec<u8> {
        ints(&v.iter().map(|x| (x * 10_000.0) as i32).collect::<Vec<_>>())
    }
    /// An object with one block of coordinates, an outline and other blocks.
    fn object(kind: i32, coords: Vec<u8>, extra: Option<(i32, Vec<u8>)>) -> Vec<u8> {
        let mut blocks = vec![(0x1e, coords), (0x0a, ints(&[7]))];
        blocks.extend(extra);
        let n = blocks.len();
        let mut pos = 20 + 8 * n;
        let mut offs = vec![];
        for b in &blocks {
            offs.push(pos as i32);
            pos += b.1.len();
        }
        let mut d = ints(&[pos as i32, n as i32, 20, 20 + 4 * n as i32, kind]);
        d.extend(ints(&offs));
        d.extend(ints(&blocks.iter().rev().map(|b| b.0).collect::<Vec<_>>()));
        d.extend(blocks.into_iter().flat_map(|b| b.1));
        // moved 5 mm to the right
        let mut t = ints(&[72, 1, 12, 16]);
        t.extend([8, 0, 0, 0, 0, 0, 0, 0]);
        t.extend([1.0, 0.0, 50_000.0, 0.0, 1.0, 0.0f64].iter().flat_map(|x| x.to_le_bytes()));
        list(b"obj ", &[rec(b"loda", &d), list(b"trfl", &[rec(b"trfd", &t)])])
    }
    fn sample() -> Vec<u8> {
        let mut outline = ints(&[7]);
        outline.extend([0; 8]);
        outline.extend([0; 12 + 52]);
        outline.extend([2, 0, 0, 0, 0, 0, 0, 0, 0, 100, 100, 0]); // red, as CMYK
        let curve = [vec![4, 0, 0, 0], mm(&[0.0, 0.0, 10.0, 0.0, 10.0, 10.0, 0.0, 0.0]), vec![0, 0x40, 0x40, 0x48]].concat();
        let side = [vec![2, 0, 0, 0], mm(&[0.0, 1.0, 0.8660254, 0.5]), vec![0, 0x40]].concat();
        let mut hexagon = ints(&[0, 6, 1, 1]);
        hexagon.extend([10_000.0 / 10_000.0 * 10.0, 10.0f64].iter().flat_map(|x| x.to_le_bytes()));
        hexagon.extend(mm(&[0.0, 0.0]));
        list(b"CDRB", &[
            rec(b"vrsn", &[0x4c, 4]),
            list(b"doc ", &[rec(b"mcfg", &[ints(&[0]), mm(&[210.0, 297.0])].concat()), rec(b"outl", &outline)]),
            list(b"page", &[rec(b"flgs", &ints(&[0x1_0000])), object(1, mm(&[1.0; 6]), None)]),
            list(b"page", &[
                rec(b"flgs", &ints(&[0])),
                object(3, curve, None),
                object(1, mm(&[40.0, 20.0, 5.0, 0.0, 0.0, 0.0]), None),
                object(2, [mm(&[30.0, 10.0]), ints(&[0, 0, 0])].concat(), None),
                object(0x14, side, Some((0x2af8, hexagon))),
                object(4, vec![], None),
            ]),
            list(b"page", &[rec(b"flgs", &ints(&[0])), object(1, mm(&[1.0; 6]), None)]),
        ])
    }

    #[test]
    fn reads_the_shapes_of_a_cdr() {
        let d = import_cdr(&sample()).unwrap();
        assert_eq!((d.shapes.len(), d.texts, d.images, d.others, d.pages), (4, 1, 0, 0, 2));
        assert!(d.shapes.iter().all(|s| s.0 == [255, 0, 0]));
        let size = |i: usize| {
            let p = &d.shapes[i].1[0].pts;
            let f = |k: usize| (p.iter().map(|q| q[k]).fold(f64::MAX, f64::min), p.iter().map(|q| q[k]).fold(f64::MIN, f64::max));
            [f(0).0, f(0).1, f(1).0, f(1).1].map(|x| (x * 100.0).round() / 100.0)
        };
        assert_eq!(size(0), [110.0, 120.0, 148.5, 158.5]);
        assert_eq!(size(1), [110.0, 150.0, 148.5, 168.5]);
        assert_eq!(size(2), [110.0, 140.0, 148.5, 158.5]);
        assert_eq!(size(3), [101.34, 118.66, 138.5, 158.5]);
        assert_eq!((d.shapes[0].1[0].pts.len(), d.shapes[3].1[0].pts.len()), (3, 6));
        assert!(d.shapes.iter().all(|s| s.1.len() == 1 && s.1[0].closed));
        // the rounded corner is 5 mm
        assert!(d.shapes[1].1[0].pts.iter().all(|p| dist(*p, [150.0, 148.5]) > 2.0));
    }

    #[test]
    fn damaged_files_do_not_crash() {
        let good = sample();
        assert!(import_cdr(b"").is_err() && import_cdr(b"PK").is_err() && import_cdr(&good[..11]).is_err());
        let mut seed = 1u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize
        };
        for i in 0..20_000 {
            let mut b = good.clone();
            for _ in 0..1 + next() % 4 {
                let p = next() % b.len();
                b[p] = [0, 0xff, 0x7f, next() as u8][next() % 4];
            }
            if i % 3 == 0 {
                b.truncate(next() % b.len());
            }
            let _ = import_cdr(&b);
        }
    }
}
