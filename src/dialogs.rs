// Pop-up windows.
use crate::grbl::UsbDriver;
use crate::app::*;
use crate::i18n::tr;
use crate::model::*;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind};

pub const CH340_DRIVER_URL: &str = "https://www.wch-ic.com/downloads/CH341SER_EXE.html";
pub const CP210X_DRIVER_URL: &str = "https://www.silabs.com/developers/usb-to-uart-bridge-vcp-drivers?tab=downloads";
pub const FTDI_DRIVER_URL: &str = "https://ftdichip.com/drivers/vcp-drivers/";

pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).creation_flags(0x08000000).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

fn grbl_param_desc(k: &str) -> &'static str {
    match k {
        "0" => "Step pulse time (µs)",
        "1" => "Step idle delay (ms)",
        "2" => "Step pulse invert (mask)",
        "3" => "Step direction invert (mask)",
        "4" => "Invert step enable pin",
        "5" => "Invert limit pins",
        "6" => "Invert probe pin",
        "10" => "Status report options",
        "11" => "Junction deviation (mm)",
        "12" => "Arc tolerance (mm)",
        "13" => "Report in inches",
        "20" => "Soft limits enable",
        "21" => "Hard limits enable",
        "22" => "Homing cycle enable",
        "23" => "Homing direction invert (mask)",
        "24" => "Homing locate feed rate (mm/min)",
        "25" => "Homing search seek rate (mm/min)",
        "26" => "Homing switch debounce delay (ms)",
        "27" => "Homing switch pull-off distance (mm)",
        "30" => "Maximum spindle speed / laser S max",
        "31" => "Minimum spindle speed",
        "32" => "Laser mode enable (must be 1 for lasers)",
        "100" => "X steps/mm",
        "101" => "Y steps/mm",
        "102" => "Z steps/mm",
        "110" => "X max rate (mm/min)",
        "111" => "Y max rate (mm/min)",
        "112" => "Z max rate (mm/min)",
        "120" => "X acceleration (mm/s²)",
        "121" => "Y acceleration (mm/s²)",
        "122" => "Z acceleration (mm/s²)",
        "130" => "X max travel (mm)",
        "131" => "Y max travel (mm)",
        "132" => "Z max travel (mm)",
        _ => "",
    }
}

impl App {
    pub fn open_machine_settings(&mut self) {
        self.show_machine = true;
        if self.connected {
            self.grbl_params.clear();
            self.collecting_params = true;
            self.send_line("$$");
        }
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) {
        self.cut_settings_window(ctx);
        self.devices_window(ctx);
        self.machine_window(ctx);
        self.preview_window(ctx);
        self.text_window(ctx);
        self.small_windows(ctx);
        self.rotary_window(ctx);
        self.material_window(ctx);
        self.recover_window(ctx);
        self.update_window(ctx);
    }

