//! Grading through apparel DXF: grade rule numbers on the pieces' points, and the rule table
//! (`.RUL`) written beside the file.
//!
//! **Export.** Every grade point of a panel's outline carries a rule. So does any other
//! point of a written line whose growth differs by more than [`TOLERANCE`] from what a
//! reader gives a point without a rule: the proportional blend of the tagged points before
//! and after it along the line (zero on a line with none). That covers proportional points
//! next to curve rules, curve points, the cut line, cutout corners, internal lines and
//! notches that do not keep their share of the boundary, so a pattern CAD grades the same
//! outlines FashionCraft shows. Equal growths share one rule.
//!
//! **Import.** A rule number on an outline corner becomes that point's rule; corners without
//! one become proportional points. Numbers on curve points become the curve's rule (a least
//! squares fit of its middle's growth); numbers on notches become a notch rule keeping the
//! growth's place along the boundary. Numbers on cutouts and internal lines are not needed:
//! those follow the outline.
use super::{
    Grading, NotchMode, NotchRule, Rule, SizeGroup, Target, apply,
    rul::{self, RuleTable},
};
use crate::garment::{
    GarmentTemplate, curves,
    dxf_aama::{self, Dialect, GradePoint, PatternFile, Piece, Units, template::PieceOptions},
    markings::{self, polyline_length},
    polygon::PolygonPattern,
};
use glam::DVec2;
use std::collections::BTreeMap;

/// A point whose growth differs from the proportional blend by more than this carries its
/// own rule, metres: half the 0.01 mm a metric table writes.
pub const TOLERANCE: f64 = 0.005e-3;
/// How near a rule number must sit to the point it grades when read, metres.
const MATCH_M: f64 = 0.05e-3;
/// How near a rule number must sit to a curve when read, metres: the importer fits curves
/// within 0.1 mm of their points, and the file rounds to 0.01 mm.
const CURVE_MATCH_M: f64 = 0.15e-3;

/// Material point to DXF point (+Y up).
fn out(p: DVec2) -> DVec2 {
    DVec2::new(p.x, -p.y)
}

/// The cubic of boundary `i`, or its straight segment as a cubic.
fn controls(p: &PolygonPattern, i: usize) -> [DVec2; 4] {
    let (a, b) = (p.points[i], p.points[(i + 1) % p.points.len()]);
    match p.curves.get(&p.edges[i]) {
        Some([c, d]) => [a, *c, *d, b],
        None => [a, a + (b - a) / 3., a + (b - a) * (2. / 3.), b],
    }
}

fn growths_differ(a: &BTreeMap<String, DVec2>, b: &BTreeMap<String, DVec2>) -> bool {
    a.keys().chain(b.keys()).any(|k| {
        let da = a.get(k).copied().unwrap_or(DVec2::ZERO);
        let db = b.get(k).copied().unwrap_or(DVec2::ZERO);
        da.distance(db) > 1e-6
    })
}

fn outline_grade_layer_priority(layer: u32) -> u8 {
    match layer {
        dxf_aama::layer::SEW => 0,
        dxf_aama::layer::BOUNDARY => 2,
        _ => 1,
    }
}

/// The parameter of `x`, a point on cubic `c`.
fn parameter(c: [DVec2; 4], x: DVec2) -> f64 {
    let mut t = (0..=64)
        .map(|k| k as f64 / 64.)
        .min_by(|a, b| {
            curves::cubic(c, *a)
                .distance_squared(x)
                .total_cmp(&curves::cubic(c, *b).distance_squared(x))
        })
        .unwrap_or(0.);
    for _ in 0..8 {
        let u = 1. - t;
        let d1 = (c[1] - c[0]) * (3. * u * u)
            + (c[2] - c[1]) * (6. * u * t)
            + (c[3] - c[2]) * (3. * t * t);
        let d2 = (c[2] - c[1] * 2. + c[0]) * (6. * u) + (c[3] - c[2] * 2. + c[1]) * (6. * t);
        let r = curves::cubic(c, t) - x;
        let f = r.dot(d1);
        let df = d1.dot(d1) + r.dot(d2);
        if df.abs() < 1e-30 {
            break;
        }
        t = (t - f / df).clamp(0., 1.);
    }
    t
}

/// One point of a written line, DXF frame: where it is and where it goes in each size.
#[derive(Clone, Debug)]
struct Mark {
    at: DVec2,
    growth: Vec<DVec2>,
    /// A grade point: it carries a rule whatever its growth.
    must: bool,
}

/// Which marks of a line carry a rule: the grade points, then every point a reader would
/// misplace by more than [`TOLERANCE`] when blending between the tagged points around it.
fn tag_line(marks: &[Mark], closed: bool) -> Vec<bool> {
    let n = marks.len();
    let mut tagged: Vec<bool> = marks.iter().map(|m| m.must).collect();
    if n == 0 {
        return tagged;
    }
    let sizes = marks[0].growth.len();
    let gap = |i: usize, j: usize| marks[i].at.distance(marks[j].at);
    for _ in 0..n {
        let mut more = vec![];
        for i in (0..n).filter(|i| !tagged[*i]) {
            let prediction: Vec<DVec2> = if !tagged.iter().any(|t| *t) {
                vec![DVec2::ZERO; sizes]
            } else {
                // The tagged points before and after along the line, with the distances.
                let walk = |forward: bool| {
                    let (mut k, mut d) = (i, 0.);
                    loop {
                        let next = if forward {
                            if k + 1 == n {
                                if !closed {
                                    return None;
                                }
                                0
                            } else {
                                k + 1
                            }
                        } else if k == 0 {
                            if !closed {
                                return None;
                            }
                            n - 1
                        } else {
                            k - 1
                        };
                        d += gap(k, next);
                        k = next;
                        if tagged[k] {
                            return Some((k, d));
                        }
                    }
                };
                match (walk(false), walk(true)) {
                    (Some((p, a)), Some((q, b))) => {
                        let t = if a + b > 0. { a / (a + b) } else { 0.5 };
                        (0..sizes)
                            .map(|s| marks[p].growth[s] * (1. - t) + marks[q].growth[s] * t)
                            .collect()
                    }
                    (Some((p, _)), None) => marks[p].growth.clone(),
                    (None, Some((q, _))) => marks[q].growth.clone(),
                    (None, None) => vec![DVec2::ZERO; sizes],
                }
            };
            let off = marks[i]
                .growth
                .iter()
                .zip(&prediction)
                .any(|(g, p)| g.distance(*p) > TOLERANCE);
            if off {
                more.push(i);
            }
        }
        if more.is_empty() {
            break;
        }
        for i in more {
            tagged[i] = true;
        }
    }
    tagged
}

/// Rules shared between equal growths, numbered from 1.
#[derive(Default)]
struct Numbering {
    rules: BTreeMap<i64, Vec<DVec2>>,
    by_growth: BTreeMap<Vec<(i64, i64)>, i64>,
}

impl Numbering {
    fn id(&mut self, growth: &[DVec2]) -> i64 {
        let key: Vec<(i64, i64)> = growth
            .iter()
            .map(|g| ((g.x * 1e7).round() as i64, (g.y * 1e7).round() as i64))
            .collect();
        if let Some(id) = self.by_growth.get(&key) {
            return *id;
        }
        let id = self.rules.len() as i64 + 1;
        self.by_growth.insert(key, id);
        self.rules.insert(id, growth.to_vec());
        id
    }
}

