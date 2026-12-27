// Designs from op-laser.com. Nothing is requested until the tab is opened.
use crate::app::*;
use crate::dialogs::open_url;
use crate::i18n::tr;
use crate::ui::elide;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SITE: &str = "https://op-laser.com";
/// Formats this program can open, best first.
const FORMATS: [&str; 3] = ["svg", "dxf", "cdr"];
const MAX_JSON: u64 = 2 << 20;
const MAX_THUMB: u64 = 4 << 20;
const MAX_FILE: u64 = 48 << 20;
/// Names used by the site, with the text shown here.
const CATEGORIES: [(&str, &str); 10] = [
    ("Decoración", "Decor"),
    ("Hogar y cocina", "Home and kitchen"),
    ("Llaveros y joyería", "Keychains and jewelry"),
    ("Cajas y encastres", "Boxes and joints"),
    ("Cartelería", "Signs"),
    ("Fiestas y regalos", "Parties and gifts"),
    ("Geométricos", "Geometric"),
    ("Naturaleza", "Nature"),
    ("Herramientas", "Tools"),
    ("Otros", "Other"),
];

#[derive(Clone, Debug, Deserialize)]
pub struct Design {
    id: i64,
    titulo: String,
    #[serde(default)]
    autor: String,
    ancho: Option<f64>,
    alto: Option<f64>,
    #[serde(default)]
    formatos: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Page {
    #[serde(rename = "hayMas")]
    more: bool,
    disenos: Vec<Design>,
}

#[derive(Clone, Debug, Deserialize)]
struct DesignFile {
    id: i64,
    nombre: String,
    formato: String,
}

#[derive(Debug, Deserialize)]
struct Detail {
    archivos: Vec<DesignFile>,
}

enum Msg {
    Page { search: u64, res: Result<Page, String> },
    Thumb { id: i64, img: Option<egui::ColorImage> },
    Files { load: u64, res: Result<Vec<DesignFile>, String> },
    Data { load: u64, ext: &'static str, res: Result<Vec<u8>, String> },
}

enum Thumb {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

struct Link {
    agent: ureq::Agent,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    thumbs: Sender<i64>,
}

#[derive(Default)]
pub struct Web {
    link: Option<Link>,
    query: String,
    typed_at: Option<Instant>,
    category: usize, // 0 = all, else CATEGORIES[i - 1]
    popular: bool,
    // current list
    search: u64,
    page: u32,
    more: bool,
    busy: bool,
    error: Option<String>,
    designs: Vec<Design>,
    thumbs: HashMap<i64, Thumb>,
    // design being loaded
    load: u64,
    loading: Option<Design>,
    choose: Vec<DesignFile>,
    load_error: Option<String>,
}

fn site() -> String {
    // checks of the test build can point at a local copy of the site
    #[cfg(debug_assertions)]
    if let Ok(s) = std::env::var("OPLASER_SITE") {
        return s;
    }
    SITE.to_string()
}

pub fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    // Windows: the system's own encryption and certificates
    let tls = if cfg!(windows) { TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build() } else { TlsConfig::default() };
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(concat!("OPLaser/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn get(agent: &ureq::Agent, url: &str, max: u64) -> Result<Vec<u8>, String> {
    let no_link = || tr("Could not connect to op-laser.com. Check your Internet connection.").to_string();
    let mut r = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(c) => format!("op-laser.com: error {c}"),
        _ => no_link(),
    })?;
    r.body_mut().with_config().limit(max).read_to_vec().map_err(|e| match e {
        ureq::Error::BodyExceedsLimit(_) => e.to_string(),
        _ => no_link(),
    })
}

fn get_json<T: serde::de::DeserializeOwned>(agent: &ureq::Agent, url: &str) -> Result<T, String> {
    serde_json::from_slice(&get(agent, url, MAX_JSON)?).map_err(|e| format!("op-laser.com: {e}"))
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn list_url(site: &str, query: &str, category: &str, popular: bool, page: u32) -> String {
    let mut u = format!("{site}/api/disenos?pagina={page}");
    if !query.trim().is_empty() {
        u += &format!("&q={}", encode(query.trim()));
    }
    if !category.is_empty() {
        u += &format!("&categoria={}", encode(category));
    }
    if popular {
        u += "&orden=descargas";
    }
    u
}

fn decode_thumb(data: &[u8]) -> Option<egui::ColorImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(6000);
    limits.max_image_height = Some(6000);
    limits.max_alloc = Some(200 << 20);
    r.limits(limits);
    let img = r.decode().ok()?.thumbnail(360, 360).to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &img))
}

