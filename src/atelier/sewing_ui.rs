//! Shared sewing draft for 2D/3D: ranges and ordered sides remain material references.
use super::{authoring_ui::Tool, board::same_edge, *};
use fashioncraft::{
    authoring::Command,
    garment::seam::{BoundaryCurve, BoundaryRef, audit},
};

/// An explicit snapshot, independent of the editable sewing draft. Generation
/// invalidation is conservative: even placement/tool changes can make it stale.
#[derive(Default)]
pub(super) struct SewingAuditUi {
    generation: Option<u64>,
    result: Option<Result<audit::SewingAudit, String>>,
    /// Open the audit section on the next frame (Sewing › Check sewing length).
    reveal: bool,
}

/// A seam whose two sides differ by more than this, in metres, is reported as uneven.
const UNEVEN_M: f64 = 0.001;

#[derive(Debug, PartialEq)]
enum AuditAction {
    Refresh,
    Inspect(String),
}

impl SewingAuditUi {
    fn refresh(&mut self, template: &fashioncraft::garment::GarmentTemplate, generation: u64) {
        // Replace a previous successful report even when compilation fails.
        self.result = Some(audit::report(template));
        self.generation = Some(generation);
    }

    fn is_current(&self, generation: u64) -> bool {
        self.result.is_some() && self.generation == Some(generation)
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        generation: u64,
        panels: &[fashioncraft::garment::template::Panel],
    ) -> Option<AuditAction> {
        let lang = i18n::ui_language(ui.ctx());
        let t = |text| i18n::tr(lang, text);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        let warning = ui.visuals().warn_fg_color;
        let error_color = ui.visuals().error_fg_color;
        let mut action = None;
        let refresh = ui.button(t(if self.result.is_some() {
            "Refresh audit"
        } else {
            "Run audit"
        }));
        #[cfg(test)]
        super::authoring_smoke::widget_harness::named(ui, &refresh, "audit.refresh");
        if refresh.clicked() {
            action = Some(AuditAction::Refresh);
        }
        ui.small(t(
            "Material rest lengths · not draped gaps or simulation stress.",
        ));
        let Some(result) = &self.result else {
            ui.small(t("Check authored sewing without changing the garment."));
            return action;
        };
        let current = self.is_current(generation);
        if !current {
            ui.colored_label(warning, t("Out of date — refresh before inspecting seams."));
        }
        let report = match result {
            Ok(report) => report,
            Err(error) => {
                ui.colored_label(error_color, format!("{}: {error}", t("Audit unavailable")));
                return action;
            }
        };
        ui.label(format!(
            "{} {} · {} {}",
            report.seams.len(),
            t("seams"),
            report.junctions.len(),
            t("shared material endpoints")
        ));
        ui.colored_label(
            if !current {
                warning
            } else if report.valid {
                if ui.visuals().dark_mode {
                    Color32::LIGHT_GREEN
                } else {
                    Color32::from_rgb(20, 110, 55)
                }
            } else {
                error_color
            },
            t(if report.valid {
                "Snapshot: no authored-sewing errors"
            } else {
                "Snapshot: authored-sewing errors"
            }),
        );
        ui.small(t(
            "Positive B − A means extra material on side B. Easing may be intentional.",
        ));
        egui::ScrollArea::vertical().id_salt("sewing_audit_rows").max_height(300.).show(ui, |ui| {
            for seam in &report.seams {
                ui.push_id(seam.seam_index, |ui| {
                    let mismatch = seam.difference_m.map_or_else(|| t("unresolved").into(), |d| format!("{:+.2} mm", d * 1000.));
                    let display_seam = i18n::seam_display_name(lang, &seam.seam_id);
                    let _header = egui::CollapsingHeader::new(super::workspace::section(format!("{display_seam} · B − A {mismatch}"))).show(ui, |ui| {
                        if let Some([a, b]) = seam.lengths_m {
                            ui.label(format!("A {:.2} mm · B {:.2} mm", a * 1000., b * 1000.));
                        }
                        ui.label(format!("{}: {}", t("Easing"), t(if seam.allow_ease { "allowed" } else { "not allowed" })));
                        ui.label(format!("{}: {}", t("B direction"), t(if seam.reverse_b { "reversed" } else { "forward" })));
                        for error in &seam.errors {
                            ui.colored_label(error_color, &error.message);
                        }
                        for (side, segments) in [("A", &seam.a), ("B", &seam.b)] {
                            for segment in segments {
                                let raw_panel = panels
                                    .iter()
                                    .find(|p| p.id == segment.panel_id)
                                    .map_or(segment.panel_id.as_str(), |p| p.name.as_str());
                                let piece = i18n::piece_display_name(lang, raw_panel);
                                let boundary = segment.edge.as_deref().map_or_else(
                                    || segment.rectangle_side.map_or_else(|| i18n::tr_ui("unresolved boundary").into(), |side| format!("{side:?}")),
                                    |edge| i18n::boundary_display_name(lang, edge),
                                );
                                ui.label(format!("{side}: {piece} / {boundary}"));
                                for error in &segment.errors {
                                    ui.colored_label(error_color, &error.message);
                                }
                            }
                        }
                        for (i, interval) in seam.intervals.iter().enumerate() {
                            ui.label(format!("{} {}: A {:.2} / B {:.2} mm · B − A {:+.2} mm{}", t("Interval"), i + 1,
                                interval.lengths_m[0] * 1000., interval.lengths_m[1] * 1000., interval.difference_m * 1000.,
                                if interval.requires_easing { format!(" · {}", t("easing required")) } else { String::new() }));
                        }
                        // Duplicate IDs cannot navigate unambiguously through the existing editor.
                        let unique = report.seams.iter().filter(|s| s.seam_id == seam.seam_id).count() == 1;
                        let inspect = ui.add_enabled(current && unique, egui::Button::new(t("Inspect seam")))
                            .on_hover_text(t("Open the existing sewing draft. The document changes only on Apply."))
                            .on_disabled_hover_text(t(if current { "Several seams share this id: rename one first" } else { "Refresh the audit first" }));
                        #[cfg(test)]
                        super::authoring_smoke::widget_harness::named(ui, &inspect, format!("audit.seam.{}.inspect", seam.seam_id));
                        if inspect.clicked() {
                            action = Some(AuditAction::Inspect(seam.seam_id.clone()));
                        }
                    });
                    #[cfg(test)]
                    super::authoring_smoke::widget_harness::named(ui, &_header.header_response, format!("audit.seam.{}.toggle", seam.seam_id));
                });
            }
        });
        action
    }
}

#[derive(Default)]
pub(super) struct SewingDraft {
    pub card: Option<egui::Pos2>,
    pub chain_mode: bool,
    pub sides: [Vec<BoundaryRef>; 2],
    pub active: usize,
    pub editing: Option<String>,
    pub partial: bool,
    pub start: Option<(BoundaryRef, f64)>,
}
impl SewingDraft {
    fn from_spec(seam: &fashioncraft::garment::seam::SeamSpec) -> Self {
        Self {
            chain_mode: !seam.a_tail.is_empty() || !seam.b_tail.is_empty(),
            sides: [
                seam.side(false).cloned().collect(),
                seam.side(true).cloned().collect(),
            ],
            editing: Some(seam.id.clone()),
            ..Default::default()
        }
    }
}
/// Use the same relative tolerance as the seam compiler. Display rounding must
/// not suggest that two edges can sew without easing when compilation rejects it.
fn needs_easing(lengths: [f64; 2]) -> bool {
    (lengths[0] - lengths[1]).abs() > 1e-8 * lengths[0].max(lengths[1])
}

/// The primary action deliberately includes consent to unequal-length sewing.
/// Return whether that consent was given; unrelated clicks do not change it.
fn sewing_primary_action(ui: &mut egui::Ui, editing: bool, easing_needed: bool) -> Option<bool> {
    let lang = i18n::ui_language(ui.ctx());
    let label = i18n::tr(
        lang,
        match (editing, easing_needed) {
            (false, false) => "Sew these edges",
            (false, true) => "Sew with easing",
            (true, false) => "Apply seam changes",
            (true, true) => "Apply with easing",
        },
    );
    let button = ui.add_sized(
        [ui.available_width(), 34.],
        egui::Button::new(egui::RichText::new(i18n::tr_ui(label)).strong())
            .fill(super::workspace::accent(ui.visuals())),
    );
    super::demo::mark(ui.ctx(), "sew.confirm", button.rect);
    button.clicked().then_some(easing_needed)
}

/// Consumes `Enter` in pair mode, or `Cmd+Enter` / `Ctrl+Enter` in M:N chain mode.
fn consume_commit_seam_key(chain_mode: bool, ctx: &egui::Context) -> bool {
    if chain_mode {
        ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
                || i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter)
        })
    } else {
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
    }
}