/// Pieces graded with rule numbers, and the rule table that grades them.
pub struct Export {
    pub pieces: Vec<Piece>,
    /// `None` when the garment is not graded, or shows only its base size.
    pub table: Option<RuleTable>,
}

/// Pieces for an apparel DXF in the base size, with grade rule numbers on their points and
/// the rule table that grows them into the group's shown sizes. Hidden sizes are left out.
/// The chosen pieces must be graded in one size group.
pub fn export(
    template: &GarmentTemplate,
    options: &PieceOptions,
    units: Units,
    dialect: Dialect,
) -> Result<Export, String> {
    let mut pieces = dxf_aama::template::pieces(template, options)?;
    let Some(grading) = &template.grading else {
        return Ok(Export {
            pieces,
            table: None,
        });
    };
    let panels: Vec<_> = template
        .panels
        .iter()
        .filter(|p| {
            options
                .panels
                .as_ref()
                .is_none_or(|ids| ids.contains(&p.id))
        })
        .collect();
    let mut group: Option<&SizeGroup> = None;
    for panel in &panels {
        let g = grading.group_of(&panel.id).ok_or("No size group")?;
        match group {
            Some(h) if h.id != g.id => {
                return Err(
                    "The pieces are graded in different size groups: export one group at a time"
                        .into(),
                );
            }
            _ => group = Some(g),
        }
    }
    let group = group.ok_or("There are no pieces to export")?;
    let sizes: Vec<_> = group.visible().collect();
    for piece in &mut pieces {
        piece.size = group.base_name().into();
    }
    if sizes.len() < 2 {
        return Ok(Export {
            pieces,
            table: None,
        });
    }
    // Every shown size: the whole garment, so cut lines and notches come out as written.
    let graded: Vec<Option<GarmentTemplate>> = sizes
        .iter()
        .map(|s| {
            if group.is_base(&s.id) {
                Ok(None)
            } else {
                apply::template_in_size(template, &group.id, &s.id).map(Some)
            }
        })
        .collect::<Result<_, String>>()?;
    let mut numbering = Numbering::default();
    for (panel, piece) in panels.iter().zip(&mut pieces) {
        let Some(base) = &panel.polygon else {
            continue;
        };
        // The panel and its piece in every shown size (the base for the base size).
        let mut polys = vec![];
        let mut fields = vec![];
        let mut grown = vec![];
        for (size, t) in sizes.iter().zip(&graded) {
            match t {
                None => {
                    polys.push(base.clone());
                    fields.push(apply::Field::default());
                    grown.push(piece.clone());
                }
                Some(t) => {
                    let p = t
                        .panels
                        .iter()
                        .find(|p| p.id == panel.id)
                        .ok_or("A graded panel is missing")?;
                    let g = apply::panel_in_size(template, &panel.id, &size.id)?
                        .ok_or("A graded panel lost its outline")?;
                    // The cut garment moves a panel that grows past zero over; growths are
                    // measured without that move.
                    let moved = p
                        .polygon
                        .as_ref()
                        .ok_or("A graded panel lost its outline")?;
                    let by = out(moved.points[0] - g.polygon.points[0]);
                    let mut piece = dxf_aama::template::piece(t, p, options)?;
                    shift_piece(&mut piece, -by);
                    polys.push(g.polygon);
                    fields.push(g.field);
                    grown.push(piece);
                }
            }
        }
        let n = base.points.len();
        // The sew line: every sample of the outline, its growth read on the same curve
        // parameter in each size.
        let mut sew = vec![];
        for i in 0..n {
            let samples = base.edge_points(i)?;
            let c = controls(base, i);
            for (k, x) in samples[..samples.len() - 1].iter().enumerate() {
                let t = if k == 0 { 0. } else { parameter(c, *x) };
                let growth = polys
                    .iter()
                    .map(|p| out(curves::cubic(controls(p, i), t)) - out(*x))
                    .collect();
                sew.push(Mark {
                    at: out(*x),
                    growth,
                    must: k == 0 && grading.is_grade_point(&panel.id, &base.edges[i]),
                });
            }
        }
        let mut points = vec![];
        let mut add = |marks: &[Mark], tags: &[bool], layer: u32, numbering: &mut Numbering| {
            for (m, tag) in marks.iter().zip(tags) {
                if *tag {
                    points.push(GradePoint {
                        at: m.at,
                        rule: numbering.id(&m.growth),
                        layer,
                    });
                }
            }
        };
        let sew_layer = if piece.sew.is_some() {
            dxf_aama::layer::SEW
        } else {
            dxf_aama::layer::BOUNDARY
        };
        let sew_tags = tag_line(&sew, true);
        add(&sew, &sew_tags, sew_layer, &mut numbering);
        // The cut line, when it is apart from the sew line: corners by their order in each
        // size, other points with the growth of the nearest sew-line point.
        if piece.sew.is_some() {
            let nearest = |x: DVec2| {
                sew.iter()
                    .min_by(|a, b| a.at.distance(x).total_cmp(&b.at.distance(x)))
                    .expect("an outline has points")
            };
            let corners = |p: &Piece| -> Vec<DVec2> {
                p.cut
                    .points
                    .iter()
                    .zip(&p.cut.turns)
                    .filter(|(_, t)| **t)
                    .map(|(p, _)| *p)
                    .collect()
            };
            let base_corners = corners(piece);
            let ordered = grown.iter().all(|g| corners(g).len() == base_corners.len());
            let mut k = 0;
            let cut: Vec<Mark> = piece
                .cut
                .points
                .iter()
                .zip(&piece.cut.turns)
                .map(|(x, turn)| {
                    let near = nearest(*x);
                    let growth = if *turn && ordered {
                        let g = grown.iter().map(|g| corners(g)[k] - *x).collect();
                        k += 1;
                        g
                    } else {
                        near.growth.clone()
                    };
                    Mark {
                        at: *x,
                        growth,
                        must: *turn && near.must,
                    }
                })
                .collect();
            let tags = tag_line(&cut, true);
            add(&cut, &tags, dxf_aama::layer::BOUNDARY, &mut numbering);
        }
        // Cutouts: every corner, by its order.
        for (h, ring) in piece.cutouts.iter().enumerate() {
            let marks: Vec<Mark> = ring
                .points
                .iter()
                .enumerate()
                .map(|(k, x)| Mark {
                    at: *x,
                    growth: grown
                        .iter()
                        .map(|g| {
                            g.cutouts
                                .get(h)
                                .and_then(|r| r.points.get(k))
                                .map_or(DVec2::ZERO, |p| *p - *x)
                        })
                        .collect(),
                    must: false,
                })
                .collect();
            let tags = tag_line(&marks, true);
            add(&marks, &tags, dxf_aama::layer::CUTOUTS, &mut numbering);
        }
        // Internal lines and cutout sew lines follow the outline's field.
        let follow = |x: DVec2| -> Vec<DVec2> {
            fields.iter().map(|f| out(f.displacement(out(x)))).collect()
        };
        for ring in &piece.cutout_sews {
            let marks: Vec<Mark> = ring
                .points
                .iter()
                .map(|x| Mark {
                    at: *x,
                    growth: follow(*x),
                    must: false,
                })
                .collect();
            let tags = tag_line(&marks, true);
            add(&marks, &tags, dxf_aama::layer::SEW, &mut numbering);
        }
        for line in &piece.internal {
            let marks: Vec<Mark> = line
                .points
                .iter()
                .map(|x| Mark {
                    at: *x,
                    growth: follow(*x),
                    must: false,
                })
                .collect();
            let tags = tag_line(&marks, line.closed);
            add(&marks, &tags, dxf_aama::layer::INTERNAL, &mut numbering);
        }
        // Notches that do not keep their share of the boundary.
        let rules = grading.panels.get(&panel.id);
        let mut k = 0;
        for (edge, list) in &base.notches {
            for notch in list {
                let graded_rule = rules.and_then(|r| r.notch(edge, notch.at)).is_some();
                if graded_rule && let Some(mark) = piece.notches.get(k) {
                    let growth: Vec<DVec2> = grown
                        .iter()
                        .map(|g| g.notches.get(k).map_or(DVec2::ZERO, |n| n.base - mark.base))
                        .collect();
                    points.push(GradePoint {
                        at: mark.base,
                        rule: numbering.id(&growth),
                        layer: dxf_aama::layer::NOTCHES,
                    });
                }
                k += 1;
            }
        }
        piece.grade_points = points;
        let (lo, hi) = piece.cut.points.iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        let (w, cy) = (hi.x - lo.x, (lo.y + hi.y) * 0.5);
        piece.grade_reference = Some([
            DVec2::new(lo.x + w * 0.25, cy),
            DVec2::new(lo.x + w * 0.75, cy),
        ]);
    }
    let (date, time) = dxf_aama::template::now_utc();
    let table = RuleTable {
        name: rul::table_name(&dxf_aama::template::file_stem(&template.name)),
        units,
        sizes: sizes.iter().map(|s| rul::size_word(&s.name)).collect(),
        sample: rul::size_word(group.base_name()),
        author: dxf_aama::template::author(),
        created: Some((date, time)),
        version: if dialect == Dialect::Astm {
            rul::ASTM_VERSION.into()
        } else {
            String::new()
        },
        rules: numbering.rules,
        notes: vec![],
    };
    for piece in &mut pieces {
        piece.size = table.sample.clone();
    }
    Ok(Export {
        pieces,
        table: Some(table),
    })
}

