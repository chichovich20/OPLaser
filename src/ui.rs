// Menus, toolbars, left toolbox, colour palette and status bar.
use crate::app::*;
use crate::i18n::tr;
use crate::icons::{self, Ic};
use crate::model::*;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};

pub fn icon_button(ui: &mut Ui, ic: Ic, tip: &str, enabled: bool, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        if enabled && resp.hovered() {
            ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(229, 241, 251));
            ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, Color32::from_rgb(160, 200, 235)), StrokeKind::Inside);
        }
        let col = if enabled { Color32::from_gray(25) } else { Color32::from_gray(170) };
        icons::draw(ui.painter(), rect.shrink(size * 0.14), ic, col);
    }
    resp.on_hover_text(tip)
}

pub fn tool_button(ui: &mut Ui, ic: Ic, tip: &str, active: bool) -> egui::Response {
    let size = 30.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if active {
        ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(204, 228, 247));
        ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, Color32::from_rgb(0, 120, 215)), StrokeKind::Inside);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(229, 241, 251));
    }
    icons::draw(ui.painter(), rect.shrink(6.0), ic, Color32::from_gray(15));
    resp.on_hover_text(tip)
}

/// Pill-style toggle like the original's switches.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str, on_color: Color32) -> egui::Response {
    toggle_sized(ui, on, label, on_color, f32::INFINITY)
}

/// Like `toggle`, but never wider than the space left (long labels end in "…"),
/// so it can't push a panel past the window edge.
pub fn toggle_fit(ui: &mut Ui, on: &mut bool, label: &str, on_color: Color32) -> egui::Response {
    let room = ui.available_width();
    toggle_sized(ui, on, label, on_color, room)
}

fn toggle_sized(ui: &mut Ui, on: &mut bool, label: &str, on_color: Color32, max_w: f32) -> egui::Response {
    let font = egui::FontId::proportional(12.5);
    let natural = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font.clone(), Color32::BLACK).size().x);
    let room = (max_w - 24.0).max(20.0);
    let shown = if natural > room { elide(ui, label, &font, room) } else { label.to_string() };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(18.0 + 6.0 + natural.min(room), 16.0), Sense::click());
    if shown != label {
        resp = resp.on_hover_text(label);
    }
    let label = shown.as_str();
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let pill = Rect::from_min_size(pos2(rect.left(), rect.center().y - 5.5), vec2(18.0, 11.0));
    let bg = if *on { on_color } else { Color32::from_gray(120) };
    ui.painter().rect_filled(pill, 5.5, bg);
    let kx = if *on { pill.right() - 5.5 } else { pill.left() + 5.5 };
    ui.painter().circle_filled(pos2(kx, pill.center().y), 4.0, Color32::from_gray(235));
    ui.painter().text(pos2(pill.right() + 6.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.5), Color32::from_gray(20));
    resp
}