impl Atelier {
    pub(super) fn sewing_audit_controls(&mut self, ui: &mut egui::Ui) {
        let ui_lang = self.prefs.language;
        let reveal = std::mem::take(&mut self.authoring.sewing_audit.reveal);
        let action = egui::CollapsingHeader::new(super::workspace::section(i18n::tr(
            ui_lang,
            "Sewing audit",
        )))
        .open(reveal.then_some(true))
        .show(ui, |ui| {
            self.authoring
                .sewing_audit
                .show(ui, self.generation, &self.project.template.panels)
        })
        .body_returned
        .flatten();
        match action {
            Some(AuditAction::Refresh) => self
                .authoring
                .sewing_audit
                .refresh(&self.project.template, self.generation),
            Some(AuditAction::Inspect(id)) => self.begin_seam_edit(&id),
            None => {}
        }
    }
    /// Sewing › Check sewing length: audit every seam, open the report in the inspector and
    /// sum up the uneven ones in the status bar.
    pub(super) fn check_sewing_lengths(&mut self) -> Result<(), String> {
        if self.project.template.seams.is_empty() {
            return Err("The garment has no seams to check".into());
        }
        let audit = &mut self.authoring.sewing_audit;
        audit.refresh(&self.project.template, self.generation);
        audit.reveal = true;
        self.prefs.workspace.show_inspector();
        self.inspector_tab = super::chrome::InspectorTab::Piece;
        let report = match &self.authoring.sewing_audit.result {
            Some(Ok(report)) => report,
            Some(Err(error)) => return Err(format!("Sewing audit unavailable: {error}")),
            None => return Ok(()),
        };
        let ui_lang = self.prefs.language;
        let uneven: Vec<String> = report
            .seams
            .iter()
            .filter(|s| s.difference_m.is_some_and(|d| d.abs() > UNEVEN_M))
            .map(|s| {
                format!(
                    "{} {:+.1} mm",
                    i18n::seam_display_name(ui_lang, &s.seam_id),
                    s.difference_m.unwrap_or_default() * 1000.
                )
            })
            .collect();
        let broken = report.seams.iter().filter(|s| !s.errors.is_empty()).count();
        let total = report.seams.len();
        self.status = match (uneven.len(), broken) {
            (0, 0) => format!("All {total} seams match within 1 mm"),
            (0, b) => format!("{b} of {total} seams could not be measured · see the audit"),
            (n, _) => format!(
                "{n} of {total} seams differ by more than 1 mm: {}",
                uneven.join(", ")
            ),
        };
        Ok(())
    }
    /// A deliberate third click confirms the visible pair. Widget clicks and
    /// endpoint drags keep their own ownership; no underlying edge is selected.
    pub(super) fn sewing_canvas_confirm(&mut self, response: &egui::Response) -> bool {
        if self.authoring.tool == Tool::Sew
            && self.sewing_sides().iter().all(|s| !s.is_empty())
            && (!self.authoring.sewing.chain_mode || response.ctx.input(|i| i.modifiers.command))
            && response.clicked()
        {
            self.commit_seam();
            return true;
        }
        false
    }
    pub(super) fn sewing_context(&mut self, ctx: &egui::Context) {
        let ui_lang = self.prefs.language;
        if !matches!(self.authoring.tool, Tool::Edit | Tool::Sew)
            || self.quick.blocked
            || self.authoring.radial.blocked
            || self.authoring.selection.board_menu_blocked
        {
            return;
        }
        let sides = self.sewing_sides();
        let drafting = self.authoring.tool == Tool::Sew
            && (sides.iter().any(|s| !s.is_empty()) || self.authoring.sewing.start.is_some());
        let ready = drafting && sides.iter().all(|s| !s.is_empty());
        let seams = self.edge_seams();
        let at = if drafting {
            self.authoring.sewing.card
        } else {
            self.authoring.selection.seam_card
        };
        let Some(at) = at.filter(|_| drafting || !seams.is_empty()) else {
            return;
        };
        // Keep the card inside a canvas. Covering the inspector makes its
        // range/chain controls impossible to click near the board's right edge.
        let bounds = [
            self.authoring.selection.board_rect,
            self.authoring.selection.garment_rect,
        ]
        .into_iter()
        .flatten()
        .find(|r| r.contains(at))
        .unwrap_or_else(|| ctx.content_rect())
        .intersect(ctx.content_rect());
        let x = if at.x + 306. <= bounds.right() {
            at.x + 22.
        } else {
            at.x - 306.
        };
        let at = if ready {
            egui::pos2(
                x.clamp(bounds.left(), (bounds.right() - 306.).max(bounds.left())),
                (at.y + 18.).clamp(bounds.top(), (bounds.bottom() - 330.).max(bounds.top())),
            )
        } else {
            // Only a hint while the next edge is picked: in the view's corner, not beside the
            // pointer, where it would cover the pieces the next click is for.
            bounds.left_top() + egui::vec2(8., 8.)
        };
        egui::Window::new(i18n::tr(ui_lang, "Sewing at cursor"))
            .id(egui::Id::new("sewing-context"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_pos(at)
            .default_width(280.)
            .max_width(280.)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if ready {
                    let lengths = sides
                        .each_ref()
                        .map(|s| self.sewing_curve(s, false).map_or(0., |c| c.length * 1000.));
                    ui.strong(if self.authoring.sewing.editing.is_some() {
                        i18n::tr(ui_lang, "EDIT SEAM")
                    } else {
                        i18n::tr(ui_lang, "3 · CONFIRM SEAM")
                    });
                    for (side, refs) in sides.iter().enumerate() {
                        let details = format!(
                            "{}: {}",
                            if side == 0 { "A" } else { "B" },
                            refs.iter()
                                .map(|r| {
                                    let raw_panel = self
                                        .project
                                        .template
                                        .panels
                                        .iter()
                                        .find(|p| p.id == r.panel)
                                        .map_or(r.panel.as_str(), |p| p.name.as_str());
                                    let piece = i18n::piece_display_name(ui_lang, raw_panel);
                                    let edge = r.edge.as_deref().map_or_else(
                                        || i18n::tr(ui_lang, "boundary").to_owned(),
                                        |e| i18n::boundary_display_name(ui_lang, e),
                                    );
                                    format!("{piece} / {edge}")
                                })
                                .collect::<Vec<_>>()
                                .join(" + ")
                        );
                        ui.add(egui::Label::new(egui::RichText::new(&details).small()).truncate())
                            .on_hover_text(details);
                    }
                    ui.label(format!("A {:.1} mm  ↔  B {:.1} mm", lengths[0], lengths[1]));
                    ui.small(i18n::trf!(
                        "Difference {:.1} mm",
                        (lengths[0] - lengths[1]).abs()
                    ));
                    ui.separator();
                    let flip = ui.checkbox(&mut self.authoring.reverse, i18n::tr(ui_lang, "Swap seam ends · F"));
                    self.smoke_target_ui(ui, "cursor_flip", flip.rect);
                    let ease = ui.checkbox(&mut self.authoring.ease, i18n::tr(ui_lang, "Allow different lengths · E"));
                    self.smoke_target_ui(ui, "cursor_ease", ease.rect);
                    if flip.changed() || ease.changed() {
                        self.authoring.error = None;
                    }
                    if let Some(error) = &self.authoring.error {
                        ui.colored_label(Color32::from_rgb(225, 120, 75), error);
                    }
                    let easing_needed = needs_easing(lengths) && !self.authoring.ease;
                    if easing_needed {
                        ui.colored_label(Color32::from_rgb(225, 155, 65),
                            i18n::tr(ui_lang, "Different lengths: easing gathers the longer side. It does not soften the fabric."));
                    }
                    if let Some(allow_ease) = sewing_primary_action(
                        ui, self.authoring.sewing.editing.is_some(), easing_needed,
                    ) {
                        self.authoring.ease |= allow_ease;
                        self.commit_seam();
                    }
                    if self.authoring.sewing.chain_mode {
                        ui.small(super::keymap::shown(i18n::tr(
                            ui_lang,
                            "Keep adding edges, or Cmd+Enter to apply",
                        )));
                    } else if !easing_needed {
                        ui.small(i18n::tr(ui_lang, "Or click either canvas / press Enter to sew"));
                    }
                    ui.small(i18n::tr(ui_lang, "F / Shift+wheel: flip direction · Esc: cancel"));
                    if ui.small_button(i18n::tr(ui_lang, "Cancel · Esc")).clicked() {
                        self.authoring.ends.clear();
                        self.authoring.sewing = Default::default();
                    }
                } else if drafting {
                    ui.strong(if self.authoring.sewing.partial && self.authoring.sewing.start.is_some() {
                        i18n::tr(ui_lang, "PICK THE END OF THIS RANGE")
                    } else if self.authoring.sewing.chain_mode {
                        i18n::tr(ui_lang, "BUILD THE TWO SEAM SIDES")
                    } else {
                        i18n::tr(ui_lang, "2 · CLICK THE SECOND EDGE")
                    });
                    ui.label(i18n::tr(ui_lang, "Choose a boundary in either the 2D or 3D view."));
                    if !self.authoring.sewing.chain_mode && self.authoring.sewing.start.is_none() {
                        ui.small(i18n::tr(ui_lang, "The highlighted edge is side A. The next edge becomes side B."));
                    }
                    if self.authoring.sewing.chain_mode {
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.authoring.sewing.active, 0, i18n::tr(ui_lang, "Add to A"));
                            ui.selectable_value(&mut self.authoring.sewing.active, 1, i18n::tr(ui_lang, "Add to B"));
                        });
                    }
                    if ui.small_button(i18n::tr(ui_lang, "Cancel · Esc")).clicked() {
                        self.authoring.ends.clear();
                        self.authoring.sewing = Default::default();
                    }
                } else {
                    ui.strong(i18n::tr(ui_lang, "SELECTED SEAM"));
                    for id in seams {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(
                                    self.authoring.selection.seam.as_ref() == Some(&id),
                                    &id,
                                )
                                .clicked()
                            {
                                self.authoring.selection.seam = Some(id.clone());
                            }
                            if ui.small_button(i18n::tr(ui_lang, "Edit")).clicked() {
                                self.begin_seam_edit(&id);
                                self.authoring.sewing.card = Some(at);
                            }
                            let delete = ui.small_button(i18n::tr(ui_lang, "Delete"));
                            self.smoke_target_ui(ui, "cursor_delete_seam", delete.rect);
                            if delete.clicked() {
                                self.remove_seam(id);
                            }
                        });
                    }
                    ui.small(super::keymap::shown(i18n::tr(
                        ui_lang,
                        "Del removes the selected seam · Cmd+Z restores it",
                    )));
                }
            });
    }
    pub(super) fn sewing_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F)) {
            self.authoring.reverse = !self.authoring.reverse;
            self.authoring.error = None;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::E)) {
            self.authoring.ease = !self.authoring.ease;
            self.authoring.error = None;
        }
        let commit = consume_commit_seam_key(self.authoring.sewing.chain_mode, ctx);
        if commit {
            self.commit_seam();
        }
    }

    pub(super) fn sewing_wheel(&mut self, response: &egui::Response) {
        if self.authoring.tool != Tool::Sew || !response.hovered() {
            return;
        }
        let flipped = response.ctx.input_mut(|i| {
            let mut count = 0;
            i.events.retain(|e| {
                if matches!(e, egui::Event::MouseWheel { modifiers, delta, .. } if modifiers.shift && delta.length_sq() > 0.) {
                    count += 1; false
                } else { true }
            });
            if count > 0 { i.smooth_scroll_delta = Vec2::ZERO; }
            count % 2 == 1
        });
        if flipped {
            self.authoring.reverse = !self.authoring.reverse;
            self.authoring.error = None;
        }
    }

    /// The sewing tool's step, lengths and options, in the floating capsule of one view (the
    /// 2D board when it is on screen, else the 3D view) instead of rows that pushed both views
    /// down. `garment` says which view is asking.
    pub(super) fn sewing_strip(&mut self, ui: &mut egui::Ui, garment: bool) {
        let ui_lang = self.prefs.language;
        if self.authoring.tool != Tool::Sew {
            return;
        }
        let host_3d = self.prefs.workspace.mode == super::layout::ViewMode::Garment;
        if garment != host_3d {
            return;
        }
        let sides = self.sewing_sides();
        let lengths = sides
            .each_ref()
            .map(|s| self.sewing_curve(s, false).map_or(0., |c| c.length * 1000.));
        let ready = sides.iter().all(|s| !s.is_empty());
        {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                let step = if ready {
                    i18n::tr(ui_lang, "3 · Confirm seam")
                } else if sides.iter().any(|s| !s.is_empty()) {
                    i18n::tr(ui_lang, "2 · Pick second edge")
                } else {
                    i18n::tr(ui_lang, "1 · Pick first edge")
                };
                ui.label(egui::RichText::new(step).strong()).on_hover_text(i18n::tr(
                    ui_lang,
                    "F / Shift+wheel: direction · E: easing · Q: quick actions",
                ));
                ui.label(
                    egui::RichText::new(format!("A {:.1} · B {:.1} mm", lengths[0], lengths[1]))
                        .weak(),
                );
                if self.authoring.sewing.chain_mode {
                    ui.selectable_value(
                        &mut self.authoring.sewing.active,
                        0,
                        i18n::tr(ui_lang, "Add to A"),
                    );
                    ui.selectable_value(
                        &mut self.authoring.sewing.active,
                        1,
                        i18n::tr(ui_lang, "Add to B"),
                    );
                }
                let flip = ui
                    .selectable_label(self.authoring.reverse, i18n::tr(ui_lang, "Flip · F"))
                    .on_hover_text(i18n::tr(
                        ui_lang,
                        "Reverse side B · F or Shift + wheel over either canvas",
                    ));
                self.smoke_target_ui(ui, "quick_flip", flip.rect);
                if flip.clicked() {
                    self.authoring.reverse = !self.authoring.reverse;
                    self.authoring.error = None;
                }
                let ease = ui
                    .selectable_label(self.authoring.ease, i18n::tr(ui_lang, "Ease · E"))
                    .on_hover_text(i18n::tr(
                        ui_lang,
                        "Explicitly allow unequal lengths. This changes correspondence, not the fabric's elasticity.",
                    ));
                self.smoke_target_ui(ui, "quick_ease", ease.rect);
                if ease.clicked() {
                    self.authoring.ease = !self.authoring.ease;
                    self.authoring.error = None;
                }
                let label = if self.authoring.sewing.editing.is_some() {
                    i18n::tr(ui_lang, "Apply")
                } else {
                    i18n::tr(ui_lang, "Sew")
                };
                let mut button = egui::Button::new(if ready {
                    egui::RichText::new(label).strong().color(if ui.visuals().dark_mode {
                        Color32::from_rgb(0x1b, 0x1b, 0x1f)
                    } else {
                        Color32::WHITE
                    })
                } else {
                    egui::RichText::new(label)
                });
                if ready {
                    button = button.fill(super::workspace::accent(ui.visuals()));
                }
                if ui
                    .add_enabled(ready, button)
                    .on_hover_text(super::keymap::shown(i18n::tr(
                        ui_lang,
                        "Enter commits a pair · Cmd+Enter commits a chain",
                    )))
                    .clicked()
                {
                    self.commit_seam();
                }
            });
            if ready && needs_easing(lengths) && !self.authoring.ease {
                ui.label(
                    egui::RichText::new(i18n::tr(
                        ui_lang,
                        "Different lengths · click Sew with easing beside the cursor, or press E",
                    ))
                    .small()
                    .color(Color32::from_rgb(0xe8, 0x9a, 0x4a)),
                );
            }
        }
    }
    /// Closest point in screen space, converted back to normalized rest arclength.
    /// In Free sewing (`partial`), clicks within [`super::board::SNAP_POINT_PX`] (10 px) of an
    /// internal-shape corner or contour endpoint snap to that exact corner.
    pub(super) fn boundary_parameter(
        &self,
        edge: &BoundaryRef,
        rect: egui::Rect,
        pointer: egui::Pos2,
        in_3d: bool,
    ) -> f64 {
        let snap_corners = self.authoring.tool == Tool::Sew
            && self.authoring.sewing.partial
            && self.authoring.board.snap_pattern;
        self.boundary_parameter_with_snap(edge, rect, pointer, in_3d, snap_corners)
    }

    pub(super) fn boundary_parameter_with_snap(
        &self,
        edge: &BoundaryRef,
        rect: egui::Rect,
        pointer: egui::Pos2,
        in_3d: bool,
        snap_corners: bool,
    ) -> f64 {
        let Some(i) = self
            .scene
            .garment
            .panels
            .iter()
            .position(|p| p.id == edge.panel)
        else {
            return 0.;
        };
        let panel = &self.scene.garment.panels[i];
        let ids = if let Some(name) = &edge.edge {
            panel.boundaries.get(name).cloned().unwrap_or_default()
        } else {
            self.project.template.panels[i].boundary_vertices(edge.side, panel.vertices.start)
        };
        let matrix = self.camera.matrix(rect.width() / rect.height());
        let project = |id: usize| {
            if in_3d {
                super::gizmo::project_matrix(matrix, rect, self.scene.state.x[id])
            } else {
                Some(self.authoring.board.screen(
                    rect,
                    self.board_origin(i)
                        + fashioncraft::authoring::rotate_2d(
                            self.scene.garment.mesh.uv[id],
                            self.board_angle(i),
                        ),
                ))
            }
        };
        let perspective_w = |id: usize| {
            if in_3d {
                Some((matrix * self.scene.state.x[id].as_vec3().extend(1.)).w)
            } else {
                None
            }
        };
        boundary_parameter_for(
            &self.project.template.panels[i],
            edge,
            &ids,
            &self.scene.garment.mesh.uv,
            pointer,
            project,
            perspective_w,
            snap_corners.then_some(super::board::SNAP_POINT_PX),
        )
    }

    /// Whether `edge` references a closed internal shape on its panel.
    fn is_closed_internal_line(&self, edge: &BoundaryRef) -> bool {
        let Some(name) = edge.edge.as_deref() else {
            return false;
        };
        self.project
            .template
            .panels
            .iter()
            .find(|p| p.id == edge.panel)
            .and_then(|p| p.polygon.as_ref())
            .and_then(|poly| poly.lines.iter().find(|l| l.id == name))
            .is_some_and(|line| line.closed)
    }

    /// True if `pointer` on the 2D board lies within [`super::board::SNAP_POINT_PX`] of any
    /// corner of `edge` (respecting piece and internal-line locks).
    pub(super) fn pointer_near_boundary_corner_2d(
        &self,
        edge: &BoundaryRef,
        rect: egui::Rect,
        pointer: egui::Pos2,
    ) -> bool {
        if !self.authoring.board.snap_pattern || self.board_locked(&edge.panel) {
            return false;
        }
        let Some(i) = self
            .scene
            .garment
            .panels
            .iter()
            .position(|p| p.id == edge.panel)
        else {
            return false;
        };
        let panel = &self.project.template.panels[i];
        if self.project.template.internal_lines_locked
            && let Some(name) = edge.edge.as_deref()
            && panel
                .polygon
                .as_ref()
                .is_some_and(|poly| poly.lines.iter().any(|l| l.id == name))
        {
            return false;
        }
        let compiled = &self.scene.garment.panels[i];
        let ids = if let Some(name) = &edge.edge {
            compiled.boundaries.get(name).cloned().unwrap_or_default()
        } else {
            panel.boundary_vertices(edge.side, compiled.vertices.start)
        };
        let origin = self.board_origin(i);
        let angle = self.board_angle(i);
        boundary_corners(panel, edge, &ids, &self.scene.garment.mesh.uv)
            .into_iter()
            .any(|(vertex_id, _)| {
                let pos = self.authoring.board.screen(
                    rect,
                    origin
                        + fashioncraft::authoring::rotate_2d(
                            self.scene.garment.mesh.uv[vertex_id],
                            angle,
                        ),
                );
                pos.distance(pointer) <= super::board::SNAP_POINT_PX
            })
    }
    pub(super) fn paint_sewing_ranges(&mut self, ui: &egui::Ui, rect: egui::Rect, in_3d: bool) {
        let painter = ui.painter().with_clip_rect(rect);
        let mut sides = self.sewing_sides();
        let draft = sides.iter().enumerate().flat_map(|(s, rs)| {
            rs.iter().enumerate().map(move |(i, r)| {
                (
                    r.clone(),
                    Color32::from_rgb(248, 117, 188),
                    Some((s, i)),
                    true,
                )
            })
        });
        let stored = self.project.template.seams.iter().flat_map(|s| {
            s.references().map(|r| {
                (
                    r.clone(),
                    super::seam_links::seam_color(
                        &self.project.template.seams,
                        &s.id,
                        !in_3d && self.prefs.pattern_display.paper,
                    ),
                    None,
                    self.authoring.selection.seam.as_ref() == Some(&s.id),
                )
            })
        });
        let ranges: Vec<_> = stored.chain(draft).collect();
        let mut updated = false;
        for (r, color, handle, selected) in ranges {
            if in_3d && !self.panel_shown_3d(&r.panel) {
                continue;
            }
            let Some(curve) = self.display_boundary(&r, false) else {
                continue;
            };
            let i = self
                .scene
                .garment
                .panels
                .iter()
                .position(|p| p.id == r.panel)
                .unwrap();
            let matrix = self.camera.matrix(rect.width() / rect.height());
            let screen = |t| {
                let weights = curve.point(t);
                if in_3d {
                    let p: glam::DVec3 = weights
                        .iter()
                        .map(|(v, w)| self.scene.state.x[*v] * *w)
                        .sum();
                    let (origin, dir) = self
                        .camera
                        .ray(super::gizmo::project_matrix(matrix, rect, p)?, rect);
                    if self
                        .scene
                        .collider
                        .occludes_ray(origin, dir, p.distance(origin) - 0.0001)
                    {
                        return None;
                    }
                    super::gizmo::project_matrix(matrix, rect, p)
                } else {
                    let uv: glam::DVec2 = weights
                        .iter()
                        .map(|(v, w)| self.scene.garment.mesh.uv[*v] * *w)
                        .sum();
                    Some(self.authoring.board.screen(
                        rect,
                        self.board_origin(i)
                            + fashioncraft::authoring::rotate_2d(uv, self.board_angle(i)),
                    ))
                }
            };
            let points: Vec<_> = (0..=32).map(|k| screen(k as f64 / 32.)).collect();
            // On the 3D garment stored seams stay quiet: only the chosen one shows, as a fine
            // dashed accent line, and all of them thinly while sewing. The board keeps the
            // coloured seam lines a pattern maker reads at a glance.
            let quiet_3d = in_3d && handle.is_none();
            if quiet_3d && !selected && self.authoring.tool != Tool::Sew {
                continue;
            }
            if quiet_3d && selected {
                let accent = super::workspace::accent(ui.visuals());
                for pair in points.windows(2) {
                    if let [Some(a), Some(b)] = pair {
                        painter.extend(egui::Shape::dashed_line(
                            &[*a, *b],
                            Stroke::new(1.8, accent),
                            4.,
                            3.,
                        ));
                    }
                }
                continue;
            }
            for pair in points.windows(2) {
                if let [Some(a), Some(b)] = pair {
                    if quiet_3d {
                        painter.line_segment([*a, *b], Stroke::new(1.2, color));
                        continue;
                    }
                    if selected {
                        painter.line_segment([*a, *b], Stroke::new(6., Color32::WHITE));
                    }
                    painter.line_segment([*a, *b], Stroke::new(3., color));
                }
            }
            for end in 0..2 {
                let Some(pos) = screen(end as f64) else {
                    continue;
                };
                if quiet_3d {
                    continue;
                }
                painter.circle_filled(pos, if handle.is_some() { 5. } else { 3. }, color);
                if let Some((side, index)) = handle {
                    let label = format!(
                        "{}{}.{}",
                        if side == 0 { "A" } else { "B" },
                        index + 1,
                        if side == 1 && self.authoring.reverse {
                            1 - end
                        } else {
                            end
                        }
                    );
                    painter.text(
                        pos + Vec2::new(7., -7.),
                        egui::Align2::LEFT_BOTTOM,
                        label,
                        egui::FontId::proportional(12.),
                        color,
                    );
                    if !self.authoring.radial.blocked
                        && self.authoring.tool == Tool::Sew
                        && rect.contains(pos)
                    {
                        let response = ui.interact(
                            egui::Rect::from_center_size(pos, Vec2::splat(14.)).intersect(rect),
                            ui.id().with(("sew-end", side, index, end)),
                            egui::Sense::drag(),
                        );
                        if response.dragged()
                            && let Some(pointer) = response.interact_pointer_pos()
                        {
                            let t = self.boundary_parameter_with_snap(
                                &r,
                                rect,
                                pointer,
                                in_3d,
                                self.authoring.board.snap_pattern,
                            );
                            let physical_end = if r.reversed { 1 - end } else { end };
                            let range = &mut sides[side][index].range;
                            if physical_end == 0 {
                                range[0] = t.min(range[1] - 1e-6).max(0.);
                            } else {
                                range[1] = t.max(range[0] + 1e-6).min(1.);
                            }
                            updated = true;
                        }
                    }
                }
            }
        }
        if updated {
            if self.authoring.sewing.chain_mode {
                self.authoring.sewing.sides = sides;
            } else {
                self.authoring.ends = sides.into_iter().flatten().collect();
            }
        }
    }
    pub(super) fn sewing_sides(&self) -> [Vec<BoundaryRef>; 2] {
        if self.authoring.sewing.chain_mode {
            self.authoring.sewing.sides.clone()
        } else {
            [
                self.authoring.ends.first().cloned().into_iter().collect(),
                self.authoring.ends.get(1).cloned().into_iter().collect(),
            ]
        }
    }
    /// Which way the two picked edges meet, as a person means it: a click near an end of each
    /// edge joins those ends (as segment sewing does in other garment tools); clicks near the
    /// middles join the ends that lie nearer each other in 3D. Without this a seam between a
    /// piece and a mirrored one came out twisted, its start sewn to the other's end.
    fn natural_direction(&self) -> bool {
        if let [ta, tb] = self.authoring.ends_t[..]
            && (ta - 0.5).abs() > 0.2
            && (tb - 0.5).abs() > 0.2
        {
            return (ta < 0.5) != (tb < 0.5);
        }
        let [a, b] = self.sewing_sides();
        let (Some(ca), Some(cb)) = (self.sewing_curve(&a, false), self.sewing_curve(&b, false))
        else {
            return self.authoring.reverse;
        };
        let x = &self.scene.state.x;
        let at = |c: &fashioncraft::garment::seam::BoundaryCurve, t: f64| -> glam::DVec3 {
            c.point(t)
                .iter()
                .filter_map(|(v, w)| x.get(*v).map(|p| *p * *w))
                .sum()
        };
        let (a0, a1, b0, b1) = (at(&ca, 0.), at(&ca, 1.), at(&cb, 0.), at(&cb, 1.));
        a0.distance(b1) + a1.distance(b0) < a0.distance(b0) + a1.distance(b1)
    }
    pub(super) fn sewing_curve(
        &self,
        refs: &[BoundaryRef],
        reverse: bool,
    ) -> Option<BoundaryCurve> {
        BoundaryCurve::concatenate(
            refs.iter()
                .map(|r| self.display_boundary(r, false))
                .collect::<Option<Vec<_>>>()?,
            reverse,
        )
        .ok()
    }
    pub(super) fn pick_sewing_boundary(
        &mut self,
        mut edge: BoundaryRef,
        t: f64,
        pointer: egui::Pos2,
    ) {
        let ui_lang = self.prefs.language;
        self.authoring.sewing.card = Some(pointer);
        self.authoring.selection.seam_card = Some(pointer);
        self.authoring.selection.seam = self
            .project
            .template
            .seams
            .iter()
            .find(|s| {
                s.references()
                    .any(|r| same_edge(r, &edge) && t >= r.range[0] && t <= r.range[1])
            })
            .map(|s| s.id.clone());
        if self.authoring.tool == Tool::Sew
            && self.authoring.ends.is_empty()
            && !self.authoring.sewing.chain_mode
            && !self.authoring.sewing.partial
            && self.authoring.selection.seam.is_some()
        {
            self.cancel_preview();
            self.authoring.selected = Some(edge.panel.clone());
            self.authoring.edge = Some(edge);
            self.authoring.anchor = None;
            self.authoring.board.selection.clear();
            self.authoring.board.point_groups.clear();
            self.authoring.board.selection_panel = None;
            return;
        }
        if self.authoring.tool == Tool::Sew && self.authoring.sewing.partial {
            if let Some((start, s)) = self.authoring.sewing.start.take() {
                if !same_edge(&start, &edge) {
                    self.authoring.sewing.start = Some((edge, t));
                    self.status =
                        i18n::tr(ui_lang, "Start moved to this boundary · click its end").into();
                    return;
                }
                let closed_loop = self.is_closed_internal_line(&edge);
                let Some((range, reversed)) = resolve_partial_range(s, t, closed_loop) else {
                    self.status =
                        i18n::tr(ui_lang, "Choose two different positions on the boundary").into();
                    return;
                };
                edge.range = range;
                edge.reversed = reversed;
            } else {
                self.authoring.sewing.start = Some((edge, t));
                self.status = i18n::tr(
                    ui_lang,
                    "Partial sewing · click the other endpoint on this boundary",
                )
                .into();
                return;
            }
        }
        self.authoring.error = None;
        self.select_boundary(edge);
        // A partial range already runs the way its two clicks went: keep that direction.
        if !self.authoring.sewing.chain_mode && !self.authoring.sewing.partial {
            self.authoring
                .ends_t
                .truncate(self.authoring.ends.len().saturating_sub(1));
            self.authoring.ends_t.push(t);
            if self.authoring.ends.len() == 2 {
                self.authoring.reverse = self.natural_direction();
            }
        }
        self.status = if self.sewing_sides().iter().all(|s| !s.is_empty()) {
            "Seam preview ready · click Sew beside the cursor or press Enter"
        } else {
            "First edge selected · click the second edge in either view"
        }
        .into();
    }
    /// Sewing › Auto sewing: sew the unsewn segments that pair up on the pieces as they are
    /// laid around the body; openings the body passes through stay open.
    pub(super) fn auto_sew(&mut self) -> Result<(), String> {
        let no_body = fashioncraft::avatar::SurfaceMesh {
            vertices: vec![],
            triangles: vec![],
        };
        let found = fashioncraft::garment::auto_sew::auto_sew(
            &self.project.template,
            &self.scene.garment,
            &self.scene.state.x,
            if self.project.avatar_removed {
                &no_body
            } else {
                &self.scene.collider.surface
            },
        );
        if found.is_empty() {
            return Err(
                "Nothing to sew: no unsewn segments of equal length face each other around the body (lay the pieces around it first)"
                    .into(),
            );
        }
        let added: Vec<String> = found
            .iter()
            .map(|seam| {
                format!(
                    "{} ↔ {}",
                    seam.a.edge.clone().unwrap_or_default(),
                    seam.b.edge.clone().unwrap_or_default()
                )
            })
            .collect();
        let seams = found
            .into_iter()
            .map(|seam| {
                let ease = (seam.lengths_m[0] - seam.lengths_m[1]).abs() > 1e-6;
                (seam.a, seam.b, seam.reverse, ease)
            })
            .collect();
        if !self.edit(Command::SewMany { seams }) {
            return Err(self.status.clone());
        }
        self.status = format!(
            "Auto sewing: {} added ({}) · openings the body passes through stay open",
            super::garment_display::counted(added.len(), "seam", "seams"),
            added.join(", ")
        );
        Ok(())
    }
    pub(super) fn begin_seam_edit(&mut self, id: &str) {
        let Some(s) = self
            .project
            .template
            .seams
            .iter()
            .find(|s| s.id == id)
            .cloned()
        else {
            return;
        };
        self.set_authoring_tool(Tool::Sew, false);
        self.authoring.reverse = s.reverse_b;
        self.authoring.ease = s.allow_ease;
        self.authoring.ends = vec![s.a.clone(), s.b.clone()];
        self.authoring.sewing = SewingDraft::from_spec(&s);
        self.prefs.workspace.show_inspector();
    }
    /// Open the Sew tool in one of its modes: several segments per side (`chain`, the M:N
    /// sewing) and/or two clicks per segment for a part of it (`partial`, the free sewing).
    pub(super) fn sewing_mode(&mut self, chain: bool, partial: bool) -> Result<(), String> {
        self.set_authoring_tool(Tool::Sew, false);
        let sewing = &self.authoring.sewing;
        if chain != sewing.chain_mode {
            let sides = self.sewing_sides();
            if chain {
                self.authoring.sewing.sides = sides;
            } else if sides.iter().any(|s| s.len() > 1) {
                return Err("Remove extra segments before switching to single-edge sewing".into());
            } else {
                self.authoring.ends = sides.into_iter().flatten().collect();
            }
            self.authoring.sewing.chain_mode = chain;
        }
        if partial != self.authoring.sewing.partial {
            self.authoring.sewing.partial = partial;
            self.authoring.sewing.start = None;
        }
        Ok(())
    }

    /// Whether the Sew tool is open in this mode, for the Sewing menu's highlight.
    pub(super) fn in_sewing_mode(&self, chain: bool, partial: bool) -> bool {
        self.authoring.tool == Tool::Sew
            && self.authoring.sewing.chain_mode == chain
            && self.authoring.sewing.partial == partial
    }

    pub(super) fn sewing_controls(&mut self, ui: &mut egui::Ui) {
        let ui_lang = self.prefs.language;
        super::workspace::group_title(ui, i18n::tr(ui_lang, "Sewing"));
        if let Some(id) = &self.authoring.sewing.editing {
            ui.label(i18n::trf!("Editing {id} · apply to commit"));
        }
        let mut chain = self.authoring.sewing.chain_mode;
        let chain_button = ui.checkbox(&mut chain, i18n::tr(ui_lang, "Multiple edges per side"));
        self.smoke_target_ui(ui, "sew_chain", chain_button.rect);
        if chain_button.changed() {
            let sides = self.sewing_sides();
            if chain {
                self.authoring.sewing.sides = sides;
            } else if sides.iter().any(|s| s.len() > 1) {
                self.status = i18n::tr(
                    ui_lang,
                    "Remove extra segments before switching to single-edge sewing",
                )
                .into();
                chain = true;
            } else {
                self.authoring.ends = sides.into_iter().flatten().collect();
            }
            self.authoring.sewing.chain_mode = chain;
        }
        if ui
            .checkbox(
                &mut self.authoring.sewing.partial,
                i18n::tr(ui_lang, "Pick partial range (two clicks)"),
            )
            .changed()
        {
            self.authoring.sewing.start = None;
        }
        if chain {
            ui.horizontal(|ui| {
                ui.selectable_value(
                    &mut self.authoring.sewing.active,
                    0,
                    i18n::tr(ui_lang, "Add to A"),
                );
                let button = ui.selectable_value(
                    &mut self.authoring.sewing.active,
                    1,
                    i18n::tr(ui_lang, "Add to B"),
                );
                self.smoke_target_ui(ui, "sew_side_b", button.rect);
            });
            ui.small(i18n::tr(
                ui_lang,
                "Click edges in sewing order. Enter switches A/B. Reverse changes one segment.",
            ));
        } else {
            ui.small(i18n::tr(
                ui_lang,
                "Select A then B in either view. Ranges use rest length, in mm.",
            ));
        }
        let mut sides = self.sewing_sides();
        for (side, refs) in sides.iter_mut().enumerate() {
            let mut remove = None;
            let mut move_up = None;
            for (i, r) in refs.iter_mut().enumerate() {
                ui.push_id((side, i), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{}{} · {} / {}",
                            if side == 0 { "A" } else { "B" },
                            i + 1,
                            r.panel,
                            r.edge.as_deref().unwrap_or(i18n::tr_ui("edge"))
                        ));
                        if chain
                            && i > 0
                            && ui
                                .small_button(i18n::tr(ui_lang, "Up"))
                                .on_hover_text(i18n::tr(ui_lang, "Move earlier in the chain"))
                                .clicked()
                        {
                            move_up = Some(i);
                        }
                        if ui
                            .small_button("×")
                            .on_hover_text(i18n::tr(ui_lang, "Remove this segment from the draft"))
                            .clicked()
                        {
                            remove = Some(i);
                        }
                    });
                    let mut full = r.clone();
                    full.range = [0., 1.];
                    if let Some(c) = self.display_boundary(&full, false) {
                        let length = c.length * 1000.;
                        let mut mm = r.range.map(|t| t * length);
                        super::workspace::prop_row(ui, i18n::tr(ui_lang, "From"), |ui| {
                            ui.add(
                                egui::DragValue::new(&mut mm[0])
                                    .range(0. ..=length)
                                    .speed(0.5)
                                    .suffix(" mm"),
                            );
                            ui.label(i18n::tr(ui_lang, "To"));
                            let to = ui.add(
                                egui::DragValue::new(&mut mm[1])
                                    .range(0. ..=length)
                                    .speed(0.5)
                                    .suffix(" mm"),
                            );
                            self.smoke_target_ui(ui, &format!("sew_to_{side}_{i}"), to.rect);
                        });
                        if mm[1] > mm[0] + 1e-5 {
                            r.range = mm.map(|m| m / length);
                        }
                        ui.horizontal(|ui| {
                            let mut selected = (r.range[1] - r.range[0]) * length;
                            ui.label(i18n::tr(ui_lang, "Length"));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut selected)
                                        .range(0.01..=(length * (1. - r.range[0])))
                                        .speed(0.5)
                                        .suffix(" mm"),
                                )
                                .changed()
                            {
                                r.range[1] = r.range[0] + selected / length;
                            }
                            ui.checkbox(&mut r.reversed, i18n::tr(ui_lang, "Reverse"));
                        });
                    }
                });
            }
            if let Some(i) = remove {
                refs.remove(i);
            } else if let Some(i) = move_up {
                refs.swap(i, i - 1);
            }
        }
        let lengths = sides
            .each_ref()
            .map(|s| self.sewing_curve(s, false).map_or(0., |c| c.length));
        ui.label(format!(
            "A {:.1} mm / B {:.1} mm",
            lengths[0] * 1000.,
            lengths[1] * 1000.
        ));
        ui.checkbox(
            &mut self.authoring.reverse,
            i18n::tr(ui_lang, "Reverse the entire B side"),
        );
        let easing = ui.checkbox(
            &mut self.authoring.ease,
            i18n::tr(ui_lang, "Allow easing (different lengths)"),
        );
        self.smoke_target_ui(ui, "sew_easing", easing.rect);
        if needs_easing(lengths) && !self.authoring.ease {
            ui.colored_label(
                Color32::GOLD,
                i18n::tr(
                    ui_lang,
                    "Lengths differ. Adjust the ranges or explicitly allow easing.",
                ),
            );
        }
        let ready = sides.iter().all(|s| !s.is_empty());
        if chain {
            self.authoring.sewing.sides = sides;
        } else {
            self.authoring.ends = sides.into_iter().flatten().collect();
        }
        ui.horizontal(|ui| {
            let button = ui.add_enabled(
                ready,
                egui::Button::new(if self.authoring.sewing.editing.is_some() {
                    i18n::tr(ui_lang, "Apply seam")
                } else {
                    i18n::tr(ui_lang, "Commit the seam")
                }),
            );
            self.smoke_target_ui(ui, "sew", button.rect);
            if button.clicked() {
                self.commit_seam();
            }
            if ui.button(i18n::tr(ui_lang, "Cancel draft")).clicked() {
                self.authoring.ends.clear();
                self.authoring.sewing = Default::default();
            }
        });
        ui.separator();
    }
    pub(super) fn commit_seam(&mut self) -> bool {
        let ui_lang = self.prefs.language;
        let [a, b] = self.sewing_sides();
        if a.is_empty() || b.is_empty() {
            return false;
        }
        let lengths = [&a, &b].map(|side| self.sewing_curve(side, false).map_or(0., |c| c.length));
        if needs_easing(lengths) && !self.authoring.ease {
            self.authoring.error = Some(
                i18n::tr(ui_lang, "These edges have different lengths. Click Sew with easing to gather the longer side, or adjust the ranges.").into()
            );
            return false;
        }
        if self.edit(Command::SewChain {
            seam: self.authoring.sewing.editing.clone(),
            a,
            b,
            reverse: self.authoring.reverse,
            ease: self.authoring.ease,
        }) {
            self.authoring.ends.clear();
            self.authoring.sewing = Default::default();
            self.authoring.selection.seam_card = None;
            self.status = i18n::tr(
                ui_lang,
                "Seam created · pick two more edges, or press Space to simulate",
            )
            .into();
            true
        } else {
            false
        }
    }
}