/// The point at arclength `distance` along a polyline, and the share of its length.
fn nearest_share(points: &[DVec2], x: DVec2) -> (f64, f64) {
    let total = polyline_length(points);
    let (mut best, mut at, mut walked) = (f64::INFINITY, 0., 0.);
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = a.distance(b);
        let t = if len > 0. {
            ((x - a).dot(b - a) / (len * len)).clamp(0., 1.)
        } else {
            0.
        };
        let d = (a + (b - a) * t).distance(x);
        if d < best {
            best = d;
            at = walked + t * len;
        }
        walked += len;
    }
    (best, if total > 0. { at / total } else { 0. })
}

/// Read grading for pieces just imported: `panels[k]` is the panel made from
/// `file.pieces[selected[k]]`. Sizes come from the table: an existing group with the same
/// sizes and base is reused, else a group is added. Returns notes for the import review.
pub fn attach(
    template: &mut GarmentTemplate,
    file: &PatternFile,
    selected: &[usize],
    panels: &[String],
    table: &RuleTable,
) -> Result<Vec<String>, String> {
    let mut notes = table.notes.clone();
    let names: Vec<String> = table.sizes.clone();
    let sample = names
        .iter()
        .position(|s| s == &table.sample)
        .ok_or("The sample size is not in the size list")?;
    let group_title = |fallback: &str, notes: &mut Vec<String>| -> String {
        let cleaned: String = table
            .name
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            return fallback.to_string();
        }
        if trimmed.chars().count() > super::MAX_NAME_LEN {
            let short: String = trimmed
                .chars()
                .take(super::MAX_NAME_LEN)
                .collect::<String>()
                .trim()
                .to_string();
            let short = if short.is_empty() {
                fallback.to_string()
            } else {
                short
            };
            notes.push(format!(
                "Rule table name '{}' was shortened to {} characters ('{}')",
                trimmed,
                super::MAX_NAME_LEN,
                short
            ));
            short
        } else {
            trimmed.to_string()
        }
    };
    let mut grading = match template.grading.take() {
        Some(g) => g,
        None => {
            let title = group_title("Sizes", &mut notes);
            let sizes: Vec<&str> = names.iter().map(String::as_str).collect();
            Grading::new(&title, &sizes, sample)?
        }
    };
    let same = |g: &SizeGroup| {
        g.sizes.len() == names.len()
            && g.sizes
                .iter()
                .zip(&names)
                .all(|(a, b)| rul::size_word(&a.name).eq_ignore_ascii_case(b))
            && g.rank(&g.base) == Some(sample)
    };
    let group_id = match grading.groups.iter().find(|g| same(g)) {
        Some(g) => g.id.clone(),
        None => {
            let sizes: Vec<&str> = names.iter().map(String::as_str).collect();
            let title = group_title("Imported sizes", &mut notes);
            grading.add_group(&title, &sizes, sample)?
        }
    };
    let group = grading.group(&group_id).expect("just made").clone();
    let size_ids: Vec<String> = group.sizes.iter().map(|s| s.id.clone()).collect();
    let mut missing = std::collections::BTreeSet::new();
    for (&index, panel_id) in selected.iter().zip(panels) {
        let piece = file.pieces.get(index).ok_or("Stale piece selection")?;
        let mut poly = template
            .panels
            .iter()
            .find(|p| &p.id == panel_id)
            .and_then(|p| p.polygon.clone())
            .ok_or("An imported panel has no outline")?;
        let panel_has_seams = template
            .seams
            .iter()
            .any(|s| s.references().any(|r| r.panel == *panel_id));
        grading.assign(std::slice::from_ref(panel_id), &group_id)?;
        if piece.grade_points.is_empty() {
            continue;
        }
        let sew = piece.sew_line();
        let (lo, hi) = sew.points.iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        let to_material = |p: DVec2| DVec2::new(p.x - lo.x, hi.y - p.y);
        let angle = piece
            .grade_reference
            .map_or(0., |[a, b]| (b - a).y.atan2((b - a).x));
        let (sin, cos) = angle.sin_cos();
        // A rule's growths in material frame, by size id.
        let growths = |rule: i64, missing: &mut std::collections::BTreeSet<i64>| {
            let Some(list) = table.rules.get(&rule) else {
                missing.insert(rule);
                return None;
            };
            Some(
                list.iter()
                    .zip(&size_ids)
                    .map(|(g, id)| {
                        let d = DVec2::new(g.x * cos - g.y * sin, g.x * sin + g.y * cos);
                        (id.clone(), DVec2::new(d.x, -d.y))
                    })
                    .collect::<BTreeMap<String, DVec2>>(),
            )
        };
        let n = poly.points.len();
        let edge_samples: Vec<Vec<DVec2>> = (0..n)
            .map(|i| poly.edge_points(i))
            .collect::<Result<_, _>>()?;
        let mut raw_ring: Vec<DVec2> = sew.points.iter().map(|p| to_material(*p)).collect();
        let mut raw_turns: Vec<bool> = sew.turns.clone();
        if crate::garment::domain::area(&raw_ring) <= 0. {
            raw_ring.reverse();
            raw_turns.reverse();
        }
        let raw_len = raw_ring.len();
        let cut_outer: Vec<DVec2> = piece.cut.points.iter().map(|p| to_material(*p)).collect();
        let mut poly_raw_idx = map_polygon_to_raw_ring(&poly.points, &raw_ring);
        let mut raw_tagged: BTreeMap<usize, BTreeMap<String, DVec2>> = BTreeMap::new();
        let mut corners: BTreeMap<usize, BTreeMap<String, DVec2>> = BTreeMap::new();
        let mut on_cut: Vec<(DVec2, bool, BTreeMap<String, DVec2>)> = vec![];
        type CurvePoint = (f64, DVec2, BTreeMap<String, DVec2>);
        let mut on_curves: BTreeMap<usize, Vec<CurvePoint>> = BTreeMap::new();
        let mut sew_layer_points: Vec<(DVec2, BTreeMap<String, DVec2>)> = vec![];
        let mut layer1_sew_conflicts: Vec<DVec2> = vec![];
        let mut has_non_layer1_outline_grade = false;
        let mut notch_points = vec![];
        let mut unused = 0;
        let mut grade_order: Vec<usize> = (0..piece.grade_points.len()).collect();
        grade_order.sort_by_key(|&k| outline_grade_layer_priority(piece.grade_points[k].layer));
        for k in grade_order {
            let gp = &piece.grade_points[k];
            let at = to_material(gp.at);
            if gp.is_notch() {
                notch_points.push((at, gp.rule));
                continue;
            }
            let Some(growth) = growths(gp.rule, &mut missing) else {
                continue;
            };
            // Internal lines (8) and cutouts (11) follow the outline via MVC; their own
            // rule numbers are not needed and must not overwrite an outline corner rule.
            if matches!(
                gp.layer,
                dxf_aama::layer::INTERNAL | dxf_aama::layer::CUTOUTS
            ) {
                unused += 1;
                continue;
            }
            let on_sew_line = raw_len > 0 && ring_distance(&raw_ring, at) <= MATCH_M;
            if gp.layer == dxf_aama::layer::SEW
                && on_sew_line
                && !sew_layer_points
                    .iter()
                    .any(|(p, _)| p.distance(at) <= MATCH_M)
            {
                sew_layer_points.push((at, growth.clone()));
            }
            // A layer-1 grade point lying on the sew line (`<= MATCH_M`) counts as an outline
            // grade point just like layer 14; if layer 14 also defines a rule at the same
            // position, layer 14 wins (emitting a note if the two rules differ).
            if gp.layer == dxf_aama::layer::BOUNDARY
                && on_sew_line
                && let Some((_, sew_growth)) = sew_layer_points
                    .iter()
                    .find(|(p, _)| p.distance(at) <= MATCH_M)
            {
                if growths_differ(sew_growth, &growth)
                    && !layer1_sew_conflicts
                        .iter()
                        .any(|p| p.distance(at) <= MATCH_M)
                {
                    layer1_sew_conflicts.push(at);
                }
                continue;
            }
            // Non-turn curve samples whose rule has zero growth in every size are not active
            // grade points (some CADs tag every curve sample with a zero rule): skip them so
            // they neither pin piecewise-cubic fit splits to zero nor warp curve rules.
            let moves = growth.values().any(|g| g.length_squared() > 1e-18);
            let on_turn = sew
                .points
                .iter()
                .zip(&sew.turns)
                .any(|(p, t)| *t && to_material(*p).distance(at) <= MATCH_M);
            let on_cut_turn = piece.sew.is_some()
                && piece
                    .cut
                    .points
                    .iter()
                    .zip(&piece.cut.turns)
                    .any(|(p, t)| *t && p.distance(gp.at) <= MATCH_M);
            if !moves && !on_turn && !on_cut_turn {
                continue;
            }
            // When the piece has a separate sew line (14), only layer-1 points that lie OFF
            // the sew line (`!on_sew_line`) AND ON the outer cut ring (`<= MATCH_M`) go to
            // `on_cut` for bounded cut-only projection; layer-1 points off both rings (e.g.,
            // an inner cutout drawn on layer 1) are ignored as unused.
            if piece.sew.is_some() && gp.layer == dxf_aama::layer::BOUNDARY && !on_sew_line {
                if ring_distance(&piece.cut.points, gp.at) <= MATCH_M {
                    let is_cut_corner =
                        dxf_aama::template::is_ring_corner(&piece.cut, gp.at, MATCH_M);
                    on_cut.push((at, is_cut_corner, growth));
                } else {
                    unused += 1;
                }
                continue;
            }
            let is_non_layer1 = gp.layer != dxf_aama::layer::BOUNDARY;
            if let Some((r, d)) = raw_ring
                .iter()
                .enumerate()
                .map(|(r, p)| (r, p.distance(at)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                && d <= MATCH_M
            {
                if is_non_layer1 {
                    has_non_layer1_outline_grade = true;
                }
                raw_tagged.entry(r).or_insert_with(|| growth.clone());
            }
            if let Some(i) = (0..n).find(|i| poly.points[*i].distance(at) <= MATCH_M) {
                if is_non_layer1 {
                    has_non_layer1_outline_grade = true;
                }
                // Keep the higher-priority layer (14 > other > 1) if the same corner repeats
                // its rule on multiple layers.
                corners.entry(i).or_insert(growth);
                continue;
            }
            let on_edge = (0..n)
                .map(|i| (i, nearest_share(&edge_samples[i], at).0))
                .filter(|(i, d)| {
                    let curved = poly.curves.contains_key(&poly.edges[*i]);
                    *d <= if curved { CURVE_MATCH_M } else { MATCH_M }
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            match on_edge {
                Some((i, _)) if poly.curves.contains_key(&poly.edges[i]) => {
                    if is_non_layer1 {
                        has_non_layer1_outline_grade = true;
                    }
                    if let Some((r, d)) = raw_ring
                        .iter()
                        .enumerate()
                        .map(|(r, p)| (r, p.distance(at)))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        && d <= CURVE_MATCH_M
                    {
                        raw_tagged.entry(r).or_insert_with(|| growth.clone());
                    }
                    let t = parameter(controls(&poly, i), at);
                    let list = on_curves.entry(i).or_default();
                    if !list.iter().any(|(_, prev, _)| prev.distance(at) <= 1e-6) {
                        list.push((t, at, growth));
                    }
                }
                Some(_) => {
                    if is_non_layer1 {
                        has_non_layer1_outline_grade = true;
                    }
                    unused += 1;
                }
                None if piece.sew.is_some()
                    && !on_sew_line
                    && ring_distance(&piece.cut.points, gp.at) <= MATCH_M =>
                {
                    let is_cut_corner =
                        dxf_aama::template::is_ring_corner(&piece.cut, gp.at, MATCH_M);
                    on_cut.push((at, is_cut_corner, growth));
                }
                None => unused += 1,
            }
        }
        if !layer1_sew_conflicts.is_empty() {
            notes.push(format!(
                "{}: {} outline grade point(s) had different rules on layers 1 and 14; used layer 14",
                piece.name,
                layer1_sew_conflicts.len()
            ));
        }
        // Corners/curve points graded only on an offset cut line project onto the nearest sew
        // vertex only within `cut_projection_limit` (mitered local seam allowance + 2 mm).
        // Cut-line corners are processed first and prefer original sew turn corners so a
        // concave cut corner maps to its sew corner rather than a closer curve sample.
        if !has_non_layer1_outline_grade && !on_cut.is_empty() {
            on_cut.sort_by_key(|(_, is_corner, _)| !*is_corner);
            let poly_is_turn: Vec<bool> = (0..n)
                .map(|i| poly_raw_idx.as_ref().is_none_or(|idx| raw_turns[idx[i]]))
                .collect();
            let mut projected_any = false;
            for (at, is_cut_corner, growth) in &on_cut {
                let mut matched = false;
                let find_poly_corner = |only_turns: bool| -> Option<usize> {
                    (0..n)
                        .filter(|&i| !only_turns || poly_is_turn[i])
                        .map(|i| {
                            let limit = poly_raw_idx
                                .as_ref()
                                .map(|idx| {
                                    dxf_aama::template::cut_projection_limit(
                                        &raw_ring, idx[i], &cut_outer,
                                    )
                                })
                                .unwrap_or_else(|| {
                                    let prev = (i + n - 1) % n;
                                    poly.allowance_of(&poly.edges[prev])
                                        .max(poly.allowance_of(&poly.edges[i]))
                                        * 8.0
                                        + dxf_aama::template::CUT_PROJECTION_TOL_M
                                });
                            (i, poly.points[i].distance(*at), limit)
                        })
                        .filter(|&(_, d, limit)| d <= limit)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(i, _, _)| i)
                };
                let corner_i = if *is_cut_corner {
                    find_poly_corner(true).or_else(|| find_poly_corner(false))
                } else {
                    find_poly_corner(false)
                };
                if let Some(i) = corner_i {
                    corners.entry(i).or_insert_with(|| growth.clone());
                    matched = true;
                }
                if raw_len > 0
                    && let Some(r) = dxf_aama::template::project_cut_point_to_sew(
                        &raw_ring,
                        &raw_turns,
                        &cut_outer,
                        *at,
                        *is_cut_corner,
                    )
                {
                    raw_tagged.entry(r).or_insert_with(|| growth.clone());
                    matched = true;
                }
                if matched {
                    projected_any = true;
                } else {
                    unused += 1;
                }
            }
            if projected_any {
                notes.push(format!(
                    "{}: grade rules read from the cut line's corners",
                    piece.name
                ));
            }
        }
        // Compute the CAD arc-length-interpolated growth field on every vertex of the raw
        // sew outline (linear interpolation by arc length between neighbouring tagged raw
        // vertices, matching `tag_line` and `apply::point_deltas`).
        let raw_growth: Vec<BTreeMap<String, DVec2>> = if !raw_tagged.is_empty() && raw_len >= 3 {
            let seg_len: Vec<f64> = (0..raw_len)
                .map(|r| raw_ring[r].distance(raw_ring[(r + 1) % raw_len]))
                .collect();
            (0..raw_len)
                .map(|r| {
                    if let Some(g) = raw_tagged.get(&r) {
                        return g.clone();
                    }
                    let (mut p, mut back) = (r, 0.);
                    loop {
                        p = (p + raw_len - 1) % raw_len;
                        back += seg_len[p];
                        if raw_tagged.contains_key(&p) {
                            break;
                        }
                    }
                    let (mut q, mut ahead) = (r, 0.);
                    loop {
                        ahead += seg_len[q];
                        q = (q + 1) % raw_len;
                        if raw_tagged.contains_key(&q) {
                            break;
                        }
                    }
                    let t = if back + ahead > 0. {
                        back / (back + ahead)
                    } else {
                        0.5
                    };
                    let gp = &raw_tagged[&p];
                    let gq = &raw_tagged[&q];
                    size_ids
                        .iter()
                        .map(|id| {
                            let a = gp.get(id).copied().unwrap_or(DVec2::ZERO);
                            let b = gq.get(id).copied().unwrap_or(DVec2::ZERO);
                            (id.clone(), a * (1. - t) + b * t)
                        })
                        .collect()
                })
                .collect()
        } else {
            vec![]
        };
        for (i, edge) in poly.edges.iter().enumerate().take(n) {
            match corners.get(&i) {
                Some(deltas) => {
                    let deltas = deltas
                        .iter()
                        .filter(|(_, d)| **d != DVec2::ZERO)
                        .map(|(k, v)| (k.clone(), *v))
                        .collect();
                    grading.set_rule(
                        &Target::Point {
                            panel: panel_id.clone(),
                            edge: edge.clone(),
                        },
                        Rule { deltas, step: None },
                    )?;
                }
                None if !corners.is_empty() => grading.set_grade_point(panel_id, edge, false),
                None => {}
            }
        }
        // When an interior moving grade point was not split during import (e.g. `prepare`
        // called without a rule table), intermediate piecewise-cubic split vertices between
        // two corners would otherwise interpolate past it. Give any non-corner vertex whose
        // CAD arc-length growth differs from proportional interpolation its CAD growth.
        if let Some(raw_idx) = &poly_raw_idx
            && !raw_growth.is_empty()
            && !corners.is_empty()
        {
            let prop_by_size: BTreeMap<String, Vec<DVec2>> = size_ids
                .iter()
                .filter(|id| !group.is_base(id))
                .map(|id| {
                    Ok((
                        id.clone(),
                        apply::point_deltas(&poly, grading.panels.get(panel_id), &group, id)?,
                    ))
                })
                .collect::<Result<_, String>>()?;
            for (i, edge) in poly.edges.iter().enumerate().take(n) {
                if corners.contains_key(&i) {
                    continue;
                }
                let r = raw_idx[i];
                let differs = prop_by_size.iter().any(|(id, prop)| {
                    let cad = raw_growth[r].get(id).copied().unwrap_or(DVec2::ZERO);
                    cad.distance(prop[i]) > TOLERANCE
                });
                if differs {
                    let deltas = raw_growth[r]
                        .iter()
                        .filter(|(id, d)| !group.is_base(id) && **d != DVec2::ZERO)
                        .map(|(k, v)| (k.clone(), *v))
                        .collect();
                    grading.set_rule(
                        &Target::Point {
                            panel: panel_id.clone(),
                            edge: edge.clone(),
                        },
                        Rule { deltas, step: None },
                    )?;
                }
            }
        }
        // Adaptive de Casteljau refinement of curved edges whose graded residual against the
        // CAD arc-length-interpolated raw outline still exceeds tolerance after fitting a
        // symmetric `Target::Curve` bump (e.g., an unsplit interior moving grade point when
        // `prepare` was called without a rule table, or an asymmetric cubic whose
        // antisymmetric parameterization residual exceeds tolerance). Base-size geometry,
        // seam allowances and notch positions/keepouts are preserved verbatim.
        const CURVE_GRADE_SPLIT_TOL_M: f64 = 0.15e-3;
        const DENSE_CURVE_GRADE_SPLIT_TOL_M: f64 = 0.40e-3;
        const MAX_CURVE_SPLITS: usize = 16;
        let mut poly_modified = false;
        if !panel_has_seams
            && !raw_growth.is_empty()
            && !corners.is_empty()
            && let Some(raw_idx) = poly_raw_idx.as_mut()
        {
            for _ in 0..MAX_CURVE_SPLITS {
                let cur_n = poly.points.len();
                let ends_by_size: BTreeMap<String, Vec<DVec2>> = size_ids
                    .iter()
                    .filter(|id| !group.is_base(id))
                    .map(|id| {
                        Ok((
                            id.clone(),
                            apply::point_deltas(&poly, grading.panels.get(panel_id), &group, id)?,
                        ))
                    })
                    .collect::<Result<_, String>>()?;
                let mut worst_split: Option<(f64, usize, usize, f64)> = None;
                for i in 0..cur_n {
                    if !poly.curves.contains_key(&poly.edges[i]) {
                        continue;
                    }
                    let j = (i + 1) % cur_n;
                    let c = controls(&poly, i);
                    let mut raw_samples: Vec<(usize, f64, DVec2)> = vec![];
                    let mut r = (raw_idx[i] + 1) % raw_len;
                    while r != raw_idx[j] {
                        let t = parameter(c, raw_ring[r]);
                        raw_samples.push((r, t, curves::cubic(c, t)));
                        r = (r + 1) % raw_len;
                    }
                    if raw_samples.is_empty() {
                        continue;
                    }
                    let mut edge_worst_err = 0.0_f64;
                    let mut edge_worst_k = 0usize;
                    for (size, ends) in &ends_by_size {
                        let sz_samples: Vec<(f64, DVec2, DVec2)> = raw_samples
                            .iter()
                            .map(|&(r, t, base_at)| {
                                let g = raw_growth[r].get(size).copied().unwrap_or(DVec2::ZERO);
                                (t, base_at, g)
                            })
                            .collect();
                        let (_, err, k) = fit_curve_bump(c, ends[i], ends[j], &sz_samples);
                        if err > edge_worst_err {
                            edge_worst_err = err;
                            edge_worst_k = k;
                        }
                    }
                    let tagged_interior: Vec<usize> = raw_samples
                        .iter()
                        .enumerate()
                        .filter(|&(_, &(r, _, _))| raw_tagged.contains_key(&r))
                        .map(|(k, _)| k)
                        .collect();
                    let dense_curve_tags = !tagged_interior.is_empty()
                        && tagged_interior.len() * 3 >= raw_samples.len();
                    let tol = if dense_curve_tags {
                        DENSE_CURVE_GRADE_SPLIT_TOL_M
                    } else {
                        CURVE_GRADE_SPLIT_TOL_M
                    };
                    if edge_worst_err <= tol {
                        continue;
                    }
                    // Prefer splitting at an interior tagged raw vertex on this edge when
                    // one exists (e.g., unsplit moving grade point from `prepare()` without
                    // rules), else at the sample of largest residual; shift away from any
                    // notch keepout on this edge so notches stay untouched.
                    let preferred_k = if !tagged_interior.is_empty() && !dense_curve_tags {
                        tagged_interior
                            .into_iter()
                            .min_by_key(|&k| k.abs_diff(edge_worst_k))
                            .unwrap_or(edge_worst_k)
                    } else {
                        edge_worst_k
                    };
                    let clear_k = (0..raw_samples.len())
                        .filter(|&k| {
                            let t = raw_samples[k].1;
                            (0.02..=0.98).contains(&t) && cubic_split_is_clear(&poly, i, t)
                        })
                        .min_by_key(|&k| k.abs_diff(preferred_k));
                    let Some(chosen_k) = clear_k else {
                        continue;
                    };
                    let (r_split, t_split, _) = raw_samples[chosen_k];
                    if worst_split.is_none_or(|(best, _, _, _)| edge_worst_err > best) {
                        worst_split = Some((edge_worst_err, i, r_split, t_split));
                    }
                }
                let Some((_, edge_i, r_split, t_split)) = worst_split else {
                    break;
                };
                let Some(new_edge) = split_cubic_edge(&mut poly, edge_i, t_split) else {
                    break;
                };
                poly_modified = true;
                raw_idx.insert(edge_i + 1, r_split);
                // Shift `corners` indices after `edge_i` and record the new split vertex's
                // exact CAD growth rule (or proportional if it already matches).
                corners = corners
                    .into_iter()
                    .map(|(idx, g)| (if idx > edge_i { idx + 1 } else { idx }, g))
                    .collect();
                let deltas: BTreeMap<String, DVec2> = raw_growth[r_split]
                    .iter()
                    .filter(|(id, d)| !group.is_base(id) && **d != DVec2::ZERO)
                    .map(|(k, v)| (k.clone(), *v))
                    .collect();
                if raw_tagged.contains_key(&r_split) {
                    corners.insert(edge_i + 1, raw_growth[r_split].clone());
                    grading.set_rule(
                        &Target::Point {
                            panel: panel_id.clone(),
                            edge: new_edge,
                        },
                        Rule { deltas, step: None },
                    )?;
                } else {
                    grading.set_grade_point(panel_id, &new_edge, false);
                    let differs = size_ids.iter().filter(|id| !group.is_base(id)).try_fold(
                        false,
                        |acc, id| -> Result<bool, String> {
                            if acc {
                                return Ok(true);
                            }
                            let prop = apply::point_deltas(
                                &poly,
                                grading.panels.get(panel_id),
                                &group,
                                id,
                            )?;
                            let cad = raw_growth[r_split].get(id).copied().unwrap_or(DVec2::ZERO);
                            Ok(cad.distance(prop[edge_i + 1]) > TOLERANCE)
                        },
                    )?;
                    if differs {
                        grading.set_rule(
                            &Target::Point {
                                panel: panel_id.clone(),
                                edge: new_edge,
                            },
                            Rule { deltas, step: None },
                        )?;
                    }
                }
            }
        }
        if poly_modified && let Some(panel) = template.panels.iter_mut().find(|p| &p.id == panel_id)
        {
            panel.polygon = Some(poly.clone());
        }
        let n = poly.points.len();
        // Curve rules: the middle's growth that puts each curved boundary nearest its
        // CAD-graded raw samples. A cubic grows by `(1-t)·start + t·end + 4t(1-t)·middle`;
        // fitting against the arc-length-interpolated CAD growth field along every curved
        // edge reproduces both explicit curve rules and the CAD's arc-length grading even
        // when a refitted cubic has non-uniform Bézier parameterization (`u(t) != t`).
        let ends_by_size: BTreeMap<String, Vec<DVec2>> = size_ids
            .iter()
            .filter(|id| !group.is_base(id))
            .map(|id| {
                Ok((
                    id.clone(),
                    apply::point_deltas(&poly, grading.panels.get(panel_id), &group, id)?,
                ))
            })
            .collect::<Result<_, String>>()?;
        for i in 0..n {
            let edge = &poly.edges[i];
            if !poly.curves.contains_key(edge) {
                continue;
            }
            let j = (i + 1) % n;
            let c = controls(&poly, i);
            let mut samples: Vec<CurvePoint> = vec![];
            if let Some(raw_idx) = &poly_raw_idx
                && !raw_growth.is_empty()
            {
                let mut r = (raw_idx[i] + 1) % raw_len;
                while r != raw_idx[j] {
                    let t = parameter(c, raw_ring[r]);
                    let base_at = curves::cubic(c, t);
                    samples.push((t, base_at, raw_growth[r].clone()));
                    r = (r + 1) % raw_len;
                }
            }
            if !poly_modified && let Some(explicit) = on_curves.get(&i) {
                for (t, at, growth) in explicit {
                    if !samples
                        .iter()
                        .any(|(_, prev, _)| prev.distance(*at) <= 1e-6)
                    {
                        samples.push((*t, curves::cubic(c, *t), growth.clone()));
                    }
                }
            }
            if samples.len() < 5 && !corners.is_empty() {
                // Coarse curved span: synthesize arc-length-interpolated samples along `c`
                // so asymmetric Bézier handles still follow arc-length grading.
                const ARC_STEPS: usize = 16;
                let pts: Vec<DVec2> = (0..=ARC_STEPS)
                    .map(|k| curves::cubic(c, k as f64 / ARC_STEPS as f64))
                    .collect();
                let mut cum = Vec::with_capacity(ARC_STEPS + 1);
                cum.push(0.);
                for w in pts.windows(2) {
                    cum.push(cum.last().unwrap() + w[0].distance(w[1]));
                }
                let total = cum.last().copied().unwrap_or(0.);
                if total > 1e-9 {
                    for k in 1..ARC_STEPS {
                        let t = k as f64 / ARC_STEPS as f64;
                        let u = cum[k] / total;
                        let growth: BTreeMap<String, DVec2> = ends_by_size
                            .iter()
                            .map(|(id, ends)| (id.clone(), ends[i] * (1. - u) + ends[j] * u))
                            .collect();
                        samples.push((t, pts[k], growth));
                    }
                }
            }
            if samples.is_empty() {
                continue;
            }
            let mut deltas = BTreeMap::new();
            for (size, ends) in &ends_by_size {
                let sz_samples: Vec<(f64, DVec2, DVec2)> = samples
                    .iter()
                    .map(|(t, at, growth)| {
                        (*t, *at, growth.get(size).copied().unwrap_or(DVec2::ZERO))
                    })
                    .collect();
                let (delta, _, _) = fit_curve_bump(c, ends[i], ends[j], &sz_samples);
                if delta.length() > TOLERANCE {
                    deltas.insert(size.clone(), delta);
                }
            }
            if !deltas.is_empty() {
                grading.set_rule(
                    &Target::Curve {
                        panel: panel_id.clone(),
                        edge: edge.clone(),
                    },
                    Rule { deltas, step: None },
                )?;
            }
        }
        // Notch rules: where the growth puts the notch along its boundary in each size.
        for (at, rule) in notch_points {
            let Some(growth) = growths(rule, &mut missing) else {
                continue;
            };
            let found = poly.notches.iter().find_map(|(edge, list)| {
                let boundary = poly.closed_boundary(edge)?;
                let width = poly.allowance_of(edge);
                list.iter().find_map(|notch| {
                    let p = curves::arclength_point(&boundary, notch.at);
                    let (_, dir) = direction_at(&boundary, notch.at);
                    let outward = DVec2::new(dir.y, -dir.x);
                    ((p + outward * width).distance(at) <= width + 0.5e-3)
                        .then(|| (edge.clone(), notch.at, boundary.clone()))
                })
            });
            let Some((edge, base_at, boundary)) = found else {
                unused += 1;
                continue;
            };
            let base_len = polyline_length(&boundary);
            let base_point = curves::arclength_point(&boundary, base_at);
            let mut deltas = BTreeMap::new();
            for size in &size_ids {
                if group.is_base(size) {
                    continue;
                }
                let graded =
                    apply::grade_polygon(&poly, grading.panels.get(panel_id), &group, size)?;
                let Some(grown) = graded.polygon.closed_boundary(&edge) else {
                    continue;
                };
                let target = base_point + growth.get(size).copied().unwrap_or(DVec2::ZERO);
                let (_, share) = nearest_share(&grown, target);
                let extra = share * polyline_length(&grown) - base_at * base_len;
                if extra.abs() > TOLERANCE {
                    deltas.insert(size.clone(), extra);
                }
            }
            grading.set_notch_rule(
                panel_id,
                NotchRule {
                    edge,
                    at: base_at,
                    mode: NotchMode::FromStart,
                    deltas,
                },
            )?;
        }
        if unused > 0 {
            notes.push(format!(
                "{}: {unused} grade rule number(s) on internal lines, cutouts or straight boundaries were not needed",
                piece.name
            ));
        }
    }
    if !missing.is_empty() {
        let list: Vec<String> = missing.iter().map(i64::to_string).collect();
        notes.push(format!(
            "Rules {} are not in the rule table: those points do not grow",
            list.join(", ")
        ));
    }
    grading.validate()?;
    template.grading = Some(grading);
    Ok(notes)
}

/// The unit direction of a polyline at `share` of its length.
fn direction_at(points: &[DVec2], share: f64) -> (DVec2, DVec2) {
    let total = polyline_length(points);
    let mut left = total * share;
    for pair in points.windows(2) {
        let len = pair[0].distance(pair[1]);
        if len <= 1e-12 {
            continue;
        }
        if left <= len {
            let d = (pair[1] - pair[0]) / len;
            return (pair[0] + d * left, d);
        }
        left -= len;
    }
    (points[points.len() - 1], DVec2::X)
}

/// Fit the symmetric middle-curve growth (`Target::Curve` bump) for one curved boundary in
/// one size against `(t_base, base_at, growth)` target samples by Gauss-Newton on geometric
/// distance. Returns `(delta, worst_residual_m, worst_sample_index)`.
fn fit_curve_bump(
    c: [DVec2; 4],
    end_i: DVec2,
    end_j: DVec2,
    samples: &[(f64, DVec2, DVec2)],
) -> (DVec2, f64, usize) {
    let grown = |delta: DVec2| {
        let bump = delta * (4. / 3.);
        [
            c[0] + end_i,
            c[1] + end_i * (2. / 3.) + end_j * (1. / 3.) + bump,
            c[2] + end_i * (1. / 3.) + end_j * (2. / 3.) + bump,
            c[3] + end_j,
        ]
    };
    let mut delta = DVec2::ZERO;
    for round in 0..8 {
        let curve = grown(delta);
        let (mut num, mut den) = (DVec2::ZERO, 0.);
        for &(t0, at, growth) in samples {
            let x = at + growth;
            let t = if round == 0 { t0 } else { parameter(curve, x) };
            let w = 4. * t * (1. - t);
            num += (x - curves::cubic(curve, t)) * w;
            den += w * w;
        }
        if den <= 0. {
            break;
        }
        let step = num / den;
        delta += step;
        if step.length() < 1e-9 {
            break;
        }
    }
    let curve = grown(delta);
    let (mut worst_err, mut worst_k) = (0.0_f64, 0usize);
    for (k, &(_, at, growth)) in samples.iter().enumerate() {
        let x = at + growth;
        let t = parameter(curve, x);
        let err = x.distance(curves::cubic(curve, t));
        if err > worst_err {
            worst_err = err;
            worst_k = k;
        }
    }
    (delta, worst_err, worst_k)
}

/// Whether splitting curved boundary `edge_idx` at Bézier parameter `t` leaves both halves
/// non-degenerate and outside every notch's end clearance on that edge.
fn cubic_split_is_clear(poly: &PolygonPattern, edge_idx: usize, t: f64) -> bool {
    let n = poly.points.len();
    if edge_idx >= n || !(0.01..=0.99).contains(&t) {
        return false;
    }
    let edge_name = &poly.edges[edge_idx];
    let Some(&[c1, c2]) = poly.curves.get(edge_name) else {
        return false;
    };
    let p0 = poly.points[edge_idx];
    let p3 = poly.points[(edge_idx + 1) % n];
    let p01 = p0.lerp(c1, t);
    let p12 = c1.lerp(c2, t);
    let p23 = c2.lerp(p3, t);
    let p012 = p01.lerp(p12, t);
    let p123 = p12.lerp(p23, t);
    let mid = p012.lerp(p123, t);
    let Some(len_left) = curves::flatten([p0, p01, p012, mid], curves::FLATNESS_M)
        .ok()
        .map(|f| polyline_length(&f))
    else {
        return false;
    };
    let Some(len_right) = curves::flatten([mid, p123, p23, p3], curves::FLATNESS_M)
        .ok()
        .map(|f| polyline_length(&f))
    else {
        return false;
    };
    let len_total = len_left + len_right;
    if len_left < 1e-4 || len_right < 1e-4 || len_total <= 0. {
        return false;
    }
    if let Some(notches) = poly.notches.get(edge_name) {
        for notch in notches {
            let s = notch.at * len_total;
            if (s - len_left).abs() < markings::end_clearance(notch) + 0.0005 {
                return false;
            }
        }
    }
    true
}

/// Split curved boundary `edge_idx` of `poly` at Bézier parameter `t` via exact de Casteljau
/// subdivision, preserving base-size geometry, seam allowances, and notch positions/keepouts.
/// Returns the new second-half edge name, or `None` if splitting would violate notch keepouts.
fn split_cubic_edge(poly: &mut PolygonPattern, edge_idx: usize, t: f64) -> Option<String> {
    let n = poly.points.len();
    if edge_idx >= n || !(0.01..=0.99).contains(&t) {
        return None;
    }
    let edge_name = poly.edges[edge_idx].clone();
    let [c1, c2] = *poly.curves.get(&edge_name)?;
    let p0 = poly.points[edge_idx];
    let p3 = poly.points[(edge_idx + 1) % n];
    let p01 = p0.lerp(c1, t);
    let p12 = c1.lerp(c2, t);
    let p23 = c2.lerp(p3, t);
    let p012 = p01.lerp(p12, t);
    let p123 = p12.lerp(p23, t);
    let mid = p012.lerp(p123, t);
    let left = [p0, p01, p012, mid];
    let right = [mid, p123, p23, p3];
    let len_left = curves::flatten(left, curves::FLATNESS_M)
        .ok()
        .map(|f| polyline_length(&f))?;
    let len_right = curves::flatten(right, curves::FLATNESS_M)
        .ok()
        .map(|f| polyline_length(&f))?;
    let len_total = len_left + len_right;
    if len_left < 1e-4 || len_right < 1e-4 || len_total <= 0. {
        return None;
    }
    // Never place a split inside a notch's end clearance.
    if let Some(notches) = poly.notches.get(&edge_name) {
        for notch in notches {
            let s = notch.at * len_total;
            if (s - len_left).abs() < markings::end_clearance(notch) + 0.0005 {
                return None;
            }
        }
    }
    let mut serial = poly.edges.len() + 1;
    let new_edge = loop {
        let candidate = format!("edge_{serial}");
        if !poly.edges.contains(&candidate) {
            break candidate;
        }
        serial += 1;
    };
    poly.points.insert(edge_idx + 1, mid);
    poly.edges.insert(edge_idx + 1, new_edge.clone());
    poly.curves.insert(edge_name.clone(), [p01, p012]);
    poly.curves.insert(new_edge.clone(), [p123, p23]);
    if let Some(&width) = poly.seam_allowances.get(&edge_name) {
        poly.seam_allowances.insert(new_edge.clone(), width);
    }
    if let Some(notches) = poly.notches.remove(&edge_name) {
        let mut left_notches = vec![];
        let mut right_notches = vec![];
        for mut notch in notches {
            let s = notch.at * len_total;
            if s < len_left {
                notch.at = s / len_left;
                left_notches.push(notch);
            } else {
                notch.at = (s - len_left) / len_right;
                right_notches.push(notch);
            }
        }
        if !left_notches.is_empty() {
            poly.notches.insert(edge_name, left_notches);
        }
        if !right_notches.is_empty() {
            poly.notches.insert(new_edge.clone(), right_notches);
        }
    }
    Some(new_edge)
}

/// Map each polygon vertex to its corresponding vertex on the CCW raw sew ring in strict
/// cyclic order, returning `None` if the polygon vertices do not partition `raw_ring`.
fn map_polygon_to_raw_ring(poly_pts: &[DVec2], raw_ring: &[DVec2]) -> Option<Vec<usize>> {
    let n = poly_pts.len();
    let m = raw_ring.len();
    if n < 3 || m < n {
        return None;
    }
    let mut indices = Vec::with_capacity(n);
    for p in poly_pts {
        let (r, d) = raw_ring
            .iter()
            .enumerate()
            .map(|(r, q)| (r, q.distance(*p)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        if d > CURVE_MATCH_M {
            return None;
        }
        indices.push(r);
    }
    let mut total_step = 0usize;
    for i in 0..n {
        let step = (indices[(i + 1) % n] + m - indices[i]) % m;
        if step == 0 {
            return None;
        }
        total_step += step;
    }
    (total_step == m).then_some(indices)
}

/// Distance from `x` to a closed ring.
fn ring_distance(ring: &[DVec2], x: DVec2) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let len2 = a.distance_squared(b);
            let t = if len2 > 0. {
                ((x - a).dot(b - a) / len2).clamp(0., 1.)
            } else {
                0.
            };
            (a + (b - a) * t).distance(x)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Move every point of a piece by `by`.
fn shift_piece(piece: &mut Piece, by: DVec2) {
    if by == DVec2::ZERO {
        return;
    }
    let rings = std::iter::once(&mut piece.cut)
        .chain(piece.sew.as_mut())
        .chain(piece.cutouts.iter_mut())
        .chain(piece.cutout_sews.iter_mut());
    for ring in rings {
        for p in &mut ring.points {
            *p += by;
        }
    }
    for line in &mut piece.internal {
        for p in &mut line.points {
            *p += by;
        }
    }
    for notch in &mut piece.notches {
        notch.base += by;
        notch.tip += by;
    }
    for p in piece
        .grain
        .iter_mut()
        .flatten()
        .chain(piece.drill_holes.iter_mut())
    {
        *p += by;
    }
}
