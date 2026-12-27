#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// OPLaser: free laser design & GRBL control software.

mod app;
mod autosave;
mod canvas;
mod cdr;
mod dialogs;
mod dock;
mod gcode;
mod grbl;
mod i18n;
mod icons;
mod import;
mod material;
mod model;
mod rotary;
mod ui;
mod update;
mod web;

use eframe::egui;
use std::sync::{Arc, Mutex};

struct Shot {
    path: std::path::PathBuf,
    frames: u32,
    requested: bool,
    image: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

struct Main {
    app: app::App,
    shot: Option<Shot>,
    pending_open: Option<std::path::PathBuf>,
}

impl eframe::App for Main {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let a = &mut self.app;
        i18n::set_spanish(a.spanish);
        a.poll();
        a.web_poll(&ctx);
        a.update_poll(&ctx);
        a.autosave_poll(&ctx);
        if let Some(p) = self.pending_open.take() {
            a.import_file(p);
        }
        // window title
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(a.title()));
        // close with unsaved changes
        if ctx.input(|i| i.viewport().close_requested()) && !a.allow_close && self.shot.is_none() {
            if a.dirty || a.job_running {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                a.confirm_close = true;
            }
        }
        // drag & drop files
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            a.view = app::View::Design;
        }
        for p in dropped {
            a.import_file(p);
        }

        let panel_fill = egui::Color32::from_gray(240);
        egui::Panel::top("menu").frame(egui::Frame::new().fill(egui::Color32::WHITE).inner_margin(egui::Margin::symmetric(2, 1))).show(ui, |ui| {
            a.menu_bar(ui);
        });
        egui::Panel::top("toolbar")
            .frame(egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin::symmetric(0, 0)).stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(215))))
            .show(ui, |ui| {
                a.main_toolbar(ui);
            });
        let numeric_h = if a.numeric_two_rows(ui.available_width()) { 96.0 } else { 46.0 };
        egui::Panel::top("numeric").exact_size(numeric_h).frame(egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin::symmetric(0, 1))).show(ui, |ui| {
            a.numeric_toolbar(ui);
        });
        egui::Panel::bottom("status").exact_size(20.0).frame(egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin::symmetric(2, 1)).stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(215)))).show(ui, |ui| {
            a.status_bar(ui);
        });
        egui::Panel::bottom("palette").exact_size(36.0).frame(egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin::symmetric(0, 6))).show(ui, |ui| {
            a.palette(ui);
        });
        egui::Panel::right("dock").exact_size(387.0).resizable(false).frame(egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin { left: 1, right: 2, top: 0, bottom: 0 })).show(ui, |ui| {
            a.dock(ui);
        });
        egui::Panel::left("toolbox").exact_size(62.0).resizable(false).frame(egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin::symmetric(2, 2))).show(ui, |ui| {
            a.left_toolbox(ui);
        });
        egui::Panel::top("views").exact_size(21.0).frame(egui::Frame::new().fill(panel_fill)).show(ui, |ui| {
            ui::tab_bar(ui, &mut a.view, &[(app::View::Design, i18n::tr("My design")), (app::View::Web, i18n::tr("Load designs from the web"))]);
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(egui::Color32::WHITE)).show(ui, |ui| match a.view {
            app::View::Design => a.canvas(ui),
            app::View::Web => a.web_view(ui),
        });
        a.dialogs(&ctx);
        // the keyboard shortcuts edit the drawing, which is hidden while the web designs are shown
        if a.view == app::View::Design {
            a.shortcuts(&ctx);
        }
        if a.job_running || a.connected || a.reconnect.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        // --screenshot support
        if let Some(s) = &mut self.shot {
            s.frames += 1;
            ctx.request_repaint();
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            if s.frames >= 120 && !s.requested {
                s.requested = true;
                let slot = s.image.clone();
                ctx.request_screenshot(move |img| {
                    *slot.lock().unwrap() = Some(img);
                });
            }
            let got = s.image.lock().unwrap().take();
            if let Some(img) = got {
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for p in &img.pixels {
                    let [r, g, b, _] = p.to_array();
                    bytes.extend_from_slice(&[r, g, b, 255]);
                }
                if let Some(d) = s.path.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                if let Err(e) = image::save_buffer(&s.path, &bytes, w as u32, h as u32, image::ColorType::Rgba8) {
                    eprintln!("screenshot failed: {e}");
                }
                a.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if s.frames > 1200 {
                eprintln!("screenshot timed out");
                a.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.save_settings();
        self.app.autosave.finish();
        self.app.shutdown();
        // after an update: open the new version once the port is free
        self.app.update.reopen();
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut shot_path = None;
    let mut open_path = None;
    let mut size = [1272.0f32, 808.0];
    let mut open_rotary = false;
    let mut open_web = false;
    let mut demo_mark: Option<[f64; 2]> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            shot_path = Some(std::path::PathBuf::from(&args[i + 1]));
            i += 2;
            continue;
        }
        // --size 1024x700 : start with another window size (handy to check small screens)
        if args[i] == "--size" && i + 1 < args.len() {
            if let Some((w, h)) = args[i + 1].split_once('x') {
                if let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>()) {
                    size = [w.max(800.0), h.max(520.0)];
                }
            }
            i += 2;
            continue;
        }
        if args[i] == "--web" {
            open_web = true;
        }
        if args[i] == "--rotary-setup" {
            open_rotary = true;
        }
        // --rotary-mark X,Y : (screenshot checks) turn the rotary on with this marked position
        if args[i] == "--rotary-mark" && i + 1 < args.len() {
            if let Some((x, y)) = args[i + 1].split_once(',') {
                if let (Ok(x), Ok(y)) = (x.parse::<f64>(), y.parse::<f64>()) {
                    demo_mark = Some([x, y]);
                }
            }
            i += 2;
            continue;
        }
        if !args[i].starts_with("--") {
            open_path = Some(std::path::PathBuf::from(&args[i]));
        }
        i += 1;
    }
    let screenshot = shot_path.is_some();
    let mut viewport = egui::ViewportBuilder::default().with_title("OPLaser").with_inner_size(size).with_min_inner_size([800.0, 520.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icono.png")) {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    if screenshot {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    let _ = &mut options;
    eframe::run_native(
        "OPLaser",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc, screenshot);
            if !screenshot {
                app.update.start(&cc.egui_ctx, false);
                app.autosave = autosave::Autosave::start(app::settings_path().with_file_name("copias"));
            }
            if let Some(m) = demo_mark {
                if screenshot {
                    app.dev.rotary.enabled = true;
                    app.dev.rotary_mark = Some(m);
                }
            }
            if open_web {
                app.view = app::View::Web;
            }
            if open_rotary {
                app.open_rotary_setup();
            }
            let shot = shot_path.map(|p| Shot { path: p, frames: 0, requested: false, image: Arc::new(Mutex::new(None)) });
            Ok(Box::new(Main { app, shot, pending_open: open_path }))
        }),
    )
}