pub fn gradient_header(ui: &mut Ui, title: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let mut mesh = egui::Mesh::default();
    let c0 = Color32::from_rgb(8, 14, 28);
    let c1 = Color32::from_rgb(10, 72, 112);
    let c2 = Color32::from_rgb(8, 145, 195);
    let mid = pos2(rect.left() + rect.width() * 0.45, rect.top());
    let add = |mesh: &mut egui::Mesh, a: egui::Pos2, b: egui::Pos2, ca: Color32, cb: Color32| {
        let i = mesh.vertices.len() as u32;
        mesh.colored_vertex(pos2(a.x, rect.top()), ca);
        mesh.colored_vertex(pos2(b.x, rect.top()), cb);
        mesh.colored_vertex(pos2(b.x, rect.bottom()), cb);
        mesh.colored_vertex(pos2(a.x, rect.bottom()), ca);
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    };
    add(&mut mesh, rect.left_top(), mid, c0, c1);
    add(&mut mesh, mid, rect.right_top(), c1, c2);
    ui.painter().add(egui::Shape::mesh(mesh));
    ui.painter().text(pos2(rect.left() + 6.0, rect.center().y), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(12.5), Color32::WHITE);
    // float / close glyphs
    let r = rect.right();
    ui.painter().rect_stroke(Rect::from_min_size(pos2(r - 32.0, rect.top() + 6.0), vec2(8.0, 7.0)), 0.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
    ui.painter().line_segment([pos2(r - 13.0, rect.top() + 6.0), pos2(r - 6.0, rect.top() + 13.0)], Stroke::new(1.5, Color32::WHITE));
    ui.painter().line_segment([pos2(r - 6.0, rect.top() + 6.0), pos2(r - 13.0, rect.top() + 13.0)], Stroke::new(1.5, Color32::WHITE));
    resp
}

pub fn tab_bar<T: PartialEq + Copy>(ui: &mut Ui, cur: &mut T, items: &[(T, &str)]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::hover());
    ui.painter().line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, Color32::from_gray(200)));
    // natural widths; squeeze the padding, then the text, so every tab fits inside the panel
    let text_w: Vec<f32> = items.iter().map(|(_, l)| ui.fonts_mut(|f| f.layout_no_wrap(l.to_string(), egui::FontId::proportional(12.0), Color32::BLACK).size().x)).collect();
    let n = items.len().max(1) as f32;
    let total_text: f32 = text_w.iter().sum();
    let pad = ((rect.width() - total_text) / n).clamp(6.0, 22.0);
    let shrink = if total_text + pad * n > rect.width() { ((rect.width() - pad * n) / total_text).max(0.3) } else { 1.0 };
    let painter = ui.painter().with_clip_rect(rect);
    let mut x = rect.left();
    for (i, (v, label)) in items.iter().enumerate() {
        let w = text_w[i] * shrink + pad;
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(w, 20.0));
        let resp = ui.interact(r, ui.scope_id().with(label), Sense::click());
        let resp = if shrink < 1.0 { resp.on_hover_text(*label) } else { resp };
        let sel = *cur == *v;
        if sel {
            painter.rect_filled(r, 0.0, Color32::WHITE);
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_gray(200)), StrokeKind::Inside);
        } else if resp.hovered() {
            painter.rect_filled(r, 0.0, Color32::from_rgb(229, 241, 251));
        }
        let font = egui::FontId::proportional(12.0);
        let shown = elide(ui, label, &font, w - 4.0);
        painter.text(r.center(), egui::Align2::CENTER_CENTER, shown, font, Color32::from_gray(20));
        if resp.clicked() {
            *cur = *v;
        }
        x += w;
    }
}

/// Shortens `text` with "…" so it fits in `max_w` pixels.
pub fn elide(ui: &Ui, text: &str, font: &egui::FontId, max_w: f32) -> String {
    let width = |s: &str| ui.fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), Color32::BLACK).size().x);
    if width(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 0 {
        n -= 1;
        let s: String = chars[..n].iter().collect::<String>().trim_end().to_string() + "…";
        if width(&s) <= max_w {
            return s;
        }
    }
    String::new()
}

fn sep(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(7.0, 28.0), Sense::hover());
    ui.painter().line_segment([pos2(r.center().x, r.top() + 3.0), pos2(r.center().x, r.bottom() - 3.0)], Stroke::new(1.0, Color32::from_gray(200)));
}