    fn cut_settings_window(&mut self, ctx: &egui::Context) {
        let Some(l) = self.cut_editor else { return };
        let mut open = true;
        let before = self.doc.layers[l].clone();
        egui::Window::new(format!("{} - {:02}", tr("Cut Settings Editor"), l)).open(&mut open).resizable(false).collapsible(false).default_pos(pos2(420.0, 160.0)).show(ctx, |ui| {
            let cs = &mut self.doc.layers[l];
            egui::Grid::new("cse").num_columns(2).spacing(vec2(10.0, 5.0)).show(ui, |ui| {
                ui.label(tr("Name"));
                ui.text_edit_singleline(&mut cs.name);
                ui.end_row();
                ui.label(tr("Mode"));
                egui::ComboBox::from_id_salt("csmode").selected_text(tr(cs.mode.label())).show_ui(ui, |ui| {
                    for m in Mode::ALL {
                        ui.selectable_value(&mut cs.mode, m, tr(m.label()));
                    }
                });
                ui.end_row();
                ui.label(tr("Speed (mm/s)"));
                ui.add(egui::DragValue::new(&mut cs.speed).speed(0.5).range(0.1..=1000.0));
                ui.end_row();
                ui.label(tr("Power Max (%)"));
                ui.add(egui::Slider::new(&mut cs.max_power, 0.0..=100.0));
                ui.end_row();
                ui.label(tr("Power Min (%)"));
                ui.add(egui::Slider::new(&mut cs.min_power, 0.0..=100.0));
                ui.end_row();
                ui.label(tr("Number of Passes"));
                ui.add(egui::DragValue::new(&mut cs.passes).range(1..=100));
                ui.end_row();
                ui.label(tr("Output"));
                ui.checkbox(&mut cs.output, tr("Burn this layer"));
                ui.end_row();
                ui.label(tr("Air Assist"));
                ui.checkbox(&mut cs.air, "M8 / M9");
                ui.end_row();
                if cs.mode != Mode::Line {
                    ui.label(tr("Interval (mm)"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut cs.interval).speed(0.005).range(0.01..=10.0).fixed_decimals(3));
                        ui.label(format!("= {:.0} DPI", 25.4 / cs.interval.max(0.001)));
                    });
                    ui.end_row();
                    ui.label(tr("Bi-directional"));
                    ui.checkbox(&mut cs.bidirectional, "");
                    ui.end_row();
                    ui.label(tr("Overscan (mm)"));
                    ui.add(egui::DragValue::new(&mut cs.overscan).speed(0.1).range(0.0..=50.0));
                    ui.end_row();
                }
                if cs.mode == Mode::Fill {
                    ui.label(tr("Scan Angle"));
                    ui.add(egui::DragValue::new(&mut cs.angle).speed(1.0).range(0.0..=180.0).suffix("°"));
                    ui.end_row();
                }
                if cs.mode == Mode::Image {
                    ui.label(tr("Image Mode"));
                    egui::ComboBox::from_id_salt("dith").selected_text(tr(cs.dither.label())).show_ui(ui, |ui| {
                        for d in Dither::ALL {
                            ui.selectable_value(&mut cs.dither, d, tr(d.label()));
                        }
                    });
                    ui.end_row();
                }
            });
        });
        if self.doc.layers[l] != before {
            self.dirty = true;
            self.preview = None;
        }
        if !open {
            self.cut_editor = None;
        }
    }

    fn devices_window(&mut self, ctx: &egui::Context) {
        if !self.show_devices {
            return;
        }
        let mut open = true;
        let before = format!("{:?}", self.dev);
        egui::Window::new(tr("Devices - GRBL laser")).open(&mut open).resizable(true).default_width(520.0).default_pos(pos2(300.0, 90.0)).show(ctx, |ui| {
            ui.heading(tr("Connection"));
            ui.horizontal(|ui| {
                ui.label(tr("Baud rate"));
                egui::ComboBox::from_id_salt("baud").selected_text(self.dev.baud.to_string()).show_ui(ui, |ui| {
                    for b in [9600u32, 19200, 38400, 57600, 115200, 230400, 250000, 460800, 921600] {
                        ui.selectable_value(&mut self.dev.baud, b, b.to_string());
                    }
                });
                ui.checkbox(&mut self.dev.auto_connect, tr("Connect automatically to the laser"));
            });
            ui.add_space(4.0);
            egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, Color32::from_gray(180))).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.ports.is_empty() {
                    ui.colored_label(Color32::from_rgb(180, 60, 20), tr("No serial ports found."));
                }
                let ports = self.ports.clone();
                for p in ports {
                    ui.horizontal(|ui| {
                        let is_conn = self.connected && self.conn_port == p.name;
                        ui.label(egui::RichText::new(&p.name).strong());
                        match p.chip {
                            Some(c) => {
                                ui.colored_label(Color32::from_rgb(20, 130, 40), c);
                            }
                            None => {}
                        }
                        ui.label(egui::RichText::new(&p.desc).color(Color32::from_gray(110)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if is_conn {
                                if ui.button(tr("Disconnect")).clicked() {
                                    self.disconnect();
                                }
                                ui.colored_label(Color32::from_rgb(20, 130, 40), tr("Connected"));
                            } else if ui.button(tr("Connect")).clicked() {
                                self.connect(&p.name);
                            }
                        });
                    });
                }
                if let Some(r) = &self.probe_result {
                    ui.separator();
                    for (p, b) in r {
                        match b {
                            Some(b) => ui.colored_label(Color32::from_rgb(20, 130, 40), format!("{}: {} ({})", p, tr("GRBL found"), b)),
                            None => ui.colored_label(Color32::from_gray(120), format!("{}: {}", p, tr("no GRBL answer"))),
                        };
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button(tr("Refresh ports")).clicked() {
                    self.refresh_ports();
                }
                let busy = self.probe.is_some();
                if ui.add_enabled(!busy && !self.ports.is_empty(), egui::Button::new(tr("Find my laser"))).on_hover_text(tr("Opens each port and waits for the GRBL greeting")).clicked() {
                    self.start_probe();
                }
                if busy {
                    ui.spinner();
                    ui.label(tr("Searching..."));
                }
                if ui.button(tr("USB driver help")).clicked() {
                    self.show_driver = true;
                }
            });
            ui.separator();
            ui.heading(tr("Machine"));
            egui::Grid::new("devgrid").num_columns(2).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                ui.label(tr("Name"));
                ui.text_edit_singleline(&mut self.dev.name);
                ui.end_row();
                ui.label(tr("Work area width (mm)"));
                ui.add(egui::DragValue::new(&mut self.dev.width).range(10.0..=3000.0));
                ui.end_row();
                ui.label(tr("Work area height (mm)"));
                ui.add(egui::DragValue::new(&mut self.dev.height).range(10.0..=3000.0));
                ui.end_row();
                ui.label(tr("Origin"));
                let names = [tr("Front Left"), tr("Rear Left"), tr("Rear Right"), tr("Front Right")];
                egui::ComboBox::from_id_salt("orig").selected_text(names[self.dev.origin_corner as usize % 4]).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut self.dev.origin_corner, i as u8, *n);
                    }
                });
                ui.end_row();
                ui.label(tr("S value max ($30)"));
                ui.add(egui::DragValue::new(&mut self.dev.s_max).range(1.0..=100000.0));
                ui.end_row();
                ui.label(tr("Laser power mode"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.dev.m4_dynamic, true, tr("M4 dynamic (recommended)"));
                    ui.radio_value(&mut self.dev.m4_dynamic, false, tr("M3 constant"));
                });
                ui.end_row();
                ui.label(tr("Home on connect"));
                ui.checkbox(&mut self.dev.home_on_connect, tr("Machine has limit switches ($22=1)"));
                ui.end_row();
                ui.label(tr("Return to origin after job"));
                ui.checkbox(&mut self.dev.return_to_origin, "");
                ui.end_row();
                ui.label(tr("Frame speed (mm/s)"));
                ui.add(egui::DragValue::new(&mut self.dev.frame_speed).range(1.0..=500.0));
                ui.end_row();
                ui.label(tr("Frame power (%)"));
                ui.add(egui::DragValue::new(&mut self.dev.frame_power).range(0.0..=10.0).speed(0.1)).on_hover_text(tr("0 = laser off while framing"));
                ui.end_row();
                ui.label(tr("Travel speed for estimates (mm/min)"));
                ui.add(egui::DragValue::new(&mut self.dev.rapid_speed).range(100.0..=50000.0));
                ui.end_row();
                ui.label(tr("Start G-code"));
                ui.add(egui::TextEdit::multiline(&mut self.dev.header).desired_rows(2).desired_width(260.0));
                ui.end_row();
                ui.label(tr("End G-code"));
                ui.add(egui::TextEdit::multiline(&mut self.dev.footer).desired_rows(2).desired_width(260.0));
                ui.end_row();
                ui.label(tr("Rotary Job Header"));
                ui.add(egui::TextEdit::multiline(&mut self.dev.header_rotary).desired_rows(1).desired_width(260.0))
                    .on_hover_text(tr("Added to the job header only when rotary mode is enabled. Leave blank for none."));
                ui.end_row();
                ui.label(tr("Non-Rotary Job Header"));
                ui.add(egui::TextEdit::multiline(&mut self.dev.header_non_rotary).desired_rows(1).desired_width(260.0))
                    .on_hover_text(tr("Added to the job header only when rotary mode is disabled. Leave blank for none."));
                ui.end_row();
                ui.label(tr("Rotary"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.dev.show_rotary_on_main, tr("Show Rotary Enable on Main Window"))
                        .on_hover_text(tr("Turn this on to show the 'Rotary Enable' toggle in the main laser window"));
                    if ui.button(tr("Rotary Setup...")).clicked() {
                        self.open_rotary_setup();
                    }
                });
                ui.end_row();
            });
            if self.connected {
                ui.horizontal(|ui| {
                    if ui.button(tr("Read size from machine ($130/$131)")).clicked() {
                        self.open_machine_settings();
                        self.show_machine = true;
                    }
                });
            }
        });
        if format!("{:?}", self.dev) != before {
            self.settings_dirty = true;
            self.view_init = false;
        }
        if !open {
            self.show_devices = false;
        }
    }

    fn machine_window(&mut self, ctx: &egui::Context) {
        if !self.show_machine {
            return;
        }
        let mut open = true;
        egui::Window::new(tr("Machine Settings (GRBL $$)")).open(&mut open).default_size(vec2(480.0, 460.0)).default_pos(pos2(320.0, 100.0)).show(ctx, |ui| {
            if !self.connected {
                ui.colored_label(Color32::from_rgb(180, 60, 20), tr("Connect the laser to read its settings."));
                return;
            }
            ui.horizontal(|ui| {
                if ui.button(tr("Read")).clicked() {
                    self.grbl_params.clear();
                    self.collecting_params = true;
                    self.send_line("$$");
                }
                let changed: Vec<(String, String)> = self.grbl_params.iter().filter(|p| p.value != p.orig).map(|p| (p.key.clone(), p.value.clone())).collect();
                if ui.add_enabled(!changed.is_empty(), egui::Button::new(format!("{} ({})", tr("Write"), changed.len()))).clicked() {
                    for (k, v) in changed {
                        self.send_line(&format!("${}={}", k, v));
                    }
                    for p in self.grbl_params.iter_mut() {
                        p.orig = p.value.clone();
                    }
                }
                if let (Some(w), Some(h)) = (
                    self.grbl_params.iter().find(|p| p.key == "130").and_then(|p| p.value.parse::<f64>().ok()),
                    self.grbl_params.iter().find(|p| p.key == "131").and_then(|p| p.value.parse::<f64>().ok()),
                ) {
                    if ui.button(format!("{} {:.0} x {:.0} mm", tr("Use work area"), w, h)).clicked() {
                        self.dev.width = w;
                        self.dev.height = h;
                        self.settings_dirty = true;
                        self.view_init = false;
                    }
                }
            });
            if self.grbl_params.iter().any(|p| p.key == "32" && p.value == "0") {
                ui.colored_label(Color32::from_rgb(190, 30, 30), tr("Laser mode ($32) is off: set it to 1 so the laser turns off between moves."));
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("params").striped(true).num_columns(3).show(ui, |ui| {
                    for p in self.grbl_params.iter_mut() {
                        ui.monospace(format!("${}", p.key));
                        ui.add(egui::TextEdit::singleline(&mut p.value).desired_width(90.0));
                        ui.label(tr(grbl_param_desc(&p.key)));
                        ui.end_row();
                    }
                });
            });
        });
        if !open {
            self.show_machine = false;
        }
    }

    fn preview_window(&mut self, ctx: &egui::Context) {
        if !self.show_preview {
            return;
        }
        if self.preview.is_none() {
            self.make_preview();
        }
        let mut open = true;
        let (w, h) = (self.dev.width, self.dev.height);
        egui::Window::new(tr("Preview")).open(&mut open).default_size(vec2(640.0, 560.0)).default_pos(pos2(200.0, 80.0)).show(ctx, |ui| {
            let Some(pv) = &mut self.preview else { return };
            let t = pv.time as u64;
            ui.horizontal(|ui| {
                ui.label(format!("{} {}:{:02}:{:02}", tr("Estimated time:"), t / 3600, (t / 60) % 60, t % 60));
                ui.separator();
                ui.label(format!("{} {:.0} mm", tr("Cut length:"), pv.cut_len));
                ui.separator();
                ui.label(format!("{} {:.0} mm", tr("Travel:"), pv.travel_len));
            });
            ui.add(egui::Slider::new(&mut pv.progress, 0.0..=1.0).show_value(false).text(tr("Progress")));
            let avail = ui.available_size() - vec2(0.0, 4.0);
            let (rect, _) = ui.allocate_exact_size(avail, Sense::hover());
            let pa = ui.painter_at(rect);
            pa.rect_filled(rect, 0.0, Color32::WHITE);
            let z = ((rect.width() - 20.0) / w as f32).min((rect.height() - 20.0) / h as f32);
            let ox = rect.center().x - w as f32 * z / 2.0;
            let oy = rect.center().y + h as f32 * z / 2.0;
            let ts = |x: f64, y: f64| pos2(ox + x as f32 * z, oy - y as f32 * z);
            pa.rect_stroke(Rect::from_two_pos(ts(0.0, 0.0), ts(w, h)), 0.0, Stroke::new(1.0, Color32::from_gray(120)), StrokeKind::Middle);
            let n = (pv.moves.len() as f32 * pv.progress) as usize;
            let mut cur = (0.0, 0.0);
            let mut shapes = vec![];
            for m in pv.moves.iter().take(n) {
                let a = ts(cur.0, cur.1);
                let b = ts(m.x, m.y);
                if m.rapid {
                    shapes.push(egui::Shape::line_segment([a, b], Stroke::new(0.5, Color32::from_rgb(120, 170, 255))));
                } else if m.power > 0.0 {
                    let k = (255.0 - m.power.clamp(0.0, 100.0) * 2.4) as u8;
                    shapes.push(egui::Shape::line_segment([a, b], Stroke::new(1.0, Color32::from_rgb(k, k / 3, k / 3))));
                }
                cur = (m.x, m.y);
            }
            pa.extend(shapes);
            let lp = ts(cur.0, cur.1);
            pa.circle_filled(lp, 3.0, Color32::RED);
        });
        if !open {
            self.show_preview = false;
        }
    }

    fn text_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.text_edit else { return };
        let Some(td) = self.doc.shapes.iter().find(|s| s.id == id).and_then(|s| if let Kind::Text(td, _) = &s.kind { Some(td.clone()) } else { None }) else {
            self.text_edit = None;
            return;
        };
        let mut text = td.text.clone();
        let mut open = true;
        let mut done = false;
        egui::Window::new(tr("Text")).open(&mut open).collapsible(false).resizable(false).default_pos(pos2(360.0, 200.0)).show(ctx, |ui| {
            ui.label(tr("Type your text (Enter = new line). Use %n for a serial number."));
            let r = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(3).desired_width(320.0));
            if self.text_edit_focus {
                r.request_focus();
                self.text_edit_focus = false;
            }
            if ui.button(tr("OK")).clicked() {
                done = true;
            }
        });
        if text != td.text {
            let nt = TextData { text: text.clone(), ..td.clone() };
            let polys = self.render_text(&nt);
            if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == id) {
                s.kind = Kind::Text(nt, polys);
            }
            self.dirty = true;
        }
        if !open || done {
            self.text_edit = None;
            if text.trim().is_empty() {
                self.doc.shapes.retain(|s| s.id != id);
                self.sel.remove(&id);
            }
        }
    }

    fn small_windows(&mut self, ctx: &egui::Context) {
        // about
        if self.show_about {
            let mut open = true;
            egui::Window::new(tr("About")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                let id = egui::Id::new("about_logo");
                let logo = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).or_else(|| {
                    let img = image::load_from_memory(include_bytes!("../assets/logo.png")).ok()?.to_rgba8();
                    let size = [img.width() as usize, img.height() as usize];
                    let tex = ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR);
                    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
                    Some(tex)
                });
                if let Some(tex) = logo {
                    let s = tex.size_vec2();
                    ui.vertical_centered(|ui| ui.image((tex.id(), s * (300.0 / s.x))));
                    ui.add_space(6.0);
                }
                ui.heading(concat!("OPLaser ", env!("CARGO_PKG_VERSION")));
                ui.label(tr("Free laser design and control software for GRBL engravers."));
                ui.label(tr("Connects over USB serial (CH340, CP210x, FTDI and native USB)."));
            });
            self.show_about = open;
        }
        // parts of an imported file that were left out
        if let Some(n) = self.import_note.clone() {
            let mut open = true;
            let mut ok = false;
            egui::Window::new(tr("Some things were not imported")).open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).default_width(400.0).show(ctx, |ui| {
                for l in n.lines() {
                    ui.label(l);
                    ui.add_space(3.0);
                }
                ok = ui.button(tr("OK")).clicked();
            });
            if ok || !open {
                self.import_note = None;
            }
        }
        // driver help
        if self.show_driver {
            let mut open = true;
            egui::Window::new(tr("Connecting your laser")).open(&mut open).default_width(470.0).collapsible(false).show(ctx, |ui| {
                ui.label(tr("The laser's board talks through a USB chip, and Windows needs that chip's driver to create a COM port."));
                ui.add_space(4.0);
                ui.label(tr("1. Plug the laser in with the USB cable and turn it on."));
                ui.label(tr("2. Click the button below to see which chip it has and whether its driver works."));
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.usb_scan.is_none(), egui::Button::new(tr("Check my laser's USB chip"))).clicked() {
                        self.start_usb_scan();
                    }
                    if self.usb_scan.is_some() {
                        ui.spinner();
                    }
                });
                if let Some(r) = &self.usb_result {
                    if r.is_empty() {
                        ui.colored_label(Color32::from_rgb(180, 60, 20), tr("No known USB chip detected. Check the cable (some cables only charge) and that the laser is on."));
                    }
                    for d in r {
                        if d.code == 0 {
                            ui.colored_label(Color32::from_rgb(20, 130, 40), format!("{}  - {}", d.name, tr("driver OK")));
                        } else {
                            let what = match d.driver {
                                UsbDriver::Ch340 => tr("install the CH340 driver"),
                                UsbDriver::Cp210x => tr("install the CP210x driver"),
                                UsbDriver::Ftdi => tr("install the FTDI driver"),
                                UsbDriver::Native => tr("Windows includes this driver: unplug the cable, plug it back in and run Windows Update"),
                            };
                            ui.colored_label(Color32::from_rgb(190, 30, 30), format!("× {}  - {} ({})", d.name, what, d.code));
                        }
                    }
                }
                ui.add_space(4.0);
                ui.label(tr("3. If the driver is missing, download it and install it (needs administrator rights):"));
                ui.add_space(2.0);
                egui::Grid::new("usb_drivers").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                    for (chip, url, boards) in [
                        ("CH340 / CH341", CH340_DRIVER_URL, tr("The most common one: most lasers and CNC boards")),
                        ("CP2102 / CP2104", CP210X_DRIVER_URL, tr("Common in ESP32 boards with Wi-Fi")),
                        ("FTDI FT232", FTDI_DRIVER_URL, tr("Some higher quality boards and original Arduinos")),
                    ] {
                        if ui.add(egui::Button::new(format!("{} {}", tr("Download"), chip)).min_size(vec2(165.0, 0.0))).on_hover_text(url).clicked() {
                            open_url(url);
                        }
                        ui.label(boards);
                        ui.end_row();
                    }
                });
                ui.label(tr("Boards with native USB (STM32, ESP32-S2/S3) need no driver on Windows 10 and 11."));
                ui.add_space(4.0);
                ui.label(tr("4. Unplug and plug the laser back in. Its port (for example COM3) appears in the list and connects automatically."));
                ui.label(tr("5. Close any other laser program: only one program can use the port at a time."));
                ui.add_space(4.0);
                let known: Vec<String> = self.ports.iter().filter(|p| p.chip.is_some()).map(|p| p.label()).collect();
                let list = if known.is_empty() { tr("none").to_string() } else { known.join(", ") };
                ui.label(format!("{} {}", tr("Laser ports right now:"), list));
                if known.len() > 1 {
                    ui.label(tr("If the wrong one connects, or none does, choose yours in the port list of the Laser panel."));
                }
            });
            self.show_driver = open;
        }
        // optimization
        if self.show_opt {
            let mut open = true;
            egui::Window::new(tr("Optimization Settings")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.checkbox(&mut self.optimize, tr("Optimize cut path"));
                ui.label(tr("Cuts inner shapes before outer ones and picks the nearest next shape to reduce travel."));
                ui.label(tr("Layers are burned in the order shown in Cuts / Layers."));
            });
            self.show_opt = open;
        }
        // settings
        if self.show_settings {
            let mut open = true;
            egui::Window::new(tr("Settings")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Language"));
                    if ui.radio(!self.spanish, "English").clicked() {
                        self.spanish = false;
                        self.settings_dirty = true;
                    }
                    if ui.radio(self.spanish, "Español").clicked() {
                        self.spanish = true;
                        self.settings_dirty = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Units"));
                    ui.radio_value(&mut self.units_mm, true, "mm");
                    ui.radio_value(&mut self.units_mm, false, tr("inches"));
                });
                if ui.button(tr("Device Settings")).clicked() {
                    self.show_devices = true;
                }
            });
            self.show_settings = open;
        }
        // grid array
        if self.show_array {
            let mut open = true;
            let mut apply = false;
            egui::Window::new(tr("Grid Array")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                egui::Grid::new("ga").show(ui, |ui| {
                    ui.label(tr("Columns"));
                    ui.add(egui::DragValue::new(&mut self.arr_cols).range(1..=100));
                    ui.end_row();
                    ui.label(tr("Rows"));
                    ui.add(egui::DragValue::new(&mut self.arr_rows).range(1..=100));
                    ui.end_row();
                    ui.label(tr("Horizontal spacing (mm)"));
                    ui.add(egui::DragValue::new(&mut self.arr_dx).speed(0.1));
                    ui.end_row();
                    ui.label(tr("Vertical spacing (mm)"));
                    ui.add(egui::DragValue::new(&mut self.arr_dy).speed(0.1));
                    ui.end_row();
                });
                apply = ui.add_enabled(!self.sel.is_empty(), egui::Button::new(tr("Create copies"))).clicked();
                if self.sel.is_empty() {
                    ui.label(tr("Select something first."));
                }
            });
            if apply {
                self.grid_array();
                open = false;
            }
            self.show_array = open;
        }
        if self.show_circ_array {
            let mut open = true;
            let mut apply = false;
            egui::Window::new(tr("Circular Array")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                egui::Grid::new("ca").show(ui, |ui| {
                    ui.label(tr("Number of copies"));
                    ui.add(egui::DragValue::new(&mut self.circ_count).range(2..=360));
                    ui.end_row();
                    ui.label(tr("Radius (mm)"));
                    ui.add(egui::DragValue::new(&mut self.circ_radius).speed(0.2));
                    ui.end_row();
                    ui.label(tr("Rotate copies"));
                    ui.checkbox(&mut self.circ_rotate, "");
                    ui.end_row();
                });
                apply = ui.add_enabled(!self.sel.is_empty(), egui::Button::new(tr("Create copies"))).clicked();
            });
            if apply {
                self.circular_array();
                open = false;
            }
            self.show_circ_array = open;
        }
        if self.show_offset {
            let mut open = true;
            let mut apply = false;
            egui::Window::new(tr("Offset Shapes")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Distance (mm)"));
                    ui.add(egui::DragValue::new(&mut self.offset_dist).speed(0.1).range(0.01..=500.0));
                });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.offset_outward, true, tr("Outward"));
                    ui.radio_value(&mut self.offset_outward, false, tr("Inward"));
                });
                ui.checkbox(&mut self.offset_delete, tr("Delete original"));
                apply = ui.add_enabled(!self.sel.is_empty(), egui::Button::new(tr("OK"))).clicked();
            });
            if apply {
                self.offset_selection();
                open = false;
            }
            self.show_offset = open;
        }
        if self.show_image {
            let mut open = true;
            let id = self.doc.shapes.iter().find(|s| self.sel.contains(&s.id) && s.is_image()).map(|s| s.id);
            let mut changed = false;
            let mut layer_cs: Option<usize> = None;
            egui::Window::new(tr("Adjust Image")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                let Some(id) = id else {
                    ui.label(tr("Select an image first."));
                    return;
                };
                if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == id) {
                    layer_cs = Some(s.layer);
                    if let Kind::Image(img) = &mut s.kind {
                        changed |= ui.add(egui::Slider::new(&mut img.brightness, -100.0..=100.0).text(tr("Brightness"))).changed();
                        changed |= ui.add(egui::Slider::new(&mut img.contrast, -100.0..=100.0).text(tr("Contrast"))).changed();
                        changed |= ui.checkbox(&mut img.invert, tr("Invert")).changed();
                        ui.label(format!("{} x {} px", img.w, img.h));
                        if changed {
                            img.version += 1;
                        }
                    }
                }
                if let Some(l) = layer_cs {
                    let cs = &mut self.doc.layers[l];
                    ui.horizontal(|ui| {
                        ui.label(tr("Image Mode"));
                        egui::ComboBox::from_id_salt("dith2").selected_text(tr(cs.dither.label())).show_ui(ui, |ui| {
                            for d in Dither::ALL {
                                ui.selectable_value(&mut cs.dither, d, tr(d.label()));
                            }
                        });
                    });
                }
            });
            if changed {
                self.dirty = true;
                self.preview = None;
            }
            self.show_image = open;
        }
        if let Some(m) = self.show_jobdone.clone() {
            let mut open = true;
            egui::Window::new(tr("Job")).open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label(m);
                if ui.button(tr("OK")).clicked() {
                    self.show_jobdone = None;
                }
            });
            if !open {
                self.show_jobdone = None;
            }
        }
        if let Some(what) = self.confirm_replace.clone() {
            egui::Window::new(tr("Unsaved changes")).id(egui::Id::unique("confirm_replace")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label(tr("Save changes before continuing?"));
                ui.horizontal(|ui| {
                    if ui.button(tr("Save")).clicked() {
                        self.save_project(false);
                        if !self.dirty {
                            self.replace_doc_now(what.clone());
                        }
                    }
                    if ui.button(tr("Don't save")).clicked() {
                        self.replace_doc_now(what.clone());
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        self.confirm_replace = None;
                    }
                });
            });
        }
        if self.confirm_close {
            egui::Window::new(tr("Unsaved changes")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label(tr("Save changes before closing?"));
                if self.job_running {
                    ui.colored_label(Color32::from_rgb(190, 30, 30), tr("A job is running! Closing will stop it."));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Save")).clicked() {
                        self.save_project(false);
                        if !self.dirty {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    if ui.button(tr("Don't save")).clicked() {
                        self.allow_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        self.confirm_close = false;
                        self.update.cancel_restart();
                    }
                });
            });
        }
    }
}
