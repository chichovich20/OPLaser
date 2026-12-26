// Rotary Setup window, the "Rotary" switch in the Laser window and the controller read-back.
// Values and rules are described in MECHANICS.md ("Rotary").
use crate::app::*;
use crate::i18n::tr;
use crate::model::*;
use crate::ui::toggle_fit as toggle;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use std::f64::consts::PI;

/// GRBL settings key holding the steps/mm of the axis the rotary is wired to.
pub fn steps_key(axis: RotaryAxis) -> &'static str {
    match axis {
        RotaryAxis::Y => "101",
        RotaryAxis::Z => "102",
        RotaryAxis::A => "103",
        RotaryAxis::B => "104",
    }
}

fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new().stroke(Stroke::new(1.0, Color32::from_gray(200))).corner_radius(2.0).inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 6 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new(title).size(12.0).color(Color32::from_gray(60)));
        add(ui);
    });
}

/// Small picture of the rotary type (drawn, no image files).
fn draw_rotary_picture(ui: &mut Ui, chuck: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(150.0, 92.0), Sense::hover());
    let pa = ui.painter();
    pa.rect_filled(r, 3.0, Color32::from_rgb(246, 247, 250));
    pa.rect_stroke(r, 3.0, Stroke::new(1.0, Color32::from_gray(205)), StrokeKind::Inside);
    let metal = Color32::from_rgb(120, 126, 136);
    let dark = Color32::from_rgb(70, 74, 82);
    let glass = Color32::from_rgb(170, 205, 230);
    let base_y = r.bottom() - 14.0;
    pa.rect_filled(Rect::from_min_max(pos2(r.left() + 10.0, base_y), pos2(r.right() - 10.0, base_y + 6.0)), 1.0, dark);
    if chuck {
        // chuck on the left gripping a long cylinder
        let cy = r.top() + 40.0;
        pa.rect_filled(Rect::from_min_max(pos2(r.left() + 14.0, cy - 26.0), pos2(r.left() + 34.0, base_y)), 2.0, metal);
        pa.rect_filled(Rect::from_min_max(pos2(r.left() + 34.0, cy - 20.0), pos2(r.left() + 44.0, cy + 20.0)), 2.0, dark);
        for dy in [-16.0, 10.0] {
            pa.rect_filled(Rect::from_min_size(pos2(r.left() + 44.0, cy + dy), vec2(8.0, 6.0)), 1.0, dark);
        }
        pa.rect_filled(Rect::from_min_max(pos2(r.left() + 48.0, cy - 13.0), pos2(r.right() - 16.0, cy + 13.0)), 4.0, glass);
        pa.rect_stroke(Rect::from_min_max(pos2(r.left() + 48.0, cy - 13.0), pos2(r.right() - 16.0, cy + 13.0)), 4.0, Stroke::new(1.0, Color32::from_rgb(90, 130, 160)), StrokeKind::Inside);
        // turning arrow
        pa.circle_stroke(pos2(r.left() + 24.0, cy - 2.0), 6.0, Stroke::new(1.5, Color32::from_rgb(200, 60, 40)));
    } else {
        // object sitting on two rollers (end view)
        let rr = 11.0;
        let c1 = pos2(r.center().x - 22.0, base_y - rr);
        let c2 = pos2(r.center().x + 22.0, base_y - rr);
        for c in [c1, c2] {
            pa.circle_filled(c, rr, metal);
            pa.circle_filled(c, 3.0, dark);
        }
        let obj_r = 28.0;
        let oc = pos2(r.center().x, c1.y - (((rr + obj_r) as f32).powi(2) - 22.0f32.powi(2)).sqrt());
        pa.circle_filled(oc, obj_r, glass);
        pa.circle_stroke(oc, obj_r, Stroke::new(1.0, Color32::from_rgb(90, 130, 160)));
        // laser beam
        pa.line_segment([pos2(oc.x, r.top() + 2.0), pos2(oc.x, oc.y - obj_r)], Stroke::new(2.0, Color32::from_rgb(220, 40, 40)));
    }
}

impl App {
    /// Remember where the laser head and the rotary are right now.
    pub fn mark_rotary_position(&mut self) {
        if !self.connected || self.status.state.is_empty() {
            let m = tr("Connect the laser to mark the rotary position");
            self.flash(m);
            self.rotary_status = m.to_string();
            return;
        }
        let m = [self.status.wpos[0], self.status.wpos[1]];
        self.dev.rotary_mark = Some(m);
        self.settings_dirty = true;
        self.preview = None;
        let msg = format!("{} X {:.2}  Y {:.2}", tr("Rotary position marked:"), m[0], m[1]);
        self.log(&msg);
        self.flash(msg.clone());
        self.rotary_status = msg;
    }

