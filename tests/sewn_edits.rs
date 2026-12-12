//! Editing sewn boundaries: splitting a boundary, removing a point and cutting a dart on
//! boundaries that carry seams (single and M:N chains, reversed, partial, eased), notches,
//! target lengths, allowances, grade rules and points of measure. Every accepted edit must keep
//! each seam's sewn length, every notch's material position, the sewing audit and every size's
//! outline; undo must give the original document back.
use fashioncraft::{
    authoring::{self, Command, History},
    garment::{
        GarmentTemplate, curves,
        dxf_aama::{self, Dialect, ReadOptions, Units, template::PieceOptions},
        export,
        grading::{Grading, NotchMode, NotchRule, PanelRules, Rule, apply, pom},
        markings::{Notch, NotchKind, polyline_length},
        meshing::MeshingSettings,
        presets::{self, GarmentKind},
        print_pdf::{Paper, PrintOptions, print_pattern_pdf},
        seam::{BoundaryRef, SeamSpec, Side, audit},
    },
};
use glam::DVec2;
use std::collections::BTreeMap;

/// 0.01 mm, the tolerance asked of every invariant.
const HUNDREDTH_MM: f64 = 1e-5;

/// Deterministic generator (64-bit LCG) so every run explores the same partitions.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn r(panel: &str, edge: &str, range: [f64; 2], reversed: bool) -> BoundaryRef {
    BoundaryRef {
        reversed,
        panel: panel.into(),
        side: Side::Top,
        edge: Some(edge.into()),
        range,
    }
}

fn seam(id: &str, a: Vec<BoundaryRef>, b: Vec<BoundaryRef>, reverse_b: bool) -> SeamSpec {
    SeamSpec {
        id: id.into(),
        a: a[0].clone(),
        b: b[0].clone(),
        a_tail: a[1..].to_vec(),
        b_tail: b[1..].to_vec(),
        reverse_b,
        notches: vec![],
        stiffness: 50_000.,
        allow_ease: false,
    }
}

/// Two 400 x 600 mm pieces, edge_1 along the bottom; `curve` bends edge_1 of both outward.
fn pieces(curve: bool) -> GarmentTemplate {
    let t = authoring::apply(
        &presets::basic(GarmentKind::Tshirt, 0),
        Command::Polygon {
            points: vec![
                DVec2::ZERO,
                DVec2::new(0.4, 0.),
                DVec2::new(0.4, 0.6),
                DVec2::new(0., 0.6),
            ],
            tangents: vec![],
            meshing: MeshingSettings {
                target_edge_m: 0.05,
                ..Default::default()
            },
            fabric: "woven-reference".into(),
            replace: true,
        },
    )
    .unwrap()
    .template;
    let t = if curve {
        let mut polygon = t.panels[0].polygon.clone().unwrap();
        polygon.curves.insert(
            "edge_1".into(),
            [DVec2::new(0.07, -0.09), DVec2::new(0.31, -0.05)],
        );
        authoring::apply(
            &t,
            Command::Shape {
                panel: t.panels[0].id.clone(),
                polygon,
            },
        )
        .unwrap()
        .template
    } else {
        t
    };
    authoring::apply(
        &t,
        Command::Duplicate {
            panel: t.panels[0].id.clone(),
        },
    )
    .unwrap()
    .template
}

fn ids(t: &GarmentTemplate) -> (String, String) {
    (t.panels[0].id.clone(), t.panels[1].id.clone())
}

/// Straight pieces with: a reversed 1:1 seam, an M:N chain with interior correspondences, an
/// eased partial seam, notches, a target length, an allowance, grade rules (points,
/// proportional, notch) and points of measure.
fn rich_straight() -> GarmentTemplate {
    let mut t = pieces(false);
    let (p, q) = ids(&t);
    t.seams.push(seam(
        "bottom",
        vec![r(&p, "edge_1", [0., 1.], false)],
        vec![r(&q, "edge_1", [0., 1.], false)],
        true,
    ));
    let mut chain = seam(
        "chain",
        vec![
            r(&p, "edge_2", [0., 1.], false),
            r(&p, "edge_3", [0., 1.], false),
        ],
        vec![
            r(&q, "edge_4", [0., 1.], true),
            r(&q, "edge_3", [0., 1.], true),
        ],
        false,
    );
    chain.notches = vec![[0.3, 0.3], [0.6, 0.6], [0.85, 0.85]];
    t.seams.push(chain);
    let mut eased = seam(
        "eased",
        vec![r(&p, "edge_4", [0.1, 0.9], false)],
        vec![r(&q, "edge_2", [0.2, 0.5], false)],
        true,
    );
    eased.allow_ease = true;
    t.seams.push(eased);
    t.seam_strengths.insert("bottom".into(), 2.);
    {
        let polygon = t.panels[0].polygon.as_mut().unwrap();
        polygon.notches.insert(
            "edge_1".into(),
            vec![
                Notch::new(0.25, 0.006, NotchKind::Slit),
                Notch::new(0.8, 0.006, NotchKind::V),
            ],
        );
        polygon.notches.insert(
            "edge_2".into(),
            vec![Notch::new(0.5, 0.006, NotchKind::Slit)],
        );
        polygon.target_lengths.insert("edge_2".into(), 0.6);
        polygon.seam_allowances.insert("edge_1".into(), 0.01);
    }
    let mut g = Grading::new("Sizes", &["S", "M", "L"], 1).unwrap();
    let step = |x: f64, y: f64| Rule {
        step: Some(DVec2::new(x, y)),
        ..Default::default()
    };
    let mut rules = PanelRules::default();
    rules.points.insert("edge_2".into(), step(0.01, 0.));
    rules.points.insert("edge_3".into(), step(0.01, 0.015));
    rules.points.insert("edge_4".into(), step(0., 0.015));
    rules.notches.push(NotchRule {
        edge: "edge_1".into(),
        at: 0.25,
        mode: NotchMode::FromStart,
        deltas: BTreeMap::from([("s3".into(), 0.002)]),
    });
    g.panels.insert(p.clone(), rules);
    let mut other = PanelRules::default();
    other.points.insert("edge_3".into(), step(0.012, 0.01));
    other.proportional.insert("edge_4".into());
    g.panels.insert(q.clone(), other);
    g.measurements.push(pom::Measurement {
        id: "m1".into(),
        name: "Bottom".into(),
        kind: pom::length(&[(&p, "edge_1")]),
        tolerance_m: 0.,
    });
    g.measurements.push(pom::Measurement {
        id: "m2".into(),
        name: "Diagonal".into(),
        kind: pom::distance(&p, "edge_1", "edge_3"),
        tolerance_m: 0.,
    });
    t.grading = Some(g);
    t.compile().unwrap();
    assert!(audit::report(&t).unwrap().valid);
    t
}