/// The files this program can open: all those of the best format available.
fn usable(files: Vec<DesignFile>) -> Vec<DesignFile> {
    for f in FORMATS {
        let v: Vec<DesignFile> = files.iter().filter(|a| a.formato == f).cloned().collect();
        if !v.is_empty() {
            return v;
        }
    }
    vec![]
}

impl Web {
    fn connect(&mut self, ctx: &egui::Context) {
        if self.link.is_some() {
            return;
        }
        let agent = agent();
        let (tx, rx) = channel();
        let (thumbs, queue) = channel::<i64>();
        let queue = Arc::new(Mutex::new(queue));
        for _ in 0..4 {
            let (agent, tx, queue, ctx) = (agent.clone(), tx.clone(), queue.clone(), ctx.clone());
            std::thread::spawn(move || {
                loop {
                    let id = match queue.lock() {
                        Ok(q) => q.recv(),
                        Err(_) => return,
                    };
                    let Ok(id) = id else { return };
                    let img = get(&agent, &format!("{}/vista/{id}", site()), MAX_THUMB).ok().and_then(|d| decode_thumb(&d));
                    if tx.send(Msg::Thumb { id, img }).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        self.link = Some(Link { agent, tx, rx, thumbs });
        self.restart(ctx);
    }

    fn spawn(&self, ctx: &egui::Context, job: impl FnOnce(&ureq::Agent) -> Msg + Send + 'static) {
        let Some(l) = &self.link else { return };
        let (agent, tx, ctx) = (l.agent.clone(), l.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(job(&agent));
            ctx.request_repaint();
        });
    }

    fn restart(&mut self, ctx: &egui::Context) {
        self.search += 1;
        self.page = 0;
        self.designs.clear();
        self.typed_at = None;
        self.thumbs.retain(|_, t| !matches!(t, Thumb::Failed));
        self.next_page(ctx);
    }

    fn next_page(&mut self, ctx: &egui::Context) {
        self.busy = true;
        self.error = None;
        let search = self.search;
        let cat = if self.category == 0 { "" } else { CATEGORIES[self.category - 1].0 };
        let url = list_url(&site(), &self.query, cat, self.popular, self.page + 1);
        self.spawn(ctx, move |a| Msg::Page { search, res: get_json(a, &url) });
    }

    fn start_load(&mut self, ctx: &egui::Context, d: Design) {
        self.load += 1;
        self.load_error = None;
        self.choose.clear();
        let (load, id) = (self.load, d.id);
        self.loading = Some(d);
        self.spawn(ctx, move |a| Msg::Files { load, res: get_json::<Detail>(a, &format!("{}/api/disenos/{id}", site())).map(|d| usable(d.archivos)) });
    }

    fn fetch_file(&mut self, ctx: &egui::Context, f: &DesignFile) {
        self.choose.clear();
        let (load, id) = (self.load, f.id);
        let Some(ext) = FORMATS.into_iter().find(|x| *x == f.formato) else { return };
        self.spawn(ctx, move |a| Msg::Data { load, ext, res: get(a, &format!("{}/descargar/{id}", site()), MAX_FILE) });
    }

    fn fail_load(&mut self, e: String) {
        let t = self.loading.take().map(|d| d.titulo).unwrap_or_default();
        self.load_error = Some(format!("{t}: {e}"));
    }
}

impl App {
    pub fn web_poll(&mut self, ctx: &egui::Context) {
        if self.view == View::Web {
            self.web.connect(ctx);
        }
        loop {
            let Some(m) = self.web.link.as_ref().and_then(|l| l.rx.try_recv().ok()) else { break };
            let w = &mut self.web;
            match m {
                Msg::Page { search, res } if search == w.search => {
                    w.busy = false;
                    match res {
                        Ok(p) => {
                            w.page += 1;
                            w.more = p.more;
                            for d in p.disenos {
                                // a design published meanwhile shifts the pages: skip the ones already listed
                                if !w.designs.iter().any(|x| x.id == d.id) {
                                    w.designs.push(d);
                                }
                            }
                        }
                        Err(e) => w.error = Some(e),
                    }
                }
                Msg::Thumb { id, img } => {
                    let t = match img {
                        Some(i) => Thumb::Ready(ctx.load_texture(format!("web{id}"), i, egui::TextureOptions::LINEAR)),
                        None => Thumb::Failed,
                    };
                    w.thumbs.insert(id, t);
                }
                Msg::Files { load, res } if load == w.load && w.loading.is_some() => match res {
                    Ok(f) if f.is_empty() => w.fail_load(tr("This design has no SVG, DXF or CDR file").into()),
                    Ok(f) if f.len() == 1 => w.fetch_file(ctx, &f[0]),
                    Ok(f) => w.choose = f,
                    Err(e) => w.fail_load(e),
                },
                Msg::Data { load, ext, res } if load == w.load && w.loading.is_some() => match res {
                    Ok(data) => self.web_import(ext, &data),
                    Err(e) => w.fail_load(e),
                },
                _ => {} // answer to an earlier search or a cancelled load
            }
        }
    }

    fn web_import(&mut self, ext: &str, data: &[u8]) {
        let p = std::env::temp_dir().join(format!("oplaser-{}-{}.{ext}", std::process::id(), self.web.load));
        if let Err(e) = std::fs::write(&p, data) {
            self.web.fail_load(e.to_string());
            return;
        }
        let before = self.doc.shapes.len();
        self.message = None;
        self.import_file(p.clone());
        let _ = std::fs::remove_file(&p);
        if self.doc.shapes.len() == before {
            let e = self.message.take().map(|m| m.0).unwrap_or_else(|| tr("the drawing is empty").into());
            self.web.fail_load(e);
            return;
        }
        let title = self.web.loading.take().map(|d| d.titulo).unwrap_or_default();
        self.set_tool(Tool::Select); // also goes back to the drawing
        self.fit_frames = 4;
        let fill = self.message.take().map(|m| m.0);
        let mut m = format!("{} {title}", tr("Design loaded:"));
        let b = self.sel_bbox();
        if b.max[0] - b.min[0] > self.dev.width || b.max[1] - b.min[1] > self.dev.height {
            m += &format!(". {}", tr("It is larger than your work area"));
        } else if let Some(f) = fill {
            m += &format!(". {f}");
        }
        self.flash(m);
    }

    pub fn web_view(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let w = &mut self.web;
        let mut restart = false;
        egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut w.query).hint_text(tr("Search designs")).desired_width(210.0).char_limit(80));
                if r.changed() {
                    w.typed_at = Some(Instant::now());
                }
                if let Some(t) = w.typed_at {
                    let wait = Duration::from_millis(500);
                    if t.elapsed() >= wait || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        restart = true;
                    } else {
                        ctx.request_repaint_after(wait - t.elapsed());
                    }
                }
                let name = |i: usize| if i == 0 { tr("All") } else { tr(CATEGORIES[i - 1].1) };
                egui::ComboBox::from_id_salt("webcat").width(150.0).selected_text(format!("{}: {}", tr("Category"), name(w.category))).height(320.0).show_ui(ui, |ui| {
                    for i in 0..=CATEGORIES.len() {
                        restart |= ui.selectable_value(&mut w.category, i, name(i)).changed();
                    }
                });
                egui::ComboBox::from_id_salt("weborder").width(120.0).selected_text(if w.popular { tr("Most downloaded") } else { tr("Newest") }).show_ui(ui, |ui| {
                    restart |= ui.selectable_value(&mut w.popular, false, tr("Newest")).changed();
                    restart |= ui.selectable_value(&mut w.popular, true, tr("Most downloaded")).changed();
                });
                restart |= ui.button(tr("Refresh")).clicked();
                ui.hyperlink_to("op-laser.com", SITE);
            });
            if let Some(e) = &w.load_error {
                ui.colored_label(Color32::from_rgb(180, 30, 30), e);
            }
        });
        if restart {
            w.restart(&ctx);
        }
        ui.separator();

        let mut load = None;
        let mut more = false;
        egui::ScrollArea::vertical().id_salt(("web", w.search)).auto_shrink([false, false]).show(ui, |ui| {
            const GAP: f32 = 12.0;
            let full = ui.available_width() - GAP; // room for the scroll bar
            let cols = ((full - GAP) / (190.0 + GAP)).floor().max(1.0);
            let cw = ((full - GAP) / cols - GAP).floor();
            let size = vec2(cw, cw * 0.86 + 84.0);
            let rows = w.designs.len().div_ceil(cols as usize);
            let (area, _) = ui.allocate_exact_size(vec2(full, rows as f32 * (size.y + GAP) + GAP), Sense::hover());
            for (i, d) in w.designs.iter().enumerate() {
                let (c, r) = ((i % cols as usize) as f32, (i / cols as usize) as f32);
                let card = Rect::from_min_size(area.min + vec2(GAP + c * (cw + GAP), GAP + r * (size.y + GAP)), size);
                if !ui.is_rect_visible(card) {
                    continue;
                }
                let thumb = w.thumbs.entry(d.id).or_insert_with(|| {
                    if let Some(l) = &w.link {
                        let _ = l.thumbs.send(d.id);
                    }
                    Thumb::Loading
                });
                let busy = w.loading.as_ref().map(|l| l.id);
                if design_card(ui, card, d, thumb, busy) {
                    load = Some(d.clone());
                }
            }
            ui.vertical_centered(|ui| {
                if w.busy {
                    ui.spinner();
                } else if let Some(e) = &w.error {
                    ui.add_space(20.0);
                    ui.label(e);
                    more = ui.button(tr("Try again")).clicked();
                } else if w.designs.is_empty() {
                    ui.add_space(20.0);
                    ui.label(tr("No designs found"));
                } else if w.more {
                    // reached the end of the list: ask for the next page
                    let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    more = ui.is_rect_visible(r);
                }
                ui.add_space(12.0);
            });
        });
        if more {
            w.next_page(&ctx);
        }
        if let Some(d) = load {
            w.start_load(&ctx, d);
        }

        if !w.choose.is_empty() {
            let mut pick = None;
            let mut cancel = false;
            egui::Window::new(tr("Which file do you want to load?")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(&ctx, |ui| {
                for f in &w.choose {
                    if ui.button(&f.nombre).clicked() {
                        pick = Some(f.clone());
                    }
                }
                ui.separator();
                cancel = ui.button(tr("Cancel")).clicked();
            });
            if let Some(f) = pick {
                w.fetch_file(&ctx, &f);
            } else if cancel {
                w.choose.clear();
                w.loading = None;
            }
        }
    }
}