    /// Send the head and the rotary back to the marked position.
    pub fn go_to_rotary_mark(&mut self) {
        let Some(m) = self.dev.rotary_mark else { return };
        let f = self.dev.jog_speed * 60.0;
        let r = self.dev.rotary.clone();
        self.send_line(&format!("$J=G90 G21 X{:.3} {}{:.3} F{:.0}", m[0], r.axis.letter(), r.mark_axis_value(m), f));
    }

    /// Turning the rotary on marks where the laser is.
    fn rotary_turned_on(&mut self) {
        if self.connected && !self.status.state.is_empty() {
            self.mark_rotary_position();
        } else {
            self.flash(tr("Rotary on. Connect the laser and press 'Mark current position' to mark where it starts."));
        }
    }

    pub fn open_rotary_setup(&mut self) {
        self.rotary_edit = Some(self.dev.rotary.clone());
        self.rotary_status.clear();
        self.show_rotary = true;
    }

    /// Ask GRBL for its settings ($$); the answer is picked up in `rotary_params_read`.
    pub fn rotary_read_settings(&mut self) {
        if !self.connected {
            self.rotary_status = tr("Error: Settings could not be read from controller").to_string();
            return;
        }
        self.grbl_params.clear();
        self.collecting_params = true;
        self.rotary_reading = true;
        self.rotary_status = tr("Reading...").to_string();
        self.send_line("$$");
    }

    /// Called when a $$ listing finished.
    pub fn rotary_params_read(&mut self) {
        if !self.rotary_reading {
            return;
        }
        self.rotary_reading = false;
        let axis = self.rotary_edit.as_ref().map(|r| r.axis).unwrap_or(self.dev.rotary.axis);
        let key = steps_key(axis);
        match self.grbl_params.iter().find(|p| p.key == key).and_then(|p| p.value.parse::<f64>().ok()) {
            Some(v) => {
                self.rotary_steps_mm = Some(v);
                self.rotary_status = format!("{}  (${} = {} {})", tr("Settings read from controller successfully"), key, v, tr("steps/mm"));
            }
            None => {
                self.rotary_status = format!("{} (${})", tr("Error: Settings could not be read from controller"), key);
            }
        }
    }

    /// Turn the rotary one full turn so the setting can be checked on the real object.
    fn rotary_test(&mut self, r: &RotarySettings) {
        if !self.connected {
            self.rotary_status = tr("Laser not connected").to_string();
            return;
        }
        let f = self.dev.jog_speed * 60.0;
        let d = if r.mirror { -r.mm_per_rotation } else { r.mm_per_rotation };
        self.send_line(&format!("$J=G91 G21 {}{:.3} F{:.0}", r.axis.letter(), d, f));
        self.rotary_status = tr("Test: the rotary should turn exactly one full turn.").to_string();
    }

