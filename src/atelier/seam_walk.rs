//! Interactive 2D Seam Walking tool (`Tool::WalkSeam`): anchors side A stationary
//! on the board and rolls a read-only ghost outline of side B along side A by
//! arclength `s`, aligning position, tangent, and outward normal.
use super::super::{authoring_ui::Tool, i18n, *};
use fashioncraft::{
    authoring::seam_walk::{BoardNotch, SeamWalk, WalkReadout},
    garment::markings::NotchKind,
};
use glam::DVec2;

/// Default depth (metres) of a matched notch pair placed from the seam-walk HUD.
const DEFAULT_WALK_NOTCH_M: f64 = 0.005;
/// Pointer capture radius in screen pixels when clicking a sewn edge to walk it.
const PICK_SEAM_PX: f32 = 14.;
/// Keyboard arrow step sizes along the seam, in metres.
const STEP_NORMAL_M: f64 = 0.005;
const STEP_COARSE_M: f64 = 0.020;
const STEP_FINE_M: f64 = 0.001;

/// Transient UI state for interactive 2D seam walking. Strictly read-only on the
/// document until the user explicitly requests a matched notch pair.
#[derive(Clone, Debug, Default)]
pub(in super::super) struct SeamWalkUi {
    pub seam_id: Option<String>,
    pub walked_m: f64,
    pub last_pointer: Option<egui::Pos2>,
    pub note: Option<String>,
}

impl SeamWalkUi {
    pub(in super::super) fn start(&mut self, seam_id: &str) {
        self.seam_id = Some(seam_id.to_owned());
        self.walked_m = 0.;
        self.last_pointer = None;
        self.note = None;
    }

    pub(in super::super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(in super::super) fn step(&mut self, delta_m: f64, max_m: f64) {
        self.walked_m = (self.walked_m + delta_m).clamp(0., max_m.max(0.));
        self.note = None;
    }
}

/// Format a signed millimetre delta at 0.01 mm precision matching `seam::audit::report`.
pub(super) fn format_delta_mm(delta_m: f64) -> String {
    let mm = delta_m * 1000.;
    if mm.abs() < 0.005 {
        "0.00 mm".into()
    } else {
        format!("{mm:+.2} mm").replacen('-', "\u{2212}", 1)
    }
}

/// Closest seam to `board_pt` across all seams in `template`, checking side A and
/// side B polylines, returning `(seam_id, initial_walked_m, distance_m)`.
fn pick_seam_at(
    template: &fashioncraft::garment::GarmentTemplate,
    board_pt: DVec2,
    max_distance_m: f64,
) -> Option<(String, f64, f64)> {
    let mut best: Option<(String, f64, f64)> = None;
    for seam in &template.seams {
        let Ok(walk) = SeamWalk::new(template, &seam.id) else {
            continue;
        };
        let (s_a, dist_a) = walk.project_board_point(template, board_pt);
        if dist_a <= max_distance_m && best.as_ref().is_none_or(|b| dist_a < b.2) {
            best = Some((seam.id.clone(), s_a, dist_a));
        }
        // Also allow picking by clicking side B on the board.
        for seg in &walk.chain_b.segments {
            let Some(panel_idx) = template.panels.iter().position(|p| p.id == seg.panel_id) else {
                continue;
            };
            let origin = fashioncraft::authoring::layout(template, panel_idx);
            let angle = template.panels[panel_idx].layout_rotation_degrees;
            let mut consumed = 0.0;
            for w in seg.points_local.windows(2) {
                let a = origin + fashioncraft::authoring::rotate_2d(w[0], angle);
                let b = origin + fashioncraft::authoring::rotate_2d(w[1], angle);
                let d = b - a;
                let len = d.length();
                if len <= 1e-15 {
                    continue;
                }
                let t = ((board_pt - a).dot(d) / (len * len)).clamp(0., 1.);
                let dist = board_pt.distance(a + d * t);
                if dist <= max_distance_m && best.as_ref().is_none_or(|best| dist < best.2) {
                    let s_b = (seg.seg_start_s + consumed + t * len).clamp(0., walk.max_walk_m());
                    best = Some((seam.id.clone(), s_b, dist));
                }
                consumed += len;
            }
        }
    }
    best
}

fn paint_notch(
    painter: &egui::Painter,
    board: &super::Board,
    rect: egui::Rect,
    notch: &BoardNotch,
    color: Color32,
) {
    let base = board.screen(rect, notch.base);
    let tip = board.screen(rect, notch.tip);
    if notch.is_seam_knot {
        let r = 4.5;
        let diamond = vec![
            base + egui::vec2(0., -r),
            base + egui::vec2(r, 0.),
            base + egui::vec2(0., r),
            base + egui::vec2(-r, 0.),
        ];
        painter.add(egui::Shape::convex_polygon(
            diamond,
            color.gamma_multiply(0.35),
            Stroke::new(1.5, color),
        ));
    } else {
        painter.line_segment([base, tip], Stroke::new(1.8, color));
        painter.circle_filled(base, 2.8, color);
    }
}

impl Atelier {
    /// Activate interactive seam walking on `seam_id` and make sure the 2D board is visible.
    pub(in super::super) fn start_seam_walk(&mut self, seam_id: String) {
        self.set_authoring_tool(Tool::WalkSeam, false);
        self.authoring.seam_walk.start(&seam_id);
        self.authoring
            .select_seam_in(&self.project.template, seam_id.clone());
        if self.prefs.workspace.mode == super::super::layout::ViewMode::Garment {
            self.prefs.workspace.mode = super::super::layout::ViewMode::Split;
        }
        let ui_lang = self.prefs.language;
        self.status = format!(
            "{}: {seam_id} · {}",
            i18n::tr(ui_lang, "Walk seam"),
            i18n::tr(
                ui_lang,
                "Move along the seam or use Left/Right arrows · Shift+Click adds notches · Esc exits"
            )
        );
    }

