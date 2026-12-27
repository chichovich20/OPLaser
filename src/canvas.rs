// The design canvas: drawing, selection, tools, zoom & pan.
use crate::app::*;
use crate::i18n::tr;
use crate::model::*;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Shape as EShape, Stroke, StrokeKind, Ui};

/// Smallest "nice" step (1, 2 or 5 times a power of ten) that is at least `min`.
pub fn nice_step(min: f64) -> f64 {
    let min = min.max(1e-3);
    let p = 10f64.powf(min.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if m * p >= min - 1e-9 {
            return m * p;
        }
    }
    10.0 * p
}

impl App {
    pub fn to_screen(&self, p: P) -> Pos2 {
        self.canvas_rect.min + self.view_origin + vec2(p[0] as f32 * self.zoom, -(p[1] as f32) * self.zoom)
    }
    pub fn to_mm(&self, s: Pos2) -> P {
        let v = s - self.canvas_rect.min - self.view_origin;
        [(v.x / self.zoom) as f64, (-v.y / self.zoom) as f64]
    }
    /// Outline in screen points, without the ones too close together to be seen (half a pixel).
    fn screen_points(&self, p: &Poly, xf: &Affine) -> Vec<Pos2> {
        let mut out: Vec<Pos2> = Vec::with_capacity(p.pts.len());
        let last = p.pts.len().saturating_sub(1);
        for (i, q) in p.pts.iter().enumerate() {
            let s = self.to_screen(xf.apply(*q));
            if i == 0 || i == last || out.last().is_none_or(|o| o.distance_sq(s) > 0.25) {
                out.push(s);
            }
        }
        out
    }
    pub fn fit_view(&mut self) {
        let r = self.canvas_rect;
        let w = self.dev.width as f32;
        let h = self.dev.height as f32;
        // room around the frame for the ruler numbers (sides ~80 px, top and bottom ~20 px)
        let zx = (r.width() - 165.0) / w;
        let zy = (r.height() - 44.0) / h;
        self.zoom = zx.min(zy).max(0.05);
        let used_w = w * self.zoom;
        let left = (r.width() - used_w) / 2.0;
        let top = (r.height() - h * self.zoom) / 2.0;
        self.view_origin = vec2(left, top + h * self.zoom);
        self.view_init = true;
    }
    pub fn zoom_by(&mut self, f: f32, about: Option<Pos2>) {
        let about = about.unwrap_or(self.canvas_rect.center());
        let mm = self.to_mm(about);
        self.zoom = (self.zoom * f).clamp(0.05, 400.0);
        let after = self.to_screen(mm);
        self.view_origin += about - after;
    }
    pub fn zoom_to_selection(&mut self) {
        let b = self.sel_bbox();
        if !b.is_valid() {
            self.view_init = false;
            return;
        }
        let r = self.canvas_rect;
        let z = ((r.width() - 80.0) / b.w().max(1.0) as f32).min((r.height() - 80.0) / b.h().max(1.0) as f32);
        self.zoom = z.clamp(0.05, 400.0);
        let c = b.center();
        let sc = self.to_screen(c);
        self.view_origin += r.center() - sc;
    }

    fn handle_positions(&self, b: &BBox) -> Vec<(Handle, Pos2)> {
        let mut v = vec![];
        for i in 0..9 {
            if i == 4 {
                continue;
            }
            v.push((Handle::Scale(i), self.to_screen(b.anchor(i))));
        }
        let top = self.to_screen(b.anchor(1));
        v.push((Handle::Rotate, top - vec2(0.0, 22.0)));
        v
    }