/// Draws one design; true when its button is pressed.
fn design_card(ui: &mut Ui, card: Rect, d: &Design, thumb: &Thumb, busy: Option<i64>) -> bool {
    let p = ui.painter().with_clip_rect(card.intersect(ui.clip_rect()));
    let pic = Rect::from_min_max(card.min, pos2(card.max.x, card.max.y - 84.0));
    p.rect_filled(card, 4.0, Color32::from_gray(247));
    p.rect_filled(pic.shrink(1.0), 4.0, Color32::WHITE);
    p.rect_stroke(card, 4.0, Stroke::new(1.0, Color32::from_gray(205)), StrokeKind::Inside);
    match thumb {
        Thumb::Ready(t) => {
            let s = t.size_vec2();
            let k = ((pic.width() - 12.0) / s.x).min((pic.height() - 12.0) / s.y);
            p.image(t.id(), Rect::from_center_size(pic.center(), s * k), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        Thumb::Loading => {
            p.text(pic.center(), Align2::CENTER_CENTER, tr("Loading..."), FontId::proportional(12.0), Color32::from_gray(150));
        }
        Thumb::Failed => {
            p.text(pic.center(), Align2::CENTER_CENTER, "—", FontId::proportional(18.0), Color32::from_gray(150));
        }
    }
    let x = card.left() + 8.0;
    let wmax = card.width() - 16.0;
    let title_font = FontId::proportional(14.0);
    let small = FontId::proportional(11.5);
    p.text(pos2(x, pic.bottom() + 6.0), Align2::LEFT_TOP, elide(ui, &d.titulo, &title_font, wmax), title_font, Color32::from_gray(20));
    let mut info = String::new();
    if let (Some(a), Some(b)) = (d.ancho, d.alto) {
        info = format!("{a:.0} × {b:.0} mm");
    }
    if !d.autor.is_empty() {
        info += &format!("{}{} {}", if info.is_empty() { "" } else { " · " }, tr("by"), d.autor);
    }
    p.text(pos2(x, pic.bottom() + 26.0), Align2::LEFT_TOP, elide(ui, &info, &small, wmax), small, Color32::from_gray(95));
    let usable = d.formatos.iter().any(|f| FORMATS.contains(&f.as_str()));
    let label = match busy {
        Some(id) if id == d.id => tr("Loading..."),
        _ if usable => tr("Load"),
        _ => tr("See on the web"),
    };
    let r = Rect::from_min_max(pos2(x, card.bottom() - 36.0), pos2(card.right() - 8.0, card.bottom() - 8.0));
    let mut inner = ui.new_child(egui::UiBuilder::new().id_salt(("web", d.id)).max_rect(r));
    let b = inner.add_enabled_ui(busy.is_none(), |ui| {
        let b = if usable { egui::Button::new(egui::RichText::new(label).color(Color32::WHITE)).fill(Color32::from_rgb(8, 125, 168)) } else { egui::Button::new(label) };
        ui.add_sized(r.size(), b).on_hover_text(&d.titulo).clicked()
    });
    if b.inner && !usable {
        open_url(&format!("{SITE}/diseno/{}", d.id));
        return false;
    }
    b.inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(list_url("s", " árbol & nieve ", "Llaveros y joyería", true, 2), "s/api/disenos?pagina=2&q=%C3%A1rbol%20%26%20nieve&categoria=Llaveros%20y%20joyer%C3%ADa&orden=descargas");
        assert_eq!(list_url("s", "", "", false, 1), "s/api/disenos?pagina=1");
    }

    #[test]
    fn answers_of_the_site() {
        let p: Page = serde_json::from_str(r#"{"pagina":1,"hayMas":true,"disenos":[{"id":3,"titulo":"A","autor":"L","ancho":null,"alto":10.5,"formatos":["dxf","svg"],"vista":"/vista/3","es_foto":0}]}"#).unwrap();
        assert!(p.more && p.disenos[0].ancho.is_none() && p.disenos[0].alto == Some(10.5));
        let f = |n: &str, e: &str| DesignFile { id: 1, nombre: n.into(), formato: e.into() };
        let u = usable(vec![f("a.pdf", "pdf"), f("a.dxf", "dxf"), f("a.svg", "svg"), f("b.svg", "svg")]);
        assert_eq!(u.iter().map(|x| x.nombre.as_str()).collect::<Vec<_>>(), ["a.svg", "b.svg"]);
        assert!(usable(vec![f("a.pdf", "pdf")]).is_empty());
    }
}