    pub fn rotary_window(&mut self, ctx: &egui::Context) {
        if !self.show_rotary {
            return;
        }
        let mut r = self.rotary_edit.clone().unwrap_or_else(|| self.dev.rotary.clone());
        let mut open = true;
        let mut ok = false;
        let mut cancel = false;
        let mut apply = false;
        let mut test = false;
        let mut read = false;
        let mut mark = self.dev.rotary_mark;
        let mut mark_now = false;
        let mut go_mark = false;
        egui::Window::new(tr("Rotary Setup")).open(&mut open).resizable(false).collapsible(false).default_width(430.0).default_pos(pos2(330.0, 110.0)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.set_width(430.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    group(ui, tr("Rotary Type"), |ui| {
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut r.chuck, false, tr("Roller"));
                            ui.add_space(12.0);
                            ui.radio_value(&mut r.chuck, true, tr("Chuck"));
                        });
                    });
                    ui.add_space(2.0);
                    ui.checkbox(&mut r.enabled, egui::RichText::new(tr("Enable Rotary")).strong());
                    ui.checkbox(&mut r.mirror, tr("Mirror Output to Rotary")).on_hover_text(tr("When enabled, vertically flips all output to the rotary.\nReverses the output without re-wiring, or turning the machine."));
                });
                ui.add_space(6.0);
                draw_rotary_picture(ui, r.chuck);
            });
            group(ui, tr("Rotary Axis"), |ui| {
                ui.horizontal(|ui| {
                    for (a, l) in [(RotaryAxis::Y, "Y Axis"), (RotaryAxis::Z, "Z Axis"), (RotaryAxis::A, "A Axis"), (RotaryAxis::B, "B Axis")] {
                        let resp = ui.radio_value(&mut r.axis, a, tr(l));
                        if a != RotaryAxis::Y {
                            resp.on_hover_text(tr("Needs a controller with this extra axis (for example grblHAL). Standard GRBL boards use the Y axis."));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(self.connected, egui::Button::new(tr("Test")).min_size(vec2(60.0, 22.0))).on_hover_text(tr("Turns the rotary one full turn")).on_disabled_hover_text(tr("Laser not connected")).clicked() {
                            test = true;
                        }
                    });
                });
            });
            let unit = tr("mm");
            egui::Grid::new("rotgrid").num_columns(3).spacing(vec2(8.0, 5.0)).show(ui, |ui| {
                ui.label(tr("mm per rotation")).on_hover_text(tr("How far GRBL thinks it moves (in mm) while the rotary makes one full turn. Use Test to check it."));
                ui.add(egui::DragValue::new(&mut r.mm_per_rotation).speed(0.5).range(0.01..=100000.0).fixed_decimals(2));
                ui.label("");
                ui.end_row();
                ui.label(tr("Roller or Object Diameter")).on_hover_text(tr("Roller rotary: diameter of the roller that turns the object. Chuck rotary: diameter of the object."));
                ui.add(egui::DragValue::new(&mut r.diameter).speed(0.1).range(0.1..=2000.0).fixed_decimals(2));
                ui.label(unit);
                ui.end_row();
            });
            ui.add_space(2.0);
            if !r.chuck {
                ui.label(egui::RichText::new(tr("For a roller rotary the values below are not required.\nThis is just a useful calculator.")).size(11.5).color(Color32::from_gray(100)));
            }
            egui::Grid::new("rotcalc").num_columns(3).spacing(vec2(8.0, 5.0)).show(ui, |ui| {
                if !r.chuck {
                    ui.label(tr("Object Diameter"));
                    ui.add(egui::DragValue::new(&mut r.object_diameter).speed(0.1).range(0.1..=2000.0).fixed_decimals(2));
                    ui.label(unit);
                    ui.end_row();
                }
                ui.label(tr("Circumference"));
                let mut c = r.circumference();
                if ui.add(egui::DragValue::new(&mut c).speed(0.3).range(0.3..=6000.0).fixed_decimals(2)).changed() {
                    // typing the circumference fills in the diameter (diameter = circumference / pi)
                    if r.chuck {
                        r.diameter = c / PI;
                    } else {
                        r.object_diameter = c / PI;
                    }
                }
                ui.label(unit);
                ui.end_row();
            });
            group(ui, tr("Park Position"), |ui| {
                ui.horizontal(|ui| {
                    for (i, l) in ["X", "Y", "Z"].iter().enumerate() {
                        ui.checkbox(&mut r.park_on[i], *l);
                        ui.add_enabled(r.park_on[i], egui::DragValue::new(&mut r.park[i]).speed(0.5).fixed_decimals(1));
                        ui.add_space(4.0);
                    }
                    ui.label(unit);
                });
                ui.label(egui::RichText::new(tr("Ticked axes move here before a rotary job starts.")).size(11.0).color(Color32::from_gray(110)));
            });
            group(ui, tr("Start position (mark)"), |ui| {
                ui.horizontal(|ui| {
                    match mark.as_mut() {
                        Some(m) => {
                            ui.label("X");
                            ui.add(egui::DragValue::new(&mut m[0]).speed(0.1).fixed_decimals(2));
                            ui.label(r.axis.letter());
                            ui.add_enabled(r.axis == RotaryAxis::Y, egui::DragValue::new(&mut m[1]).speed(0.1).fixed_decimals(2));
                            ui.label(unit);
                        }
                        None => {
                            ui.label(egui::RichText::new(tr("no position marked")).color(Color32::from_gray(110)));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(mark.is_some(), egui::Button::new(tr("Clear"))).on_hover_text(tr("Clear the mark")).clicked() {
                            mark = None;
                        }
                        if ui.add_enabled(self.connected && mark.is_some(), egui::Button::new(tr("Go to mark"))).on_disabled_hover_text(tr("Laser not connected")).clicked() {
                            go_mark = true;
                        }
                        if ui.add_enabled(self.connected, egui::Button::new(tr("Mark current position"))).on_disabled_hover_text(tr("Laser not connected")).clicked() {
                            mark_now = true;
                        }
                    });
                });
                ui.checkbox(&mut r.start_at_mark, tr("Start rotary jobs at the mark and come back to it at the end"))
                    .on_hover_text(tr("The job's origin point (Job Origin) is placed on the mark, so the engraving starts where you put the laser on the object."));
                ui.label(egui::RichText::new(tr("Turning the rotary on marks where the laser is.")).size(11.0).color(Color32::from_gray(110)));
            });
            group(ui, tr("Find mm per rotation"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Motor steps per turn"));
                    ui.add(egui::DragValue::new(&mut r.motor_steps).speed(10.0).range(1.0..=1_000_000.0).fixed_decimals(0)).on_hover_text(tr("Full steps of the motor (usually 200) x microsteps of the driver, times any gear ratio."));
                    let key = steps_key(r.axis);
                    match self.rotary_steps_mm {
                        Some(spm) if spm > 0.0 => {
                            let v = r.motor_steps / spm;
                            ui.label(format!("÷ ${} {} = {:.2}", key, spm, v));
                            if ui.button(tr("Use")).clicked() {
                                r.mm_per_rotation = v;
                            }
                        }
                        _ => {
                            ui.label(egui::RichText::new(format!("÷ ${} ({})", key, tr("read it with Read Settings"))).color(Color32::from_gray(110)));
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(tr("Status")).strong());
                let s = if self.rotary_status.is_empty() { if self.connected { tr("Ready").to_string() } else { tr("Laser not connected").to_string() } } else { self.rotary_status.clone() };
                ui.add(egui::Label::new(s).truncate());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Read Settings")).clicked() {
                        read = true;
                    }
                });
            });
            ui.label(
                egui::RichText::new(format!(
                    "{} {:.4}  ({} {:.2} mm = {:.2} mm {})",
                    tr("Scale along the rotary:"),
                    r.scale(),
                    tr("one turn moves"),
                    r.surface_per_rotation(),
                    r.mm_per_rotation,
                    tr("on the controller")
                ))
                .size(11.0)
                .color(Color32::from_gray(100)),
            );
            ui.separator();
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(tr("Cancel")).min_size(vec2(80.0, 24.0))).clicked() {
                        cancel = true;
                    }
                    if ui.add(egui::Button::new(tr("Apply")).min_size(vec2(80.0, 24.0))).clicked() {
                        apply = true;
                    }
                    if ui.add(egui::Button::new(tr("OK")).min_size(vec2(80.0, 24.0))).clicked() {
                        ok = true;
                    }
                });
            });
        });
        if test {
            self.rotary_test(&r);
        }
        if read {
            self.rotary_edit = Some(r.clone());
            self.rotary_read_settings();
        }
        if mark != self.dev.rotary_mark {
            self.dev.rotary_mark = mark;
            self.settings_dirty = true;
            self.preview = None;
        }
        if mark_now {
            self.mark_rotary_position();
        }
        if go_mark {
            self.go_to_rotary_mark();
        }
        if ok || apply {
            if self.dev.rotary != r {
                let turned_on = r.enabled && !self.dev.rotary.enabled;
                self.dev.rotary = r.clone();
                self.settings_dirty = true;
                self.preview = None;
                if turned_on {
                    self.rotary_turned_on();
                }
            }
        }
        self.rotary_edit = Some(r);
        if ok || cancel || !open {
            self.show_rotary = false;
            self.rotary_edit = None;
        }
    }

    /// Rotary switch shown in the Laser window (when enabled in Device Settings).
    pub fn rotary_switch(&mut self, ui: &mut Ui) {
        let mut on = self.dev.rotary.enabled;
        let resp = toggle(ui, &mut on, tr("Rotary"), Color32::from_rgb(45, 160, 70));
        if resp.changed() {
            self.dev.rotary.enabled = on;
            self.settings_dirty = true;
            self.preview = None;
            if on {
                self.rotary_turned_on();
            }
        }
        let tip = if self.dev.rotary.enabled { self.rotary_summary() } else { tr("Rotary is off").to_string() };
        resp.on_hover_text(format!("{}\n{}", tip, tr("Right-click for Rotary Setup"))).context_menu(|ui| {
            if ui.add_enabled(self.connected, egui::Button::new(tr("Mark current position"))).clicked() {
                self.mark_rotary_position();
                ui.close();
            }
            if ui.add_enabled(self.connected && self.dev.rotary_mark.is_some(), egui::Button::new(tr("Go to mark"))).clicked() {
                self.go_to_rotary_mark();
                ui.close();
            }
            ui.separator();
            if ui.button(tr("Rotary Setup...")).clicked() {
                self.open_rotary_setup();
                ui.close();
            }
        });
    }

    pub fn rotary_summary(&self) -> String {
        let r = &self.dev.rotary;
        let mut s = format!("{}: Ø {:.2}, {:.2} {}", tr("Rotary Enabled"), r.diameter, r.mm_per_rotation, tr("mm per rotation"));
        if let Some(m) = self.dev.rotary_mark {
            s.push_str(&format!("  ·  {} X {:.2} Y {:.2}", tr("mark"), m[0], m[1]));
            if self.rotary_uses_mark() {
                s.push_str(&format!(" ({})", tr("jobs start here")));
            }
        } else {
            s.push_str(&format!("  ·  {}", tr("no position marked")));
        }
        s
    }
}