/// Curved pieces sewn edge_1 to edge_1 without ease, with notches, a curve rule and grade
/// points at both ends of the curve.
fn rich_curved() -> GarmentTemplate {
    let mut t = pieces(true);
    let (p, q) = ids(&t);
    t.seams.push(seam(
        "curve",
        vec![r(&p, "edge_1", [0., 1.], false)],
        vec![r(&q, "edge_1", [0., 1.], false)],
        false,
    ));
    t.panels[0].polygon.as_mut().unwrap().notches.insert(
        "edge_1".into(),
        vec![
            Notch::new(0.3, 0.006, NotchKind::Slit),
            Notch::new(0.7, 0.006, NotchKind::Slit),
        ],
    );
    let mut g = Grading::new("Sizes", &["S", "M", "L"], 1).unwrap();
    let mut rules = PanelRules::default();
    for (edge, d) in [
        ("edge_1", DVec2::new(-0.004, 0.)),
        ("edge_2", DVec2::new(0.01, 0.)),
        ("edge_3", DVec2::new(0.01, 0.02)),
    ] {
        rules.points.insert(
            edge.into(),
            Rule {
                step: Some(d),
                ..Default::default()
            },
        );
    }
    rules.curves.insert(
        "edge_1".into(),
        Rule {
            step: Some(DVec2::new(0., -0.006)),
            ..Default::default()
        },
    );
    g.panels.insert(p, rules);
    t.grading = Some(g);
    t.compile().unwrap();
    assert!(audit::report(&t).unwrap().valid);
    t
}

fn panel_index(t: &GarmentTemplate, panel: &str) -> usize {
    t.panels.iter().position(|p| p.id == panel).unwrap()
}

/// A material point of a panel on the board: independent of the outline's re-anchoring.
fn board(t: &GarmentTemplate, panel: usize, local: DVec2) -> DVec2 {
    authoring::layout(t, panel)
        + authoring::rotate_2d(local, t.panels[panel].layout_rotation_degrees)
}

/// Every notch's position on the board, by panel.
fn notch_points(t: &GarmentTemplate) -> Vec<(usize, DVec2)> {
    let mut out = vec![];
    for (i, panel) in t.panels.iter().enumerate() {
        let polygon = panel.polygon.as_ref().unwrap();
        for (edge, list) in &polygon.notches {
            let points = polygon.named_boundary(edge).unwrap();
            for notch in list {
                out.push((i, board(t, i, curves::arclength_point(&points, notch.at))));
            }
        }
    }
    out
}

/// What the sewing audit says of each seam: validity, both sides' lengths, ease and the
/// lengths of every correspondence interval.
#[derive(Debug)]
struct SeamSummary {
    errors: Vec<&'static str>,
    lengths: [f64; 2],
    allow_ease: bool,
    reverse_b: bool,
    intervals: Vec<[f64; 2]>,
}

fn sewing(t: &GarmentTemplate) -> (bool, BTreeMap<String, SeamSummary>) {
    let report = audit::report(t).unwrap();
    let seams = report
        .seams
        .iter()
        .map(|s| {
            (
                s.seam_id.clone(),
                SeamSummary {
                    errors: s.errors.iter().map(|e| e.code).collect(),
                    lengths: s.lengths_m.unwrap(),
                    allow_ease: s.allow_ease,
                    reverse_b: s.reverse_b,
                    intervals: s.intervals.iter().map(|i| i.lengths_m).collect(),
                },
            )
        })
        .collect();
    (report.valid, seams)
}

