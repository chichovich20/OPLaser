// Right-hand dock: Cuts/Layers, Move, Console, Camera, Variable Text, Laser and Library.
use crate::app::*;
use crate::i18n::tr;
use crate::icons::Ic;
use crate::model::*;
use crate::ui::{gradient_header, icon_button, tab_bar, toggle, toggle_fit};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};

fn wide_button(ui: &mut Ui, w: f32, h: f32, ic: Option<Ic>, label: &str, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), if enabled { Sense::click() } else { Sense::hover() });
    let bg = if !enabled {
        Color32::from_gray(204)
    } else if resp.is_pointer_button_down_on() {
        Color32::from_rgb(204, 228, 247)
    } else if resp.hovered() {
        Color32::from_rgb(229, 241, 251)
    } else {
        Color32::from_gray(225)
    };
    ui.painter().rect_filled(rect, 1.0, bg);
    ui.painter().rect_stroke(rect, 1.0, Stroke::new(1.0, if resp.hovered() && enabled { Color32::from_rgb(0, 120, 215) } else { Color32::from_gray(173) }), StrokeKind::Inside);
    let col = if enabled { Color32::from_gray(15) } else { Color32::from_gray(120) };
    let font = egui::FontId::proportional(12.5);
    let icw = if ic.is_some() { 20.0 } else { 0.0 };
    let label = crate::ui::elide(ui, label, &font, w - icw - 6.0);
    let label = label.as_str();
    let tw = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font.clone(), col).size().x);
    let x0 = rect.center().x - (tw + icw) / 2.0;
    if let Some(ic) = ic {
        crate::icons::draw(ui.painter(), Rect::from_min_size(pos2(x0, rect.center().y - 8.0), vec2(16.0, 16.0)), ic, col);
    }
    ui.painter().text(pos2(x0 + icw, rect.center().y), egui::Align2::LEFT_CENTER, label, font, col);
    resp
}

/// Jog button with a drawn arrow (fonts don't always have the arrow characters).
fn arrow_button(ui: &mut Ui, dir: egui::Vec2, enabled: bool) -> egui::Response {
    let r = wide_button(ui, 38.0, 30.0, None, "", enabled);
    let d = dir.normalized() * 8.0;
    let side = vec2(-d.y, d.x) * 0.6;
    let c = r.rect.center();
    let col = Color32::from_gray(if enabled { 15 } else { 120 });
    ui.painter().add(egui::Shape::convex_polygon(vec![c + d, c - d * 0.7 + side, c - d * 0.7 - side], col, Stroke::NONE));
    r
}

