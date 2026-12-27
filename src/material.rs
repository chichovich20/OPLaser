// Material test: burns a grid with different speeds and powers and keeps the best one in the library.
use crate::app::{App, Replace, Tool, View};
use crate::i18n::tr;
use crate::model::*;
use eframe::egui::{self, Color32, DragValue, vec2};

pub struct MaterialTest {
    pub open: bool,
    pub choosing: bool,
    pick: Option<(usize, usize)>,
}

impl Default for MaterialTest {
    fn default() -> Self {
        MaterialTest { open: false, choosing: false, pick: None }
    }
}

fn number(v: f64) -> String {
    if v.fract().abs() < 0.05 { format!("{v:.0}") } else { format!("{v:.1}") }
}

/// Settings of one square, on top of a layer's.
fn settings(t: &TestGrid, row: usize, col: usize, base: CutSettings) -> CutSettings {
    CutSettings { mode: if t.fill { Mode::Fill } else { Mode::Line }, speed: t.speed_at(row), max_power: t.power_at(col), passes: t.passes, interval: t.interval, ..base }
}

impl App {
    pub fn create_material_test(&mut self) {
        let t = self.test_grid.clone();
        self.checkpoint();
        let used = self.doc.used_layers();
        let mut free = (0..30).filter(|l| *l != RED && !used.contains(l));
        let (Some(text), Some(cells)) = (free.next(), free.next()) else {
            self.flash(tr("There are no free layers for the test."));
            return;
        };
        self.doc.layers[text] = CutSettings { name: tr("Labels").into(), speed: t.text_speed, max_power: t.text_power, ..CutSettings::new(text) };
        self.doc.layers[cells] = settings(&t, 0, 0, CutSettings { name: tr("Grid").into(), ..CutSettings::new(cells) });
        let total = t.total();
        let o = [((self.dev.width - total[0]) / 2.0).max(0.0), ((self.dev.height - total[1]) / 2.0).max(0.0)];
        self.sel.clear();
        self.doc.next_group += 1;
        let group = self.doc.next_group;
        let add = |app: &mut App, layer: usize, kind: Kind, at: P, test: Option<[f64; 2]>| {
            let id = app.doc.new_id();
            app.doc.shapes.push(Shape { id, layer, xf: Affine::translate(o[0] + at[0], o[1] + at[1]), kind, group, hidden: false, test });
            app.sel.insert(id);
        };
        let height = (t.size * 0.32).clamp(1.8, 3.5);
        let label = |app: &mut App, s: String, align_x: u8| {
            let td = TextData { text: s, height, align_x, align_y: 1, ..Default::default() };
            let polys = app.render_text(&td);
            Kind::Text(td, polys)
        };
        let k = label(self, tr("Power %").into(), 0);
        add(self, text, k, [TestGrid::LEFT, total[1] - height / 2.0], None);
        let k = label(self, "mm/s".into(), 2);
        add(self, text, k, [TestGrid::LEFT - 2.0, total[1] - TestGrid::TOP + 2.0 + height / 2.0], None);
        for c in 0..t.cols {
            let k = label(self, number(t.power_at(c)), 1);
            let x = t.corner(0, c)[0] + t.size / 2.0;
            add(self, text, k, [x, total[1] - TestGrid::TOP + 2.0 + height / 2.0], None);
        }
        for r in 0..t.rows {
            let k = label(self, number(t.speed_at(r)), 2);
            let y = t.corner(r, 0)[1] + t.size / 2.0;
            add(self, text, k, [TestGrid::LEFT - 2.0, y], None);
        }
        for r in 0..t.rows {
            for c in 0..t.cols {
                add(self, cells, Kind::Path(vec![rect_poly(0.0, 0.0, t.size, t.size, 0.0)]), t.corner(r, c), Some([t.speed_at(r), t.power_at(c)]));
            }
        }
        self.doc.place_new_layers(&[text, cells]);
        self.last_test = Some(t);
        self.settings_dirty = true;
        self.material.pick = None;
        self.material.choosing = true;
        self.material.open = false;
        self.set_tool(Tool::Select);
        self.fit_frames = 4;
        self.flash(tr("Test ready. Burn it on a scrap, then choose the best square in Tools > Material Test."));
    }