fn assert_same_sewing(before: &GarmentTemplate, after: &GarmentTemplate) {
    let (valid, old) = sewing(before);
    let (valid_after, new) = sewing(after);
    assert_eq!(valid, valid_after);
    assert_eq!(
        old.keys().collect::<Vec<_>>(),
        new.keys().collect::<Vec<_>>()
    );
    for (id, a) in &old {
        let b = &new[id];
        assert_eq!(a.errors, b.errors, "{id}");
        assert_eq!(a.allow_ease, b.allow_ease, "{id}");
        assert_eq!(a.reverse_b, b.reverse_b, "{id}");
        for k in 0..2 {
            assert!(
                (a.lengths[k] - b.lengths[k]).abs() < HUNDREDTH_MM,
                "{id} side {k}: {} -> {}",
                a.lengths[k],
                b.lengths[k]
            );
        }
        assert_eq!(a.intervals.len(), b.intervals.len(), "{id}");
        for (x, y) in a.intervals.iter().zip(&b.intervals) {
            assert!((x[0] - y[0]).abs() < HUNDREDTH_MM && (x[1] - y[1]).abs() < HUNDREDTH_MM);
        }
    }
    // Shared seam ends stay shared, with the same seams meeting there.
    let junctions = |t: &GarmentTemplate| {
        let mut j: Vec<(usize, Vec<String>)> = audit::report(t)
            .unwrap()
            .junctions
            .iter()
            .map(|j| {
                let mut s: Vec<String> = j.endpoints.iter().map(|e| e.seam_id.clone()).collect();
                s.sort();
                s.dedup();
                (j.degree, s)
            })
            .collect();
        j.sort();
        j
    };
    assert_eq!(junctions(before), junctions(after));
}

fn assert_same_notches(before: &GarmentTemplate, after: &GarmentTemplate, tolerance: f64) {
    let (a, b) = (notch_points(before), notch_points(after));
    assert_eq!(a.len(), b.len());
    for (panel, point) in &a {
        let nearest = b
            .iter()
            .filter(|(q, _)| q == panel)
            .map(|(_, p)| p.distance(*point))
            .fold(f64::INFINITY, f64::min);
        assert!(nearest < tolerance, "notch at {point} moved by {nearest}");
    }
}

/// Growth of every contour point in every size, keyed by where the point is on the board.
fn growths(t: &GarmentTemplate) -> Vec<(usize, DVec2, String, DVec2)> {
    let grading = t.grading.as_ref().unwrap();
    let mut out = vec![];
    for (i, panel) in t.panels.iter().enumerate() {
        let group = grading.group_of(&panel.id).unwrap();
        let base = panel.polygon.as_ref().unwrap();
        for size in &group.sizes {
            let graded = apply::panel_in_size(t, &panel.id, &size.id)
                .unwrap()
                .unwrap();
            assert!(graded.problem.is_none(), "{:?}", graded.problem);
            for (p, q) in base.points.iter().zip(&graded.polygon.points) {
                out.push((i, board(t, i, *p), size.id.clone(), *q - *p));
            }
        }
    }
    out
}

/// Every old contour point grows as it did in every size; only a deleted point may be missing.
fn assert_same_growth(before: &GarmentTemplate, after: &GarmentTemplate) {
    let count = |t: &GarmentTemplate| {
        t.panels
            .iter()
            .map(|p| p.polygon.as_ref().unwrap().points.len())
            .sum::<usize>()
    };
    let deleted = count(before) - count(after).min(count(before));
    let new = growths(after);
    let mut missing = std::collections::BTreeSet::new();
    for (panel, at, size, growth) in growths(before) {
        let Some((_, _, _, now)) = new
            .iter()
            .find(|(q, p, s, _)| *q == panel && p.distance(at) < 1e-9 && *s == size)
        else {
            missing.insert((panel, at.x.to_bits(), at.y.to_bits()));
            continue;
        };
        assert!(
            now.distance(growth) < 1e-9,
            "{at} in {size}: {growth} -> {now}"
        );
    }
    assert!(missing.len() <= deleted, "points gone: {missing:?}");
}

fn measurements(t: &GarmentTemplate) -> Vec<f64> {
    let grading = t.grading.as_ref().unwrap();
    let mut out = vec![];
    for m in &grading.measurements {
        for size in &grading.groups[0].sizes {
            out.push(pom::measure(t, m, &size.id).unwrap());
        }
    }
    out
}

fn target_sum(t: &GarmentTemplate) -> f64 {
    t.panels
        .iter()
        .flat_map(|p| p.polygon.as_ref().unwrap().target_lengths.values())
        .sum()
}

/// `command` on `t`, checking that undo gives `t` back exactly.
fn apply_with_undo(t: &GarmentTemplate, command: Command) -> Result<GarmentTemplate, String> {
    let edit = authoring::apply(t, command)?;
    let mut history = History::default();
    history.record(t.clone());
    let undone = history.restore(&edit.template, false).unwrap().template;
    assert_eq!(
        serde_json::to_value(&undone).unwrap(),
        serde_json::to_value(t).unwrap()
    );
    Ok(edit.template)
}

/// All the invariants an edit must keep.
fn assert_invariants(before: &GarmentTemplate, after: &GarmentTemplate) {
    after.compile().unwrap();
    assert_same_sewing(before, after);
    assert_same_notches(before, after, HUNDREDTH_MM);
    assert_same_growth(before, after);
    let (m0, m1) = (measurements(before), measurements(after));
    for (a, b) in m0.iter().zip(&m1) {
        assert!((a - b).abs() < HUNDREDTH_MM, "point of measure {a} -> {b}");
    }
    assert!((target_sum(before) - target_sum(after)).abs() < 1e-12);
    // The document reads back as it was written.
    let json = serde_json::to_string(after).unwrap();
    let back: GarmentTemplate = serde_json::from_str(&json).unwrap();
    assert_eq!(
        serde_json::to_value(&back).unwrap(),
        serde_json::to_value(after).unwrap()
    );
}

fn sewn_edges(t: &GarmentTemplate) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = t
        .seams
        .iter()
        .flat_map(|s| s.references())
        .map(|r| (r.panel.clone(), r.edge.clone().unwrap()))
        .collect();
    out.sort();
    out.dedup();
    out
}