/// Authored corner vertices along a compiled boundary `ids`, paired with their exact normalized
/// rest arclength in `0..=1`.
///
/// For an internal line or closed internal shape, every anchor in `line.points` is returned (with
/// a closed shape's first anchor at both `0.0` and `1.0`). For an outer contour edge, hole edge,
/// or legacy rectangle side, the two endpoints (`0.0` and `1.0`) are returned.
pub(super) fn boundary_corners(
    panel: &fashioncraft::garment::template::Panel,
    edge: &BoundaryRef,
    ids: &[usize],
    uv: &[glam::DVec2],
) -> Vec<(usize, f64)> {
    if ids.len() < 2 {
        return Vec::new();
    }
    let mut cum = Vec::with_capacity(ids.len());
    cum.push(0.0);
    for pair in ids.windows(2) {
        let len = uv[pair[0]].distance(uv[pair[1]]);
        cum.push(*cum.last().unwrap() + len);
    }
    let total = *cum.last().unwrap();
    if total <= 0.0 {
        return Vec::new();
    }
    if let Some(line) = edge.edge.as_deref().and_then(|name| {
        panel
            .polygon
            .as_ref()
            .and_then(|poly| poly.lines.iter().find(|l| l.id == name))
    }) {
        let mut corners = Vec::with_capacity(line.points.len() + usize::from(line.closed));
        corners.push((ids[0], 0.0));
        let search_end = if line.closed {
            ids.len().saturating_sub(1)
        } else {
            ids.len()
        };
        for anchor in line.points.iter().skip(1) {
            if let Some((idx, _)) = (1..search_end)
                .map(|k| (k, uv[ids[k]].distance(*anchor)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|(_, d)| *d <= 1e-5)
            {
                corners.push((ids[idx], (cum[idx] / total).clamp(0.0, 1.0)));
            }
        }
        if line.closed {
            corners.push((ids[ids.len() - 1], 1.0));
        }
        return corners;
    }
    vec![(ids[0], 0.0), (ids[ids.len() - 1], 1.0)]
}

/// Closest point in screen space on boundary `ids`, converted back to normalized rest arclength.
/// When `snap_radius_px` is `Some(r)`, a pointer within `r` screen pixels of an authored boundary
/// corner (internal-shape anchor or contour endpoint) snaps to that exact corner's arclength.
#[allow(clippy::too_many_arguments)]
pub(super) fn boundary_parameter_for(
    panel: &fashioncraft::garment::template::Panel,
    edge: &BoundaryRef,
    ids: &[usize],
    uv: &[glam::DVec2],
    pointer: egui::Pos2,
    project: impl Fn(usize) -> Option<egui::Pos2>,
    perspective_w: impl Fn(usize) -> Option<f32>,
    snap_radius_px: Option<f32>,
) -> f64 {
    let mut total = 0.;
    let mut best = (f32::INFINITY, 0.);
    for pair in ids.windows(2) {
        let length = uv[pair[0]].distance(uv[pair[1]]);
        if let (Some(a), Some(b)) = (project(pair[0]), project(pair[1])) {
            let v = b - a;
            let mut t = ((pointer - a).dot(v) / v.length_sq().max(1e-12)).clamp(0., 1.);
            let distance = pointer.distance(a + v * t);
            if let (Some(wa), Some(wb)) = (perspective_w(pair[0]), perspective_w(pair[1])) {
                t = (t / wb) / ((1. - t) / wa + t / wb);
            }
            if distance < best.0 {
                best = (distance, total + length * f64::from(t));
            }
        }
        total += length;
    }
    let raw_t = if total > 0. {
        (best.1 / total).clamp(0., 1.)
    } else {
        0.
    };
    if let Some(radius_px) = snap_radius_px {
        let mut best_corner: Option<(f32, f64)> = None;
        for (vertex_id, corner_t) in boundary_corners(panel, edge, ids, uv) {
            let Some(pos) = project(vertex_id) else {
                continue;
            };
            let dist = pos.distance(pointer);
            if dist > radius_px {
                continue;
            }
            let replace = match best_corner {
                None => true,
                Some((best_d, best_t)) => {
                    dist < best_d - 1e-4
                        || ((dist - best_d).abs() <= 1e-4
                            && (corner_t - raw_t).abs() < (best_t - raw_t).abs())
                }
            };
            if replace {
                best_corner = Some((dist, corner_t));
            }
        }
        if let Some((_, corner_t)) = best_corner {
            return corner_t;
        }
    }
    raw_t
}

/// Pair two free-sewing clicks `(s, t)` on one boundary into `(range, reversed)`.
/// On a closed internal shape (`closed_loop`), the closing corner appears at both `0.0` and `1.0`,
/// so pairing it with another corner takes the shorter arc along the loop rather than wrapping
/// around the remaining sides.
pub(super) fn resolve_partial_range(
    mut s: f64,
    mut t: f64,
    closed_loop: bool,
) -> Option<([f64; 2], bool)> {
    if closed_loop {
        let is_closure = |u: f64| u <= 1e-9 || (1.0 - u).abs() <= 1e-9;
        match (is_closure(s), is_closure(t)) {
            (true, true) => return None,
            (true, false) => s = if (1.0 - t).abs() < t { 1.0 } else { 0.0 },
            (false, true) => t = if (1.0 - s).abs() < s { 1.0 } else { 0.0 },
            (false, false) => {}
        }
    }
    if (s - t).abs() < 1e-6 {
        return None;
    }
    Some(([s.min(t), s.max(t)], s > t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_widgets_audit_refresh_inspection_staleness_and_failure() {
        use super::super::authoring_smoke::widget_harness::Harness;
        struct Case {
            template: fashioncraft::garment::GarmentTemplate,
            audit: SewingAuditUi,
            draft: SewingDraft,
            generation: u64,
            refreshes: usize,
        }
        let mut case = Case {
            template: fashioncraft::garment::GarmentTemplate::two_panel_demo(),
            audit: Default::default(),
            draft: Default::default(),
            generation: 1,
            refreshes: 0,
        };
        // Equal total lengths with deliberately different local correspondence.
        case.template.seams[0].notches = vec![[0.25, 0.75]];
        case.template.seams[0].allow_ease = true;
        let before = serde_json::to_string(&case.template).unwrap();
        let id = case.template.seams[0].id.clone();
        let mut draw = |ui: &mut egui::Ui, c: &mut Case| match c.audit.show(
            ui,
            c.generation,
            &c.template.panels,
        ) {
            Some(AuditAction::Refresh) => {
                c.audit.refresh(&c.template, c.generation);
                c.refreshes += 1;
            }
            Some(AuditAction::Inspect(id)) => {
                let seam = c.template.seams.iter().find(|s| s.id == id).unwrap();
                c.draft = SewingDraft::from_spec(seam);
            }
            None => {}
        };
        let mut h = Harness::new(Vec2::new(650., 700.));
        h.frame(&mut case, &mut draw);
        assert_eq!(case.refreshes, 0);
        h.click("audit.refresh", &mut case, &mut draw).unwrap();
        assert_eq!(case.refreshes, 1);
        h.frame(&mut case, &mut draw);
        assert_eq!(case.refreshes, 1);
        assert!(
            case.audit.result.as_ref().unwrap().as_ref().unwrap().seams[0]
                .intervals
                .iter()
                .all(|i| i.requires_easing)
        );
        h.click(&format!("audit.seam.{id}.toggle"), &mut case, &mut draw)
            .unwrap();
        h.frame(&mut case, &mut draw);
        let inspect = format!("audit.seam.{id}.inspect");
        h.click(&inspect, &mut case, &mut draw).unwrap();
        assert_eq!(case.draft.editing.as_deref(), Some(id.as_str()));
        assert_eq!(case.draft.sides[0].len(), 1);
        assert_eq!(serde_json::to_string(&case.template).unwrap(), before);
        case.generation += 1;
        h.frame(&mut case, &mut draw);
        assert!(
            h.click(&inspect, &mut case, &mut draw)
                .unwrap_err()
                .contains("disabled")
        );
        h.click("audit.refresh", &mut case, &mut draw).unwrap();
        assert!(case.audit.is_current(case.generation));
        case.template.version = u32::MAX;
        case.generation += 1;
        h.frame(&mut case, &mut draw);
        h.click("audit.refresh", &mut case, &mut draw).unwrap();
        assert!(case.audit.result.as_ref().unwrap().is_err());
        h.frame(&mut case, &mut draw);
        assert!(
            h.click(&inspect, &mut case, &mut draw)
                .unwrap_err()
                .contains("missing")
        );
    }

    #[test]
    fn sewing_audit_snapshot_preserves_document_and_replaces_success_on_error() {
        let mut template = fashioncraft::garment::GarmentTemplate::two_panel_demo();
        let before = serde_json::to_string(&template).unwrap();
        let mut cache = SewingAuditUi::default();
        assert!(!cache.is_current(0));
        cache.refresh(&template, 7);
        assert!(cache.is_current(7));
        assert!(!cache.is_current(8));
        assert!(cache.result.as_ref().unwrap().as_ref().unwrap().valid);
        assert_eq!(serde_json::to_string(&template).unwrap(), before);
        template.version = u32::MAX;
        cache.refresh(&template, 8);
        assert!(cache.is_current(8));
        assert!(cache.result.as_ref().unwrap().is_err());
    }

    #[test]
    fn sewing_audit_keeps_local_easing_even_with_equal_total_lengths() {
        let mut template = fashioncraft::garment::GarmentTemplate::two_panel_demo();
        template.seams[0].notches = vec![[0.25, 0.75]];
        let mut cache = SewingAuditUi::default();
        cache.refresh(&template, 1);
        let report = cache.result.as_ref().unwrap().as_ref().unwrap();
        assert!(!report.valid);
        assert_eq!(report.seams[0].difference_m, Some(0.));
        assert!(report.seams[0].intervals.iter().all(|i| i.requires_easing));
    }

    #[test]
    fn sewing_audit_button_requests_refresh_without_compiling_during_render() {
        let ctx = egui::Context::default();
        let cache = SewingAuditUi::default();
        let frame = |events| {
            let mut action = None;
            let mut at = egui::Pos2::ZERO;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(400., 500.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        at = ui.next_widget_position() + Vec2::new(30., 9.);
                        action = cache.show(ui, 1, &[]);
                    });
                },
            );
            output.textures_delta.clear();
            (action, at)
        };
        let (action, at) = frame(vec![]);
        assert_eq!(action, None);
        let click = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(
            frame(vec![egui::Event::PointerMoved(at), click(true)]).0,
            None
        );
        assert_eq!(frame(vec![click(false)]).0, Some(AuditAction::Refresh));
        assert_eq!(frame(vec![]).0, None);
        assert!(cache.result.is_none());
    }

    #[test]
    fn unequal_length_primary_action_requires_an_explicit_click() {
        let ctx = egui::Context::default();
        let mut center = egui::Pos2::ZERO;
        let mut frame = |events| {
            let mut consent = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(320., 240.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        center = ui.next_widget_position() + Vec2::new(120., 17.);
                        consent = sewing_primary_action(ui, false, true);
                    });
                },
            );
            output.textures_delta.clear();
            (consent, center)
        };
        let (initial, at) = frame(vec![]);
        assert_eq!(initial, None);
        let click = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(
            frame(vec![egui::Event::PointerMoved(at), click(true)]).0,
            None
        );
        assert_eq!(frame(vec![click(false)]).0, Some(true));
        assert_eq!(frame(vec![]).0, None);
    }

    #[test]
    fn commit_seam_key_supports_command_and_ctrl_in_chain_mode() {
        let press = |modifiers| {
            vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                },
            ]
        };

        for (chain_mode, mods, expected_commit) in [
            (false, egui::Modifiers::NONE, true),
            (false, egui::Modifiers::COMMAND, false),
            (true, egui::Modifiers::NONE, false),
            (true, egui::Modifiers::COMMAND, true),
            (true, egui::Modifiers::CTRL, true),
        ] {
            let ctx = egui::Context::default();
            let mut committed = false;
            let mut retained = false;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: press(mods),
                    ..Default::default()
                },
                |_| {
                    committed = consume_commit_seam_key(chain_mode, &ctx);
                    retained = ctx.input(|i| i.key_pressed(egui::Key::Enter));
                },
            );
            output.textures_delta.clear();
            assert_eq!(
                committed, expected_commit,
                "chain={chain_mode} mods={mods:?}"
            );
            assert_eq!(retained, !expected_commit);
        }
    }

    fn pentagon_panel_template() -> (fashioncraft::garment::GarmentTemplate, Vec<glam::DVec2>) {
        use fashioncraft::garment::{
            GarmentTemplate, domain::InternalLine, polygon::PolygonPattern,
        };
        use glam::DVec2;
        let mut template = GarmentTemplate::two_panel_demo();
        template.version = 2;
        template.seams.clear();
        template.panels.truncate(1);
        template.panels[0].pins.clear();
        let center = DVec2::new(0.20, 0.20);
        let radius = 0.08;
        let pentagon: Vec<DVec2> = (0..5)
            .map(|k| {
                let angle = -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * (k as f64) / 5.0;
                center + DVec2::new(radius * angle.cos(), radius * angle.sin())
            })
            .collect();
        template.panels[0].polygon = Some(PolygonPattern {
            points: vec![
                DVec2::new(0.0, 0.0),
                DVec2::new(0.4, 0.0),
                DVec2::new(0.4, 0.4),
                DVec2::new(0.0, 0.4),
            ],
            edges: vec!["top".into(), "right".into(), "bottom".into(), "left".into()],
            subdivisions: 2,
            meshing: None,
            curves: Default::default(),
            holes: vec![],
            lines: vec![InternalLine {
                id: "pentagon".into(),
                points: pentagon.clone(),
                tangents: vec![DVec2::ZERO; 5],
                closed: true,
                group: None,
            }],
            target_lengths: Default::default(),
            seam_allowances: Default::default(),
            notches: Default::default(),
            corner_treatments: Default::default(),
        });
        (template, pentagon)
    }

    #[test]
    fn free_sewing_snaps_to_internal_pentagon_corners_and_exact_side_length() {
        use super::super::board::{Board, SNAP_POINT_PX};
        use fashioncraft::garment::seam::{BoundaryCurve, BoundaryRef, Side};
        use glam::DVec2;

        let (template, pentagon) = pentagon_panel_template();
        let garment = template.compile().unwrap();
        let panel = &template.panels[0];
        let compiled_panel = &garment.panels[0];
        let ids = &compiled_panel.boundaries["pentagon"];

        let mut board = Board::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800., 800.));
        board.scale = 1200.; // 3 mm = 3.6 px <= SNAP_POINT_PX (10 px)
        board.center = DVec2::new(0.20, 0.20);
        let project = |id: usize| Some(board.screen(rect, garment.mesh.uv[id]));
        let edge = BoundaryRef {
            reversed: false,
            panel: panel.id.clone(),
            side: Side::Top,
            edge: Some("pentagon".into()),
            range: [0., 1.],
        };

        // Test every consecutive side of the pentagon, including the closing side 4 -> 0 and 0 -> 4.
        for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 4), (4, 0), (0, 4)] {
            let a = pentagon[i];
            let b = pentagon[j];
            let along = (b - a).normalize();
            // Click 3 mm inward along the side from each corner (3.6 px <= SNAP_POINT_PX).
            let click_a = board.screen(rect, a + along * 0.003);
            let click_b = board.screen(rect, b - along * 0.003);
            let s = boundary_parameter_for(
                panel,
                &edge,
                ids,
                &garment.mesh.uv,
                click_a,
                project,
                |_| None,
                Some(SNAP_POINT_PX),
            );
            let t = boundary_parameter_for(
                panel,
                &edge,
                ids,
                &garment.mesh.uv,
                click_b,
                project,
                |_| None,
                Some(SNAP_POINT_PX),
            );
            let (range, reversed) =
                resolve_partial_range(s, t, true).expect("distinct consecutive corners");
            let curve = BoundaryCurve::new(&garment.mesh, ids.clone(), range, reversed).unwrap();
            let start_uv: DVec2 = curve
                .point(0.)
                .iter()
                .map(|&(v, w)| garment.mesh.uv[v] * w)
                .sum();
            let end_uv: DVec2 = curve
                .point(1.)
                .iter()
                .map(|&(v, w)| garment.mesh.uv[v] * w)
                .sum();
            let expected_len = a.distance(b);
            assert!(
                start_uv.distance(a) <= 1e-9,
                "side {i}->{j}: start {start_uv} != corner {a} (err {:.3e} m)",
                start_uv.distance(a)
            );
            assert!(
                end_uv.distance(b) <= 1e-9,
                "side {i}->{j}: end {end_uv} != corner {b} (err {:.3e} m)",
                end_uv.distance(b)
            );
            assert!(
                (curve.length - expected_len).abs() <= 1e-9,
                "side {i}->{j}: sewn length {:.9} m != side length {:.9} m (err {:.3e} m)",
                curve.length,
                expected_len,
                (curve.length - expected_len).abs()
            );
        }

        // Off-axis click 2.5 mm from a corner (3.0 px <= SNAP_POINT_PX) also snaps to that corner,
        // and clicking the closing corner twice (0.0 and 1.0) is rejected as the same position.
        let off_axis = board.screen(rect, pentagon[2] + DVec2::new(0.002, -0.0015));
        let snapped_c2 = boundary_parameter_for(
            panel,
            &edge,
            ids,
            &garment.mesh.uv,
            off_axis,
            project,
            |_| None,
            Some(SNAP_POINT_PX),
        );
        assert!((snapped_c2 - 0.4).abs() <= 1e-9);
        assert_eq!(resolve_partial_range(0.0, 1.0, true), None);
        assert_eq!(resolve_partial_range(1.0, 0.0, true), None);
    }

    #[test]
    fn free_sewing_snaps_to_outer_contour_corners_and_leaves_interior_clicks_unsnapped() {
        use super::super::board::{Board, SNAP_POINT_PX};
        use fashioncraft::garment::seam::{BoundaryCurve, BoundaryRef, Side};
        use glam::DVec2;

        let (template, pentagon) = pentagon_panel_template();
        let garment = template.compile().unwrap();
        let panel = &template.panels[0];
        let compiled_panel = &garment.panels[0];

        let mut board = Board::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800., 800.));
        board.scale = 1200.;
        board.center = DVec2::new(0.20, 0.20);
        let project = |id: usize| Some(board.screen(rect, garment.mesh.uv[id]));

        // 1. Outer contour edge: clicks 3 mm from start/end corners snap to exact endpoints 0 and 1.
        let top_ids = &compiled_panel.boundaries["top"];
        let top_edge = BoundaryRef {
            reversed: false,
            panel: panel.id.clone(),
            side: Side::Top,
            edge: Some("top".into()),
            range: [0., 1.],
        };
        let s_top = boundary_parameter_for(
            panel,
            &top_edge,
            top_ids,
            &garment.mesh.uv,
            board.screen(rect, DVec2::new(0.003, 0.0)),
            project,
            |_| None,
            Some(SNAP_POINT_PX),
        );
        let t_top = boundary_parameter_for(
            panel,
            &top_edge,
            top_ids,
            &garment.mesh.uv,
            board.screen(rect, DVec2::new(0.397, 0.0)),
            project,
            |_| None,
            Some(SNAP_POINT_PX),
        );
        assert_eq!(s_top, 0.0, "click near start outer corner must snap to 0.0");
        assert_eq!(t_top, 1.0, "click near end outer corner must snap to 1.0");
        let curve =
            BoundaryCurve::new(&garment.mesh, top_ids.clone(), [s_top, t_top], false).unwrap();
        assert!((curve.length - 0.4).abs() <= 1e-9);

        // 2. Click far from corners on the pentagon (midpoint of side 1 -> 2, > SNAP_POINT_PX from
        // every corner) behaves exactly as before without snapping.
        let pent_ids = &compiled_panel.boundaries["pentagon"];
        let pent_edge = BoundaryRef {
            reversed: false,
            panel: panel.id.clone(),
            side: Side::Top,
            edge: Some("pentagon".into()),
            range: [0., 1.],
        };
        let mid_pt = pentagon[1].lerp(pentagon[2], 0.37);
        let click_mid = board.screen(rect, mid_pt);
        for corner in &pentagon {
            assert!(
                board.screen(rect, *corner).distance(click_mid) > SNAP_POINT_PX * 2.0,
                "precondition: test click must be well outside snap radius"
            );
        }
        let snapped = boundary_parameter_for(
            panel,
            &pent_edge,
            pent_ids,
            &garment.mesh.uv,
            click_mid,
            project,
            |_| None,
            Some(SNAP_POINT_PX),
        );
        let unsnapped = boundary_parameter_for(
            panel,
            &pent_edge,
            pent_ids,
            &garment.mesh.uv,
            click_mid,
            project,
            |_| None,
            None,
        );
        assert_eq!(
            snapped, unsnapped,
            "click far from corners must not snap (got {snapped} vs {unsnapped})"
        );
        let expected_t = (1.0 + 0.37) / 5.0;
        assert!(
            (snapped - expected_t).abs() < 1e-4,
            "interior click {snapped} != expected {expected_t}"
        );
    }
}