    pub fn material_window(&mut self, ctx: &egui::Context) {
        if !self.material.open {
            return;
        }
        let mut open = true;
        let mut create = false;
        egui::Window::new(tr("Material Test")).open(&mut open).collapsible(false).resizable(false).default_pos(egui::pos2(300.0, 150.0)).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.material.choosing, false, tr("1. Create the test"));
                ui.add_enabled_ui(self.last_test.is_some(), |ui| ui.selectable_value(&mut self.material.choosing, true, tr("2. Choose the best square")));
            });
            ui.separator();
            if self.material.choosing && self.last_test.is_some() {
                self.choose_square(ui);
            } else {
                create = self.test_form(ui);
            }
        });
        if create {
            self.replace_doc(Replace::Test);
        } else {
            self.material.open = open;
        }
    }

    fn test_form(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.test_grid.clone();
        let t = &mut self.test_grid;
        ui.label(tr("Burns squares with different speeds and powers on a scrap, so you can see which one looks best."));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.radio(t.fill, tr("For engraving")).clicked() && !t.fill {
                *t = TestGrid::engrave();
            }
            if ui.radio(!t.fill, tr("For cutting")).clicked() && t.fill {
                *t = TestGrid::cut();
            }
        });
        ui.add_space(4.0);
        egui::Grid::new("mattest").num_columns(2).spacing(vec2(12.0, 5.0)).show(ui, |ui| {
            let range = |ui: &mut egui::Ui, v: &mut [f64; 2], min: f64, max: f64| {
                ui.horizontal(|ui| {
                    ui.label(tr("from"));
                    ui.add(DragValue::new(&mut v[0]).speed(0.5).range(min..=max));
                    ui.label(tr("to"));
                    ui.add(DragValue::new(&mut v[1]).speed(0.5).range(min..=max));
                });
            };
            ui.label(tr("Power Max (%)"));
            range(ui, &mut t.power, 1.0, 100.0);
            ui.end_row();
            ui.label(tr("Speed (mm/s)"));
            range(ui, &mut t.speed, 0.5, 1000.0);
            ui.end_row();
            ui.label(tr("Powers and speeds"));
            ui.horizontal(|ui| {
                ui.add(DragValue::new(&mut t.cols).range(1..=12));
                ui.label("×");
                ui.add(DragValue::new(&mut t.rows).range(1..=12));
            });
            ui.end_row();
            ui.label(tr("Square size and gap (mm)"));
            ui.horizontal(|ui| {
                ui.add(DragValue::new(&mut t.size).speed(0.2).range(4.0..=60.0));
                ui.label("/");
                ui.add(DragValue::new(&mut t.gap).speed(0.1).range(1.0..=20.0));
            });
            ui.end_row();
            ui.label(tr("Number of Passes"));
            ui.add(DragValue::new(&mut t.passes).range(1..=50));
            ui.end_row();
            if t.fill {
                ui.label(tr("Interval (mm)"));
                ui.add(DragValue::new(&mut t.interval).speed(0.005).range(0.02..=2.0).fixed_decimals(3));
                ui.end_row();
            }
            ui.label(tr("Numbers: speed and power"));
            ui.horizontal(|ui| {
                ui.add(DragValue::new(&mut t.text_speed).speed(0.5).range(0.5..=1000.0).suffix(" mm/s"));
                ui.add(DragValue::new(&mut t.text_power).speed(0.5).range(1.0..=100.0).suffix(" %"));
            });
            ui.end_row();
        });
        let total = t.total();
        let fits = total[0] <= self.dev.width && total[1] <= self.dev.height;
        ui.add_space(4.0);
        let size = format!("{} {:.0} × {:.0} mm", tr("It takes up"), total[0], total[1]);
        if fits {
            ui.label(size);
        } else {
            ui.colored_label(Color32::from_rgb(190, 30, 30), format!("{size}. {}", tr("It is larger than your work area")));
        }
        ui.colored_label(Color32::from_rgb(150, 90, 0), tr("Do not leave the laser alone: the slow squares with high power can catch fire. Never use PVC or vinyl."));
        ui.add_space(4.0);
        let go = ui.add_enabled(fits, egui::Button::new(tr("Create the test"))).clicked();
        if self.test_grid != before {
            self.settings_dirty = true;
        }
        go
    }

    fn choose_square(&mut self, ui: &mut egui::Ui) {
        let Some(t) = self.last_test.clone() else { return };
        ui.label(tr("Click the square that looks best on the piece you burned."));
        ui.add_space(4.0);
        egui::ScrollArea::both().max_height(330.0).show(ui, |ui| {
            egui::Grid::new("matpick").spacing(vec2(3.0, 3.0)).show(ui, |ui| {
                ui.label(egui::RichText::new("mm/s \\ %").size(11.0));
                for c in 0..t.cols {
                    ui.vertical_centered(|ui| ui.label(number(t.power_at(c))));
                }
                ui.end_row();
                for r in 0..t.rows {
                    ui.label(number(t.speed_at(r)));
                    for c in 0..t.cols {
                        // darker = more energy, like the burned piece
                        let e = |r, c| t.power_at(c) / t.speed_at(r).max(0.1);
                        let k = (e(r, c) / e(0, t.cols - 1).max(e(t.rows - 1, 0)).max(1e-9)).clamp(0.0, 1.0).sqrt();
                        let mix = |a: f64, b: f64| (a + (b - a) * k) as u8;
                        let color = Color32::from_rgb(mix(236.0, 60.0), mix(208.0, 34.0), mix(168.0, 20.0));
                        let on = self.material.pick == Some((r, c));
                        let b = egui::Button::new("").fill(color).stroke(if on { egui::Stroke::new(3.0, Color32::from_rgb(8, 125, 168)) } else { egui::Stroke::NONE }).min_size(vec2(34.0, 24.0));
                        if ui.add(b).on_hover_text(format!("{} mm/s, {} %", number(t.speed_at(r)), number(t.power_at(c)))).clicked() {
                            self.material.pick = Some((r, c));
                        }
                    }
                    ui.end_row();
                }
            });
        });
        ui.add_space(6.0);
        let Some((r, c)) = self.material.pick.filter(|(r, c)| *r < t.rows && *c < t.cols) else { return };
        ui.strong(format!("{}: {} mm/s, {} %, x{}", tr(if t.fill { "Fill" } else { "Line" }), number(t.speed_at(r)), number(t.power_at(c)), t.passes));
        ui.horizontal(|ui| {
            ui.label(tr("Material"));
            ui.add(egui::TextEdit::singleline(&mut self.lib_material).desired_width(150.0));
            ui.label(tr("Thickness"));
            ui.add(egui::TextEdit::singleline(&mut self.lib_thickness).desired_width(60.0));
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.lib_material.trim().is_empty(), egui::Button::new(tr("Save to the library"))).clicked() {
                let e = LibraryEntry { material: self.lib_material.trim().into(), thickness: self.lib_thickness.trim().into(), settings: settings(&t, r, c, CutSettings::new(0)) };
                self.library.push(e);
                self.settings_dirty = true;
                self.flash(tr("Saved to the library"));
                self.bottom_tab = crate::app::BottomTab::Library;
                self.view = View::Design;
            }
            if let Some(l) = self.sel_layer_row {
                if ui.button(format!("{} {}", tr("Use in layer"), self.doc.layers[l].name)).clicked() {
                    self.checkpoint();
                    self.doc.layers[l] = settings(&t, r, c, self.doc.layers[l].clone());
                }
            }
        });
    }
}