fn edge_len(t: &GarmentTemplate, panel: &str, edge: &str) -> f64 {
    let polygon = t.panels[panel_index(t, panel)].polygon.as_ref().unwrap();
    authoring::edge_length(polygon, edge).unwrap()
}

#[test]
fn random_splits_of_sewn_straight_boundaries_keep_every_invariant() {
    let original = rich_straight();
    let mut rng = Rng(0x5eed);
    let mut t = original.clone();
    let mut accepted = 0;
    for _ in 0..24 {
        let edges = sewn_edges(&t);
        let (panel, edge) = edges[(rng.next() * edges.len() as f64) as usize].clone();
        let length = edge_len(&t, &panel, &edge);
        let at_m = length * (0.03 + 0.94 * rng.next());
        match apply_with_undo(
            &t,
            Command::SplitBoundary {
                panel: panel.clone(),
                edge: edge.clone(),
                at_m,
            },
        ) {
            Ok(next) => {
                assert_invariants(&t, &next);
                assert_invariants(&original, &next);
                accepted += 1;
                t = next;
            }
            // Only a notch next to the split point may refuse it.
            Err(e) => assert!(e.contains("notch"), "{e}"),
        }
    }
    assert!(accepted >= 20, "{accepted}");
    // Every M:N side grew into a longer chain.
    assert!(t.seams.iter().any(|s| s.a_tail.len() >= 2));
    // Removing every added point gives the original outline, seams and markings back.
    let mut back = t.clone();
    loop {
        let mut done = true;
        for (i, panel) in back.panels.clone().iter().enumerate() {
            let polygon = panel.polygon.as_ref().unwrap();
            let original_points: Vec<DVec2> = original.panels[i]
                .polygon
                .as_ref()
                .unwrap()
                .points
                .iter()
                .map(|p| board(&original, i, *p))
                .collect();
            if let Some(point) = polygon.points.iter().position(|p| {
                let at = board(&back, i, *p);
                !original_points.iter().any(|q| q.distance(at) < 1e-9)
            }) {
                let next = apply_with_undo(
                    &back,
                    Command::RemovePoint {
                        panel: panel.id.clone(),
                        point,
                    },
                )
                .unwrap();
                assert_invariants(&back, &next);
                back = next;
                done = false;
                break;
            }
        }
        if done {
            break;
        }
    }
    assert_invariants(&original, &back);
    for (a, b) in original.panels.iter().zip(&back.panels) {
        let (pa, pb) = (a.polygon.as_ref().unwrap(), b.polygon.as_ref().unwrap());
        assert_eq!(pa.edges, pb.edges);
        assert_eq!(pa.notches.len(), pb.notches.len());
        for (edge, list) in &pa.notches {
            for (x, y) in list.iter().zip(&pb.notches[edge]) {
                assert!((x.at - y.at).abs() < 1e-9);
            }
        }
        for (edge, target) in &pa.target_lengths {
            assert!((target - pb.target_lengths[edge]).abs() < 1e-12);
        }
    }
    for (a, b) in original.seams.iter().zip(&back.seams) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.a_tail.len(), b.a_tail.len());
        assert_eq!(a.b_tail.len(), b.b_tail.len());
        for (x, y) in a.references().zip(b.references()) {
            assert_eq!((&x.edge, x.reversed), (&y.edge, y.reversed));
            assert!((x.range[0] - y.range[0]).abs() < 1e-9);
            assert!((x.range[1] - y.range[1]).abs() < 1e-9);
        }
    }
    // The grading carries no rule for a point that is gone.
    let g = back.grading.as_ref().unwrap();
    for (panel, rules) in &g.panels {
        let polygon = back.panels[panel_index(&back, panel)]
            .polygon
            .as_ref()
            .unwrap();
        assert!(
            rules
                .points
                .keys()
                .chain(&rules.proportional)
                .all(|e| polygon.edges.contains(e))
        );
    }
}

#[test]
fn a_split_point_on_a_straight_seam_grows_on_its_boundary_in_every_size() {
    let t = rich_straight();
    let (p, _) = ids(&t);
    let next = apply_with_undo(
        &t,
        Command::SplitBoundary {
            panel: p.clone(),
            edge: "edge_2".into(),
            at_m: 0.21,
        },
    )
    .unwrap();
    let polygon = next.panels[0].polygon.as_ref().unwrap();
    assert_eq!(polygon.edges[2], "edge_2_2");
    // The target, the notch and its rule moved with the material.
    assert!((polygon.target_lengths["edge_2"] - 0.21).abs() < 1e-12);
    assert!((polygon.target_lengths["edge_2_2"] - 0.39).abs() < 1e-12);
    assert!((polygon.notches["edge_2_2"][0].at - 0.09 / 0.39).abs() < 1e-12);
    let g = next.grading.as_ref().unwrap();
    assert!(g.panels[&p].proportional.contains("edge_2_2"));
    // The new point, between grade points (0.4, 0) and (0.4, 0.6), grows as the straight
    // boundary between their growths does: 0.35 of the way.
    let group = g.group_of(&p).unwrap();
    for size in &group.sizes {
        let graded = apply::panel_in_size(&next, &p, &size.id).unwrap().unwrap();
        let q = &graded.polygon.points;
        assert!((q[2] - q[1].lerp(q[3], 0.35)).length() < 1e-12);
    }
    // The chain seam now runs over three boundaries on side A.
    let chain = next.seams.iter().find(|s| s.id == "chain").unwrap();
    let names: Vec<_> = chain.side(false).map(|r| r.edge.clone().unwrap()).collect();
    assert_eq!(names, ["edge_2", "edge_2_2", "edge_3"]);
    // The point of measure along the bottom is unchanged; one along edge_1 gains its half.
    let next = apply_with_undo(
        &next,
        Command::SplitBoundary {
            panel: p.clone(),
            edge: "edge_1".into(),
            at_m: 0.2,
        },
    )
    .unwrap();
    match &next.grading.as_ref().unwrap().measurements[0].kind {
        pom::MeasureKind::Length { segments } => assert_eq!(segments.len(), 2),
        other => panic!("{other:?}"),
    }
    // The notch rule followed its notch onto the first half, still matching it.
    let rule = &next.grading.as_ref().unwrap().panels[&p].notches[0];
    assert_eq!(rule.edge, "edge_1");
    let notch = &next.panels[0].polygon.as_ref().unwrap().notches["edge_1"][0];
    assert!((rule.at - notch.at).abs() < 1e-12);
    assert!((notch.at - 0.5).abs() < 1e-12);
}