    /// Keyboard navigation while `Tool::WalkSeam` is active.
    pub(in super::super) fn seam_walk_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.authoring.seam_walk.clear();
            self.set_authoring_tool(Tool::Edit, false);
            return;
        }
        let Some(seam_id) = self.authoring.seam_walk.seam_id.clone() else {
            return;
        };
        let Ok(walk) = SeamWalk::new(&self.project.template, &seam_id) else {
            return;
        };
        let max_m = walk.max_walk_m();
        let (left, right, home, end, shift, alt) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Home),
                i.key_pressed(egui::Key::End),
                i.modifiers.shift,
                i.modifiers.alt,
            )
        });
        let step_m = if shift {
            STEP_COARSE_M
        } else if alt {
            STEP_FINE_M
        } else {
            STEP_NORMAL_M
        };
        if left {
            self.authoring.seam_walk.step(-step_m, max_m);
        } else if right {
            self.authoring.seam_walk.step(step_m, max_m);
        } else if home {
            self.authoring.seam_walk.walked_m = 0.;
            self.authoring.seam_walk.note = None;
        } else if end {
            self.authoring.seam_walk.walked_m = max_m;
            self.authoring.seam_walk.note = None;
        }
    }

    fn place_walked_notch_pair(&mut self, walk: &SeamWalk) {
        let walked_m = self.authoring.seam_walk.walked_m;
        match walk.matched_notch_command(
            &self.project.template,
            walked_m,
            DEFAULT_WALK_NOTCH_M,
            NotchKind::V,
        ) {
            Ok(cmd) => {
                if self.edit(cmd) {
                    self.authoring.seam_walk.note = None;
                    let ui_lang = self.prefs.language;
                    self.status = format!(
                        "{} ({:.1} mm) · {}",
                        i18n::tr(ui_lang, "Matched notches added"),
                        walked_m * 1000.,
                        i18n::tr(ui_lang, "Ctrl+Z to undo")
                            .replace("Ctrl+Z", &super::super::keymap::shown("Cmd+Z"))
                    );
                } else if let Some(err) = self.authoring.error.as_deref() {
                    self.authoring.seam_walk.note =
                        Some(i18n::tr_any(self.prefs.language, err).to_owned());
                }
            }
            Err(err) => {
                self.authoring.seam_walk.note =
                    Some(i18n::tr_any(self.prefs.language, &err).to_owned());
            }
        }
    }

    /// Pointer interaction for `Tool::WalkSeam` on the 2D board.
    pub(super) fn seam_walk_events(&mut self, response: &egui::Response, rect: egui::Rect) {
        // Adopt the currently selected seam if none is active yet.
        let active_valid = self
            .authoring
            .seam_walk
            .seam_id
            .as_ref()
            .is_some_and(|id| self.project.template.seams.iter().any(|s| &s.id == id));
        if !active_valid {
            self.authoring.seam_walk.seam_id = self
                .authoring
                .selection
                .seam
                .clone()
                .filter(|id| self.project.template.seams.iter().any(|s| &s.id == id))
                .or_else(|| self.edge_seams().into_iter().next());
            self.authoring.seam_walk.walked_m = 0.;
            self.authoring.seam_walk.last_pointer = None;
        }

        let shift = response.ctx.input(|i| i.modifiers.shift);
        if response.clicked()
            && !shift
            && let Some(pos) = response.interact_pointer_pos()
        {
            let world_pt = self.authoring.board.world(rect, pos);
            let max_dist =
                f64::from(PICK_SEAM_PX) / self.authoring.board.pixels_per_metre().max(1.);
            if let Some((seam_id, s, _)) = pick_seam_at(&self.project.template, world_pt, max_dist)
            {
                self.authoring.seam_walk.start(&seam_id);
                self.authoring.seam_walk.walked_m = s;
                self.authoring.seam_walk.last_pointer = Some(pos);
                self.authoring
                    .select_seam_in(&self.project.template, seam_id);
                return;
            }
        }

        let Some(seam_id) = self.authoring.seam_walk.seam_id.clone() else {
            return;
        };
        let Ok(walk) = SeamWalk::new(&self.project.template, &seam_id) else {
            return;
        };

        if let Some(pos) = response.hover_pos()
            && rect.contains(pos)
        {
            let moved = self
                .authoring
                .seam_walk
                .last_pointer
                .is_none_or(|prev| prev.distance(pos) > 0.5);
            if moved {
                let world_pt = self.authoring.board.world(rect, pos);
                let (s, _) = walk.project_board_point(&self.project.template, world_pt);
                self.authoring.seam_walk.walked_m = s;
                self.authoring.seam_walk.last_pointer = Some(pos);
            }
        }

        if response.clicked() && shift {
            self.place_walked_notch_pair(&walk);
        }
    }

    /// Paint the ghost outline of piece B, aligned notches, contact frame, and HUD pill.
    pub(super) fn paint_seam_walk(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let ui_lang = self.prefs.language;
        let painter = ui.painter().with_clip_rect(rect);
        let paper = self.prefs.pattern_display.paper;
        let colors = self.prefs.pattern_display.colors();

        let Some(seam_id) = self.authoring.seam_walk.seam_id.clone() else {
            let text = i18n::tr(
                ui_lang,
                "Walk seam · click any sewn edge to roll side B along side A · Esc to exit",
            );
            super::paint_pill(
                &painter,
                &colors,
                egui::pos2(rect.center().x, rect.top() + 14.),
                egui::Align2::CENTER_TOP,
                text.to_owned(),
                colors.selection,
                colors.pill_text,
            );
            return;
        };
        let Ok(walk) = SeamWalk::new(&self.project.template, &seam_id) else {
            return;
        };
        let readout: WalkReadout =
            walk.walk(&self.project.template, self.authoring.seam_walk.walked_m);
        let board = &self.authoring.board;

        let ghost_stroke = if paper {
            Color32::from_rgb(0x00, 0x79, 0x6b)
        } else {
            Color32::from_rgb(0x4d, 0xd0, 0xe1)
        };
        let ghost_fill = ghost_stroke.gamma_multiply(if paper { 0.12 } else { 0.10 });
        let side_a_color = if paper {
            Color32::from_rgb(0xb2, 0x5c, 0x00)
        } else {
            Color32::from_rgb(0xff, 0xc1, 0x4d)
        };

        // 1. Ghost outline of piece B transformed to meet stationary side A at walked_m.
        if readout.ghost_outline_board.len() >= 3 {
            let screen_ring: Vec<egui::Pos2> = readout
                .ghost_outline_board
                .iter()
                .map(|p| board.screen(rect, *p))
                .collect();
            // Subtle fill via fan/convex or polygon shape if small; dashed outline always crisp.
            if let Some(fill_shape) = ghost_fill_shape(&screen_ring, ghost_fill) {
                painter.add(fill_shape);
            }
            let mut closed = screen_ring.clone();
            closed.push(screen_ring[0]);
            painter.extend(egui::Shape::dashed_line(
                &closed,
                Stroke::new(1.8, ghost_stroke),
                6.,
                4.,
            ));
        }

        // 2. Stationary side A seam curve and transformed side B seam curve.
        for seg in &readout.seam_a_board {
            let pts: Vec<egui::Pos2> = seg.iter().map(|p| board.screen(rect, *p)).collect();
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(pts, Stroke::new(2.5, side_a_color)));
            }
        }
        for seg in &readout.ghost_seam_b_board {
            let pts: Vec<egui::Pos2> = seg.iter().map(|p| board.screen(rect, *p)).collect();
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(pts, Stroke::new(2.2, ghost_stroke)));
            }
        }

        // 3. Notches on stationary side A and transformed notches on ghost side B.
        for notch in &readout.notches_a_board {
            paint_notch(&painter, board, rect, notch, side_a_color);
        }
        for notch in &readout.notches_b_board {
            paint_notch(&painter, board, rect, notch, ghost_stroke);
        }

        // 4. Contact point marker with tangent and outward normal indicators.
        let contact = board.screen(rect, readout.contact_a_board);
        let tangent_end = board.screen(
            rect,
            readout.contact_a_board + readout.tangent_a_board * 0.025,
        );
        let normal_end = board.screen(
            rect,
            readout.contact_a_board + readout.normal_a_board * 0.015,
        );
        painter.arrow(
            contact,
            tangent_end - contact,
            Stroke::new(1.6, side_a_color),
        );
        painter.line_segment([contact, normal_end], Stroke::new(1.4, ghost_stroke));
        painter.circle_filled(contact, 5., colors.selection);
        painter.circle_stroke(contact, 7.5, Stroke::new(1.6, Color32::WHITE));

        // 5. Concise floating HUD pill with walked distance, remaining lengths, delta,
        // and one-click matched notch placement.
        let mut add_notches = false;
        let mut exit_walk = false;
        let hud_note = self.authoring.seam_walk.note.clone();
        egui::Area::new(ui.id().with("seam-walk-hud"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(rect.left() + 14., rect.top() + 12.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(colors.pill_fill)
                    .stroke(Stroke::new(1., colors.pill_stroke))
                    .corner_radius(6.)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(format!(
                                "{} · {}",
                                i18n::tr(ui_lang, "Walk seam"),
                                i18n::seam_display_name(ui_lang, &readout.seam_id)
                            ));
                            ui.separator();
                            ui.monospace(format!(
                                "{}: {:.1} mm",
                                i18n::tr(ui_lang, "Walked"),
                                readout.walked_m * 1000.
                            ));
                            ui.monospace(format!(
                                "A: {:.1} mm · B: {:.1} mm",
                                readout.remaining_a_m * 1000.,
                                readout.remaining_b_m * 1000.
                            ));
                            let delta_color = if readout.difference_m.abs() > 0.001 {
                                colors.warn
                            } else {
                                colors.pill_text
                            };
                            ui.colored_label(
                                delta_color,
                                egui::RichText::new(format!(
                                    "\u{0394} {}",
                                    format_delta_mm(readout.difference_m)
                                ))
                                .monospace(),
                            );
                            if ui
                                .small_button(i18n::tr(ui_lang, "Add notch pair"))
                                .on_hover_text(i18n::tr(
                                    ui_lang,
                                    "Shift+Click · place matched notches on both sides in one undo step",
                                ))
                                .clicked()
                            {
                                add_notches = true;
                            }
                            if ui.small_button(i18n::tr(ui_lang, "Exit")).clicked() {
                                exit_walk = true;
                            }
                        });
                        if let Some(note) = &hud_note {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                i18n::status(ui_lang, note),
                            );
                        }
                    });
            });
        if add_notches {
            self.place_walked_notch_pair(&walk);
        }
        if exit_walk {
            self.authoring.seam_walk.clear();
            self.set_authoring_tool(Tool::Edit, false);
        }
    }
}