    fn hit_test(&self, p: P) -> Option<u64> {
        let tol = (5.0 / self.zoom) as f64;
        for s in self.doc.shapes.iter().rev() {
            if !self.doc.layers[s.layer].show || s.hidden {
                continue;
            }
            let b = s.bbox();
            if p[0] < b.min[0] - tol || p[0] > b.max[0] + tol || p[1] < b.min[1] - tol || p[1] > b.max[1] + tol {
                continue;
            }
            if s.is_image() {
                if crate::model::point_in_polys(p, &s.world_polys()) {
                    return Some(s.id);
                }
                continue;
            }
            if dist_to_polys(p, &s.world_polys()) <= tol {
                return Some(s.id);
            }
        }
        // inside closed shapes: smallest first
        let mut best: Option<(f64, u64)> = None;
        for s in self.doc.shapes.iter() {
            if !self.doc.layers[s.layer].show || s.hidden || s.is_image() {
                continue;
            }
            let b = s.bbox();
            if !b.contains(p) {
                continue;
            }
            let polys = s.world_polys();
            if point_in_polys(p, &polys) {
                let a = b.w() * b.h();
                if best.map(|x| a < x.0).unwrap_or(true) {
                    best = Some((a, s.id));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn ensure_texture(&mut self, ctx: &egui::Context, s: &Shape) -> Option<egui::TextureId> {
        let Kind::Image(img) = &s.kind else { return None };
        let key = std::sync::Arc::as_ptr(&img.gray) as usize;
        if let Some((v, k, t)) = self.textures.get(&s.id) {
            if *v == img.version && *k == key {
                return Some(t.id());
            }
        }
        let mut pix = Vec::with_capacity((img.w * img.h) as usize);
        for y in 0..img.h {
            for x in 0..img.w {
                pix.push(img.value(x, y).round() as u8);
            }
        }
        let ci = egui::ColorImage::from_gray([img.w as usize, img.h as usize], &pix);
        let t = ctx.load_texture(format!("img{}", s.id), ci, egui::TextureOptions::LINEAR);
        let id = t.id();
        self.textures.insert(s.id, (img.version, key, t));
        Some(id)
    }

    pub fn canvas(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let size_changed = self.canvas_rect.size() != rect.size();
        self.canvas_rect = rect;
        if self.fit_frames > 0 {
            self.fit_frames -= 1;
            ui.ctx().request_repaint();
            self.fit_view();
        } else if !self.view_init || (size_changed && self.undo.is_empty() && self.doc.shapes.is_empty()) {
            self.fit_view();
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::WHITE);

        // grid & border
        let (w, h) = (self.dev.width, self.dev.height);
        let grid = Color32::from_gray(232);
        // grid lines at least ~30 px apart, numbers at least ~60 px apart (1-2-5 steps, like 10 / 20 mm at the normal zoom)
        let step = nice_step(30.0 / self.zoom as f64);
        let mut i = 0;
        loop {
            let x = i as f64 * step;
            if x > w + 1e-6 {
                break;
            }
            painter.line_segment([self.to_screen([x, 0.0]), self.to_screen([x, h])], Stroke::new(1.0, grid));
            i += 1;
        }
        let mut i = 0;
        loop {
            let y = i as f64 * step;
            if y > h + 1e-6 {
                break;
            }
            painter.line_segment([self.to_screen([0.0, y]), self.to_screen([w, y])], Stroke::new(1.0, grid));
            i += 1;
        }
        let page = Rect::from_two_pos(self.to_screen([0.0, h]), self.to_screen([w, 0.0]));
        painter.rect_stroke(page, 0.0, Stroke::new(1.0, Color32::from_gray(20)), StrokeKind::Middle);
        // ruler numbers: outside the frame, close to its edge, never on the line or the corners
        let lab = Color32::from_gray(110);
        let font = egui::FontId::proportional(12.0);
        let lstep = nice_step(60.0 / self.zoom as f64);
        let px = |mm: f64| mm * self.zoom as f64;
        let fmt_mm = |v: f64| if lstep >= 1.0 { format!("{}", v.round() as i64) } else { format!("{:.1}", v) };
        let gap = 4.0;
        // values along X: every lstep, plus the far edge when there is room for it
        let mut xs: Vec<f64> = (0..).map(|i| i as f64 * lstep).take_while(|x| *x <= w + 1e-6).collect();
        if let Some(&last) = xs.last() {
            if w - last > 1e-6 && px(w - last) >= 34.0 {
                xs.push(w);
            }
        }
        for x in xs {
            let sx = self.to_screen([x, h]).x;
            let t = fmt_mm(x);
            painter.text(pos2(sx, page.top() - gap), egui::Align2::CENTER_BOTTOM, &t, font.clone(), lab);
            painter.text(pos2(sx, page.bottom() + gap), egui::Align2::CENTER_TOP, &t, font.clone(), lab);
        }
        let mut ys: Vec<f64> = (0..).map(|i| i as f64 * lstep).take_while(|y| *y <= h + 1e-6).collect();
        if let Some(&last) = ys.last() {
            if h - last > 1e-6 && px(h - last) >= 18.0 {
                ys.push(h);
            }
        }
        for y in ys {
            let sy = self.to_screen([0.0, y]).y;
            let t = fmt_mm(y);
            painter.text(pos2(page.left() - gap - 2.0, sy), egui::Align2::RIGHT_CENTER, &t, font.clone(), lab);
            painter.text(pos2(page.right() + gap + 2.0, sy), egui::Align2::LEFT_CENTER, &t, font.clone(), lab);
        }

        // shapes
        // taken out while drawing (and put back below) instead of copying the whole design every frame
        let shapes: Vec<Shape> = std::mem::take(&mut self.doc.shapes);
        let view = rect.expand(4.0);
        let ctx = ui.ctx().clone();
        for s in &shapes {
            let cs = &self.doc.layers[s.layer];
            if !cs.show || s.hidden {
                continue;
            }
            let sb = s.bbox();
            if sb.is_valid() && !view.intersects(Rect::from_two_pos(self.to_screen(sb.min), self.to_screen(sb.max))) {
                continue; // outside the visible area
            }
            let c = PALETTE[s.layer];
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            let selected = self.sel.contains(&s.id);
            if let Kind::Image(img) = &s.kind {
                if let Some(tid) = self.ensure_texture(&ctx, s) {
                    let corners = [[0.0, img.size_mm[1]], [img.size_mm[0], img.size_mm[1]], [img.size_mm[0], 0.0], [0.0, 0.0]];
                    let uvs = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
                    let mut mesh = egui::Mesh::with_texture(tid);
                    for (k, cpt) in corners.iter().enumerate() {
                        mesh.vertices.push(egui::epaint::Vertex { pos: self.to_screen(s.xf.apply(*cpt)), uv: uvs[k], color: Color32::WHITE });
                    }
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(0, 2, 3);
                    painter.add(EShape::mesh(mesh));
                }
            }
            if s.is_image() && !selected {
                continue;
            }
            let frame; // only pictures need a made-up outline
            let polys: &[Poly] = match &s.kind {
                Kind::Path(p) | Kind::Text(_, p) => p,
                Kind::Image(_) => {
                    frame = s.local_polys();
                    &frame
                }
            };
            for p in polys {
                let pts = self.screen_points(p, &s.xf);
                if pts.len() < 2 {
                    continue;
                }
                if selected {
                    let mut v = pts.clone();
                    if p.closed {
                        v.push(pts[0]);
                    }
                    painter.add(EShape::line(v.clone(), Stroke::new(1.0, col)));
                    painter.extend(EShape::dashed_line(&v, Stroke::new(1.2, Color32::from_rgb(40, 40, 200)), 4.0, 4.0));
                } else if p.closed {
                    painter.add(EShape::closed_line(pts, Stroke::new(1.0, col)));
                } else {
                    painter.add(EShape::line(pts, Stroke::new(1.0, col)));
                }
            }
            // nodes
            if self.tool == Tool::Nodes && selected {
                if let Kind::Path(polys) = &s.kind {
                    for (pi, p) in polys.iter().enumerate() {
                        for (ni, q) in p.pts.iter().enumerate() {
                            let sp = self.to_screen(s.xf.apply(*q));
                            let hot = self.sel_node == Some((s.id, pi, ni)) || self.hover_node == Some((s.id, pi, ni));
                            let r = Rect::from_center_size(sp, vec2(6.0, 6.0));
                            painter.rect_filled(r, 0.0, if hot { Color32::from_rgb(255, 80, 0) } else { Color32::WHITE });
                            painter.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_rgb(0, 0, 200)), StrokeKind::Middle);
                        }
                    }
                }
            }
        }

        self.doc.shapes = shapes;

        // origin marker
        let o = self.to_screen([0.0, 0.0]);
        painter.rect_filled(Rect::from_min_size(o + vec2(-3.0, -5.0), vec2(8.0, 8.0)), 1.0, Color32::from_rgb(60, 170, 60));
        painter.rect_filled(Rect::from_min_size(o + vec2(-3.0, -5.0), vec2(4.0, 4.0)), 0.0, Color32::from_rgb(200, 50, 30));

        // marked rotary start position: dashed line across the bed + target with a label
        if self.dev.rotary.enabled {
            if let Some(m) = self.rotary_mark_design() {
                let mp = self.to_screen(m);
                let orange = Color32::from_rgb(235, 120, 0);
                let st = Stroke::new(1.2, orange);
                let y = mp.y.clamp(page.top(), page.bottom());
                painter.extend(EShape::dashed_line(&[pos2(page.left(), y), pos2(page.right(), y)], st, 6.0, 4.0));
                painter.circle_stroke(mp, 7.0, Stroke::new(1.8, orange));
                painter.line_segment([mp - vec2(12.0, 0.0), mp + vec2(12.0, 0.0)], st);
                painter.line_segment([mp - vec2(0.0, 12.0), mp + vec2(0.0, 12.0)], st);
                let label = if self.rotary_uses_mark() { tr("Rotary start") } else { tr("Rotary mark") };
                let galley = painter.layout_no_wrap(label.to_string(), egui::FontId::proportional(11.5), Color32::WHITE);
                let tr_ = Rect::from_min_size(mp + vec2(10.0, -22.0), galley.size() + vec2(8.0, 4.0));
                painter.rect_filled(tr_, 3.0, orange);
                painter.galley(tr_.min + vec2(4.0, 2.0), galley, Color32::WHITE);
            }
        }

        // laser position
        if self.connected || self.show_last_pos {
            let lp = self.to_screen([self.status.wpos[0], self.status.wpos[1]]);
            let red = Stroke::new(1.5, Color32::from_rgb(230, 30, 30));
            painter.line_segment([lp - vec2(9.0, 0.0), lp + vec2(9.0, 0.0)], red);
            painter.line_segment([lp - vec2(0.0, 9.0), lp + vec2(0.0, 9.0)], red);
            painter.circle_stroke(lp, 4.0, red);
        }
        // user origin
        if self.start_from == StartFrom::UserOrigin {
            let up = self.to_screen(self.user_origin);
            painter.circle_stroke(up, 5.0, Stroke::new(1.5, Color32::from_rgb(0, 150, 200)));
        }

        // selection box + handles
        let b = self.sel_bbox();
        if b.is_valid() && self.tool == Tool::Select {
            let r = Rect::from_two_pos(self.to_screen(b.min), self.to_screen(b.max));
            let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            painter.extend(EShape::dashed_line(&pts, Stroke::new(1.0, Color32::from_gray(80)), 3.0, 3.0));
            for (hd, p) in self.handle_positions(&b) {
                match hd {
                    Handle::Rotate => {
                        painter.line_segment([p + vec2(0.0, 4.0), pos2(p.x, r.top())], Stroke::new(1.0, Color32::from_gray(120)));
                        painter.circle_filled(p, 4.5, Color32::WHITE);
                        painter.circle_stroke(p, 4.5, Stroke::new(1.0, Color32::from_rgb(0, 100, 200)));
                    }
                    _ => {
                        let hr = Rect::from_center_size(p, vec2(7.0, 7.0));
                        painter.rect_filled(hr, 0.0, Color32::WHITE);
                        painter.rect_stroke(hr, 0.0, Stroke::new(1.0, Color32::from_rgb(0, 100, 200)), StrokeKind::Middle);
                    }
                }
            }
        }

        // ---------- input ----------
        let hover = resp.hover_pos();
        self.mouse_mm = hover.map(|h| self.to_mm(h));
        if let Some(hp) = hover {
            let (scroll, zd) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            if zd != 1.0 {
                self.zoom_by(zd, Some(hp));
            } else if scroll.y != 0.0 {
                self.zoom_by((scroll.y / 300.0).exp(), Some(hp));
            }
        }
        if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
            self.view_origin += resp.drag_delta();
        }
        let shift = ui.input(|i| i.modifiers.shift);
        let press = ui.input(|i| i.pointer.press_origin());

        match self.tool {
            Tool::Select => self.select_tool(&resp, press, hover, shift, &painter),
            Tool::Rect | Tool::Ellipse | Tool::Polygon => self.shape_tool(&resp, press, hover, shift, &painter),
            Tool::Line => self.pen_tool(&resp, hover, &painter),
            Tool::Text => {
                if resp.clicked() {
                    if let Some(hp) = hover {
                        let p = self.to_mm(hp);
                        if let Some(id) = self.hit_test(p).filter(|id| self.doc.shapes.iter().any(|s| s.id == *id && matches!(s.kind, Kind::Text(..)))) {
                            self.sel = [id].into_iter().collect();
                            self.text_edit = Some(id);
                        } else {
                            self.checkpoint();
                            let td = TextData { text: String::new(), ..self.text_defaults.clone() };
                            let id = self.add_shape(Kind::Text(td, vec![]), Affine::translate(p[0], p[1]));
                            self.sel = [id].into_iter().collect();
                            self.text_edit = Some(id);
                        }
                        self.text_edit_focus = true;
                    }
                }
            }
            Tool::Position => {
                if let Some(hp) = hover {
                    let p = self.to_screen(self.to_mm(hp));
                    painter.circle_stroke(p, 6.0, Stroke::new(1.0, Color32::from_rgb(230, 30, 30)));
                }
                if resp.clicked() {
                    if let Some(hp) = hover {
                        let p = self.to_mm(hp);
                        if self.connected {
                            self.go_to(p[0], p[1]);
                        } else {
                            self.flash(tr("Laser not connected"));
                        }
                    }
                }
            }
            Tool::Nodes => self.node_tool(&resp, press, hover),
        }
        if resp.hovered() {
            let cursor = match self.tool {
                Tool::Select => egui::CursorIcon::Default,
                Tool::Text => egui::CursorIcon::Text,
                _ => egui::CursorIcon::Crosshair,
            };
            ui.ctx().set_cursor_icon(cursor);
        }
    }

    fn select_tool(&mut self, resp: &egui::Response, press: Option<Pos2>, hover: Option<Pos2>, shift: bool, painter: &egui::Painter) {
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pp) = press {
                let pm = self.to_mm(pp);
                let b = self.sel_bbox();
                let mut handle = None;
                if b.is_valid() {
                    for (h, hp) in self.handle_positions(&b) {
                        if hp.distance(pp) < 7.0 {
                            handle = Some(h);
                        }
                    }
                }
                if let Some(h) = handle {
                    self.checkpoint();
                    let orig = self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)).cloned().collect();
                    self.drag = Drag::Handle { h, start: pm, bbox: b, orig };
                } else if let Some(id) = self.hit_test(pm) {
                    if !self.sel.contains(&id) {
                        if !shift {
                            self.sel.clear();
                        }
                        self.sel.insert(id);
                        self.expand_groups();
                    }
                    self.checkpoint();
                    self.drag = Drag::Move { start: pm, last: pm };
                } else if b.is_valid() && b.contains(pm) {
                    self.checkpoint();
                    self.drag = Drag::Move { start: pm, last: pm };
                } else {
                    self.drag = Drag::Rubber { start: pm };
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let Some(hp) = hover.or(resp.interact_pointer_pos()) {
                let m = self.to_mm(hp);
                match self.drag.clone() {
                    Drag::Move { start, last } => {
                        let xf = Affine::translate(m[0] - last[0], m[1] - last[1]);
                        self.transform_selection(&xf);
                        self.drag = Drag::Move { start, last: m };
                    }
                    Drag::Handle { h, start, bbox, orig } => {
                        let xf = match h {
                            Handle::Rotate => {
                                let c = bbox.center();
                                let a0 = (start[1] - c[1]).atan2(start[0] - c[0]);
                                let a1 = (m[1] - c[1]).atan2(m[0] - c[0]);
                                let mut deg = (a1 - a0).to_degrees();
                                if shift {
                                    deg = (deg / 15.0).round() * 15.0;
                                }
                                Affine::rotate_about(deg, c[0], c[1])
                            }
                            Handle::Scale(i) => {
                                let fixed = bbox.anchor(8 - i);
                                let h0 = bbox.anchor(i);
                                let col = i % 3;
                                let row = i / 3;
                                let mut sx = if col != 1 && (h0[0] - fixed[0]).abs() > 1e-9 { (m[0] - fixed[0]) / (h0[0] - fixed[0]) } else { 1.0 };
                                let mut sy = if row != 1 && (h0[1] - fixed[1]).abs() > 1e-9 { (m[1] - fixed[1]) / (h0[1] - fixed[1]) } else { 1.0 };
                                if col != 1 && row != 1 && (self.lock_ratio != shift) {
                                    let s = if (sx - 1.0).abs() > (sy - 1.0).abs() { sx } else { sy };
                                    sx = s;
                                    sy = s;
                                }
                                if sx.abs() < 1e-3 {
                                    sx = 1e-3;
                                }
                                if sy.abs() < 1e-3 {
                                    sy = 1e-3;
                                }
                                Affine::scale_about(sx, sy, fixed[0], fixed[1])
                            }
                        };
                        for o in &orig {
                            if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == o.id) {
                                s.xf = o.xf.then(&xf);
                            }
                        }
                        self.dirty = true;
                    }
                    Drag::Rubber { start } => {
                        let a = self.to_screen(start);
                        let r = Rect::from_two_pos(a, hp);
                        let ltr = hp.x >= a.x;
                        if ltr {
                            painter.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_rgb(0, 90, 220)), StrokeKind::Middle);
                        } else {
                            let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                            painter.extend(EShape::dashed_line(&pts, Stroke::new(1.0, Color32::from_rgb(0, 150, 0)), 4.0, 3.0));
                        }
                    }
                    _ => {}
                }
            }
        }
        if resp.drag_stopped_by(egui::PointerButton::Primary) {
            if let Drag::Rubber { start } = self.drag.clone() {
                if let Some(hp) = hover.or(resp.interact_pointer_pos()) {
                    let m = self.to_mm(hp);
                    let mut rb = BBox::empty();
                    rb.add(start);
                    rb.add(m);
                    let ltr = m[0] >= start[0];
                    if !shift {
                        self.sel.clear();
                    }
                    for s in &self.doc.shapes {
                        if !self.doc.layers[s.layer].show || s.hidden {
                            continue;
                        }
                        let b = s.bbox();
                        let hit = if ltr { b.inside(&rb) } else { !(b.max[0] < rb.min[0] || b.min[0] > rb.max[0] || b.max[1] < rb.min[1] || b.min[1] > rb.max[1]) };
                        if hit {
                            self.sel.insert(s.id);
                        }
                    }
                    self.expand_groups();
                }
            }
            self.drag = Drag::None;
        }
        if resp.clicked() {
            if let Some(hp) = hover {
                let pm = self.to_mm(hp);
                match self.hit_test(pm) {
                    Some(id) => {
                        if shift {
                            if self.sel.contains(&id) {
                                self.sel.remove(&id);
                            } else {
                                self.sel.insert(id);
                                self.expand_groups();
                            }
                        } else {
                            self.sel.clear();
                            self.sel.insert(id);
                            self.expand_groups();
                        }
                    }
                    None => {
                        if !shift {
                            self.sel.clear();
                        }
                    }
                }
            }
        }
        if resp.double_clicked() {
            if let Some(hp) = hover {
                let pm = self.to_mm(hp);
                if let Some(id) = self.hit_test(pm) {
                    match self.doc.shapes.iter().find(|s| s.id == id).map(|s| &s.kind) {
                        Some(Kind::Text(..)) => {
                            self.text_edit = Some(id);
                            self.text_edit_focus = true;
                        }
                        Some(Kind::Image(..)) => self.show_image = true,
                        _ => {}
                    }
                }
            }
        }
    }

    fn shape_tool(&mut self, resp: &egui::Response, press: Option<Pos2>, hover: Option<Pos2>, shift: bool, painter: &egui::Painter) {
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pp) = press {
                self.drag = Drag::Create { start: self.to_mm(pp) };
            }
        }
        let make = |tool: Tool, a: P, mut b: P, shift: bool, sides: usize| -> Poly {
            if shift && tool != Tool::Polygon {
                let d = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
                b = [a[0] + d * (b[0] - a[0]).signum(), a[1] + d * (b[1] - a[1]).signum()];
            }
            match tool {
                Tool::Rect => rect_poly(a[0], a[1], b[0], b[1], 0.0),
                Tool::Ellipse => ellipse_poly((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (b[0] - a[0]).abs() / 2.0, (b[1] - a[1]).abs() / 2.0),
                _ => {
                    let r = dist(a, b);
                    let ang = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
                    polygon_poly(a[0], a[1], r, sides, ang, false)
                }
            }
        };
        if let Drag::Create { start } = self.drag.clone() {
            if let Some(hp) = hover.or(resp.interact_pointer_pos()) {
                let m = self.to_mm(hp);
                let poly = make(self.tool, start, m, shift, self.polygon_sides);
                let pts: Vec<Pos2> = poly.pts.iter().map(|q| self.to_screen(*q)).collect();
                let c = PALETTE[self.cur_layer];
                painter.add(EShape::closed_line(pts, Stroke::new(1.0, Color32::from_rgb(c[0], c[1], c[2]))));
                if resp.drag_stopped() {
                    let s0 = self.to_screen(start);
                    if s0.distance(hp) > 3.0 {
                        self.checkpoint();
                        let id = self.add_shape(Kind::Path(vec![poly]), Affine::IDENTITY);
                        self.sel = [id].into_iter().collect();
                    }
                    self.drag = Drag::None;
                }
            }
        }
    }

    fn pen_tool(&mut self, resp: &egui::Response, hover: Option<Pos2>, painter: &egui::Painter) {
        let c = PALETTE[self.cur_layer];
        let col = Color32::from_rgb(c[0], c[1], c[2]);
        if !self.pen_points.is_empty() {
            let mut pts: Vec<Pos2> = self.pen_points.iter().map(|q| self.to_screen(*q)).collect();
            if let Some(hp) = hover {
                pts.push(hp);
            }
            painter.add(EShape::line(pts, Stroke::new(1.0, col)));
            let first = self.to_screen(self.pen_points[0]);
            painter.rect_stroke(Rect::from_center_size(first, vec2(8.0, 8.0)), 0.0, Stroke::new(1.0, col), StrokeKind::Middle);
        }
        if resp.double_clicked() {
            self.finish_pen(false);
            return;
        }
        if resp.clicked() {
            if let Some(hp) = hover {
                let p = self.to_mm(hp);
                if self.pen_points.len() >= 3 && self.to_screen(self.pen_points[0]).distance(hp) < 7.0 {
                    self.finish_pen(true);
                } else {
                    self.pen_points.push(p);
                }
            }
        }
        if resp.secondary_clicked() {
            self.finish_pen(false);
        }
    }

    pub fn finish_pen(&mut self, closed: bool) {
        let mut pts = std::mem::take(&mut self.pen_points);
        pts.dedup_by(|a, b| dist(*a, *b) < 1e-6);
        if pts.len() >= 2 {
            self.checkpoint();
            let id = self.add_shape(Kind::Path(vec![Poly { pts, closed }]), Affine::IDENTITY);
            self.sel = [id].into_iter().collect();
        }
    }

    fn node_tool(&mut self, resp: &egui::Response, press: Option<Pos2>, hover: Option<Pos2>) {
        // hover detection
        self.hover_node = None;
        let find = |app: &App, sp: Pos2| -> Option<(u64, usize, usize)> {
            for s in app.doc.shapes.iter().filter(|s| app.sel.contains(&s.id)) {
                if let Kind::Path(polys) = &s.kind {
                    for (pi, p) in polys.iter().enumerate() {
                        for (ni, q) in p.pts.iter().enumerate() {
                            if app.to_screen(s.xf.apply(*q)).distance(sp) < 6.0 {
                                return Some((s.id, pi, ni));
                            }
                        }
                    }
                }
            }
            None
        };
        if let Some(hp) = hover {
            self.hover_node = find(self, hp);
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pp) = press {
                if let Some((id, pi, ni)) = find(self, pp) {
                    self.checkpoint();
                    self.sel_node = Some((id, pi, ni));
                    self.drag = Drag::Node { shape: id, poly: pi, idx: ni };
                }
            }
        }
        if let Drag::Node { shape, poly, idx } = self.drag.clone() {
            if let Some(hp) = hover.or(resp.interact_pointer_pos()) {
                let m = self.to_mm(hp);
                if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == shape) {
                    let local = s.xf.inverse().apply(m);
                    if let Kind::Path(polys) = &mut s.kind {
                        if let Some(p) = polys.get_mut(poly) {
                            if idx < p.pts.len() {
                                p.pts[idx] = local;
                            }
                        }
                    }
                }
            }
            if resp.drag_stopped() {
                self.drag = Drag::None;
            }
        }
        if resp.clicked() {
            if let Some(hp) = hover {
                if let Some(n) = find(self, hp) {
                    self.sel_node = Some(n);
                } else {
                    let pm = self.to_mm(hp);
                    match self.hit_test(pm) {
                        Some(id) => {
                            let is_text = self.doc.shapes.iter().any(|s| s.id == id && matches!(s.kind, Kind::Text(..)));
                            self.sel = [id].into_iter().collect();
                            if is_text {
                                self.flash(tr("Text converted to path for node editing"));
                                self.convert_to_path();
                            }
                        }
                        None => {
                            self.sel.clear();
                            self.sel_node = None;
                        }
                    }
                }
            }
        }
        if resp.double_clicked() {
            // insert a node on the nearest segment
            if let Some(hp) = hover {
                let pm = self.to_mm(hp);
                let tol = (6.0 / self.zoom) as f64;
                let mut target = None;
                for s in self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)) {
                    if let Kind::Path(polys) = &s.kind {
                        for (pi, p) in polys.iter().enumerate() {
                            let n = p.pts.len();
                            for i in 0..n {
                                let j = if i + 1 < n { i + 1 } else if p.closed { 0 } else { continue };
                                let a = s.xf.apply(p.pts[i]);
                                let b = s.xf.apply(p.pts[j]);
                                if dist_to_segment(pm, a, b) < tol {
                                    target = Some((s.id, pi, i + 1, s.xf.inverse().apply(pm)));
                                }
                            }
                        }
                    }
                }
                if let Some((id, pi, at, local)) = target {
                    self.checkpoint();
                    if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == id) {
                        if let Kind::Path(polys) = &mut s.kind {
                            polys[pi].pts.insert(at, local);
                        }
                    }
                }
            }
        }
    }

    pub fn delete_node(&mut self) -> bool {
        let Some((id, pi, ni)) = self.sel_node else { return false };
        self.checkpoint();
        if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == id) {
            if let Kind::Path(polys) = &mut s.kind {
                if let Some(p) = polys.get_mut(pi) {
                    if ni < p.pts.len() && p.pts.len() > 2 {
                        p.pts.remove(ni);
                    }
                }
            }
        }
        self.sel_node = None;
        true
    }

    pub fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        use egui::{Key, KeyboardShortcut, Modifiers};
        let cmd = Modifiers::COMMAND;
        let cs = Modifiers::COMMAND | Modifiers::SHIFT;
        let sc = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        if sc(cs, Key::Z) || sc(cmd, Key::Y) {
            self.do_redo();
        }
        if sc(cmd, Key::Z) {
            self.do_undo();
        }
        if sc(cs, Key::S) {
            self.save_project(true);
        }
        if sc(cmd, Key::S) {
            self.save_project(false);
        }
        if sc(cmd, Key::O) {
            self.replace_doc(Replace::Open);
        }
        if sc(cmd, Key::N) {
            self.replace_doc(Replace::New);
        }
        if sc(cmd, Key::I) {
            self.import_dialog();
        }
        if sc(cmd, Key::A) {
            self.select_all();
        }
        if sc(cmd, Key::D) {
            self.duplicate();
        }
        if sc(cmd, Key::G) {
            self.group();
        }
        if sc(cmd, Key::U) {
            self.ungroup();
        }
        if sc(Modifiers::ALT, Key::P) {
            self.make_preview();
        }
        if sc(cmd, Key::R) {
            self.set_tool(Tool::Rect);
        }
        if sc(cmd, Key::E) {
            self.set_tool(Tool::Ellipse);
        }
        if sc(cmd, Key::L) {
            self.set_tool(Tool::Line);
        }
        if sc(cmd, Key::T) {
            self.set_tool(Tool::Text);
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                egui::Event::Copy => self.copy(),
                egui::Event::Cut => self.cut(),
                egui::Event::Paste(_) => self.paste(5.0),
                _ => {}
            }
        }
        let (del, esc, enter, l, r, u, d, shift) = ctx.input(|i| {
            (
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.modifiers.shift,
            )
        });
        if del {
            if !(self.tool == Tool::Nodes && self.delete_node()) {
                self.delete_selection();
            }
        }
        if esc {
            if !self.pen_points.is_empty() {
                self.pen_points.clear();
            } else if self.tool != Tool::Select {
                self.set_tool(Tool::Select);
            } else {
                self.sel.clear();
            }
        }
        if enter && self.tool == Tool::Line {
            self.finish_pen(false);
        }
        let step = if shift { 10.0 } else { 1.0 };
        let (dx, dy) = ((r as i32 - l as i32) as f64 * step, (u as i32 - d as i32) as f64 * step);
        if (dx != 0.0 || dy != 0.0) && !self.sel.is_empty() {
            self.checkpoint();
            self.transform_selection(&Affine::translate(dx, dy));
        }
    }
}