#[test]
fn splits_of_a_sewn_curve_keep_its_exact_length_notches_and_graded_curve() {
    let original = rich_curved();
    let (p, _) = ids(&original);
    let length = edge_len(&original, &p, "edge_1");
    let old_poly = original.panels[0].polygon.clone().unwrap();
    for k in 1..20 {
        let fraction = k as f64 / 20.;
        let at_m = length * fraction;
        let next = match apply_with_undo(
            &original,
            Command::SplitBoundary {
                panel: p.clone(),
                edge: "edge_1".into(),
                at_m,
            },
        ) {
            Ok(next) => next,
            Err(e) => {
                assert!(e.contains("notch"), "{e}");
                continue;
            }
        };
        // No ease: compiling at all proves the two sides still agree to 1e-8.
        next.compile().unwrap();
        assert_same_sewing(&original, &next);
        let polygon = next.panels[0].polygon.as_ref().unwrap();
        let halves = edge_len(&next, &p, "edge_1") + edge_len(&next, &p, "edge_1_2");
        assert!((halves - length).abs() < 1e-11, "{}", halves - length);
        // The point lands at the requested arclength within the curve's sampling.
        assert!((edge_len(&next, &p, "edge_1") - at_m).abs() < 1e-4);
        // Notches keep their arclength along the sewing line, and their place within the
        // curve's sampling tolerance.
        for (old, along) in [(0.3, 0.3 * length), (0.7, 0.7 * length)] {
            let found = polygon.notches.iter().any(|(edge, list)| {
                list.iter().any(|n| {
                    let from_start = if edge == "edge_1" {
                        n.at * edge_len(&next, &p, "edge_1")
                    } else {
                        edge_len(&next, &p, "edge_1") + n.at * edge_len(&next, &p, edge)
                    };
                    (from_start - along).abs() < 1e-9
                })
            });
            assert!(found, "notch at {old} lost its arclength");
        }
        assert_same_notches(&original, &next, 3. * curves::FLATNESS_M);
        assert_same_growth(&original, &next);
        // The new point grows to where the graded curve passes at its parameter.
        let g = next.grading.as_ref().unwrap();
        let group = g.group_of(&p).unwrap();
        let a = old_poly.points[0];
        let b = old_poly.points[1];
        let [c1, c2] = old_poly.curves["edge_1"];
        // The new point in the original piece's own frame.
        let new_point =
            polygon.points[1] + (board(&next, 0, DVec2::ZERO) - board(&original, 0, DVec2::ZERO));
        let base_curve = [a, c1, c2, b];
        let nearest = |lo: f64, hi: f64| {
            (0..=4000)
                .map(|i| lo + (hi - lo) * i as f64 / 4000.)
                .min_by(|x, y| {
                    curves::cubic(base_curve, *x)
                        .distance(new_point)
                        .total_cmp(&curves::cubic(base_curve, *y).distance(new_point))
                })
                .unwrap()
        };
        let coarse = nearest(0., 1.);
        let fine = nearest(coarse - 3e-4, coarse + 3e-4);
        let u = nearest(fine - 3e-7, fine + 3e-7);
        assert!(
            curves::cubic(base_curve, u).distance(new_point) < 1e-8,
            "{} at {fraction} u {u}",
            curves::cubic(base_curve, u).distance(new_point)
        );
        for size in &group.sizes {
            let before = apply::panel_in_size(&original, &p, &size.id)
                .unwrap()
                .unwrap();
            let after = apply::panel_in_size(&next, &p, &size.id).unwrap().unwrap();
            let graded_old = {
                let q = &before.polygon;
                let [d1, d2] = q.curves["edge_1"];
                [q.points[0], d1, d2, q.points[1]]
            };
            let expected = curves::cubic(graded_old, u) - curves::cubic(base_curve, u);
            let growth = after.polygon.points[1] - polygon.points[1];
            assert!(
                growth.distance(expected) < 1e-7,
                "{} in {}: {growth} vs {expected}",
                fraction,
                size.id
            );
        }
        // Removing the point joins the curve again with the same sewn length.
        let joined = apply_with_undo(
            &next,
            Command::RemovePoint {
                panel: p.clone(),
                point: 1,
            },
        )
        .unwrap();
        joined.compile().unwrap();
        assert_same_sewing(&original, &joined);
        assert_same_notches(&original, &joined, 3. * curves::FLATNESS_M);
        let poly = joined.panels[0].polygon.as_ref().unwrap();
        assert_eq!(poly.edges, old_poly.edges);
        assert!((edge_len(&joined, &p, "edge_1") - length).abs() < 1e-11);
        for (x, y) in poly.curves["edge_1"].iter().zip(&old_poly.curves["edge_1"]) {
            assert!(x.distance(*y) < 1e-3);
        }
        // The removed point's growth went back into the curve rule.
        let rules = &joined.grading.as_ref().unwrap().panels[&p];
        assert!(!rules.points.contains_key("edge_1_2"));
        assert!(rules.curves.contains_key("edge_1"));
        for n in &poly.notches["edge_1"] {
            assert!([0.3, 0.7].iter().any(|at| (n.at - at).abs() < 1e-9));
        }
    }
}