impl App {
    pub fn menu_bar(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(tr("File"), |ui| {
                if ui.button(tr("New")).clicked() {
                    self.replace_doc(Replace::New);
                    ui.close();
                }
                if ui.button(tr("Open...")).clicked() {
                    self.replace_doc(Replace::Open);
                    ui.close();
                }
                if ui.button(tr("Import...")).clicked() {
                    self.view = View::Design;
                    self.import_dialog();
                    ui.close();
                }
                if ui.button(tr("Load designs from the web")).clicked() {
                    self.view = View::Web;
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Save")).clicked() {
                    self.save_project(false);
                    ui.close();
                }
                if ui.button(tr("Save As...")).clicked() {
                    self.save_project(true);
                    ui.close();
                }
                if ui.button(tr("Export SVG...")).clicked() {
                    self.export_svg();
                    ui.close();
                }
                if ui.button(tr("Save GCode...")).clicked() {
                    self.save_gcode();
                    ui.close();
                }
                if ui.button(tr("Run GCode file...")).clicked() {
                    self.run_gcode_file();
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Exit")).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    ui.close();
                }
            });
            ui.menu_button(tr("Edit"), |ui| {
                if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(tr("Undo"))).clicked() {
                    self.do_undo();
                    ui.close();
                }
                if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(tr("Redo"))).clicked() {
                    self.do_redo();
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Select All")).clicked() {
                    self.select_all();
                    ui.close();
                }
                if ui.button(tr("Cut")).clicked() {
                    self.cut();
                    ui.close();
                }
                if ui.button(tr("Copy")).clicked() {
                    self.copy();
                    ui.close();
                }
                if ui.button(tr("Paste")).clicked() {
                    self.paste(5.0);
                    ui.close();
                }
                if ui.button(tr("Duplicate")).clicked() {
                    self.duplicate();
                    ui.close();
                }
                if ui.button(tr("Delete")).clicked() {
                    self.delete_selection();
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Convert to Path")).clicked() {
                    self.convert_to_path();
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Device Settings")).clicked() {
                    self.show_devices = true;
                    ui.close();
                }
                if ui.button(tr("Machine Settings (GRBL $$)")).clicked() {
                    self.open_machine_settings();
                    ui.close();
                }
                if ui.button(tr("Settings")).clicked() {
                    self.show_settings = true;
                    ui.close();
                }
            });
            ui.menu_button(tr("Tools"), |ui| {
                for (t, l) in [
                    (Tool::Select, "Select"),
                    (Tool::Line, "Draw Lines"),
                    (Tool::Rect, "Rectangle"),
                    (Tool::Ellipse, "Ellipse"),
                    (Tool::Polygon, "Polygon"),
                    (Tool::Text, "Text"),
                    (Tool::Nodes, "Edit Nodes"),
                    (Tool::Position, "Position Laser"),
                ] {
                    if ui.button(tr(l)).clicked() {
                        self.set_tool(t);
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button(tr("Material Test...")).clicked() {
                    self.material.open = true;
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Offset Shapes...")).clicked() {
                    self.show_offset = true;
                    ui.close();
                }
                if ui.button(tr("Weld Shapes")).clicked() {
                    self.boolean(0);
                    ui.close();
                }
                if ui.button(tr("Boolean Union")).clicked() {
                    self.boolean(1);
                    ui.close();
                }
                if ui.button(tr("Boolean Subtract")).clicked() {
                    self.boolean(2);
                    ui.close();
                }
                if ui.button(tr("Boolean Intersection")).clicked() {
                    self.boolean(3);
                    ui.close();
                }
                if ui.button(tr("Round Corners")).clicked() {
                    self.round_corners();
                    ui.close();
                }
                if ui.button(tr("Adjust Image...")).clicked() {
                    self.show_image = true;
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Rotary Setup...")).clicked() {
                    self.open_rotary_setup();
                    ui.close();
                }
            });
            ui.menu_button(tr("Arrange"), |ui| {
                if ui.button(tr("Group")).clicked() {
                    self.group();
                    ui.close();
                }
                if ui.button(tr("Ungroup")).clicked() {
                    self.ungroup();
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Mirror Horizontal")).clicked() {
                    self.mirror(true);
                    ui.close();
                }
                if ui.button(tr("Mirror Vertical")).clicked() {
                    self.mirror(false);
                    ui.close();
                }
                if ui.button(tr("Rotate 90° Clockwise")).clicked() {
                    self.rotate_sel(90.0);
                    ui.close();
                }
                if ui.button(tr("Rotate 90° Counter-Clockwise")).clicked() {
                    self.rotate_sel(-90.0);
                    ui.close();
                }
                ui.separator();
                for (k, l) in [
                    (0u8, "Align Left"),
                    (1, "Align Centers Horizontally"),
                    (2, "Align Right"),
                    (3, "Align Top"),
                    (4, "Align Centers Vertically"),
                    (5, "Align Bottom"),
                    (7, "Move to Page Center"),
                ] {
                    if ui.button(tr(l)).clicked() {
                        self.align(k);
                        ui.close();
                    }
                }
                if ui.button(tr("Distribute Horizontally")).clicked() {
                    self.distribute(true);
                    ui.close();
                }
                if ui.button(tr("Distribute Vertically")).clicked() {
                    self.distribute(false);
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Grid Array...")).clicked() {
                    self.show_array = true;
                    ui.close();
                }
                if ui.button(tr("Circular Array...")).clicked() {
                    self.show_circ_array = true;
                    ui.close();
                }
            });
            ui.menu_button(tr("Window"), |ui| {
                for (t, l) in [(RightTab::Cuts, "Cuts / Layers"), (RightTab::Move, "Move"), (RightTab::Console, "Console"), (RightTab::Camera, "Camera Control"), (RightTab::VarText, "Variable Text")] {
                    if ui.button(tr(l)).clicked() {
                        self.right_tab = t;
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button(tr("Preview")).clicked() {
                    self.make_preview();
                    ui.close();
                }
                if ui.button(tr("Zoom to Page")).clicked() {
                    self.view_init = false;
                    ui.close();
                }
            });
            ui.menu_button(tr("Language"), |ui| {
                if ui.radio(!self.spanish, "English").clicked() {
                    self.spanish = false;
                    self.settings_dirty = true;
                    ui.close();
                }
                if ui.radio(self.spanish, "Español").clicked() {
                    self.spanish = true;
                    self.settings_dirty = true;
                    ui.close();
                }
            });
            ui.menu_button(tr("Help"), |ui| {
                if ui.button(tr("Connecting your laser (USB drivers)")).clicked() {
                    self.show_driver = true;
                    ui.close();
                }
                if crate::update::available() && ui.button(tr("Check for updates")).clicked() {
                    self.update.start(ui.ctx(), true);
                    ui.close();
                }
                if ui.button(tr("About")).clicked() {
                    self.show_about = true;
                    ui.close();
                }
            });
        });
    }

    pub fn set_tool(&mut self, t: Tool) {
        self.view = View::Design;
        self.tool = t;
        self.pen_points.clear();
        self.drag = Drag::None;
    }

    pub fn main_toolbar(&mut self, ui: &mut Ui) {
        // wraps onto a second row when the window is too narrow, so no button is cut off
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(4.0);
            let s = 29.0;
            let has_sel = !self.sel.is_empty();
            if icon_button(ui, Ic::New, tr("New"), true, s).clicked() {
                self.replace_doc(Replace::New);
            }
            if icon_button(ui, Ic::Open, tr("Open"), true, s).clicked() {
                self.replace_doc(Replace::Open);
            }
            if icon_button(ui, Ic::Save, tr("Save"), true, s).clicked() {
                self.save_project(false);
            }
            if icon_button(ui, Ic::Import, tr("Import"), true, s).clicked() {
                self.import_dialog();
            }
            sep(ui);
            if icon_button(ui, Ic::Undo, tr("Undo"), true, s).clicked() {
                self.do_undo();
            }
            if icon_button(ui, Ic::Redo, tr("Redo"), true, s).clicked() {
                self.do_redo();
            }
            sep(ui);
            if icon_button(ui, Ic::Copy, tr("Copy"), true, s).clicked() {
                self.copy();
            }
            if icon_button(ui, Ic::Cut, tr("Cut"), true, s).clicked() {
                self.cut();
            }
            if icon_button(ui, Ic::Paste, tr("Paste"), true, s).clicked() {
                self.paste(5.0);
            }
            if icon_button(ui, Ic::Delete, tr("Delete"), true, s).clicked() {
                self.delete_selection();
            }
            sep(ui);
            if icon_button(ui, Ic::Move, tr("Pan view (middle mouse drag)"), true, s).clicked() {
                self.view_init = false;
            }
            if icon_button(ui, Ic::ZoomFit, tr("Zoom to selection"), true, s).clicked() {
                self.zoom_to_selection();
            }
            if icon_button(ui, Ic::ZoomIn, tr("Zoom In"), true, s).clicked() {
                self.zoom_by(1.25, None);
            }
            if icon_button(ui, Ic::ZoomOut, tr("Zoom Out"), true, s).clicked() {
                self.zoom_by(0.8, None);
            }
            if icon_button(ui, Ic::ZoomSel, tr("Zoom to Page"), true, s).clicked() {
                self.view_init = false;
            }
            if icon_button(ui, Ic::Camera, tr("Camera (not available)"), true, s).clicked() {
                self.right_tab = RightTab::Camera;
            }
            sep(ui);
            if icon_button(ui, Ic::Preview, tr("Preview"), true, s).clicked() {
                self.make_preview();
            }
            sep(ui);
            if icon_button(ui, Ic::Settings, tr("Settings"), true, s).clicked() {
                self.show_settings = true;
            }
            if icon_button(ui, Ic::Tools, tr("Machine Settings (GRBL $$)"), true, s).clicked() {
                self.open_machine_settings();
            }
            let rot = icon_button(ui, Ic::Rotary, tr("Rotary Setup..."), true, s);
            if self.dev.rotary.enabled {
                ui.painter().circle_filled(rot.rect.right_top() + vec2(-5.0, 5.0), 3.5, Color32::from_rgb(45, 160, 70));
            }
            if rot.clicked() {
                self.open_rotary_setup();
            }
            sep(ui);
            if icon_button(ui, Ic::Group, tr("Group"), true, s).clicked() {
                self.group();
            }
            if icon_button(ui, Ic::Ungroup, tr("Ungroup"), true, s).clicked() {
                self.ungroup();
            }
            sep(ui);
            if icon_button(ui, Ic::MirrorH, tr("Mirror Horizontal"), true, s).clicked() {
                self.mirror(true);
            }
            if icon_button(ui, Ic::MirrorV, tr("Mirror Vertical"), true, s).clicked() {
                self.mirror(false);
            }
            if icon_button(ui, Ic::Send, tr("Rotate 90° Clockwise"), true, s).clicked() {
                self.rotate_sel(90.0);
            }
            sep(ui);
            if icon_button(ui, Ic::Target, tr("Move laser to selection"), true, s).clicked() {
                let b = self.sel_bbox();
                if b.is_valid() {
                    let a = b.anchor(self.job_origin);
                    self.go_to(a[0], a[1]);
                }
            }
            if icon_button(ui, Ic::AlignCenter, tr("Move to Page Center"), true, s).clicked() {
                self.align(7);
            }
            if icon_button(ui, Ic::AlignLeft, tr("Align Left"), true, s).clicked() {
                self.align(0);
            }
            if icon_button(ui, Ic::AlignHCenter, tr("Align Centers Horizontally"), true, s).clicked() {
                self.align(1);
            }
            if icon_button(ui, Ic::AlignTop, tr("Align Top"), true, s).clicked() {
                self.align(3);
            }
            if icon_button(ui, Ic::AlignVCenter, tr("Align Centers Vertically"), true, s).clicked() {
                self.align(4);
            }
            if icon_button(ui, Ic::DistH, tr("Distribute Horizontally"), true, s).clicked() {
                self.distribute(true);
            }
            if icon_button(ui, Ic::DistV, tr("Distribute Vertically"), true, s).clicked() {
                self.distribute(false);
            }
            let _ = has_sel;
        });
    }

    fn unit(&self) -> (&'static str, f64) {
        if self.units_mm { ("mm", 1.0) } else { ("in", 1.0 / 25.4) }
    }

    /// True when the text options don't fit beside the position/size boxes and go on a second row.
    pub fn numeric_two_rows(&self, avail_w: f32) -> bool {
        self.numeric_needed_w > avail_w - 4.0
    }

    pub fn numeric_toolbar(&mut self, ui: &mut Ui) {
        let two_rows = self.numeric_two_rows(ui.available_width());
        let mut part1_w = 0.0;
        let mut text_w = 0.0;
        ui.horizontal_top(|ui| {
            let x0 = ui.cursor().left();
            self.position_boxes(ui);
            part1_w = ui.cursor().left() - x0;
            if !two_rows {
                ui.add_space(8.0);
                text_w = ui.scope(|ui| self.text_toolbar(ui)).response.rect.width();
            }
        });
        if two_rows {
            ui.add_space(3.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.spacing_mut().interact_size.y = 19.0;
                ui.add_space(6.0);
                text_w = ui.scope(|ui| self.text_toolbar(ui)).response.rect.width();
            });
        }
        self.numeric_needed_w = part1_w + 8.0 + text_w + 6.0;
        if std::env::var("OPLASER_DEBUG").is_ok() {
            eprintln!("numeric toolbar: part1 {part1_w:.0} text {text_w:.0} avail {:.0} two_rows {two_rows}", ui.available_width());
        }
    }

    fn position_boxes(&mut self, ui: &mut Ui) {
        let b = self.sel_bbox();
        let valid = b.is_valid();
        let (u, k) = self.unit();
        let gray = Color32::from_gray(120);
        {
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.spacing_mut().interact_size.y = 19.0;
            // position / size
            egui::Grid::new("numgrid").spacing(vec2(4.0, 2.0)).show(ui, |ui| {
                let a = if valid { b.anchor(self.anchor) } else { [0.0, 0.0] };
                let mut x = a[0] * k;
                let mut y = a[1] * k;
                let mut w = if valid { b.w() * k } else { 0.0 };
                let mut h = if valid { b.h() * k } else { 0.0 };
                ui.colored_label(gray, "XPos");
                let rx = ui.add_enabled(valid, egui::DragValue::new(&mut x).speed(0.1).fixed_decimals(3).min_decimals(3));
                ui.colored_label(gray, u);
                let lock_r = ui.allocate_exact_size(vec2(20.0, 18.0), Sense::click());
                ui.colored_label(gray, tr("Width"));
                let rw = ui.add_enabled(valid, egui::DragValue::new(&mut w).speed(0.1).fixed_decimals(3).range(0.0..=100000.0));
                ui.colored_label(gray, u);
                let mut pw = 100.0;
                let rpw = ui.add_enabled(valid, egui::DragValue::new(&mut pw).speed(0.5).fixed_decimals(3).suffix(""));
                ui.colored_label(gray, "%");
                ui.end_row();
                ui.colored_label(gray, "YPos");
                let ry = ui.add_enabled(valid, egui::DragValue::new(&mut y).speed(0.1).fixed_decimals(3));
                ui.colored_label(gray, u);
                ui.label("");
                ui.colored_label(gray, tr("Height"));
                let rh = ui.add_enabled(valid, egui::DragValue::new(&mut h).speed(0.1).fixed_decimals(3).range(0.0..=100000.0));
                ui.colored_label(gray, u);
                let mut ph = 100.0;
                let rph = ui.add_enabled(valid, egui::DragValue::new(&mut ph).speed(0.5).fixed_decimals(3));
                ui.colored_label(gray, "%");
                ui.end_row();

                // lock icon spans
                let (lr, lresp) = lock_r;
                icons::draw(ui.painter(), Rect::from_center_size(lr.center() + vec2(0.0, 11.0), vec2(15.0, 17.0)), if self.lock_ratio { Ic::Lock } else { Ic::Unlock }, Color32::from_gray(90));
                if lresp.on_hover_text(tr("Lock aspect ratio")).clicked() {
                    self.lock_ratio = !self.lock_ratio;
                }
                if valid {
                    let started = rx.drag_started() || ry.drag_started() || rw.drag_started() || rh.drag_started() || rpw.drag_started() || rph.drag_started();
                    let gained = rx.gained_focus() || ry.gained_focus() || rw.gained_focus() || rh.gained_focus() || rpw.gained_focus() || rph.gained_focus();
                    if started || gained {
                        self.checkpoint();
                    }
                    if rx.changed() || ry.changed() {
                        let xf = Affine::translate(x / k - a[0], y / k - a[1]);
                        self.transform_selection(&xf);
                    }
                    let mut sx = 1.0;
                    let mut sy = 1.0;
                    if rw.changed() && b.w() > 1e-9 && w > 0.0 {
                        sx = (w / k) / b.w();
                        if self.lock_ratio {
                            sy = sx;
                        }
                    }
                    if rh.changed() && b.h() > 1e-9 && h > 0.0 {
                        sy = (h / k) / b.h();
                        if self.lock_ratio {
                            sx = sy;
                        }
                    }
                    if rpw.changed() {
                        sx = pw / 100.0;
                        if self.lock_ratio {
                            sy = sx;
                        }
                    }
                    if rph.changed() {
                        sy = ph / 100.0;
                        if self.lock_ratio {
                            sx = sy;
                        }
                    }
                    if (sx != 1.0 || sy != 1.0) && sx.abs() > 1e-6 && sy.abs() > 1e-6 {
                        let xf = Affine::scale_about(sx, sy, a[0], a[1]);
                        self.transform_selection(&xf);
                    }
                }
            });
            // anchor selector 3x3
            let (ar, _) = ui.allocate_exact_size(vec2(42.0, 38.0), Sense::hover());
            for i in 0..9 {
                let c = pos2(ar.left() + 7.0 + (i % 3) as f32 * 14.0, ar.top() + 6.5 + (i / 3) as f32 * 13.5);
                let rr = Rect::from_center_size(c, vec2(13.0, 13.0));
                let resp = ui.interact(rr, ui.scope_id().with(("anchor", i)), Sense::click());
                ui.painter().circle_stroke(c, 6.0, Stroke::new(1.0, Color32::from_gray(150)));
                if self.anchor == i {
                    ui.painter().circle_filled(c, 3.5, Color32::from_gray(90));
                }
                if resp.clicked() {
                    self.anchor = i;
                }
            }
            ui.vertical(|ui| {
                ui.add_space(9.0);
                ui.horizontal(|ui| {
                    ui.colored_label(gray, tr("Rotate"));
                    let r = ui.add(egui::DragValue::new(&mut self.rotate_val).speed(1.0).fixed_decimals(1).range(-360.0..=360.0));
                    if r.lost_focus() || (r.changed() && !r.has_focus() && !r.dragged()) || r.drag_stopped() {
                        if self.rotate_val != 0.0 && valid {
                            let v = self.rotate_val;
                            self.rotate_sel(v);
                        }
                        self.rotate_val = 0.0;
                    }
                    if ui.add(egui::Button::new(u).min_size(vec2(26.0, 22.0))).on_hover_text(tr("Switch mm / inches")).clicked() {
                        self.units_mm = !self.units_mm;
                    }
                });
            });
        }
    }

    fn text_toolbar(&mut self, ui: &mut Ui) {
        let gray = Color32::from_gray(120);
        let before = self.text_defaults.clone();
        // when a text shape is selected, show its settings
        if let Some(td) = self.doc.shapes.iter().find(|s| self.sel.contains(&s.id)).and_then(|s| if let Kind::Text(td, _) = &s.kind { Some(td.clone()) } else { None }) {
            if td != self.text_defaults && !ui.ctx().egui_is_using_pointer() {
                self.text_defaults = TextData { text: String::new(), ..td };
            }
        }
        let snap = self.text_defaults.clone();
        egui::Grid::new("textgrid").spacing(vec2(4.0, 2.0)).show(ui, |ui| {
            ui.colored_label(gray, tr("Font"));
            let fams = self.font_families.clone();
            egui::ComboBox::from_id_salt("font").width(130.0).selected_text(self.text_defaults.font.clone()).show_ui(ui, |ui| {
                for f in fams {
                    ui.selectable_value(&mut self.text_defaults.font, f.clone(), f);
                }
            });
            ui.colored_label(gray, tr("Height"));
            ui.add(egui::DragValue::new(&mut self.text_defaults.height).speed(0.1).fixed_decimals(2).range(0.5..=1000.0));
            ui.colored_label(gray, "HSpace");
            ui.add(egui::DragValue::new(&mut self.text_defaults.hspace).speed(0.05).fixed_decimals(2));
            ui.colored_label(gray, "Align X");
            let ax = ["Left", "Middle", "Right"];
            egui::ComboBox::from_id_salt("alx").width(70.0).selected_text(tr(ax[self.text_defaults.align_x as usize % 3])).show_ui(ui, |ui| {
                for (i, l) in ax.iter().enumerate() {
                    ui.selectable_value(&mut self.text_defaults.align_x, i as u8, tr(l));
                }
            });
            egui::ComboBox::from_id_salt("tmode").width(86.0).selected_text(tr("Normal")).show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, tr("Normal"));
            });
            ui.end_row();
            ui.label("");
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let g = Color32::from_rgb(45, 160, 70);
                toggle(ui, &mut self.text_defaults.bold, tr("Bold"), g);
                ui.add_space(12.0);
                toggle(ui, &mut self.text_defaults.italic, tr("Italic"), g);
                ui.add_space(24.0);
                toggle(ui, &mut self.text_defaults.welded, tr("Welded"), g);
            });
            ui.label("");
            ui.label("");
            ui.colored_label(gray, "VSpace");
            ui.add(egui::DragValue::new(&mut self.text_defaults.vspace).speed(0.05).fixed_decimals(2));
            ui.colored_label(gray, "Align Y");
            let ay = ["Top", "Middle", "Bottom", "Baseline"];
            egui::ComboBox::from_id_salt("aly").width(70.0).selected_text(tr(ay[self.text_defaults.align_y as usize % 4])).show_ui(ui, |ui| {
                for (i, l) in ay.iter().enumerate() {
                    ui.selectable_value(&mut self.text_defaults.align_y, i as u8, tr(l));
                }
            });
            ui.horizontal(|ui| {
                ui.colored_label(gray, "Offset");
                ui.add(egui::DragValue::new(&mut 0.0f64).speed(0.1));
            });
            ui.end_row();
        });
        if self.text_defaults != snap {
            self.apply_text_defaults_to_selection();
        }
        let _ = before;
    }

    pub fn left_toolbox(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(4.0);
            for (t, ic, tip) in [
                (Tool::Select, Ic::Select, "Select"),
                (Tool::Line, Ic::Pen, "Draw Lines"),
                (Tool::Rect, Ic::Rect, "Rectangle"),
                (Tool::Ellipse, Ic::Ellipse, "Ellipse"),
                (Tool::Polygon, Ic::Polygon, "Polygon"),
                (Tool::Nodes, Ic::Nodes, "Edit Nodes"),
                (Tool::Text, Ic::Text, "Text"),
                (Tool::Position, Ic::Position, "Position Laser"),
            ] {
                if tool_button(ui, ic, tr(tip), self.tool == t).clicked() {
                    self.set_tool(t);
                }
            }
            ui.add_space(3.0);
            ui.separator();
            if tool_button(ui, Ic::Offset, tr("Offset Shapes..."), self.show_offset).clicked() {
                self.show_offset = true;
            }
            ui.add_space(4.0);
            if tool_button(ui, Ic::Weld, tr("Weld Shapes"), false).clicked() {
                self.boolean(0);
            }
            if tool_button(ui, Ic::Union, tr("Boolean Union"), false).clicked() {
                self.boolean(1);
            }
            if tool_button(ui, Ic::Subtract, tr("Boolean Subtract"), false).clicked() {
                self.boolean(2);
            }
            if tool_button(ui, Ic::Intersect, tr("Boolean Intersection"), false).clicked() {
                self.boolean(3);
            }
            ui.separator();
            if tool_button(ui, Ic::GridArray, tr("Grid Array..."), self.show_array).clicked() {
                self.show_array = true;
            }
            if tool_button(ui, Ic::CircArray, tr("Circular Array..."), self.show_circ_array).clicked() {
                self.show_circ_array = true;
            }
            ui.separator();
            if tool_button(ui, Ic::ToPath, tr("Convert to Path"), false).clicked() {
                self.convert_to_path();
            }
            if tool_button(ui, Ic::Corner, tr("Round Corners"), false).clicked() {
                self.round_corners();
            }
            ui.add_space(2.0);
            ui.label(egui::RichText::new(tr("Radius:")).size(11.5));
            ui.add(egui::DragValue::new(&mut self.corner_radius).speed(0.1).fixed_decimals(1).range(0.0..=1000.0));
            if self.tool == Tool::Polygon {
                ui.label(egui::RichText::new(tr("Sides:")).size(11.5));
                ui.add(egui::DragValue::new(&mut self.polygon_sides).range(3..=64));
            }
        });
    }

    pub fn palette(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            for i in 0..30 {
                let c = PALETTE[i];
                let (r, resp) = ui.allocate_exact_size(vec2(25.0, 24.0), Sense::click());
                ui.painter().rect_filled(r, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
                if i == self.cur_layer {
                    ui.painter().rect_stroke(r.expand(2.0), 0.0, Stroke::new(1.5, Color32::from_gray(60)), StrokeKind::Inside);
                    ui.painter().rect_stroke(r, 0.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
                }
                let resp = resp.on_hover_text(format!("{} {:02}", tr("Layer"), i));
                if resp.clicked() {
                    self.set_layer_of_selection(i);
                }
            }
        });
    }

    pub fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let txt = match self.mouse_mm {
                Some(p) => format!("x: {:.2}, y: {:.2} mm", p[0], p[1]),
                None => "x: 0.00, y: 0.00 mm".into(),
            };
            ui.label(egui::RichText::new(txt).size(11.5));
            if !self.sel.is_empty() {
                let b = self.sel_bbox();
                ui.separator();
                ui.label(egui::RichText::new(format!("{} {}  ({:.2} x {:.2} mm)", self.sel.len(), tr("selected"), b.w(), b.h())).size(11.5));
            }
            if self.dev.rotary.enabled {
                ui.separator();
                ui.label(egui::RichText::new(self.rotary_summary()).size(11.5).color(Color32::from_rgb(20, 110, 40)));
            }
            if let Some((m, t)) = &self.message {
                if t.elapsed().as_secs() < 6 {
                    ui.separator();
                    ui.label(egui::RichText::new(m.clone()).size(11.5).color(Color32::from_rgb(170, 40, 20)));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.connected {
                    ui.label(egui::RichText::new(format!("{} {}", tr("Connected:"), self.conn_port)).size(11.5).color(Color32::from_rgb(20, 120, 40)));
                }
            });
        });
    }
}
