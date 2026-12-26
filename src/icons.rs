// Simple vector icons drawn with the painter (no image assets needed).
use eframe::egui::{self, pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ic {
    New,
    Open,
    Save,
    Import,
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
    Delete,
    Move,
    ZoomFit,
    ZoomIn,
    ZoomOut,
    ZoomSel,
    Camera,
    Preview,
    Settings,
    Tools,
    Group,
    Ungroup,
    MirrorH,
    MirrorV,
    Send,
    Target,
    AlignCenter,
    AlignLeft,
    AlignHCenter,
    AlignTop,
    AlignVCenter,
    DistH,
    DistV,
    Select,
    Pen,
    Rect,
    Ellipse,
    Polygon,
    Nodes,
    Text,
    Position,
    Offset,
    Weld,
    Union,
    Subtract,
    Intersect,
    GridArray,
    CircArray,
    ToPath,
    Corner,
    Up,
    Down,
    Trash,
    Right,
    Left,
    Pause,
    Stop,
    Play,
    FrameRect,
    FrameRound,
    Home,
    Lock,
    Unlock,
    Rotary,
    Console,
}

fn pts(r: Rect, list: &[(f32, f32)]) -> Vec<Pos2> {
    list.iter().map(|(x, y)| pos2(r.left() + x * r.width(), r.top() + y * r.height())).collect()
}
fn p(r: Rect, x: f32, y: f32) -> Pos2 {
    pos2(r.left() + x * r.width(), r.top() + y * r.height())
}

pub fn draw(pa: &Painter, r: Rect, ic: Ic, col: Color32) {
    let w = (r.width() / 12.0).max(1.4);
    let s = Stroke::new(w, col);
    let thin = Stroke::new((w * 0.7).max(1.0), col);
    let line = |l: &[(f32, f32)], st: Stroke| {
        pa.add(Shape::line(pts(r, l), st));
    };
    let closed = |l: &[(f32, f32)], st: Stroke| {
        pa.add(Shape::closed_line(pts(r, l), st));
    };
    let fill = |l: &[(f32, f32)], c: Color32| {
        pa.add(Shape::convex_polygon(pts(r, l), c, Stroke::NONE));
    };
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32, st: Stroke| {
        pa.rect_stroke(Rect::from_two_pos(p(r, x0, y0), p(r, x1, y1)), 0.0, st, StrokeKind::Middle);
    };
    let rectf = |x0: f32, y0: f32, x1: f32, y1: f32, c: Color32| {
        pa.rect_filled(Rect::from_two_pos(p(r, x0, y0), p(r, x1, y1)), 0.0, c);
    };
    let circ = |x: f32, y: f32, rad: f32, st: Stroke| {
        pa.circle_stroke(p(r, x, y), rad * r.width(), st);
    };
    let circf = |x: f32, y: f32, rad: f32, c: Color32| {
        pa.circle_filled(p(r, x, y), rad * r.width(), c);
    };
    let dashed = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let rr = Rect::from_two_pos(p(r, x0, y0), p(r, x1, y1));
        let corners = [rr.left_top(), rr.right_top(), rr.right_bottom(), rr.left_bottom(), rr.left_top()];
        for w2 in corners.windows(2) {
            pa.extend(Shape::dashed_line(&[w2[0], w2[1]], thin, 3.0, 2.5));
        }
    };
    let arc = |cx: f32, cy: f32, rad: f32, a0: f32, a1: f32, st: Stroke| {
        let n = 16;
        let v: Vec<Pos2> = (0..=n)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
                p(r, cx + rad * a.cos(), cy + rad * a.sin())
            })
            .collect();
        pa.add(Shape::line(v, st));
    };
    let gray = Color32::from_gray(150);
    let red = Color32::from_rgb(200, 40, 40);
    match ic {
        Ic::New => {
            closed(&[(0.2, 0.1), (0.6, 0.1), (0.8, 0.3), (0.8, 0.9), (0.2, 0.9)], s);
            line(&[(0.6, 0.1), (0.6, 0.3), (0.8, 0.3)], s);
            circf(0.75, 0.78, 0.17, col);
            line(&[(0.75, 0.68), (0.75, 0.88)], Stroke::new(w, Color32::WHITE));
            line(&[(0.65, 0.78), (0.85, 0.78)], Stroke::new(w, Color32::WHITE));
        }
        Ic::Open => {
            closed(&[(0.08, 0.2), (0.38, 0.2), (0.45, 0.3), (0.85, 0.3), (0.85, 0.85), (0.08, 0.85)], s);
            fill(&[(0.2, 0.45), (0.98, 0.45), (0.85, 0.85), (0.08, 0.85)], col);
        }
        Ic::Save => {
            closed(&[(0.12, 0.12), (0.75, 0.12), (0.88, 0.25), (0.88, 0.88), (0.12, 0.88)], s);
            rectf(0.28, 0.12, 0.68, 0.38, col);
            rect(0.25, 0.55, 0.75, 0.88, s);
        }
        Ic::Import => {
            closed(&[(0.2, 0.1), (0.6, 0.1), (0.8, 0.3), (0.8, 0.9), (0.2, 0.9)], s);
            line(&[(0.05, 0.6), (0.5, 0.6)], s);
            fill(&[(0.5, 0.45), (0.65, 0.6), (0.5, 0.75)], col);
        }
        Ic::Undo | Ic::Redo => {
            let c = Color32::from_gray(110);
            circf(0.5, 0.5, 0.42, c);
            let wc = Stroke::new(w * 1.2, Color32::WHITE);
            if ic == Ic::Undo {
                arc(0.52, 0.55, 0.2, 200.0, 380.0, wc);
                fill(&[(0.18, 0.38), (0.42, 0.42), (0.26, 0.6)], Color32::WHITE);
            } else {
                arc(0.48, 0.55, 0.2, 160.0, -20.0, wc);
                fill(&[(0.82, 0.38), (0.58, 0.42), (0.74, 0.6)], Color32::WHITE);
            }
        }
        Ic::Copy => {
            rect(0.15, 0.1, 0.6, 0.65, thin);
            rectf(0.4, 0.35, 0.85, 0.9, Color32::WHITE);
            rect(0.4, 0.35, 0.85, 0.9, s);
            for y in [0.5, 0.62, 0.74] {
                line(&[(0.5, y), (0.75, y)], thin);
            }
        }
        Ic::Cut => {
            circ(0.3, 0.75, 0.12, s);
            circ(0.7, 0.75, 0.12, s);
            line(&[(0.36, 0.65), (0.7, 0.1)], s);
            line(&[(0.64, 0.65), (0.3, 0.1)], s);
        }
        Ic::Paste => {
            rect(0.2, 0.15, 0.8, 0.9, s);
            rectf(0.35, 0.08, 0.65, 0.22, col);
            for y in [0.4, 0.55, 0.7] {
                line(&[(0.32, y), (0.68, y)], thin);
            }
        }
        Ic::Delete | Ic::Trash => {
            line(&[(0.15, 0.22), (0.85, 0.22)], s);
            line(&[(0.38, 0.22), (0.4, 0.1), (0.6, 0.1), (0.62, 0.22)], thin);
            closed(&[(0.23, 0.22), (0.77, 0.22), (0.72, 0.9), (0.28, 0.9)], s);
            for x in [0.4, 0.5, 0.6] {
                line(&[(x, 0.35), (x, 0.8)], thin);
            }
        }
        Ic::Move => {
            line(&[(0.5, 0.08), (0.5, 0.92)], s);
            line(&[(0.08, 0.5), (0.92, 0.5)], s);
            fill(&[(0.5, 0.02), (0.64, 0.2), (0.36, 0.2)], col);
            fill(&[(0.5, 0.98), (0.36, 0.8), (0.64, 0.8)], col);
            fill(&[(0.02, 0.5), (0.2, 0.36), (0.2, 0.64)], col);
            fill(&[(0.98, 0.5), (0.8, 0.64), (0.8, 0.36)], col);
        }
        Ic::ZoomFit | Ic::ZoomIn | Ic::ZoomOut => {
            circ(0.42, 0.42, 0.28, s);
            line(&[(0.62, 0.62), (0.9, 0.9)], Stroke::new(w * 1.8, col));
            match ic {
                Ic::ZoomIn => {
                    line(&[(0.28, 0.42), (0.56, 0.42)], s);
                    line(&[(0.42, 0.28), (0.42, 0.56)], s);
                }
                Ic::ZoomOut => line(&[(0.28, 0.42), (0.56, 0.42)], s),
                _ => rect(0.32, 0.32, 0.52, 0.52, thin),
            }
        }
        Ic::ZoomSel => dashed(0.12, 0.12, 0.88, 0.88),
        Ic::Camera => {
            pa.rect_filled(Rect::from_two_pos(p(r, 0.08, 0.28), p(r, 0.92, 0.85)), 3.0, col);
            rectf(0.35, 0.18, 0.65, 0.3, col);
            circf(0.5, 0.56, 0.2, Color32::WHITE);
            circf(0.5, 0.56, 0.13, col);
        }
        Ic::Preview => {
            rect(0.1, 0.12, 0.9, 0.7, s);
            rectf(0.14, 0.16, 0.86, 0.66, Color32::from_rgb(40, 40, 40));
            line(&[(0.5, 0.7), (0.5, 0.85)], s);
            line(&[(0.3, 0.88), (0.7, 0.88)], s);
        }
        Ic::Settings => {
            gear(pa, p(r, 0.36, 0.58), r.width() * 0.26, col);
            gear(pa, p(r, 0.74, 0.3), r.width() * 0.17, col);
        }
        Ic::Console => {
            // a small terminal window with ">_"
            rect(0.08, 0.15, 0.92, 0.85, s);
            rectf(0.08, 0.15, 0.92, 0.3, col);
            line(&[(0.22, 0.45), (0.36, 0.57), (0.22, 0.69)], s);
            line(&[(0.44, 0.7), (0.66, 0.7)], s);
        }
        Ic::Rotary => {
            // a cylinder lying on two rollers, with a turning arrow
            rect(0.18, 0.28, 0.82, 0.62, s);
            pa.add(Shape::ellipse_stroke(p(r, 0.18, 0.45), egui::vec2(r.width() * 0.07, r.height() * 0.17), s));
            pa.add(Shape::ellipse_stroke(p(r, 0.82, 0.45), egui::vec2(r.width() * 0.07, r.height() * 0.17), s));
            circf(0.32, 0.8, 0.1, col);
            circf(0.68, 0.8, 0.1, col);
            arc(0.5, 0.45, 0.36, 200.0, 330.0, thin);
            fill(&[(0.78, 0.2), (0.86, 0.3), (0.72, 0.32)], col);
        }
        Ic::Tools => {
            line(&[(0.2, 0.85), (0.75, 0.3)], Stroke::new(w * 2.0, col));
            arc(0.78, 0.25, 0.14, 120.0, 400.0, s);
            line(&[(0.2, 0.2), (0.8, 0.85)], Stroke::new(w * 1.8, col));
            rectf(0.12, 0.12, 0.3, 0.28, col);
        }
        Ic::Group => {
            circf(0.33, 0.4, 0.13, col);
            circf(0.67, 0.4, 0.13, col);
            fill(&[(0.1, 0.85), (0.15, 0.6), (0.5, 0.58), (0.52, 0.85)], col);
            fill(&[(0.48, 0.85), (0.5, 0.58), (0.85, 0.6), (0.9, 0.85)], col);
            circf(0.5, 0.33, 0.1, Color32::from_gray(90));
        }
        Ic::Ungroup => {
            circf(0.5, 0.32, 0.17, col);
            fill(&[(0.2, 0.9), (0.25, 0.58), (0.75, 0.58), (0.8, 0.9)], col);
        }
        Ic::MirrorH => {
            line(&[(0.5, 0.05), (0.5, 0.95)], thin);
            closed(&[(0.42, 0.15), (0.42, 0.85), (0.08, 0.85)], s);
            fill(&[(0.58, 0.15), (0.92, 0.85), (0.58, 0.85)], gray);
        }
        Ic::MirrorV => {
            line(&[(0.5, 0.05), (0.5, 0.95)], thin);
            closed(&[(0.42, 0.15), (0.42, 0.85), (0.08, 0.85)], s);
            closed(&[(0.58, 0.15), (0.92, 0.85), (0.58, 0.85)], s);
        }
        Ic::Send => {
            closed(&[(0.08, 0.5), (0.92, 0.12), (0.6, 0.9), (0.45, 0.58)], s);
            line(&[(0.45, 0.58), (0.92, 0.12)], thin);
        }
        Ic::Target | Ic::Position => {
            circ(0.5, 0.5, 0.32, s);
            circf(0.5, 0.5, 0.1, col);
            line(&[(0.5, 0.04), (0.5, 0.24)], s);
            line(&[(0.5, 0.76), (0.5, 0.96)], s);
            line(&[(0.04, 0.5), (0.24, 0.5)], s);
            line(&[(0.76, 0.5), (0.96, 0.5)], s);
        }
        Ic::AlignCenter => {
            rect(0.25, 0.1, 0.75, 0.35, s);
            rectf(0.35, 0.45, 0.65, 0.65, col);
            line(&[(0.5, 0.7), (0.5, 0.95)], s);
            line(&[(0.2, 0.95), (0.8, 0.95)], s);
        }
        Ic::AlignLeft => {
            line(&[(0.12, 0.05), (0.12, 0.95)], s);
            rect(0.2, 0.2, 0.55, 0.42, s);
            rect(0.2, 0.58, 0.88, 0.8, s);
        }
        Ic::AlignHCenter => {
            line(&[(0.5, 0.05), (0.5, 0.95)], s);
            rect(0.3, 0.2, 0.7, 0.42, s);
            rect(0.15, 0.58, 0.85, 0.8, s);
        }
        Ic::AlignTop => {
            line(&[(0.05, 0.12), (0.95, 0.12)], s);
            rect(0.2, 0.2, 0.42, 0.55, s);
            rect(0.58, 0.2, 0.8, 0.88, s);
        }
        Ic::AlignVCenter => {
            line(&[(0.05, 0.5), (0.95, 0.5)], s);
            rect(0.2, 0.3, 0.42, 0.7, s);
            rect(0.58, 0.15, 0.8, 0.85, s);
        }
        Ic::DistH => {
            line(&[(0.08, 0.1), (0.08, 0.9)], thin);
            line(&[(0.92, 0.1), (0.92, 0.9)], thin);
            rect(0.18, 0.3, 0.4, 0.7, s);
            rect(0.6, 0.3, 0.82, 0.7, s);
        }
        Ic::DistV => {
            line(&[(0.1, 0.5), (0.9, 0.5)], thin);
            for x in [0.2, 0.5, 0.8] {
                line(&[(x, 0.25), (x, 0.75)], s);
            }
        }
        Ic::Select => {
            closed(&[(0.25, 0.08), (0.25, 0.8), (0.42, 0.64), (0.55, 0.92), (0.66, 0.87), (0.53, 0.6), (0.76, 0.6)], s);
        }
        Ic::Pen => {
            line(&[(0.2, 0.8), (0.75, 0.25)], Stroke::new(w * 2.6, col));
            fill(&[(0.12, 0.9), (0.15, 0.72), (0.28, 0.85)], col);
            line(&[(0.72, 0.15), (0.85, 0.28)], Stroke::new(w * 2.6, col));
        }
        Ic::Rect => rect(0.15, 0.15, 0.85, 0.85, Stroke::new(w * 1.3, col)),
        Ic::Ellipse => circ(0.5, 0.5, 0.36, Stroke::new(w * 1.3, col)),
        Ic::Polygon => {
            let v: Vec<(f32, f32)> = (0..6)
                .map(|i| {
                    let a = (i as f32 * 60.0f32).to_radians();
                    (0.5 + 0.38 * a.cos(), 0.5 + 0.38 * a.sin())
                })
                .collect();
            closed(&v, Stroke::new(w * 1.3, col));
        }
        Ic::Nodes => {
            closed(&[(0.15, 0.4), (0.5, 0.12), (0.85, 0.35), (0.75, 0.85), (0.25, 0.85)], Stroke::new(w * 1.3, col));
            for (x, y) in [(0.15, 0.4), (0.5, 0.12), (0.85, 0.35), (0.75, 0.85), (0.25, 0.85)] {
                rectf(x - 0.06, y - 0.06, x + 0.06, y + 0.06, col);
            }
        }
        Ic::Text => {
            fill(&[(0.42, 0.1), (0.58, 0.1), (0.9, 0.9), (0.72, 0.9)], col);
            fill(&[(0.42, 0.1), (0.58, 0.1), (0.28, 0.9), (0.1, 0.9)], col);
            rectf(0.3, 0.58, 0.7, 0.7, col);
        }
        Ic::Offset => {
            circ(0.5, 0.5, 0.38, Stroke::new(w * 1.4, col));
            circ(0.5, 0.5, 0.24, Stroke::new(w * 1.4, gray));
        }
        Ic::Weld | Ic::Union | Ic::Subtract | Ic::Intersect => {
            let a = Rect::from_two_pos(p(r, 0.1, 0.1), p(r, 0.62, 0.62));
            let b = Rect::from_two_pos(p(r, 0.38, 0.38), p(r, 0.9, 0.9));
            match ic {
                Ic::Weld => {
                    pa.rect_filled(a, 0.0, gray);
                    pa.rect_filled(b, 0.0, gray);
                    pa.rect_stroke(a, 0.0, thin, StrokeKind::Middle);
                    pa.rect_stroke(b, 0.0, thin, StrokeKind::Middle);
                }
                Ic::Union => {
                    pa.rect_stroke(a, 0.0, thin, StrokeKind::Middle);
                    pa.rect_filled(b, 0.0, gray);
                    pa.rect_stroke(b, 0.0, thin, StrokeKind::Middle);
                }
                Ic::Subtract => {
                    pa.rect_filled(a, 0.0, gray);
                    pa.rect_filled(b, 0.0, Color32::WHITE);
                    pa.rect_stroke(a, 0.0, thin, StrokeKind::Middle);
                    pa.rect_stroke(b, 0.0, thin, StrokeKind::Middle);
                }
                _ => {
                    pa.rect_stroke(a, 0.0, thin, StrokeKind::Middle);
                    pa.rect_stroke(b, 0.0, thin, StrokeKind::Middle);
                    pa.rect_filled(a.intersect(b), 0.0, gray);
                }
            }
        }
        Ic::GridArray => {
            for i in 0..3 {
                for j in 0..3 {
                    let x = 0.1 + i as f32 * 0.3;
                    let y = 0.1 + j as f32 * 0.3;
                    rectf(x, y, x + 0.22, y + 0.22, col);
                }
            }
        }
        Ic::CircArray => {
            for i in 0..8 {
                let a = (i as f32 * 45.0f32).to_radians();
                circf(0.5 + 0.36 * a.cos(), 0.5 + 0.36 * a.sin(), 0.09, col);
            }
            circ(0.5, 0.5, 0.15, thin);
        }
        Ic::ToPath => {
            closed(&[(0.15, 0.45), (0.45, 0.15), (0.85, 0.35), (0.7, 0.85), (0.2, 0.8)], Stroke::new(w * 1.3, col));
            fill(&[(0.72, 0.58), (0.95, 0.68), (0.8, 0.8)], col);
        }
        Ic::Corner => {
            line(&[(0.15, 0.95), (0.15, 0.5)], Stroke::new(w * 1.3, col));
            arc(0.55, 0.5, 0.4, 180.0, 270.0, Stroke::new(w * 1.3, col));
            line(&[(0.55, 0.1), (0.95, 0.1)], Stroke::new(w * 1.3, col));
        }
        Ic::Up => fill(&[(0.5, 0.3), (0.8, 0.65), (0.2, 0.65)], col),
        Ic::Down => fill(&[(0.2, 0.35), (0.8, 0.35), (0.5, 0.7)], col),
        Ic::Right => fill(&[(0.35, 0.2), (0.7, 0.5), (0.35, 0.8)], col),
        Ic::Left => fill(&[(0.65, 0.2), (0.65, 0.8), (0.3, 0.5)], col),
        Ic::Pause => {
            rectf(0.25, 0.15, 0.42, 0.85, col);
            rectf(0.58, 0.15, 0.75, 0.85, col);
        }
        Ic::Stop => rectf(0.18, 0.18, 0.82, 0.82, col),
        Ic::Play => fill(&[(0.25, 0.12), (0.85, 0.5), (0.25, 0.88)], col),
        Ic::FrameRect => dashed(0.1, 0.15, 0.9, 0.85),
        Ic::FrameRound => {
            let n = 20;
            let v: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = std::f32::consts::TAU * i as f32 / n as f32;
                    p(r, 0.5 + 0.38 * a.cos(), 0.5 + 0.38 * a.sin())
                })
                .collect();
            for (i, w2) in v.windows(2).enumerate() {
                if i % 2 == 0 {
                    pa.line_segment([w2[0], w2[1]], thin);
                }
            }
        }
        Ic::Home => {
            fill(&[(0.5, 0.08), (0.95, 0.5), (0.05, 0.5)], col);
            rectf(0.18, 0.48, 0.82, 0.92, col);
            rectf(0.42, 0.62, 0.58, 0.92, Color32::WHITE);
        }
        Ic::Lock | Ic::Unlock => {
            pa.rect_filled(Rect::from_two_pos(p(r, 0.15, 0.45), p(r, 0.85, 0.92)), 2.0, col);
            if ic == Ic::Lock {
                arc(0.5, 0.45, 0.24, 180.0, 360.0, Stroke::new(w * 1.6, col));
            } else {
                arc(0.68, 0.32, 0.2, 180.0, 360.0, Stroke::new(w * 1.6, col));
            }
        }
    }
    let _ = (red, vec2(0.0, 0.0));
}

fn gear(pa: &Painter, c: Pos2, rad: f32, col: Color32) {
    for i in 0..8 {
        let a = std::f32::consts::TAU * i as f32 / 8.0;
        let d = egui::vec2(a.cos(), a.sin());
        pa.line_segment([c, c + d * rad], Stroke::new(rad * 0.42, col));
    }
    pa.circle_filled(c, rad * 0.75, col);
    pa.circle_filled(c, rad * 0.3, Color32::from_gray(240));
}