#[test]
fn a_dart_on_a_sewn_boundary_shares_the_seam_either_side_of_its_mouth() {
    let original = rich_straight();
    let (p, _) = ids(&original);
    let dart = Command::DartCutSew {
        panel: p.clone(),
        edge: "edge_1".into(),
        left_t: 0.4,
        right_t: 0.5,
        apex: DVec2::new(0.18, 0.1),
    };
    let next = apply_with_undo(&original, dart).unwrap();
    next.compile().unwrap();
    let (valid, seams) = sewing(&next);
    assert!(valid);
    // The seam keeps its id on the stretch before the mouth; the stretch after it is a new
    // seam with the same settings; the dart's own seam joins its legs.
    let before = &seams["bottom"];
    let part = next
        .seams
        .iter()
        .find(|s| s.id.starts_with("bottom_part"))
        .unwrap();
    let after = &seams[&part.id];
    assert!((before.lengths[0] - 0.16).abs() < 1e-12 && (before.lengths[1] - 0.16).abs() < 1e-12);
    assert!((after.lengths[0] - 0.2).abs() < 1e-12 && (after.lengths[1] - 0.2).abs() < 1e-12);
    assert!(!after.allow_ease && after.reverse_b);
    assert_eq!(next.seam_strengths.get(&part.id), Some(&2.));
    assert!(seams.keys().any(|id| id.starts_with("dart")));
    // The other side's stretch facing the mouth is left unsewn: it is 40 mm, the intake.
    let first = next.seams.iter().find(|s| s.id == "bottom").unwrap();
    assert!((first.b.range[0] - 0.6).abs() < 1e-12 && first.b.range[1] == 1.);
    assert!(part.b.range[0] == 0. && (part.b.range[1] - 0.5).abs() < 1e-12);
    // Other seams, the notches either side of the mouth and the grading are untouched.
    for id in ["chain", "eased"] {
        let (a, b) = (&sewing(&original).1[id], &seams[id]);
        assert!((a.lengths[0] - b.lengths[0]).abs() < 1e-12);
    }
    // Original notches keep their exact positions; DartCutSew also adds two mouth notches
    // (one per dart leg).
    let (old_notches, new_notches) = (notch_points(&original), notch_points(&next));
    assert_eq!(new_notches.len(), old_notches.len() + 2);
    for (panel, point) in &old_notches {
        let nearest = new_notches
            .iter()
            .filter(|(q, _)| q == panel)
            .map(|(_, p)| p.distance(*point))
            .fold(f64::INFINITY, f64::min);
        assert!(nearest < 1e-12, "notch at {point} moved by {nearest}");
    }
    assert_same_growth(&original, &next);
    let polygon = next.panels[0].polygon.as_ref().unwrap();
    assert!((polygon.allowance_of("dart_1_leg_a") - 0.01).abs() < 1e-12);
    assert!((polygon.allowance_of("dart_1_leg_b") - 0.01).abs() < 1e-12);
    assert!((polygon.allowance_of("dart_1_after") - 0.01).abs() < 1e-12);
    // The dart's points stay on the graded boundary in every size: the mouth's ends at 0.4
    // and 0.5 of it, the apex moving with the mouth's middle.
    let g = next.grading.as_ref().unwrap();
    for size in &g.group_of(&p).unwrap().sizes {
        let graded = apply::panel_in_size(&next, &p, &size.id).unwrap().unwrap();
        let base = apply::panel_in_size(&original, &p, &size.id)
            .unwrap()
            .unwrap();
        let q = &graded.polygon.points;
        let (a, b) = (base.polygon.points[0], base.polygon.points[1]);
        let shift = q[0] - a;
        assert!((q[1] - shift).distance(a.lerp(b, 0.4)) < 1e-12);
        assert!((q[3] - shift).distance(a.lerp(b, 0.5)) < 1e-12);
    }
    // The notch rule followed its notch, which stays before the mouth.
    let rule = &g.panels[&p].notches[0];
    let notch = &polygon.notches["edge_1"][0];
    assert_eq!(rule.edge, "edge_1");
    assert!((rule.at - notch.at).abs() < 1e-12);
    assert!((notch.at - 0.625).abs() < 1e-12);
    assert!((polygon.notches["dart_1_after"][0].at - 0.6).abs() < 1e-12);
}