impl App {
    pub fn dock(&mut self, ui: &mut Ui) {
        let total_h = ui.available_height();
        // the Laser window needs about LASER_H; the Cuts window gets what is left (up to half)
        const LASER_H: f32 = 298.0;
        let top_h = (total_h - LASER_H).min(total_h * 0.6).max(190.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        // long labels (Spanish) are shortened with "…" instead of widening the dock past the window edge
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        let dock_rect = ui.max_rect();
        ui.set_max_width(dock_rect.width());
        ui.set_clip_rect(dock_rect.intersect(ui.clip_rect()));
        // ----- top dock -----
        let title = match self.right_tab {
            RightTab::Cuts => tr("Cuts / Layers"),
            RightTab::Move => tr("Move"),
            RightTab::Console => tr("Console"),
            RightTab::Camera => tr("Camera Control"),
            RightTab::VarText => tr("Variable Text"),
        };
        gradient_header(ui, title);
        let body_h = top_h - 20.0 - 22.0;
        ui.allocate_ui(vec2(ui.available_width(), body_h), |ui| {
            ui.set_min_height(body_h);
            ui.set_max_height(body_h);
            ui.spacing_mut().item_spacing.y = 3.0;
            // short windows: the panel scrolls instead of squeezing rows on top of each other
            egui::ScrollArea::vertical().id_salt("top_dock_scroll").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                match self.right_tab {
                    RightTab::Cuts => self.cuts_panel(ui, body_h),
                    RightTab::Move => self.move_panel(ui),
                    RightTab::Console => self.console_panel(ui, body_h),
                    RightTab::Camera => self.camera_panel(ui),
                    RightTab::VarText => self.var_text_panel(ui),
                }
            });
        });
        let mut tab = self.right_tab;
        tab_bar(
            ui,
            &mut tab,
            &[(RightTab::Cuts, tr("Cuts / Layers")), (RightTab::Move, tr("Move")), (RightTab::Console, tr("Console")), (RightTab::Camera, tr("Camera Control")), (RightTab::VarText, tr("Variable Text"))],
        );
        self.right_tab = tab;
        ui.add_space(4.0);
        // ----- laser dock -----
        gradient_header(ui, if self.bottom_tab == BottomTab::Laser { tr("Laser") } else { tr("Library") });
        let rest = ui.available_height() - 22.0;
        ui.allocate_ui(vec2(ui.available_width(), rest), |ui| {
            ui.set_min_height(rest);
            ui.set_max_height(rest);
            ui.spacing_mut().item_spacing.y = 2.0;
            match self.bottom_tab {
                // on short windows the Laser controls scroll instead of being cut off
                BottomTab::Laser => {
                    egui::ScrollArea::vertical().id_salt("laser_scroll").auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        self.laser_panel(ui);
                    });
                }
                BottomTab::Library => self.library_panel(ui),
            }
        });
        let mut bt = self.bottom_tab;
        tab_bar(ui, &mut bt, &[(BottomTab::Laser, tr("Laser")), (BottomTab::Library, tr("Library"))]);
        self.bottom_tab = bt;
    }

    fn cuts_panel(&mut self, ui: &mut Ui, body_h: f32) {
        let layers = self.doc.used_layers();
        if self.sel_layer_row.map(|l| !layers.contains(&l)).unwrap_or(true) {
            self.sel_layer_row = layers.first().copied();
        }
        ui.add_space(2.0);
        // the Cut Info block below needs about 104 px; the layer table takes the rest
        let table_h = (body_h - 118.0).max(150.0);
        ui.horizontal(|ui| {
            let tw = ui.available_width() - 30.0;
            let (tr_rect, _) = ui.allocate_exact_size(vec2(tw, table_h), Sense::hover());
            ui.painter().rect_filled(tr_rect, 0.0, Color32::WHITE);
            ui.painter().rect_stroke(tr_rect, 0.0, Stroke::new(1.0, Color32::from_gray(170)), StrokeKind::Inside);
            let cols = [(tr("#"), 8.0), (tr("Layer"), 34.0), (tr("Mode"), 72.0), (tr("Spd/Pwr"), 112.0), (tr("Output"), 168.0), (tr("Show"), 216.0)];
            let hy = tr_rect.top() + 11.0;
            for (l, x) in cols {
                ui.painter().text(pos2(tr_rect.left() + x, hy), egui::Align2::LEFT_CENTER, l, egui::FontId::proportional(12.5), Color32::from_gray(20));
            }
            let mut y = tr_rect.top() + 24.0;
            let mut toggle_out = None;
            let mut toggle_show = None;
            for l in &layers {
                let l = *l;
                let row = Rect::from_min_size(pos2(tr_rect.left() + 1.0, y), vec2(tr_rect.width() - 2.0, 20.0));
                let resp = ui.interact(row, ui.scope_id().with(("layerrow", l)), Sense::click());
                if self.sel_layer_row == Some(l) {
                    ui.painter().rect_filled(row, 0.0, Color32::from_rgb(204, 232, 255));
                }
                let c = PALETTE[l];
                let sw = Rect::from_min_size(pos2(row.left() + 4.0, row.top() + 2.0), vec2(26.0, 16.0));
                ui.painter().rect_filled(sw, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
                let lum = c[0] as u32 * 299 + c[1] as u32 * 587 + c[2] as u32 * 114;
                ui.painter().text(sw.center(), egui::Align2::CENTER_CENTER, format!("{:02}", l), egui::FontId::proportional(11.0), if lum > 128_000 { Color32::BLACK } else { Color32::WHITE });
                let cs = &self.doc.layers[l];
                let f = egui::FontId::proportional(12.0);
                let tc = Color32::from_gray(20);
                ui.painter().text(pos2(row.left() + 34.0, row.center().y), egui::Align2::LEFT_CENTER, crate::ui::elide(ui, &cs.name, &f, 36.0), f.clone(), tc);
                ui.painter().text(pos2(row.left() + 72.0, row.center().y), egui::Align2::LEFT_CENTER, tr(cs.mode.label()), f.clone(), tc);
                ui.painter().text(pos2(row.left() + 175.0, row.center().y), egui::Align2::RIGHT_CENTER, format!("{:.1}/{:.1}", cs.speed, cs.max_power), f.clone(), tc);
                for (k, on, x) in [(0, cs.output, 186.0), (1, cs.show, 230.0)] {
                    let br = Rect::from_center_size(pos2(row.left() + x, row.center().y), vec2(13.0, 13.0));
                    let bresp = ui.interact(br, ui.scope_id().with(("lt", l, k)), Sense::click());
                    ui.painter().rect_filled(br, 1.0, Color32::WHITE);
                    ui.painter().rect_stroke(br, 1.0, Stroke::new(1.0, Color32::from_gray(110)), StrokeKind::Inside);
                    if on {
                        ui.painter().line_segment([br.left_center() + vec2(2.5, 0.0), br.center_bottom() + vec2(-1.0, -3.0)], Stroke::new(1.6, Color32::from_rgb(20, 20, 20)));
                        ui.painter().line_segment([br.center_bottom() + vec2(-1.0, -3.0), br.right_top() + vec2(-2.5, 3.0)], Stroke::new(1.6, Color32::from_rgb(20, 20, 20)));
                    }
                    if bresp.clicked() {
                        if k == 0 {
                            toggle_out = Some(l);
                        } else {
                            toggle_show = Some(l);
                        }
                    }
                }
                if resp.clicked() {
                    self.sel_layer_row = Some(l);
                }
                if resp.double_clicked() {
                    self.cut_editor = Some(l);
                }
                resp.on_hover_text(tr("Double-click to edit cut settings"));
                y += 21.0;
            }
            if let Some(l) = toggle_out {
                self.checkpoint();
                self.doc.layers[l].output = !self.doc.layers[l].output;
            }
            if let Some(l) = toggle_show {
                self.doc.layers[l].show = !self.doc.layers[l].show;
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let s = 24.0;
                ui.add_space(2.0);
                if icon_button(ui, Ic::Up, tr("Move layer up (burn earlier)"), true, s).clicked() {
                    if let Some(l) = self.sel_layer_row {
                        self.doc.move_layer(l, true);
                    }
                }
                if icon_button(ui, Ic::Down, tr("Move layer down (burn later)"), true, s).clicked() {
                    if let Some(l) = self.sel_layer_row {
                        self.doc.move_layer(l, false);
                    }
                }
                // gaps share whatever height the table leaves, so the column is never taller than the table
                let free = (table_h - (5.0 * s + 6.0 * 4.0 + 2.0)).max(0.0);
                ui.add_space(free * 0.7);
                if icon_button(ui, Ic::Trash, tr("Delete all shapes in this layer"), true, s).clicked() {
                    if let Some(l) = self.sel_layer_row {
                        self.checkpoint();
                        self.doc.shapes.retain(|s| s.layer != l);
                    }
                }
                ui.add_space(free * 0.3);
                if icon_button(ui, Ic::Right, tr("Select all shapes in this layer"), true, s).clicked() {
                    if let Some(l) = self.sel_layer_row {
                        self.sel = self.doc.shapes.iter().filter(|s| s.layer == l).map(|s| s.id).collect();
                    }
                }
                if icon_button(ui, Ic::Left, tr("Move selected shapes to this layer"), true, s).clicked() {
                    if let Some(l) = self.sel_layer_row {
                        self.set_layer_of_selection(l);
                    }
                }
            });
        });
        // cut info
        ui.add_space(2.0);
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(egui::RichText::new(tr("Cut Info")).size(12.0));
        let gray = Color32::from_gray(110);
        let enabled = self.sel_layer_row.is_some();
        let l = self.sel_layer_row.unwrap_or(0);
        let before = self.doc.layers[l].clone();
        // four fixed columns sized from the panel width: label | box | label | box
        let full = ui.available_width();
        let fw = 48.0; // value box
        let gap = 6.0;
        let lw1 = ((full - 2.0 * fw - 4.0 * gap) * 0.45).max(40.0);
        let lw2 = (full - 2.0 * fw - 4.0 * gap - lw1).max(40.0);
        let label_cell = |ui: &mut Ui, w: f32, text: &str| {
            ui.allocate_ui_with_layout(vec2(w, 18.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_width(w);
                ui.add(egui::Label::new(egui::RichText::new(text).color(gray)).truncate());
            });
        };
        let cs = &mut self.doc.layers[l];
        let rows: [(&str, &str); 3] = [(tr("Layer Color"), tr("Speed (mm/s)")), (tr("Pass Count"), tr("Power Max (%)")), (tr("Interval (mm)"), tr("Power Min (%)"))];
        for (i, (a, b)) in rows.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.spacing_mut().interact_size.y = 18.0;
                label_cell(ui, lw1, a);
                ui.allocate_ui(vec2(fw, 18.0), |ui| {
                    ui.set_width(fw);
                    match i {
                        0 => {
                            let c = PALETTE[l];
                            let (r, _) = ui.allocate_exact_size(vec2(fw, 15.0), Sense::hover());
                            ui.painter().rect_filled(r, 0.0, if enabled { Color32::from_rgb(c[0], c[1], c[2]) } else { Color32::from_gray(225) });
                            ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_gray(160)), StrokeKind::Inside);
                        }
                        1 => {
                            ui.add_enabled(enabled, egui::DragValue::new(&mut cs.passes).range(1..=100));
                        }
                        2 => {
                            ui.add_enabled(enabled, egui::DragValue::new(&mut cs.interval).speed(0.005).range(0.01..=10.0).fixed_decimals(3));
                        }
                        _ => {}
                    }
                });
                label_cell(ui, lw2, b);
                ui.allocate_ui(vec2(fw, 18.0), |ui| {
                    ui.set_width(fw);
                    match i {
                        0 => ui.add_enabled(enabled, egui::DragValue::new(&mut cs.speed).speed(0.5).range(0.1..=1000.0).fixed_decimals(1)),
                        1 => ui.add_enabled(enabled, egui::DragValue::new(&mut cs.max_power).speed(0.5).range(0.0..=100.0).fixed_decimals(2)),
                        _ => ui.add_enabled(enabled, egui::DragValue::new(&mut cs.min_power).speed(0.5).range(0.0..=100.0).fixed_decimals(2)),
                    };
                });
            });
        }
        if self.doc.layers[l] != before {
            self.dirty = true;
            self.preview = None;
        }
    }

    fn move_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        let en = self.connected;
        ui.horizontal(|ui| {
            ui.label(tr("Position:"));
            ui.monospace(format!("X {:.2}  Y {:.2}  Z {:.2}", self.status.wpos[0], self.status.wpos[1], self.status.wpos[2]));
        });
        ui.horizontal(|ui| {
            ui.label(tr("State:"));
            let st = if self.connected { if self.status.state.is_empty() { "...".to_string() } else { self.status.state.clone() } } else { tr("Disconnected").to_string() };
            ui.strong(st);
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            // jog pad
            egui::Grid::new("jog").spacing(vec2(3.0, 3.0)).show(ui, |ui| {
                let s = self.dev.jog_step;
                // direction on screen: x to the right, y downwards
                let b = |ui: &mut Ui, x: f32, y: f32| arrow_button(ui, vec2(x, y), en).clicked();
                if b(ui, -1.0, -1.0) {
                    self.jog(-s, s);
                }
                if b(ui, 0.0, -1.0) {
                    self.jog(0.0, s);
                }
                if b(ui, 1.0, -1.0) {
                    self.jog(s, s);
                }
                ui.end_row();
                if b(ui, -1.0, 0.0) {
                    self.jog(-s, 0.0);
                }
                if wide_button(ui, 38.0, 30.0, Some(Ic::Home), "", en).on_hover_text(tr("Home ($H)")).clicked() {
                    self.send_line("$H");
                }
                if b(ui, 1.0, 0.0) {
                    self.jog(s, 0.0);
                }
                ui.end_row();
                if b(ui, -1.0, 1.0) {
                    self.jog(-s, -s);
                }
                if b(ui, 0.0, 1.0) {
                    self.jog(0.0, -s);
                }
                if b(ui, 1.0, 1.0) {
                    self.jog(s, -s);
                }
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Distance (mm)"));
                    ui.add(egui::DragValue::new(&mut self.dev.jog_step).range(0.01..=500.0).speed(0.1));
                });
                ui.horizontal(|ui| {
                    for v in [0.1, 1.0, 10.0, 50.0] {
                        if ui.selectable_label(self.dev.jog_step == v, format!("{}", v)).clicked() {
                            self.dev.jog_step = v;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Speed (mm/s)"));
                    ui.add(egui::DragValue::new(&mut self.dev.jog_speed).range(1.0..=500.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Z");
                    if ui.add_enabled(en, egui::Button::new("Z+")).clicked() {
                        let f = self.dev.jog_speed * 60.0;
                        let s = self.dev.jog_step;
                        self.send_line(&format!("$J=G91 G21 Z{:.3} F{:.0}", s, f));
                    }
                    if ui.add_enabled(en, egui::Button::new("Z-")).clicked() {
                        let f = self.dev.jog_speed * 60.0;
                        let s = self.dev.jog_step;
                        self.send_line(&format!("$J=G91 G21 Z{:.3} F{:.0}", -s, f));
                    }
                });
            });
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(en, egui::Button::new(tr("Set Origin"))).on_hover_text(tr("Makes the current laser position the work origin (G92 X0 Y0)")).clicked() {
                self.send_line("G92 X0 Y0");
            }
            if ui.add_enabled(en, egui::Button::new(tr("Clear Origin"))).clicked() {
                self.send_line("G92.1");
            }
            if ui.add_enabled(en, egui::Button::new(tr("Set User Origin here"))).clicked() {
                self.user_origin = [self.status.wpos[0], self.status.wpos[1]];
                self.settings_dirty = true;
            }
            if ui.add_enabled(en, egui::Button::new(tr("Go to Origin"))).clicked() {
                self.go_to(0.0, 0.0);
            }
            if ui.add_enabled(en, egui::Button::new(tr("Unlock ($X)"))).clicked() {
                self.send_line("$X");
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(tr("Fire power %"));
            ui.add(egui::DragValue::new(&mut self.fire_power).range(0.0..=20.0).speed(0.1));
            let label = if self.fire_on { tr("Laser OFF") } else { tr("Fire (low power)") };
            if ui.add_enabled(en, egui::Button::new(label).fill(if self.fire_on { Color32::from_rgb(240, 120, 110) } else { Color32::from_gray(225) })).on_hover_text(tr("Turns the laser on at low power to see the dot. Wear safety glasses.")).clicked() {
                if self.fire_on {
                    self.send_line("M5");
                    self.fire_on = false;
                } else {
                    let s = (self.fire_power / 100.0 * self.dev.s_max).round();
                    self.send_line(&format!("M3 S{}", s));
                    self.send_line("G1 F1000");
                    self.fire_on = true;
                }
            }
        });
        if let Some(a) = &self.last_alarm {
            ui.add_space(4.0);
            ui.colored_label(Color32::from_rgb(190, 30, 30), a.clone());
            ui.label(tr("Click Unlock ($X) or Home to clear the alarm."));
        }
    }

    fn console_panel(&mut self, ui: &mut Ui, body_h: f32) {
        ui.add_space(2.0);
        let mut h = body_h - 60.0;
        if let (Some(p), false) = (self.conn_problem.clone(), self.connected) {
            egui::Frame::new().fill(Color32::from_rgb(253, 236, 234)).stroke(Stroke::new(1.0, Color32::from_rgb(220, 150, 140))).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.label(egui::RichText::new(p).size(11.5).color(Color32::from_rgb(160, 20, 20)));
            });
            h -= 52.0;
        }
        let h = h.max(60.0);
        egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, Color32::from_gray(170))).show(ui, |ui| {
            ui.set_min_height(h);
            ui.set_max_height(h);
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                let start = self.console.len().saturating_sub(400);
                for l in &self.console[start..] {
                    ui.label(egui::RichText::new(l).monospace().size(11.5));
                }
            });
        });
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.console_input).desired_width(ui.available_width() - 50.0).hint_text(tr("Command (e.g. $$, $I, G0 X10)")));
            let send = ui.button(tr("Send")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if send && !self.console_input.trim().is_empty() {
                let c = self.console_input.trim().to_string();
                if c == "?" {
                    self.realtime(b'?');
                } else if c.eq_ignore_ascii_case("ctrl-x") || c == "^X" {
                    self.realtime(0x18);
                } else {
                    if c == "$$" {
                        self.grbl_params.clear();
                        self.collecting_params = true;
                    }
                    self.send_line(&c);
                }
                self.console_input.clear();
                r.request_focus();
            }
        });
        ui.horizontal(|ui| {
            for c in ["$$", "$#", "$I", "$G", "$X", "$H"] {
                if ui.add_enabled(self.connected, egui::Button::new(c)).clicked() {
                    if c == "$$" {
                        self.grbl_params.clear();
                        self.collecting_params = true;
                    }
                    self.send_line(c);
                }
            }
            if ui.add_enabled(self.connected, egui::Button::new(tr("Reset"))).on_hover_text("Ctrl-X").clicked() {
                self.realtime(0x18);
            }
            if ui.button(tr("Clear")).clicked() {
                self.console.clear();
            }
            if ui.button(tr("Copy")).on_hover_text(tr("Copies the whole Console text, to paste it when asking for help")).clicked() {
                ui.ctx().copy_text(self.console.join("\n"));
                self.flash(tr("Console text copied"));
            }
        });
    }

    fn camera_panel(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        ui.label(tr("No camera connected."));
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tr("Camera alignment and overlay are not available in this version.")).color(Color32::from_gray(110)));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_enabled(false, egui::Button::new(tr("Update Overlay")));
            ui.add_enabled(false, egui::Button::new(tr("Trace Image")));
        });
    }

    fn var_text_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.label(tr("Write %n in a text to insert the serial number, %d for today's date."));
        ui.add_space(4.0);
        let before = self.var_text.current;
        egui::Grid::new("vt").spacing(vec2(8.0, 4.0)).show(ui, |ui| {
            ui.label(tr("Start"));
            ui.add(egui::DragValue::new(&mut self.var_text.start));
            ui.label(tr("End"));
            ui.add(egui::DragValue::new(&mut self.var_text.end));
            ui.end_row();
            ui.label(tr("Current"));
            ui.add(egui::DragValue::new(&mut self.var_text.current));
            ui.label(tr("Advance by"));
            ui.add(egui::DragValue::new(&mut self.var_text.advance));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            let mut a = self.var_text.auto_advance;
            toggle(ui, &mut a, tr("Auto-advance after each job"), Color32::from_rgb(45, 160, 70));
            self.var_text.auto_advance = a;
        });
        ui.horizontal(|ui| {
            if ui.button(tr("Prev")).clicked() {
                self.var_text.current -= self.var_text.advance;
            }
            if ui.button(tr("Next")).clicked() {
                self.var_text.current += self.var_text.advance;
            }
            if ui.button(tr("Reset")).clicked() {
                self.var_text.current = self.var_text.start;
            }
        });
        if self.var_text.current != before {
            self.rerender_texts();
            self.settings_dirty = true;
        }
    }

    fn laser_panel(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        ui.spacing_mut().item_spacing.x = 2.0;
        // status line
        let st = if self.connected {
            if self.job_running {
                let (a, t) = self.progress;
                let pct = if t > 0 { a as f32 * 100.0 / t as f32 } else { 0.0 };
                let secs = self.job_start.elapsed().as_secs();
                format!("{} {:.0}%  ({}:{:02})  {}", tr("Running"), pct, secs / 60, secs % 60, self.status.state)
            } else if self.status.state.is_empty() {
                tr("Connecting...").to_string()
            } else {
                format!("{}  X {:.2} Y {:.2}", tr_state(&self.status.state), self.status.wpos[0], self.status.wpos[1])
            }
        } else if let Some(r) = &self.reconnect {
            format!("{} ({}/{})", tr("Reconnecting..."), r.attempts.max(1), RECONNECT_ATTEMPTS)
        } else if self.connecting {
            tr("Connecting...").to_string()
        } else {
            tr("Disconnected").to_string()
        };
        let shown = if self.connected && self.status.state == "Idle" && !self.job_running { tr("Ready").to_string() } else { st.clone() };
        let problem = self.conn_problem.clone();
        ui.horizontal(|ui| {
            // Console button: opens the Console tab, where every message from the laser and every error is listed
            let bw = 78.0;
            let lw = (ui.available_width() - bw - 6.0).max(40.0);
            ui.allocate_ui_with_layout(vec2(lw, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(lw);
                let col = if problem.is_some() && !self.connected { Color32::from_rgb(190, 30, 30) } else { Color32::from_gray(20) };
                ui.add(egui::Label::new(egui::RichText::new(&shown).size(12.5).color(col)).truncate()).on_hover_text(st.clone());
            });
            let tip = match &problem {
                Some(p) => format!("{}\n\n{}", tr("Open the Console to see what the laser answered and why it failed."), p),
                None => tr("Open the Console to see what the laser answered and why it failed.").to_string(),
            };
            let r = wide_button(ui, bw, 20.0, Some(Ic::Console), tr("Console"), true).on_hover_text(tip);
            if problem.is_some() && !self.connected {
                ui.painter().circle_filled(r.rect.right_top() + vec2(-4.0, 4.0), 3.5, Color32::from_rgb(220, 40, 30));
            }
            if r.clicked() {
                self.right_tab = RightTab::Console;
            }
        });
        if let (Some(p), false) = (&problem, self.connected) {
            ui.add(egui::Label::new(egui::RichText::new(p).size(11.5).color(Color32::from_rgb(190, 30, 30))).truncate()).on_hover_text(p.clone());
        }
        if self.job_running {
            let (a, t) = self.progress;
            ui.add(egui::ProgressBar::new(if t > 0 { a as f32 / t as f32 } else { 0.0 }).desired_height(4.0));
        }
        ui.add_space(1.0);
        let bw = (w - 8.0) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let pause_label = if self.job_paused { tr("Resume") } else { tr("Pause") };
            if wide_button(ui, bw, 31.0, Some(if self.job_paused { Ic::Play } else { Ic::Pause }), pause_label, true).clicked() {
                self.pause_resume();
            }
            if wide_button(ui, bw, 31.0, Some(Ic::Stop), tr("Stop"), true).clicked() {
                self.stop();
            }
            let can_start = self.connected && !self.job_running;
            if wide_button(ui, bw, 31.0, Some(Ic::Play), tr("Start"), can_start).clicked() {
                self.start_job();
            }
        });
        ui.add_space(1.0);
        let fw = (w - 12.0) / 4.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if wide_button(ui, fw, 30.0, Some(Ic::FrameRect), tr("Frame"), self.connected).on_hover_text(tr("Trace the rectangle around the job")).clicked() {
                self.frame(false);
            }
            if wide_button(ui, fw, 30.0, Some(Ic::FrameRound), tr("Frame"), self.connected).on_hover_text(tr("Trace the outline (rubber band) around the job")).clicked() {
                self.frame(true);
            }
            if wide_button(ui, fw, 30.0, None, tr("Save GCode"), !self.doc.shapes.is_empty()).clicked() {
                self.save_gcode();
            }
            if wide_button(ui, fw, 30.0, None, tr("Run GCode"), true).clicked() {
                self.run_gcode_file();
            }
        });
        ui.add_space(1.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            // widths shared out from the panel width so the "Start From" box always fits
            let bw1 = ((w - 12.0) * 0.22).clamp(60.0, 84.0);
            let bw2 = ((w - 12.0) * 0.24).clamp(64.0, 92.0);
            if wide_button(ui, bw1, 22.0, Some(Ic::Home), tr("Home"), true).clicked() {
                if self.connected {
                    self.send_line("$H");
                } else {
                    self.flash(tr("Laser not connected"));
                }
            }
            if wide_button(ui, bw2, 22.0, None, tr("Go to Origin"), true).clicked() {
                if self.connected {
                    self.go_to(0.0, 0.0);
                } else {
                    self.flash(tr("Laser not connected"));
                }
            }
            ui.add_space(2.0);
            let rest = ui.available_width();
            let lab_w = (rest * 0.42).min(ui.fonts_mut(|f| f.layout_no_wrap(tr("Start From:").to_string(), egui::FontId::proportional(12.5), Color32::BLACK).size().x) + 2.0);
            ui.allocate_ui_with_layout(vec2(lab_w, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(lab_w);
                ui.add(egui::Label::new(tr("Start From:")).truncate());
            });
            let label = match self.start_from {
                StartFrom::Absolute => tr("Absolute Coords"),
                StartFrom::UserOrigin => tr("User Origin"),
                StartFrom::CurrentPosition => tr("Current Position"),
            };
            if self.rotary_uses_mark() {
                // rotary jobs are placed on the marked position; say so instead of the usual choice
                let cw = (ui.available_width() - 6.0).max(40.0);
                let r = wide_button(ui, cw, 22.0, None, tr("Rotary mark"), true).on_hover_text(tr("Rotary jobs start at the marked position. Change it in Rotary Setup."));
                if r.clicked() {
                    self.open_rotary_setup();
                }
                return;
            }
            egui::ComboBox::from_id_salt("startfrom").width((ui.available_width() - 6.0).max(40.0)).truncate().selected_text(label).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.start_from, StartFrom::Absolute, tr("Absolute Coords"));
                ui.selectable_value(&mut self.start_from, StartFrom::UserOrigin, tr("User Origin"));
                ui.selectable_value(&mut self.start_from, StartFrom::CurrentPosition, tr("Current Position"));
            });
        });
        // job origin grid, right-aligned inside the panel
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let en = self.start_from != StartFrom::Absolute;
            let lab = tr("Job Origin");
            let lab_w = ui.fonts_mut(|f| f.layout_no_wrap(lab.to_string(), egui::FontId::proportional(12.5), Color32::BLACK).size().x) + 8.0;
            ui.add_space((w - 104.0 - lab_w - 4.0).max(0.0));
            let (lr, _) = ui.allocate_exact_size(vec2(lab_w, 46.0), Sense::hover());
            ui.painter().text(pos2(lr.right() - 4.0, lr.center().y), egui::Align2::RIGHT_CENTER, lab, egui::FontId::proportional(12.5), Color32::from_gray(if en { 20 } else { 60 }));
            let (gr, _) = ui.allocate_exact_size(vec2(100.0, 46.0), Sense::hover());
            for i in 0..9 {
                let c = pos2(gr.left() + 12.0 + (i % 3) as f32 * 33.0, gr.top() + 7.0 + (i / 3) as f32 * 15.5);
                let resp = ui.interact(Rect::from_center_size(c, vec2(14.0, 14.0)), ui.scope_id().with(("jo", i)), Sense::click());
                ui.painter().circle_filled(c, 5.5, Color32::WHITE);
                ui.painter().circle_stroke(c, 5.5, Stroke::new(1.0, Color32::from_gray(150)));
                if self.job_origin == i {
                    ui.painter().circle_filled(c, 3.0, Color32::from_gray(if en { 30 } else { 120 }));
                }
                if resp.clicked() {
                    self.job_origin = i;
                }
            }
        });
        let half = (w - 8.0) / 2.0;
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(half, 18.0), |ui| {
                ui.set_width(half);
                toggle_fit(ui, &mut self.cut_selected, tr("Cut Selected Graphics"), Color32::from_rgb(120, 40, 40));
            });
            ui.add_space(2.0);
            ui.allocate_ui(vec2(half, 18.0), |ui| {
                ui.set_width(half);
                if self.dev.show_rotary_on_main {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        self.rotary_switch(ui);
                        if crate::ui::icon_button(ui, Ic::Rotary, tr("Rotary Setup..."), true, 18.0).clicked() {
                            self.open_rotary_setup();
                        }
                    });
                } else {
                    ui.label("");
                }
            });
        });
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(half, 18.0), |ui| {
                ui.set_width(half);
                toggle_fit(ui, &mut self.use_sel_origin, tr("Use Selection Origin"), Color32::from_rgb(45, 160, 70));
            });
            ui.add_space(2.0);
            let r = wide_button(ui, half + 2.0, 20.0, None, tr("Show Last Position"), true);
            // red target just left of the (centred) label
            let lw = ui.fonts_mut(|f| f.layout_no_wrap(tr("Show Last Position").to_string(), egui::FontId::proportional(12.5), Color32::BLACK).size().x).min(r.rect.width() - 30.0);
            let ix = (r.rect.center().x - lw / 2.0 - 9.0).max(r.rect.left() + 8.0);
            crate::icons::draw(ui.painter(), Rect::from_center_size(pos2(ix, r.rect.center().y), vec2(12.0, 12.0)), Ic::Target, Color32::from_rgb(220, 30, 30));
            if r.clicked() {
                self.show_last_pos = !self.show_last_pos;
            }
        });
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(half, 18.0), |ui| {
                ui.set_width(half);
                toggle_fit(ui, &mut self.optimize, tr("Optimize Cut Path"), Color32::from_rgb(45, 160, 70));
            });
            ui.add_space(2.0);
            if wide_button(ui, half + 2.0, 20.0, None, tr("Optimization Settings"), true).clicked() {
                self.show_opt = true;
            }
        });
        ui.add_space(1.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if wide_button(ui, 84.0, 22.0, None, tr("Devices"), true).clicked() {
                self.show_devices = true;
            }
            // port selector
            let cur = if self.connected || self.connecting {
                self.ports.iter().find(|p| p.name == self.conn_port).map(|p| p.label()).unwrap_or(self.conn_port.clone())
            } else if let Some(p) = self.ports.first() {
                p.label()
            } else {
                tr("(no ports)").to_string()
            };
            let ports = self.ports.clone();
            let mut pick: Option<String> = None;
            let mut disc = false;
            let pw = (ui.available_width() - 8.0) / 2.0;
            egui::ComboBox::from_id_salt("port").width(pw).selected_text(cur).show_ui(ui, |ui| {
                if ports.is_empty() {
                    ui.label(tr("No serial ports found."));
                    ui.label(tr("Is the laser plugged in and its USB driver installed?"));
                }
                for p in &ports {
                    let txt = if p.desc.is_empty() { p.label() } else { format!("{}  - {}", p.label(), p.desc) };
                    if ui.selectable_label(self.connected && p.name == self.conn_port, txt).clicked() {
                        pick = Some(p.name.clone());
                    }
                }
                ui.separator();
                if self.connected && ui.button(tr("Disconnect")).clicked() {
                    disc = true;
                }
            });
            if let Some(p) = pick {
                self.connect(&p);
            }
            if disc {
                self.disconnect();
            }
            egui::ComboBox::from_id_salt("devkind").width(ui.available_width() - 2.0).selected_text(self.dev.name.clone()).show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "GRBL");
                if ui.button(tr("Device Settings")).clicked() {
                    self.show_devices = true;
                }
            });
        });
    }

    fn library_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(tr("Material"));
            ui.add(egui::TextEdit::singleline(&mut self.lib_material).desired_width(110.0));
            ui.label(tr("Thickness"));
            ui.add(egui::TextEdit::singleline(&mut self.lib_thickness).desired_width(60.0));
        });
        ui.horizontal(|ui| {
            if ui.button(tr("Create from layer")).on_hover_text(tr("Saves the selected layer's settings")).clicked() {
                if let Some(l) = self.sel_layer_row {
                    let e = LibraryEntry { material: if self.lib_material.is_empty() { tr("Material").to_string() } else { self.lib_material.clone() }, thickness: self.lib_thickness.clone(), settings: self.doc.layers[l].clone() };
                    self.library.push(e);
                    self.settings_dirty = true;
                }
            }
            if ui.add_enabled(self.lib_sel.is_some(), egui::Button::new(tr("Assign to layer"))).clicked() {
                if let (Some(i), Some(l)) = (self.lib_sel, self.sel_layer_row) {
                    if let Some(e) = self.library.get(i).cloned() {
                        self.checkpoint();
                        let name = self.doc.layers[l].name.clone();
                        self.doc.layers[l] = e.settings.clone();
                        self.doc.layers[l].name = name;
                    }
                }
            }
            if ui.add_enabled(self.lib_sel.is_some(), egui::Button::new(tr("Delete"))).clicked() {
                if let Some(i) = self.lib_sel {
                    if i < self.library.len() {
                        self.library.remove(i);
                        self.settings_dirty = true;
                    }
                    self.lib_sel = None;
                }
            }
        });
        egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, Color32::from_gray(170))).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(ui.available_height() - 6.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if self.library.is_empty() {
                    ui.label(egui::RichText::new(tr("No saved materials yet. Set up a layer, type a material name and click 'Create from layer'.")).color(Color32::from_gray(120)));
                }
                for (i, e) in self.library.iter().enumerate() {
                    let t = format!("{} {}  -  {}  {:.0} mm/s  {:.0}%  x{}", e.material, e.thickness, tr(e.settings.mode.label()), e.settings.speed, e.settings.max_power, e.settings.passes);
                    if ui.selectable_label(self.lib_sel == Some(i), t).clicked() {
                        self.lib_sel = Some(i);
                    }
                }
            });
        });
    }
}

fn tr_state(s: &str) -> String {
    let base = s.split(':').next().unwrap_or(s);
    match base {
        "Idle" => tr("Idle").into(),
        "Run" => tr("Running").into(),
        "Hold" => tr("Paused").into(),
        "Jog" => tr("Jogging").into(),
        "Alarm" => tr("Alarm").into(),
        "Door" => tr("Door open").into(),
        "Home" => tr("Homing").into(),
        "Check" => tr("Check mode").into(),
        "Sleep" => tr("Sleep").into(),
        _ => s.to_string(),
    }
}