/// Simple ear-clipping mesh fill for the ghost polygon so concave outlines (like
/// curved armholes) fill cleanly without convex-hull artifacts.
fn ghost_fill_shape(ring: &[egui::Pos2], fill: Color32) -> Option<egui::Shape> {
    let n = ring.len();
    if n < 3 {
        return None;
    }
    let mut mesh = egui::Mesh::default();
    for &p in ring {
        mesh.colored_vertex(p, fill);
    }
    let mut indices: Vec<usize> = (0..n).collect();
    let signed_area: f32 = (0..n)
        .map(|i| {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            a.x * b.y - b.x * a.y
        })
        .sum();
    let sign = if signed_area >= 0. { 1. } else { -1. };
    let cross = |a: egui::Pos2, b: egui::Pos2, c: egui::Pos2| {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    };
    let mut guard = n * n;
    while indices.len() > 3 && guard > 0 {
        guard -= 1;
        let m = indices.len();
        let mut clipped = false;
        for k in 0..m {
            let i0 = indices[(k + m - 1) % m];
            let i1 = indices[k];
            let i2 = indices[(k + 1) % m];
            let (a, b, c) = (ring[i0], ring[i1], ring[i2]);
            if cross(a, b, c) * sign <= 1e-6 {
                continue;
            }
            let has_inside = indices.iter().any(|&j| {
                if j == i0 || j == i1 || j == i2 {
                    return false;
                }
                let p = ring[j];
                cross(a, b, p) * sign >= -1e-6
                    && cross(b, c, p) * sign >= -1e-6
                    && cross(c, a, p) * sign >= -1e-6
            });
            if !has_inside {
                mesh.add_triangle(i0 as u32, i1 as u32, i2 as u32);
                indices.remove(k);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if indices.len() == 3 {
        mesh.add_triangle(indices[0] as u32, indices[1] as u32, indices[2] as u32);
    }
    (!mesh.indices.is_empty()).then_some(egui::Shape::mesh(mesh))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fashioncraft::garment::{
        presets::{self, GarmentKind},
        seam::audit,
    };

    #[test]
    fn seam_walk_ui_steps_clamp_and_leave_template_untouched() {
        let template = presets::basic(GarmentKind::Tshirt, 0);
        let before = serde_json::to_vec(&template).unwrap();
        let seam_id = template.seams[0].id.clone();
        let walk = SeamWalk::new(&template, &seam_id).unwrap();
        let audit_report = audit::report(&template).unwrap();
        let audited = audit_report
            .seams
            .iter()
            .find(|s| s.seam_id == seam_id)
            .unwrap();

        let mut ui_state = SeamWalkUi::default();
        ui_state.start(&seam_id);
        ui_state.step(0.05, walk.max_walk_m());
        let readout = walk.walk(&template, ui_state.walked_m);
        assert!(
            (readout.difference_m - audited.difference_m.unwrap()).abs() < 1e-5,
            "walked delta must match seam audit within 0.01 mm"
        );
        // Outward normals at the contact point oppose and tangents align.
        let b_tan = readout
            .transform_b
            .map_dir(readout.transform_b.tangent_b_local);
        let b_nrm = readout
            .transform_b
            .map_dir(readout.transform_b.normal_b_local);
        assert!((b_tan - readout.tangent_a_board).length() < 1e-12);
        assert!((b_nrm + readout.normal_a_board).length() < 1e-12);

        ui_state.step(-1.0, walk.max_walk_m());
        assert_eq!(ui_state.walked_m, 0.0);
        ui_state.step(10.0, walk.max_walk_m());
        assert!((ui_state.walked_m - walk.max_walk_m()).abs() < 1e-12);
        ui_state.clear();
        assert!(ui_state.seam_id.is_none());
        assert_eq!(serde_json::to_vec(&template).unwrap(), before);
    }

    #[test]
    fn format_delta_mm_uses_audit_precision() {
        assert_eq!(format_delta_mm(0.0), "0.00 mm");
        assert_eq!(format_delta_mm(0.01234), "+12.34 mm");
        assert_eq!(format_delta_mm(-0.00456), "\u{2212}4.56 mm");
    }
}