#[test]
fn a_dart_across_a_reversed_chain_and_its_refusals_are_atomic() {
    let original = rich_straight();
    let (p, q) = ids(&original);
    // edge_4 of the second piece is sewn reversed inside the chain seam.
    let next = apply_with_undo(
        &original,
        Command::DartCutSew {
            panel: q.clone(),
            edge: "edge_4".into(),
            left_t: 0.3,
            right_t: 0.36,
            apex: DVec2::new(0.1, 0.402),
        },
    )
    .unwrap();
    next.compile().unwrap();
    let (valid, seams) = sewing(&next);
    assert!(valid, "{seams:?}");
    let chain_parts: Vec<&SeamSpec> = next
        .seams
        .iter()
        .filter(|s| s.id == "chain" || s.id.starts_with("chain_part"))
        .collect();
    assert_eq!(chain_parts.len(), 2);
    let sewn: f64 = chain_parts.iter().map(|s| seams[&s.id].lengths[0]).sum();
    assert!((sewn - (1.0 - 0.06 * 0.6)).abs() < 1e-12, "{sewn}");
    for s in &chain_parts {
        let l = seams[&s.id].lengths;
        assert!((l[0] - l[1]).abs() < 1e-12);
    }
    // A tear on the seam to be cut refuses the dart and leaves the document unchanged.
    let mut torn = original.clone();
    torn.seam_tears.insert("bottom".into(), vec![[0.1, 0.2]]);
    let before = serde_json::to_value(&torn).unwrap();
    let error = authoring::apply(
        &torn,
        Command::DartCutSew {
            panel: p.clone(),
            edge: "edge_1".into(),
            left_t: 0.4,
            right_t: 0.5,
            apex: DVec2::new(0.18, 0.1),
        },
    )
    .err()
    .unwrap();
    assert!(error.contains("tear"), "{error}");
    assert_eq!(serde_json::to_value(&torn).unwrap(), before);
    // So does a notch in the mouth.
    let error = authoring::apply(
        &original,
        Command::DartCutSew {
            panel: p,
            edge: "edge_1".into(),
            left_t: 0.2,
            right_t: 0.3,
            apex: DVec2::new(0.1, 0.1),
        },
    )
    .err()
    .unwrap();
    assert!(error.contains("notch"), "{error}");
}

#[test]
fn removing_a_corner_of_sewn_or_marked_boundaries_is_refused_atomically() {
    let t = rich_straight();
    let (p, _) = ids(&t);
    let before = serde_json::to_value(&t).unwrap();
    for point in 0..4 {
        let error = authoring::apply(
            &t,
            Command::RemovePoint {
                panel: p.clone(),
                point,
            },
        )
        .err()
        .unwrap();
        assert!(error.contains("delete those first"), "{error}");
        assert_eq!(serde_json::to_value(&t).unwrap(), before);
    }
}

#[test]
fn removing_a_point_between_two_seams_keeps_both_and_their_junction() {
    // Two seams meet at a point in the middle of a straight run.
    let mut t = pieces(false);
    let (p, q) = ids(&t);
    let split = authoring::apply(
        &t,
        Command::SplitBoundary {
            panel: p.clone(),
            edge: "edge_1".into(),
            at_m: 0.15,
        },
    )
    .unwrap()
    .template;
    t = split;
    t.seams.push(seam(
        "left",
        vec![r(&p, "edge_1", [0., 1.], false)],
        vec![r(&q, "edge_1", [0., 0.375], false)],
        false,
    ));
    t.seams.push(seam(
        "right",
        vec![r(&p, "edge_1_2", [0., 1.], true)],
        vec![r(&q, "edge_1", [0.375, 1.], false)],
        true,
    ));
    t.panels[0].polygon.as_mut().unwrap().notches.insert(
        "edge_1_2".into(),
        vec![Notch::new(0.5, 0.004, NotchKind::Slit)],
    );
    t.compile().unwrap();
    assert!(audit::report(&t).unwrap().valid);
    let next = apply_with_undo(
        &t,
        Command::RemovePoint {
            panel: p.clone(),
            point: 1,
        },
    )
    .unwrap();
    assert_same_sewing(&t, &next);
    assert_same_notches(&t, &next, 1e-12);
    let left = next.seams.iter().find(|s| s.id == "left").unwrap();
    let right = next.seams.iter().find(|s| s.id == "right").unwrap();
    assert_eq!(left.a.edge.as_deref(), Some("edge_1"));
    assert!((left.a.range[1] - 0.375).abs() < 1e-12);
    assert_eq!(right.a.edge.as_deref(), Some("edge_1"));
    assert!((right.a.range[0] - 0.375).abs() < 1e-12 && right.a.reversed);
    let notch = &next.panels[0].polygon.as_ref().unwrap().notches["edge_1"][0];
    assert!((notch.at - (0.15 + 0.125) / 0.4).abs() < 1e-12);
    assert!(
        polyline_length(
            &next.panels[0]
                .polygon
                .as_ref()
                .unwrap()
                .named_boundary("edge_1")
                .unwrap()
        ) > 0.399
    );
}

/// Signed perpendicular distance from point `p` to the infinite line `a -> b` along its
/// outward normal `(d.y, -d.x)`.
fn outward_distance(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    let d = (b - a).normalize();
    let outward = DVec2::new(d.y, -d.x);
    (p - a).dot(outward)
}

#[test]
fn contour_dart_inherits_allowance_adds_mouth_notches_and_apex_drill_hole() {
    let original = rich_straight();
    let (p, _) = ids(&original);
    // edge_1 has a 10 mm seam allowance in rich_straight().
    assert!(
        (original.panels[0]
            .polygon
            .as_ref()
            .unwrap()
            .allowance_of("edge_1")
            - 0.01)
            .abs()
            < 1e-12
    );
    let dart = Command::DartCutSew {
        panel: p.clone(),
        edge: "edge_1".into(),
        left_t: 0.4,
        right_t: 0.5,
        apex: DVec2::new(0.18, 0.1),
    };
    let next = apply_with_undo(&original, dart).unwrap();
    let polygon = next.panels[0].polygon.as_ref().unwrap();

    // 1. Both dart legs and the trailing edge inherit the 10 mm seam allowance.
    for edge in ["edge_1", "dart_1_leg_a", "dart_1_leg_b", "dart_1_after"] {
        assert!(
            (polygon.allowance_of(edge) - 0.01).abs() < 1e-12,
            "{edge} allowance was {}",
            polygon.allowance_of(edge)
        );
    }

    // 2. Cutting contour stays at exact 10 mm outward along both dart legs.
    let contour = polygon.cutting_contour().unwrap().unwrap();
    let outer = &contour.outer;
    let m = outer.len();
    for leg in ["dart_1_leg_a", "dart_1_leg_b"] {
        let seg = polygon.named_boundary(leg).unwrap();
        let (a, b) = (seg[0], seg[1]);
        let dir = (b - a).normalize();
        let matched = (0..m).find(|&k| {
            let (u, v) = (outer[k], outer[(k + 1) % m]);
            let d = (v - u).normalize_or_zero();
            d.dot(dir) > 1. - 1e-9
                && (outward_distance(a, b, u) - 0.01).abs() < 1e-9
                && (outward_distance(a, b, v) - 0.01).abs() < 1e-9
        });
        assert!(
            matched.is_some(),
            "no cutting segment found 10 mm outward from {leg} ({a:?} -> {b:?}) in {outer:?}"
        );
    }

    // 3. Mouth notches: one per dart leg, placed 2 mm from the mouth corner.
    let leg_a_pts = polygon.named_boundary("dart_1_leg_a").unwrap();
    let leg_b_pts = polygon.named_boundary("dart_1_leg_b").unwrap();
    let leg_len = leg_a_pts[0].distance(leg_a_pts[1]);
    assert!((leg_len - leg_b_pts[0].distance(leg_b_pts[1])).abs() < 1e-12);
    let notches_a = polygon
        .notches
        .get("dart_1_leg_a")
        .expect("mouth notch on leg_a");
    let notches_b = polygon
        .notches
        .get("dart_1_leg_b")
        .expect("mouth notch on leg_b");
    assert_eq!(notches_a.len(), 1);
    assert_eq!(notches_b.len(), 1);
    assert!((notches_a[0].at * leg_len - 0.002).abs() < 1e-9);
    assert!(((1. - notches_b[0].at) * leg_len - 0.002).abs() < 1e-9);
    assert!((notches_a[0].at + notches_b[0].at - 1.).abs() < 1e-12);

    // 4. Apex drill hole backed off 15 mm into the dart intake (from (0.18, 0.10) toward
    //    mouth midpoint (0.18, 0.00) -> (0.18, 0.085)) in DXF, SVG 1:1 and PDF 1:1.
    let expected_drill = DVec2::new(0.18, 0.085);
    let outline = polygon.outer_points().unwrap();
    let mat_lo = outline
        .iter()
        .fold(DVec2::splat(f64::INFINITY), |acc, q| acc.min(*q));
    let pieces = dxf_aama::template::pieces(&next, &PieceOptions::default()).unwrap();
    let bytes = dxf_aama::write(
        &pieces,
        &dxf_aama::WriteOptions {
            dialect: Dialect::Aama,
            units: Units::Millimetres,
            style: "ContourDart".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let file = dxf_aama::read(&String::from_utf8(bytes).unwrap(), ReadOptions::default()).unwrap();
    let piece = &file.pieces[0];
    assert_eq!(
        piece.drill_holes.len(),
        1,
        "contour dart must export one apex drill hole on layer 13"
    );
    let sew = &piece.sew_line().points;
    let dxf_lo_x = sew.iter().fold(f64::INFINITY, |acc, q| acc.min(q.x));
    let dxf_hi_y = sew.iter().fold(f64::NEG_INFINITY, |acc, q| acc.max(q.y));
    let back_drill = DVec2::new(
        piece.drill_holes[0].x - dxf_lo_x,
        dxf_hi_y - piece.drill_holes[0].y,
    ) + mat_lo;
    assert!(
        back_drill.distance(expected_drill) < 2e-5,
        "expected drill hole at {expected_drill:?}, got {back_drill:?}"
    );
    // The mouth notches also go out to DXF (original 3 notches on panel 0 + 2 mouth notches = 5).
    assert_eq!(piece.notches.len(), 5);

    let svg = export::print_pattern_svg(&next).unwrap();
    assert_eq!(svg.matches("data-role=\"drill-hole\"").count(), 1);
    assert!(
        svg.contains("<circle cx=\"180.000\" cy=\"85.000\" r=\"1.500\"/>"),
        "expected SVG drill circle at (180.000, 85.000) mm"
    );
    let (pdf_bytes, _) = print_pattern_pdf(
        &next,
        &PrintOptions {
            cover: false,
            ..PrintOptions::on(Paper::Sheet)
        },
    )
    .unwrap();
    let pdf_text: String = pdf_bytes
        .iter()
        .map(|b| if *b < 0x80 { *b as char } else { '?' })
        .collect();
    let drill_circles = pdf_text
        .lines()
        .filter(|l| l.starts_with("0.333 0.333 0.333 RG 0.3 w [] 0 d") && l.ends_with(" h S"))
        .count();
    assert_eq!(
        drill_circles, 1,
        "contour dart must print one drill-hole circle in PDF"
    );
}
