//! Grading: sizes, grade rules, proportional points, curve rules, notches, graphics, points of
//! measure, persistence, undo, the size on show in the simulation, and the AAMA/ASTM rule
//! table (`.RUL`) beside an apparel DXF, out and back.
use fashioncraft::{
    authoring::History,
    garment::{
        GarmentTemplate, curves,
        dxf_aama::{self, Dialect, ReadOptions, Units, WriteOptions, template::PieceOptions},
        grading::{
            Grading, NotchMode, NotchRule, Target,
            apply::{self, grade_polygon, point_deltas, template_in_size},
            dxf, eval_mm, pom, rul,
        },
        graphics::{GraphicPlacement, GraphicSide},
        markings::{Notch, NotchKind, polyline_length},
        presets::{TshirtMeasurements, tshirt},
    },
};
use glam::DVec2;
use std::collections::BTreeMap;

const MM: f64 = 0.001;

fn point(panel: &str, edge: &str) -> Target {
    Target::Point {
        panel: panel.into(),
        edge: edge.into(),
    }
}

fn polygon<'a>(
    t: &'a GarmentTemplate,
    panel: &str,
) -> &'a fashioncraft::garment::polygon::PolygonPattern {
    t.panels
        .iter()
        .find(|p| p.id == panel)
        .unwrap()
        .polygon
        .as_ref()
        .unwrap()
}

fn index(t: &GarmentTemplate, panel: &str, edge: &str) -> usize {
    polygon(t, panel)
        .edges
        .iter()
        .position(|e| e == edge)
        .unwrap()
}

/// A T-shirt in S, M (base), L and XL: wider by 20 mm a size (10 mm each side, on both
/// pieces alike), the hem 15 mm lower a size, the neck unchanged.
fn graded_tshirt() -> GarmentTemplate {
    let mut t = tshirt(&TshirtMeasurements::default(), 0).unwrap();
    t.name = "Graded T-shirt".into();
    let mut g = Grading::new("Women", &["S", "M", "L", "XL"], 1).unwrap();
    for panel in ["front", "back"] {
        for (edge, step) in [
            ("shoulder-right", DVec2::new(5., 0.)),
            ("sleeve-top-right", DVec2::new(8., 0.)),
            ("cuff-right", DVec2::new(10., 3.)),
            ("sleeve-under-right", DVec2::new(10., 6.)),
            ("side-right", DVec2::new(10., 6.)),
            ("hem", DVec2::new(10., 15.)),
            ("side-left", DVec2::new(-10., 15.)),
            ("sleeve-under-left", DVec2::new(-10., 6.)),
            ("cuff-left", DVec2::new(-10., 6.)),
            ("sleeve-top-left", DVec2::new(-10., 3.)),
            ("shoulder-left", DVec2::new(-8., 0.)),
        ] {
            g.set_step(&point(panel, edge), step * MM).unwrap();
        }
    }
    t.grading = Some(g);
    t
}

fn size_id(t: &GarmentTemplate, name: &str) -> String {
    let g = &t.grading.as_ref().unwrap().groups[0];
    g.sizes.iter().find(|s| s.name == name).unwrap().id.clone()
}

#[test]
fn step_and_per_size_rules_grow_from_the_base() {
    let mut t = graded_tshirt();
    let (s, l, xl) = (size_id(&t, "S"), size_id(&t, "L"), size_id(&t, "XL"));
    let g = t.grading.as_ref().unwrap();
    let group = &g.groups[0];
    let rules = g.panels.get("front");
    let base = polygon(&t, "front").clone();
    let hem = index(&t, "front", "hem");
    let at = |size: &str| point_deltas(&base, rules, group, size).unwrap()[hem];
    assert_eq!(at(&group.base), DVec2::ZERO);
    assert!((at(&l) - DVec2::new(10., 15.) * MM).length() < 1e-12);
    assert!((at(&xl) - DVec2::new(20., 30.) * MM).length() < 1e-12);
    assert!((at(&s) - DVec2::new(-10., -15.) * MM).length() < 1e-12);
    // Editing one size writes the step out size by size, leaving the others where they were.
    let g = t.grading.as_mut().unwrap();
    g.set_delta(&point("front", "hem"), &xl, DVec2::new(25., 30.) * MM)
        .unwrap();
    let rule = g.rule(&point("front", "hem")).unwrap();
    assert!(rule.step.is_none());
    assert_eq!(rule.deltas[&l], DVec2::new(10., 15.) * MM);
    assert_eq!(rule.deltas[&xl], DVec2::new(25., 30.) * MM);
    // The base size never grows.
    let base_id = g.groups[0].base.clone();
    assert!(
        g.set_delta(&point("front", "hem"), &base_id, DVec2::X)
            .is_err()
    );
}

#[test]
fn proportional_points_follow_their_neighbours_by_length() {
    let mut t = graded_tshirt();
    let l = size_id(&t, "L");
    let g = t.grading.as_mut().unwrap();
    // The hem's start becomes a proportional point between side-right's start and side-left's.
    g.set_grade_point("front", "hem", false);
    assert!(!g.is_grade_point("front", "hem"));
    let group = g.groups[0].clone();
    let base = polygon(&t, "front").clone();
    let deltas = point_deltas(
        &base,
        t.grading.as_ref().unwrap().panels.get("front"),
        &group,
        &l,
    )
    .unwrap();
    let (a, h, b) = (
        index(&t, "front", "side-right"),
        index(&t, "front", "hem"),
        index(&t, "front", "side-left"),
    );
    let len = |i: usize| polyline_length(&base.edge_points(i).unwrap());
    let share = len(a) / (len(a) + len(h));
    let expected = deltas[a] * (1. - share) + deltas[b] * share;
    assert!((deltas[h] - expected).length() < 1e-12, "{:?}", deltas[h]);
    // Making it a grade point again gives it its own (now empty) rule.
    t.grading
        .as_mut()
        .unwrap()
        .set_grade_point("front", "hem", true);
    let deltas = point_deltas(
        &base,
        t.grading.as_ref().unwrap().panels.get("front"),
        &group,
        &l,
    )
    .unwrap();
    assert_eq!(deltas[h], DVec2::ZERO);
}

#[test]
fn a_curve_rule_moves_the_curve_middle_by_its_growth() {
    let mut t = graded_tshirt();
    let l = size_id(&t, "L");
    let i = index(&t, "front", "side-right");
    {
        let poly = t.panels[0].polygon.as_mut().unwrap();
        let (u, h) = (poly.points[i], poly.points[i + 1]);
        poly.curves.insert(
            "side-right".into(),
            [
                u + (h - u) / 3. - DVec2::new(0.015, 0.),
                u + (h - u) * 2. / 3. - DVec2::new(0.015, 0.),
            ],
        );
    }
    let bulge = DVec2::new(-4., 1.) * MM;
    let g = t.grading.as_mut().unwrap();
    g.set_delta(
        &Target::Curve {
            panel: "front".into(),
            edge: "side-right".into(),
        },
        &l,
        bulge,
    )
    .unwrap();
    let group = g.groups[0].clone();
    let base = polygon(&t, "front").clone();
    let graded = grade_polygon(
        &base,
        t.grading.as_ref().unwrap().panels.get("front"),
        &group,
        &l,
    )
    .unwrap();
    assert!(graded.problem.is_none(), "{:?}", graded.problem);
    let cubic = |p: &fashioncraft::garment::polygon::PolygonPattern| {
        let [c, d] = p.curves["side-right"];
        [p.points[i], c, d, p.points[i + 1]]
    };
    let d = point_deltas(
        &base,
        t.grading.as_ref().unwrap().panels.get("front"),
        &group,
        &l,
    )
    .unwrap();
    let mid = curves::cubic(cubic(&graded.polygon), 0.5) - curves::cubic(cubic(&base), 0.5);
    let expected = (d[i] + d[i + 1]) * 0.5 + bulge;
    assert!((mid - expected).length() < 1e-12, "{mid:?} vs {expected:?}");
}

#[test]
fn notches_follow_their_boundary_by_share_or_distance() {
    let mut t = graded_tshirt();
    let l = size_id(&t, "L");
    t.panels[0].polygon.as_mut().unwrap().notches.insert(
        "side-right".into(),
        vec![
            Notch::new(0.25, 0.005, NotchKind::Slit),
            Notch::new(0.5, 0.005, NotchKind::Slit),
            Notch::new(0.75, 0.005, NotchKind::V),
        ],
    );
    let g = t.grading.as_mut().unwrap();
    let rule = |at, mode, extra: Option<(&str, f64)>| NotchRule {
        edge: "side-right".into(),
        at,
        mode,
        deltas: extra
            .map(|(s, v)| BTreeMap::from([(s.to_string(), v)]))
            .unwrap_or_default(),
    };
    g.set_notch_rule("front", rule(0.25, NotchMode::FromStart, None))
        .unwrap();
    g.set_notch_rule("front", rule(0.75, NotchMode::FromEnd, Some((&l, 2. * MM))))
        .unwrap();
    let group = g.groups[0].clone();
    let base = polygon(&t, "front").clone();
    let rules = t.grading.as_ref().unwrap().panels.get("front");
    let graded = grade_polygon(&base, rules, &group, &l).unwrap();
    let len = |p: &fashioncraft::garment::polygon::PolygonPattern| {
        polyline_length(&p.closed_boundary("side-right").unwrap())
    };
    let (b, n) = (len(&base), len(&graded.polygon));
    assert!((b - n).abs() > 5. * MM, "the side seam grows");
    let at: Vec<f64> = graded.polygon.notches["side-right"]
        .iter()
        .map(|n| n.at)
        .collect();
    // Fixed from the start: the same distance from the start.
    assert!((at[0] * n - 0.25 * b).abs() < 1e-12);
    // Proportional: the same share.
    assert!((at[1] - 0.5).abs() < 1e-12);
    // Fixed from the end, 2 mm further from it in L.
    assert!(((1. - at[2]) * n - (0.25 * b + 2. * MM)).abs() < 1e-12);
    // A notch pushed off its boundary makes the size unusable rather than vanishing.
    let g = t.grading.as_mut().unwrap();
    g.set_notch_rule(
        "front",
        rule(0.75, NotchMode::FromEnd, Some((&l, 900. * MM))),
    )
    .unwrap();
    let rules = t.grading.as_ref().unwrap().panels.get("front");
    assert!(
        grade_polygon(&base, rules, &group, &l)
            .unwrap()
            .problem
            .is_some()
    );
}

#[test]
fn seams_graphics_and_the_inside_follow_each_size() {
    let mut t = graded_tshirt();
    let (l, s) = (size_id(&t, "L"), size_id(&t, "S"));
    t.graphics.push(GraphicPlacement {
        id: "logo".into(),
        panel_id: "front".into(),
        asset_id: "asset".into(),
        center_m: DVec2::new(0.62, 0.30),
        size_m: DVec2::new(0.08, 0.05),
        rotation_degrees: 0.,
        side: GraphicSide::Front,
        opacity: 1.,
    });
    let mut rule = fashioncraft::garment::grading::GraphicRule::default();
    rule.scales.insert(l.clone(), 1.25);
    rule.offsets.insert(l.clone(), DVec2::new(0., -3. * MM));
    t.grading
        .as_mut()
        .unwrap()
        .set_graphic_rule("logo", rule)
        .unwrap();
    let big = template_in_size(&t, &t.grading.as_ref().unwrap().groups[0].id, &l).unwrap();
    assert!(big.grading.is_none());
    let logo = &big.graphics[0];
    assert!((logo.size_m - DVec2::new(0.1, 0.0625)).length() < 1e-12);
    // The centre sits right of the middle, so it follows the right side outward.
    assert!(logo.center_m.x > 0.62 + 2. * MM, "{:?}", logo.center_m);
    // Seams keep their boundaries; both sides grow alike here, so none needs easing.
    assert_eq!(big.seams.len(), t.seams.len());
    assert!(big.seams.iter().all(|s| !s.allow_ease));
    big.compile().expect("size L compiles");
    // A rule only the front follows makes the side seam ease in that size, not fail.
    let g = t.grading.as_mut().unwrap();
    g.set_delta(&point("front", "hem"), &s, DVec2::new(-14., -15.) * MM)
        .unwrap();
    let small = template_in_size(&t, &t.grading.as_ref().unwrap().groups[0].id, &s).unwrap();
    assert!(small.seams.iter().any(|s| s.allow_ease));
    small.compile().expect("size S compiles");
    let group = t.grading.as_ref().unwrap().groups[0].clone();
    let diffs = apply::seam_differences(&t, &group, &s, 0.1 * MM).unwrap();
    assert!(
        diffs
            .iter()
            .any(|(id, _, _)| id == "side-right" || id == "hem"),
        "{diffs:?}"
    );
}

#[test]
fn the_size_on_show_is_what_compiles() {
    let mut t = graded_tshirt();
    let xl = size_id(&t, "XL");
    let width = |g: &fashioncraft::garment::CompiledGarment| {
        let (lo, hi) = g
            .mesh
            .uv
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p.x), hi.max(p.x))
            });
        hi - lo
    };
    let base = t.compile().unwrap();
    let group = t.grading.as_ref().unwrap().groups[0].id.clone();
    t.grading.as_mut().unwrap().set_active(&group, &xl).unwrap();
    let big = t.compile().unwrap();
    // Two front pieces side by side in uv: each 20 mm per size wider, two sizes up.
    assert!(
        width(&big) > width(&base) + 39. * MM,
        "{} {}",
        width(&big),
        width(&base)
    );
    // Showing another size changes the physics; a rule change at the base size does not.
    let mut shown = t.clone();
    shown
        .grading
        .as_mut()
        .unwrap()
        .set_active(&group, "s2")
        .unwrap();
    assert!(!fashioncraft::authoring::same_physics(&t, &shown));
    let mut edited = shown.clone();
    edited
        .grading
        .as_mut()
        .unwrap()
        .set_delta(&point("front", "hem"), &xl, DVec2::new(1., 1.) * MM)
        .unwrap();
    assert!(fashioncraft::authoring::same_physics(&shown, &edited));
    assert!(fashioncraft::authoring::only_appearance_changed(
        &shown, &edited
    ));
}

#[test]
fn sizes_are_added_inserted_renamed_and_hidden() {
    let mut t = graded_tshirt();
    let (m, l) = (size_id(&t, "M"), size_id(&t, "L"));
    let g = t.grading.as_mut().unwrap();
    let group = g.groups[0].id.clone();
    // Per-size rules interpolate a size put in between.
    g.set_delta(&point("front", "neck-left"), &l, DVec2::new(2., 4.) * MM)
        .unwrap();
    let ml = g.add_size(&group, "ML", Some(&m)).unwrap();
    let names: Vec<&str> = g.groups[0].sizes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["S", "M", "ML", "L", "XL"]);
    let rule = g.rule(&point("front", "neck-left")).unwrap();
    assert_eq!(rule.deltas[&ml], DVec2::new(1., 2.) * MM);
    // A stepped rule is written out, so L keeps its growth.
    let hem = g.rule(&point("front", "hem")).unwrap().clone();
    assert!(hem.step.is_none());
    assert_eq!(hem.deltas[&l], DVec2::new(10., 15.) * MM);
    assert_eq!(hem.deltas[&ml], DVec2::new(5., 7.5) * MM);
    // Appending carries a step on.
    let xxl = g.add_size(&group, "XXL", None).unwrap();
    assert_eq!(g.groups[0].sizes.last().unwrap().id, xxl);
    let group_def = g.groups[0].clone();
    let side = g.rule(&point("back", "side-right")).unwrap();
    assert!(side.step.is_none());
    assert_eq!(side.delta(&group_def, &xxl), DVec2::new(30., 18.) * MM);
    g.rename_size(&group, &ml, "M/L").unwrap();
    assert!(
        g.rename_size(&group, &ml, "l").is_err(),
        "names stay unique"
    );
    g.set_hidden(&group, &xxl, true).unwrap();
    assert!(
        g.set_hidden(&group, &m, true).is_err(),
        "the base stays shown"
    );
    assert!(
        g.set_active(&group, &xxl).is_err(),
        "a hidden size is not shown"
    );
    g.remove_size(&group, &xxl).unwrap();
    assert!(g.remove_size(&group, &m).is_err());
    g.validate().unwrap();
}

#[test]
fn points_of_measure_read_every_size() {
    let mut t = graded_tshirt();
    let g = t.grading.as_mut().unwrap();
    g.add_measurement(
        "Chest width",
        pom::distance("front", "side-right", "sleeve-under-left"),
        1. * MM,
    )
    .unwrap();
    g.add_measurement("Side seam", pom::length(&[("front", "side-right")]), 0.)
        .unwrap();
    g.add_measurement(
        "Hem all round",
        pom::length(&[("front", "hem"), ("back", "hem")]),
        2. * MM,
    )
    .unwrap();
    let rows = pom::table(&t);
    assert_eq!(rows.len(), 3);
    let l = size_id(&t, "L");
    let chest = &rows[0];
    // 10 mm each side per size.
    assert!((chest.difference(&l).unwrap() - 20. * MM).abs() < 1e-9);
    let s = size_id(&t, "S");
    assert!((chest.difference(&s).unwrap() + 20. * MM).abs() < 1e-9);
    let hem = &rows[2];
    assert!((hem.difference(&l).unwrap() - 40. * MM).abs() < 1e-9);
    assert_eq!(hem.tolerance_m, 2. * MM);
    let csv = pom::csv(&t);
    assert!(csv.contains("\"Chest width\""), "{csv}");
    assert!(csv.contains("\"M (base)\""), "{csv}");
    // Persisted with the garment.
    let json = serde_json::to_string(&t).unwrap();
    let back: GarmentTemplate = serde_json::from_str(&json).unwrap();
    assert_eq!(back.grading, t.grading);
}

#[test]
fn grading_saves_and_old_files_load_unchanged() {
    let plain = tshirt(&TshirtMeasurements::default(), 0).unwrap();
    let json = serde_json::to_string(&plain).unwrap();
    assert!(!json.contains("grading"));
    let back: GarmentTemplate = serde_json::from_str(&json).unwrap();
    assert!(back.grading.is_none());
    let mut t = graded_tshirt();
    let group = t.grading.as_ref().unwrap().groups[0].id.clone();
    let l = size_id(&t, "L");
    t.grading.as_mut().unwrap().set_active(&group, &l).unwrap();
    let json = serde_json::to_string_pretty(&t).unwrap();
    let back: GarmentTemplate = serde_json::from_str(&json).unwrap();
    assert_eq!(back.grading, t.grading);
    assert_eq!(back.grading.as_ref().unwrap().groups[0].active(), l);
}

#[test]
fn undo_takes_back_rules_but_not_the_size_on_show() {
    let t0 = graded_tshirt();
    let (group, l) = (
        t0.grading.as_ref().unwrap().groups[0].id.clone(),
        size_id(&t0, "L"),
    );
    let mut history = History::default();
    let mut t1 = t0.clone();
    t1.grading
        .as_mut()
        .unwrap()
        .set_delta(&point("front", "hem"), &l, DVec2::new(40., 15.) * MM)
        .unwrap();
    history.record_named(t0.clone(), "Grade rule");
    // Showing L afterwards is not an edit.
    let mut current = t1.clone();
    current
        .grading
        .as_mut()
        .unwrap()
        .set_active(&group, &l)
        .unwrap();
    let undone = history.restore(&current, false).unwrap();
    let g = undone.template.grading.as_ref().unwrap();
    assert_eq!(
        g.rule(&point("front", "hem")).unwrap().step,
        Some(DVec2::new(10., 15.) * MM)
    );
    assert_eq!(g.groups[0].active(), l, "undo keeps the size on show");
    assert!(undone.reset_simulation, "L's hem moved back");
    let redone = history.restore(&undone.template, true).unwrap();
    let g = redone.template.grading.as_ref().unwrap();
    assert_eq!(
        g.rule(&point("front", "hem")).unwrap().deltas[&l],
        DVec2::new(40., 15.) * MM
    );
}

#[test]
fn field_sums_are_evaluated() {
    assert_eq!(eval_mm("10+2"), Some(12.));
    assert_eq!(eval_mm(" 12,5 - 3*2 "), Some(6.5));
    assert_eq!(eval_mm("(4+2)/-2"), Some(-3.));
    assert_eq!(eval_mm("1/0"), None);
    assert_eq!(eval_mm("4+"), None);
    assert_eq!(eval_mm("abc"), None);
}

#[test]
fn a_rule_table_reads_back_what_was_written() {
    let table = rul::RuleTable {
        name: "TEST".into(),
        units: Units::Millimetres,
        sizes: vec![
            "34".into(),
            "36".into(),
            "38".into(),
            "40".into(),
            "42".into(),
        ],
        sample: "36".into(),
        author: "FashionCraft;FashionCraft;test".into(),
        created: Some(("22-11-2026".into(), "10:00".into())),
        version: rul::ASTM_VERSION.into(),
        rules: BTreeMap::from([
            (1, vec![DVec2::ZERO; 5]),
            (
                7,
                vec![
                    DVec2::new(-5.5, 1.25) * MM,
                    DVec2::ZERO,
                    DVec2::new(5.5, -1.25) * MM,
                    DVec2::new(11., -2.5) * MM,
                    DVec2::new(16.5, -3.75) * MM,
                ],
            ),
        ]),
        notes: vec![],
    };
    let text = rul::write(&table).unwrap();
    assert!(
        text.contains(
            "RULE: DELTA 7\n-5.50, 1.25 0.00, 0.00 5.50, -1.25 11.00, -2.50\n16.50, -3.75\n"
        ),
        "{text}"
    );
    assert!(text.trim_end().ends_with("END"));
    let back = rul::read(&text).unwrap();
    assert_eq!(back.sizes, table.sizes);
    assert_eq!(back.sample, "36");
    assert_eq!(back.version, rul::ASTM_VERSION);
    for (id, growth) in &table.rules {
        for (a, b) in growth.iter().zip(&back.rules[id]) {
            assert!(a.distance(*b) < 1e-9);
        }
    }
    // English units, inches with 4 decimals.
    let inch = rul::RuleTable {
        units: Units::Inches,
        ..table.clone()
    };
    let back = rul::read(&rul::write(&inch).unwrap()).unwrap();
    assert!((back.rules[&7][4].x - 16.5 * MM).abs() < 0.0000254);
}

#[test]
fn a_hand_written_rule_table_is_read() {
    let text = std::fs::read_to_string("tests/fixtures/grading/handmade.rul").unwrap();
    let table = rul::read(&text).unwrap();
    assert_eq!(table.units, Units::Millimetres);
    assert_eq!(table.sizes, ["XS", "S", "M", "L"]);
    assert_eq!(table.sample, "S");
    assert_eq!(table.rules.len(), 3);
    // Values spread over lines and separated by tabs and commas.
    assert_eq!(table.rules[&2][3], DVec2::new(12.5, -4.0) * MM);
    // A sample growth that is not zero is measured from the sample instead.
    assert_eq!(table.rules[&-3][1], DVec2::ZERO);
    assert_eq!(table.rules[&-3][0], DVec2::new(-1.0, 0.) * MM);
    assert!(
        table.notes.iter().any(|n| n.contains("sample")),
        "{:?}",
        table.notes
    );
    assert!(rul::read("UNITS: METRIC\nSIZE LIST: A B\nSAMPLE SIZE: C\nEND\n").is_err());
    assert!(
        rul::read("UNITS: METRIC\nSIZE LIST: A B\nSAMPLE SIZE: A\nRULE: DELTA 1\n0,0\nEND\n")
            .is_err()
    );
}

/// The T-shirt graded with allowances, notches (one fixed from the end) and a curved side.
fn production_tshirt() -> GarmentTemplate {
    let mut t = graded_tshirt();
    let xl = size_id(&t, "XL");
    for panel in &mut t.panels {
        let poly = panel.polygon.as_mut().unwrap();
        for edge in poly.edges.clone() {
            let width = if edge == "hem" { 0.025 } else { 0.01 };
            poly.seam_allowances.insert(edge, width);
        }
        let i = poly.edges.iter().position(|e| e == "side-right").unwrap();
        let (u, h) = (poly.points[i], poly.points[i + 1]);
        poly.curves.insert(
            "side-right".into(),
            [
                u + (h - u) / 3. - DVec2::new(0.012, 0.),
                u + (h - u) * 2. / 3. - DVec2::new(0.012, 0.),
            ],
        );
        poly.notches.insert(
            "side-right".into(),
            vec![
                Notch::new(0.3, 0.005, NotchKind::Slit),
                Notch::new(0.8, 0.005, NotchKind::V),
            ],
        );
        poly.notches
            .insert("hem".into(), vec![Notch::new(0.5, 0.005, NotchKind::Slit)]);
    }
    let g = t.grading.as_mut().unwrap();
    for panel in ["front", "back"] {
        g.set_notch_rule(
            panel,
            NotchRule {
                edge: "side-right".into(),
                at: 0.8,
                mode: NotchMode::FromEnd,
                deltas: BTreeMap::new(),
            },
        )
        .unwrap();
        g.set_delta(
            &Target::Curve {
                panel: panel.into(),
                edge: "side-right".into(),
            },
            &xl,
            DVec2::new(-3., 0.) * MM,
        )
        .unwrap();
        // The neck's middle follows its ends.
        g.set_grade_point(panel, "neck-bottom", false);
    }
    t
}

fn outline(p: &fashioncraft::garment::polygon::PolygonPattern) -> Vec<DVec2> {
    p.outer_points().unwrap()
}

/// Largest distance from any point of `a` to polyline ring `b`.
fn gap(a: &[DVec2], b: &[DVec2]) -> f64 {
    a.iter()
        .map(|x| {
            (0..b.len())
                .map(|i| {
                    let (p, q) = (b[i], b[(i + 1) % b.len()]);
                    let t = ((*x - p).dot(q - p) / p.distance_squared(q)).clamp(0., 1.);
                    (p + (q - p) * t).distance(*x)
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0., f64::max)
}

#[test]
fn dxf_with_its_rule_table_comes_back_graded() {
    let t = production_tshirt();
    let export = dxf::export(
        &t,
        &PieceOptions::default(),
        Units::Millimetres,
        Dialect::Astm,
    )
    .unwrap();
    let table = export
        .table
        .clone()
        .expect("a graded garment writes a rule table");
    assert_eq!(table.sizes, ["S", "M", "L", "XL"]);
    assert_eq!(table.sample, "M");
    let mut pieces = export.pieces.clone();
    assert!(pieces.iter().all(|p| p.size == "M"));
    assert!(
        pieces
            .iter()
            .all(|p| !p.grade_points.is_empty() && p.grade_reference.is_some())
    );
    let bytes = dxf_aama::write(
        &pieces,
        &WriteOptions {
            dialect: Dialect::Astm,
            units: Units::Millimetres,
            style: t.name.clone(),
            sample_size: table.sample.clone(),
            author: "test".into(),
            created: None,
            grade_rule_table: table.name.clone(),
        },
    )
    .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains(&format!("Grade Rule Table: {}", table.name)));
    assert!(text.contains("# 1"));
    let rul_text = rul::write(&table).unwrap();
    let file = dxf_aama::read(&text, ReadOptions::default()).unwrap();
    let back_table = rul::read(&rul_text).unwrap();
    for (a, b) in file.pieces.iter().zip(&mut pieces) {
        assert_eq!(a.grade_points.len(), b.grade_points.len());
        b.grade_points.clear();
    }
    // Import both pieces into an empty-ish garment and attach the rules.
    let mut target = tshirt(&TshirtMeasurements::default(), 0).unwrap();
    target.panels.clear();
    target.seams.clear();
    let fabric = target.fabrics[0].id.clone();
    let selected: Vec<usize> = (0..file.pieces.len()).collect();
    let edit = dxf_aama::template::prepare_with_rules(
        &target,
        &file,
        &selected,
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
        Some(&back_table),
    )
    .unwrap();
    let mut imported = edit.template;
    let ids: Vec<String> = imported.panels.iter().map(|p| p.id.clone()).collect();
    let notes = dxf::attach(&mut imported, &file, &selected, &ids, &back_table).unwrap();
    let g = imported.grading.as_ref().expect("grading came in");
    let names: Vec<&str> = g.groups[0].sizes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["S", "M", "L", "XL"], "{notes:?}");
    assert_eq!(g.groups[0].base_name(), "M");
    // Every size's outline and notches match the original's, to the table's 0.01 mm.
    let group = t.grading.as_ref().unwrap().groups[0].clone();
    let back_group = g.groups[0].clone();
    let mut worst: f64 = 0.;
    let mut worst_notch: f64 = 0.;
    let mut worst_corner: f64 = 0.;
    let mut base_gap: f64 = 0.;
    for (k, panel) in ["front", "back"].iter().enumerate() {
        let base_poly_a = polygon(&t, panel);
        let base_poly_b = polygon(&imported, &ids[k]);
        let lo = |p: &[DVec2]| p.iter().fold(DVec2::splat(f64::INFINITY), |m, q| m.min(*q));
        let shift = lo(&outline(base_poly_a)) - lo(&outline(base_poly_b));
        // Mandatory grade-point splits add boundary endpoints along graded curves, so match
        // each original corner of `base_poly_a` to its corresponding vertex in `base_poly_b`.
        let corner_indices: Vec<usize> = base_poly_a
            .points
            .iter()
            .map(|p| {
                base_poly_b
                    .points
                    .iter()
                    .enumerate()
                    .min_by(|(_, x), (_, y)| {
                        p.distance(**x + shift).total_cmp(&p.distance(**y + shift))
                    })
                    .map(|(idx, _)| idx)
                    .unwrap()
            })
            .collect();
        for (size, back_size) in group.sizes.iter().zip(&back_group.sizes) {
            let a = apply::panel_in_size(&t, panel, &size.id)
                .unwrap()
                .unwrap()
                .polygon;
            let b = apply::panel_in_size(&imported, &ids[k], &back_size.id)
                .unwrap()
                .unwrap()
                .polygon;
            let moved: Vec<DVec2> = outline(&b).iter().map(|p| *p + shift).collect();
            let d = gap(&outline(&a), &moved).max(gap(&moved, &outline(&a)));
            if group.is_base(&size.id) {
                base_gap = base_gap.max(d);
            }
            for (p, &j) in a.points.iter().zip(&corner_indices) {
                worst_corner = worst_corner.max(p.distance(b.points[j] + shift));
            }
            worst = worst.max(d);
            for (edge, list) in &a.notches {
                let boundary = a.closed_boundary(edge).unwrap();
                for notch in list {
                    let p = curves::arclength_point(&boundary, notch.at);
                    let nearest = b
                        .notches
                        .iter()
                        .flat_map(|(e, l)| {
                            let bb = b.closed_boundary(e).unwrap();
                            l.iter()
                                .map(move |n| curves::arclength_point(&bb, n.at) + shift)
                                .collect::<Vec<_>>()
                        })
                        .map(|q| q.distance(p))
                        .fold(f64::INFINITY, f64::min);
                    worst_notch = worst_notch.max(nearest);
                }
            }
        }
    }
    println!(
        "worst corner {:.4} mm, worst outline gap {:.4} mm (base size alone {:.4} mm), worst notch {:.4} mm",
        worst_corner / MM,
        worst / MM,
        base_gap / MM,
        worst_notch / MM
    );
    // Corners carry their rules exactly, to the table's 0.01 mm.
    assert!(
        worst_corner < 0.01 * MM,
        "a corner moved {} mm; {notes:?}",
        worst_corner / MM
    );
    // The importer refits curves (0.14 mm here in the base size); a curve rule then bows
    // the refitted curve, parameterised a little differently: 0.34 mm in XL, whose side
    // bows 3 mm.
    assert!(
        worst < base_gap + 0.25 * MM,
        "outline differs by {} mm; {notes:?}",
        worst / MM
    );
    assert!(
        worst_notch < 0.25 * MM,
        "notch moved by {} mm",
        worst_notch / MM
    );
}

#[test]
fn export_refuses_pieces_of_two_size_groups() {
    let mut t = graded_tshirt();
    let g = t.grading.as_mut().unwrap();
    let petite = g.add_group("Petite", &["PS", "PM"], 1).unwrap();
    g.assign(&["back".into()], &petite).unwrap();
    assert!(
        dxf::export(
            &t,
            &PieceOptions::default(),
            Units::Millimetres,
            Dialect::Aama
        )
        .is_err()
    );
    let front_only = PieceOptions {
        panels: Some(["front".to_string()].into()),
        ..Default::default()
    };
    let export = dxf::export(&t, &front_only, Units::Millimetres, Dialect::Aama).unwrap();
    assert_eq!(export.table.unwrap().sizes.len(), 4);
    // Each group shows its own size; the back follows Petite.
    let id = petite.clone();
    let g = t.grading.as_mut().unwrap();
    g.set_active(&id, "s1").unwrap();
    assert_eq!(g.active_size("back"), Some("s1"));
    assert_eq!(g.active_size("front"), None);
}

/// Rule numbers `# n` on layers 8, 11 and 14 (including `# -1`) are read as grade points,
/// never as cutting notes or layer-15 text; repeated rules on layers 1 and 14 without seam
/// allowance cause no conflict.
#[test]
fn grade_rule_numbers_on_layers_8_11_14_and_negative_one_are_grade_points() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dxf-aama");
    let dxf_text = std::fs::read_to_string(dir.join("handmade-cad-grading.dxf")).unwrap();
    let rul_text = std::fs::read_to_string(dir.join("handmade-cad-grading.rul")).unwrap();
    let file = dxf_aama::read(&dxf_text, ReadOptions::default()).unwrap();
    let table = rul::read(&rul_text).unwrap();
    assert_eq!(file.pieces.len(), 2);

    let bodice = &file.pieces[0];
    let belt = &file.pieces[1];
    // No annotation or note may start with '#'.
    for piece in &file.pieces {
        assert!(
            piece.annotations.iter().all(|a| !a.trim().starts_with('#')),
            "{}: grade rule leaked into annotations: {:?}",
            piece.name,
            piece.annotations
        );
        let converted = dxf_aama::template::convert(piece).unwrap();
        assert!(
            converted.notes.iter().all(|n| !n.trim().starts_with('#')),
            "{}: note starts with '#': {:?}",
            piece.name,
            converted.notes
        );
    }
    // Bodice has 4 rules on layer 1, 4 on layer 14 (including # 3 and # -1), 2 on layer 8 (# 4), 1 on layer 11 (# 5).
    assert_eq!(
        bodice.grade_points.len(),
        11,
        "expected 11 grade points on Bodice, got {:?} (annotations: {:?})",
        bodice.grade_points,
        bodice.annotations
    );
    assert!(
        bodice
            .grade_points
            .iter()
            .any(|g| g.rule == 3 && g.layer == 14),
        "missing # 3 on layer 14"
    );
    assert!(
        bodice
            .grade_points
            .iter()
            .any(|g| g.rule == -1 && g.layer == 14),
        "missing # -1 on layer 14"
    );
    assert!(
        bodice
            .grade_points
            .iter()
            .any(|g| g.rule == 4 && g.layer == 8),
        "missing # 4 on layer 8"
    );
    assert!(
        bodice
            .grade_points
            .iter()
            .any(|g| g.rule == 5 && g.layer == 11),
        "missing # 5 on layer 11"
    );
    // Belt has 4 corners repeated on layer 1 and layer 14 = 8 grade points.
    assert_eq!(belt.grade_points.len(), 8);

    // Import and attach grading.
    let mut target = tshirt(&TshirtMeasurements::default(), 0).unwrap();
    target.panels.clear();
    target.seams.clear();
    let fabric = target.fabrics[0].id.clone();
    let edit = dxf_aama::template::prepare(
        &target,
        &file,
        &[0, 1],
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
    )
    .unwrap();
    let mut imported = edit.template;
    let ids: Vec<String> = imported.panels.iter().map(|p| p.id.clone()).collect();
    for panel in &imported.panels {
        assert!(
            panel
                .cutting
                .notes
                .iter()
                .all(|n| !n.trim().starts_with('#')),
            "panel {} has '#' cutting note: {:?}",
            panel.name,
            panel.cutting.notes
        );
    }
    let notes = dxf::attach(&mut imported, &file, &[0, 1], &ids, &table).unwrap();
    assert!(
        notes.iter().any(|n| n.contains("internal lines")),
        "expected attach note about unused internal/cutout rules, got {notes:?}"
    );
    // Rule -1 on Bodice top-right (200, 300 in DXF -> (200, 0) in material): in L grows by (+8, +12) mm DXF = (+8, -12) mm material.
    let l_id = size_id(&imported, "L");
    let base_bodice = polygon(&imported, &ids[0]);
    let graded_bodice = apply::panel_in_size(&imported, &ids[0], &l_id)
        .unwrap()
        .unwrap()
        .polygon;
    let tr_idx = base_bodice
        .points
        .iter()
        .position(|p| (p.x - 0.2).abs() < 1e-4 && p.y.abs() < 1e-4)
        .expect("top-right corner (200, 0)");
    let delta = graded_bodice.points[tr_idx] - base_bodice.points[tr_idx];
    let expected = DVec2::new(8.0 * MM, -12.0 * MM);
    assert!(
        delta.distance(expected) < 0.05 * MM,
        "rule -1 growth wrong: got {:?} mm, expected {:?} mm",
        delta / MM,
        expected / MM
    );

    // Belt (no seam allowance, rules repeated on layer 1 and 14) also graded cleanly with rule -1.
    let base_belt = polygon(&imported, &ids[1]);
    let graded_belt = apply::panel_in_size(&imported, &ids[1], &l_id)
        .unwrap()
        .unwrap()
        .polygon;
    let belt_tr = base_belt
        .points
        .iter()
        .position(|p| (p.x - 0.1).abs() < 1e-4 && p.y.abs() < 1e-4)
        .expect("belt top-right corner");
    let belt_delta = graded_belt.points[belt_tr] - base_belt.points[belt_tr];
    assert!(
        belt_delta.distance(expected) < 0.05 * MM,
        "belt rule -1 growth wrong: got {:?} mm",
        belt_delta / MM
    );

    // Re-exporting produces zero '# n' texts on layer 15.
    let reexport = dxf::export(
        &imported,
        &PieceOptions::default(),
        Units::Millimetres,
        Dialect::Aama,
    )
    .unwrap();
    let bytes = dxf_aama::write(
        &reexport.pieces,
        &WriteOptions {
            dialect: Dialect::Aama,
            units: Units::Millimetres,
            style: "Reexport".into(),
            sample_size: "M".into(),
            author: "test".into(),
            created: None,
            grade_rule_table: reexport.table.as_ref().unwrap().name.clone(),
        },
    )
    .unwrap();
    let out_dxf = String::from_utf8(bytes).unwrap();
    let layer15_hashes = parse_dxf_block_entities(&out_dxf)
        .into_iter()
        .flat_map(|(_, b)| b.texts)
        .filter(|(layer, _, text)| *layer == 15 && text.trim().starts_with('#'))
        .collect::<Vec<_>>();
    assert!(
        layer15_hashes.is_empty(),
        "found '# n' texts on layer 15: {layer15_hashes:?}"
    );
}

/// A graded garment with a name longer than 40 characters exports with a <= 40-char table
/// name and reimports cleanly with identical grading (<= 0.05 mm per point).
#[test]
fn graded_garment_with_long_name_exports_and_reimports() {
    let mut t = production_tshirt();
    t.name = "Basic short sleeve T-shirt studio pattern block 01".into();
    assert!(t.name.chars().count() > 40);

    let export = dxf::export(
        &t,
        &PieceOptions::default(),
        Units::Millimetres,
        Dialect::Astm,
    )
    .unwrap();
    let table = export.table.clone().unwrap();
    assert!(
        table.name.chars().count() <= 40,
        "exported rule table name exceeds 40 chars ({}): {}",
        table.name.chars().count(),
        table.name
    );

    let bytes = dxf_aama::write(
        &export.pieces,
        &WriteOptions {
            dialect: Dialect::Astm,
            units: Units::Millimetres,
            style: t.name.clone(),
            sample_size: table.sample.clone(),
            author: "test".into(),
            created: None,
            grade_rule_table: table.name.clone(),
        },
    )
    .unwrap();
    let dxf_text = String::from_utf8(bytes).unwrap();
    let rul_text = rul::write(&table).unwrap();

    let file = dxf_aama::read(&dxf_text, ReadOptions::default()).unwrap();
    let back_table = rul::read(&rul_text).unwrap();

    let mut target = tshirt(&TshirtMeasurements::default(), 0).unwrap();
    target.panels.clear();
    target.seams.clear();
    let fabric = target.fabrics[0].id.clone();
    let selected: Vec<usize> = (0..file.pieces.len()).collect();
    let edit = dxf_aama::template::prepare_with_rules(
        &target,
        &file,
        &selected,
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
        Some(&back_table),
    )
    .unwrap();
    let mut imported = edit.template;
    let ids: Vec<String> = imported.panels.iter().map(|p| p.id.clone()).collect();
    dxf::attach(&mut imported, &file, &selected, &ids, &back_table)
        .expect("reimporting long-named garment grading must succeed");

    let g = imported.grading.as_ref().unwrap();
    assert!(
        g.groups[0].name.chars().count() <= 40,
        "group name exceeds 40 chars: {}",
        g.groups[0].name
    );

    // Check every corner in every size matches original within 0.05 mm.
    let orig_group = &t.grading.as_ref().unwrap().groups[0];
    let back_group = &g.groups[0];
    for (k, panel) in ["front", "back"].iter().enumerate() {
        let base_poly_a = polygon(&t, panel);
        let base_poly_b = polygon(&imported, &ids[k]);
        let lo = |p: &[DVec2]| p.iter().fold(DVec2::splat(f64::INFINITY), |m, q| m.min(*q));
        let shift = lo(&outline(base_poly_a)) - lo(&outline(base_poly_b));
        let corner_indices: Vec<usize> = base_poly_a
            .points
            .iter()
            .map(|p| {
                base_poly_b
                    .points
                    .iter()
                    .enumerate()
                    .min_by(|(_, x), (_, y)| {
                        p.distance(**x + shift).total_cmp(&p.distance(**y + shift))
                    })
                    .map(|(idx, _)| idx)
                    .unwrap()
            })
            .collect();
        for (sa, sb) in orig_group.sizes.iter().zip(&back_group.sizes) {
            let pa = apply::panel_in_size(&t, panel, &sa.id)
                .unwrap()
                .unwrap()
                .polygon;
            let pb = apply::panel_in_size(&imported, &ids[k], &sb.id)
                .unwrap()
                .unwrap()
                .polygon;
            for (p, &j) in pa.points.iter().zip(&corner_indices) {
                let d = p.distance(pb.points[j] + shift);
                assert!(
                    d <= 0.05 * MM,
                    "{panel} size {} corner drifted {:.4} mm",
                    sa.name,
                    d / MM
                );
            }
        }
    }

    // Also importing an external .rul with a >40-char table name trims it to 40 with a note.
    let mut external_table = back_table.clone();
    external_table.name = "EXTERNAL_CAD_VERY_LONG_GRADE_RULE_TABLE_NAME_OVER_FORTY_CHARS".into();
    let mut imported2 = dxf_aama::template::prepare(
        &target,
        &file,
        &selected,
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
    )
    .unwrap()
    .template;
    let ids2: Vec<String> = imported2.panels.iter().map(|p| p.id.clone()).collect();
    let notes = dxf::attach(&mut imported2, &file, &selected, &ids2, &external_table)
        .expect("attach must trim >40-char table name");
    let g2 = imported2.grading.as_ref().unwrap();
    assert!(g2.groups[0].name.chars().count() <= 40);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("40") || n.contains("shortened")),
        "expected note about trimming table name, got {notes:?}"
    );
}

#[derive(Default)]
struct BlockEntities {
    /// Vertices of POLYLINE entities by layer (in drawing units = mm).
    poly_vertices: BTreeMap<u32, Vec<DVec2>>,
    /// POINT entities by layer.
    points: BTreeMap<u32, Vec<DVec2>>,
    /// LINE entities by layer.
    lines: BTreeMap<u32, Vec<[DVec2; 2]>>,
    /// TEXT entities: (layer, position, content).
    texts: Vec<(u32, DVec2, String)>,
}

/// Minimal DXF parser for test assertions: collects block entities with exact layers and coordinates.
fn parse_dxf_block_entities(text: &str) -> Vec<(String, BlockEntities)> {
    let mut pairs = vec![];
    let mut lines = text.lines();
    while let (Some(c), Some(v)) = (lines.next(), lines.next()) {
        if let Ok(code) = c.trim().parse::<i32>() {
            pairs.push((code, v.trim()));
        }
    }
    let mut blocks = vec![];
    let mut in_blocks = false;
    let mut current: Option<(String, BlockEntities)> = None;
    let mut i = 0;
    while i < pairs.len() {
        let (code, val) = pairs[i];
        if code == 0 && val == "SECTION" {
            if let Some((2, name)) = pairs.get(i + 1) {
                in_blocks = *name == "BLOCKS";
            }
            i += 2;
            continue;
        }
        if code == 0 && val == "ENDSEC" {
            in_blocks = false;
            i += 1;
            continue;
        }
        if !in_blocks || code != 0 {
            i += 1;
            continue;
        }
        let kind = val;
        let start = i + 1;
        let mut end = start;
        while end < pairs.len() && pairs[end].0 != 0 {
            end += 1;
        }
        let fields = &pairs[start..end];
        let get_str = |k: i32| fields.iter().find(|(c, _)| *c == k).map(|(_, v)| *v);
        let get_f64 = |k: i32| get_str(k).and_then(|v| v.parse::<f64>().ok());
        let layer = get_str(8).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        match kind {
            "BLOCK" => {
                let name = get_str(2).unwrap_or("").to_string();
                current = Some((name, BlockEntities::default()));
            }
            "ENDBLK" => {
                if let Some(b) = current.take() {
                    blocks.push(b);
                }
            }
            "VERTEX" => {
                if let Some((_, b)) = &mut current
                    && let (Some(x), Some(y)) = (get_f64(10), get_f64(20))
                {
                    b.poly_vertices
                        .entry(layer)
                        .or_default()
                        .push(DVec2::new(x, y));
                }
            }
            "POINT" => {
                if let Some((_, b)) = &mut current
                    && let (Some(x), Some(y)) = (get_f64(10), get_f64(20))
                {
                    b.points.entry(layer).or_default().push(DVec2::new(x, y));
                }
            }
            "LINE" => {
                if let Some((_, b)) = &mut current
                    && let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                        (get_f64(10), get_f64(20), get_f64(11), get_f64(21))
                {
                    b.lines
                        .entry(layer)
                        .or_default()
                        .push([DVec2::new(x1, y1), DVec2::new(x2, y2)]);
                }
            }
            "TEXT" => {
                if let Some((_, b)) = &mut current
                    && let (Some(x), Some(y), Some(s)) = (get_f64(10), get_f64(20), get_str(1))
                {
                    b.texts.push((layer, DVec2::new(x, y), s.to_string()));
                }
            }
            _ => {}
        }
        i = end;
    }
    blocks
}

/// Exported grade rule numbers `# n` are written on their point's layer (1, 14, 11, 8, or 4),
/// never on layer 5; each sits on a vertex/notch of that same layer within 1e-6 m, while the
/// horizontal grade reference line stays on layer 5; re-importing preserves the grading.
#[test]
fn exported_grade_rule_numbers_sit_on_their_point_layer_not_layer_5() {
    use fashioncraft::garment::domain::{Hole, InternalLine};

    let mut t = production_tshirt();
    // Add an internal line and a cutout (with seam allowance) to front; clear seam allowances
    // on back so back tests the cut-only (layer 1) outline path.
    {
        let front = t.panels[0].polygon.as_mut().unwrap();
        front.lines.push(InternalLine {
            id: "dart_guide".into(),
            points: vec![DVec2::new(0.45, 0.25), DVec2::new(0.55, 0.35)],
            tangents: vec![DVec2::ZERO; 2],
            closed: false,
            group: None,
        });
        front.holes.push(Hole {
            // Clockwise in material (u, v) plane.
            points: vec![
                DVec2::new(0.48, 0.42),
                DVec2::new(0.48, 0.46),
                DVec2::new(0.52, 0.46),
                DVec2::new(0.52, 0.42),
            ],
            edges: vec![
                "hole_l".into(),
                "hole_b".into(),
                "hole_r".into(),
                "hole_t".into(),
            ],
        });
        front.seam_allowances.insert("hole_l".into(), 0.005);
        front.seam_allowances.insert("hole_b".into(), 0.005);
        front.seam_allowances.insert("hole_r".into(), 0.005);
        front.seam_allowances.insert("hole_t".into(), 0.005);
    }
    {
        let back = t.panels[1].polygon.as_mut().unwrap();
        back.seam_allowances.clear();
        back.lines.push(InternalLine {
            id: "back_guide".into(),
            points: vec![DVec2::new(0.45, 0.25), DVec2::new(0.55, 0.35)],
            tangents: vec![DVec2::ZERO; 2],
            closed: false,
            group: None,
        });
    }
    t.compile().unwrap();

    let export = dxf::export(
        &t,
        &PieceOptions::default(),
        Units::Millimetres,
        Dialect::Astm,
    )
    .unwrap();
    let table = export.table.clone().unwrap();
    let bytes = dxf_aama::write(
        &export.pieces,
        &WriteOptions {
            dialect: Dialect::Astm,
            units: Units::Millimetres,
            style: t.name.clone(),
            sample_size: table.sample.clone(),
            author: "test".into(),
            created: None,
            grade_rule_table: table.name.clone(),
        },
    )
    .unwrap();
    let dxf_text = String::from_utf8(bytes).unwrap();
    let blocks = parse_dxf_block_entities(&dxf_text);
    assert_eq!(blocks.len(), 2);

    let mut seen_layers = std::collections::BTreeSet::new();
    for (block_name, block) in &blocks {
        // Grade reference line stays on layer 5 and is horizontal.
        let ref_lines = block
            .lines
            .get(&5)
            .unwrap_or_else(|| panic!("{block_name}: missing grade reference line on layer 5"));
        assert_eq!(ref_lines.len(), 1);
        assert!(
            (ref_lines[0][0].y - ref_lines[0][1].y).abs() < 1e-6,
            "{block_name}: grade reference line not horizontal: {:?}",
            ref_lines[0]
        );

        let rule_texts: Vec<&(u32, DVec2, String)> = block
            .texts
            .iter()
            .filter(|(_, _, s)| s.trim().starts_with('#'))
            .collect();
        assert!(!rule_texts.is_empty(), "{block_name}: no # n texts");
        for &(layer, pos, ref text) in rule_texts {
            assert_ne!(
                layer, 5,
                "{block_name}: rule text {text} must not be on layer 5"
            );
            assert!(
                matches!(layer, 1 | 14 | 11 | 8 | 4),
                "{block_name}: rule text {text} on unexpected layer {layer}"
            );
            seen_layers.insert(layer);
            // Must coincide (<= 1e-6 m = 0.001 mm) with a vertex or notch on the SAME layer.
            let candidates = if layer == 4 {
                block.points.get(&4)
            } else {
                block.poly_vertices.get(&layer)
            };
            let min_mm = candidates
                .into_iter()
                .flatten()
                .map(|p| p.distance(pos))
                .fold(f64::INFINITY, f64::min);
            assert!(
                min_mm <= 0.001,
                "{block_name}: rule text {text} on layer {layer} at {pos:?} is {min_mm:.6} mm from nearest geometry on layer {layer}"
            );
        }
    }
    // Verify all five layers were covered across the exported garment.
    for expected_layer in [1u32, 14, 11, 8, 4] {
        assert!(
            seen_layers.contains(&expected_layer),
            "expected grade rules on layer {expected_layer}, saw {seen_layers:?}"
        );
    }
    // Back piece has no seam allowance: no layer-14 rule texts.
    assert!(
        blocks[1]
            .1
            .texts
            .iter()
            .filter(|(_, _, s)| s.trim().starts_with('#'))
            .all(|(layer, _, _)| *layer != 14),
        "piece without seam allowance should write outline rules on layer 1, not 14"
    );

    // Re-importing the exported DXF + .rul preserves the grading.
    let rul_text = rul::write(&table).unwrap();
    let file = dxf_aama::read(&dxf_text, ReadOptions::default()).unwrap();
    let back_table = rul::read(&rul_text).unwrap();
    let mut target = tshirt(&TshirtMeasurements::default(), 0).unwrap();
    target.panels.clear();
    target.seams.clear();
    let fabric = target.fabrics[0].id.clone();
    let edit = dxf_aama::template::prepare(
        &target,
        &file,
        &[0, 1],
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
    )
    .unwrap();
    let mut imported = edit.template;
    let ids: Vec<String> = imported.panels.iter().map(|p| p.id.clone()).collect();
    dxf::attach(&mut imported, &file, &[0, 1], &ids, &back_table).unwrap();
    let orig_group = &t.grading.as_ref().unwrap().groups[0];
    let back_group = &imported.grading.as_ref().unwrap().groups[0];
    for (k, panel) in ["front", "back"].iter().enumerate() {
        let base_poly_a = polygon(&t, panel);
        let base_poly_b = polygon(&imported, &ids[k]);
        let lo = |p: &[DVec2]| p.iter().fold(DVec2::splat(f64::INFINITY), |m, q| m.min(*q));
        let shift = lo(&outline(base_poly_a)) - lo(&outline(base_poly_b));
        let corner_indices: Vec<usize> = base_poly_a
            .points
            .iter()
            .map(|p| {
                base_poly_b
                    .points
                    .iter()
                    .enumerate()
                    .min_by(|(_, x), (_, y)| {
                        p.distance(**x + shift).total_cmp(&p.distance(**y + shift))
                    })
                    .map(|(idx, _)| idx)
                    .unwrap()
            })
            .collect();
        for (sa, sb) in orig_group.sizes.iter().zip(&back_group.sizes) {
            let pa = apply::panel_in_size(&t, panel, &sa.id)
                .unwrap()
                .unwrap()
                .polygon;
            let pb = apply::panel_in_size(&imported, &ids[k], &sb.id)
                .unwrap()
                .unwrap()
                .polygon;
            for (p, &j) in pa.points.iter().zip(&corner_indices) {
                assert!(
                    p.distance(pb.points[j] + shift) < 0.01 * MM,
                    "{panel} size {} corner drifted",
                    sa.name
                );
            }
        }
    }

    // Legacy files that put `# n` on layer 5 still read and grade identically.
    let mut legacy_pieces = export.pieces.clone();
    for piece in &mut legacy_pieces {
        for gp in &mut piece.grade_points {
            if !gp.is_notch() {
                gp.layer = dxf_aama::layer::GRADE_REFERENCE;
            }
        }
    }
    let legacy_bytes = dxf_aama::write(
        &legacy_pieces,
        &WriteOptions {
            dialect: Dialect::Astm,
            units: Units::Millimetres,
            style: t.name.clone(),
            sample_size: table.sample.clone(),
            author: "test".into(),
            created: None,
            grade_rule_table: table.name.clone(),
        },
    )
    .unwrap();
    let legacy_text = String::from_utf8(legacy_bytes).unwrap();
    let legacy_file = dxf_aama::read(&legacy_text, ReadOptions::default()).unwrap();
    assert!(
        legacy_file.pieces[0]
            .grade_points
            .iter()
            .any(|g| g.layer == dxf_aama::layer::GRADE_REFERENCE),
        "legacy layer-5 rule numbers must still be read"
    );
    let mut legacy_imported = dxf_aama::template::prepare(
        &target,
        &legacy_file,
        &[0, 1],
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
    )
    .unwrap()
    .template;
    let legacy_ids: Vec<String> = legacy_imported
        .panels
        .iter()
        .map(|p| p.id.clone())
        .collect();
    dxf::attach(
        &mut legacy_imported,
        &legacy_file,
        &[0, 1],
        &legacy_ids,
        &back_table,
    )
    .unwrap();
    let legacy_group = &legacy_imported.grading.as_ref().unwrap().groups[0];
    for (k, panel) in ["front", "back"].iter().enumerate() {
        let base_a = outline(polygon(&t, panel));
        let base_b = outline(polygon(&legacy_imported, &legacy_ids[k]));
        let lo = |p: &[DVec2]| p.iter().fold(DVec2::splat(f64::INFINITY), |m, q| m.min(*q));
        let shift = lo(&base_a) - lo(&base_b);
        for (sa, sb) in orig_group.sizes.iter().zip(&legacy_group.sizes) {
            let pa = apply::panel_in_size(&t, panel, &sa.id)
                .unwrap()
                .unwrap()
                .polygon;
            let pb = apply::panel_in_size(&legacy_imported, &legacy_ids[k], &sb.id)
                .unwrap()
                .unwrap()
                .polygon;
            for (p, q) in pa.points.iter().zip(&pb.points) {
                assert!(
                    p.distance(*q + shift) < 0.01 * MM,
                    "legacy layer-5 {panel} size {} corner drifted",
                    sa.name
                );
            }
        }
    }
}

/// A curved outline with many vertices, no intermediate turn points, and at least 3 interior
/// grade-rule points with distinct growths: every graded point must become a boundary split
/// and match `base + rule_growth` within 0.05 mm in every size (instead of collapsing into
/// a single least-squares curve bump).
#[test]
fn curved_outline_with_interior_grade_rules_grades_each_point_accurately() {
    use std::fmt::Write as _;

    // 61-sample smooth curve along top edge from (300, 300) to (0, 300): gentle arch with
    // 10 mm seam allowance (cut line on layer 1, sew line on layer 14).
    let samples = 60usize;
    let sew_curve: Vec<(f64, f64)> = (0..=samples)
        .map(|k| {
            let t = k as f64 / samples as f64;
            let x = 300.0 * (1.0 - t);
            let y = 300.0 + 30.0 * (std::f64::consts::PI * t).sin();
            (x, y)
        })
        .collect();
    // Cut line: offset outward by 10 mm along each side and along the arch normal.
    let cut_curve: Vec<(f64, f64)> = (0..=samples)
        .map(|k| {
            let t = k as f64 / samples as f64;
            let x = 300.0 * (1.0 - t);
            let y = 300.0 + 30.0 * (std::f64::consts::PI * t).sin();
            let dx = -300.0;
            let dy = 30.0 * std::f64::consts::PI * (std::f64::consts::PI * t).cos();
            let len = (dx * dx + dy * dy).sqrt();
            // Outward normal for right-to-left top curve is (-dy, dx) / len -> (+y).
            let nx = -dy / len;
            let ny = dx / len;
            (x - nx * 10.0, y - ny * 10.0)
        })
        .collect();

    let mut sew_ring = vec![(0., 0.), (300., 0.)];
    sew_ring.extend_from_slice(&sew_curve);
    let mut cut_ring = vec![(-10., -10.), (310., -10.)];
    cut_ring.extend_from_slice(&cut_curve);

    let write_poly = |out: &mut String, layer: u32, pts: &[(f64, f64)]| {
        writeln!(
            out,
            "0\nPOLYLINE\n8\n{layer}\n66\n1\n10\n0\n20\n0\n30\n0\n70\n1"
        )
        .unwrap();
        for (x, y) in pts {
            writeln!(out, "0\nVERTEX\n8\n{layer}\n10\n{x:.4}\n20\n{y:.4}\n30\n0").unwrap();
        }
        writeln!(out, "0\nSEQEND\n8\n{layer}").unwrap();
    };
    let write_point = |out: &mut String, layer: u32, (x, y): (f64, f64)| {
        writeln!(out, "0\nPOINT\n8\n{layer}\n10\n{x:.4}\n20\n{y:.4}\n30\n0").unwrap();
    };
    let write_rule = |out: &mut String, layer: u32, (x, y): (f64, f64), id: i64| {
        writeln!(
            out,
            "0\nTEXT\n8\n{layer}\n10\n{x:.4}\n20\n{y:.4}\n30\n0\n40\n5\n1\n# {id}"
        )
        .unwrap();
    };

    let mut entities = String::new();
    write_poly(&mut entities, 1, &cut_ring);
    write_poly(&mut entities, 14, &sew_ring);
    // Turn points ONLY at the 4 corners; NO intermediate turn points on the curve.
    for pt in [
        (0., 0.),
        (300., 0.),
        sew_curve[0],
        *sew_curve.last().unwrap(),
        (-10., -10.),
        (310., -10.),
        cut_curve[0],
        *cut_curve.last().unwrap(),
    ] {
        write_point(&mut entities, 2, pt);
    }
    for &pt in &sew_curve[1..sew_curve.len() - 1] {
        write_point(&mut entities, 3, pt);
    }
    for &pt in &cut_curve[1..cut_curve.len() - 1] {
        write_point(&mut entities, 3, pt);
    }
    // Grain line (7) and horizontal grade reference line (5).
    entities.push_str("0\nLINE\n8\n7\n10\n150\n20\n40\n30\n0\n11\n150\n21\n260\n31\n0\n");
    entities.push_str("0\nLINE\n8\n5\n10\n50\n20\n150\n30\n0\n11\n250\n21\n150\n31\n0\n");

    // Grade rules (DXF mm, +Y up): S, M (base = 0,0), L.
    // Three interior vertices on the curve (indices 15, 30, 45) have strongly distinct
    // growths that cannot be represented by a single symmetric cubic bump.
    let graded_specs = [
        ((0., 0.), (-10., -10.), 1i64, (5., 5.), (-5., -5.)),
        ((300., 0.), (310., -10.), 2, (-5., 5.), (5., -5.)),
        (sew_curve[0], cut_curve[0], 3, (-6., -4.), (6., 4.)),
        (sew_curve[15], cut_curve[15], 10, (-2., -15.), (2., 15.)),
        (sew_curve[30], cut_curve[30], 11, (-10., -2.), (10., 2.)),
        (sew_curve[45], cut_curve[45], 12, (4., -16.), (-4., 16.)),
        (
            *sew_curve.last().unwrap(),
            *cut_curve.last().unwrap(),
            4,
            (6., -4.),
            (-6., 4.),
        ),
    ];
    for &(sew_pt, cut_pt, id, _, _) in &graded_specs {
        write_rule(&mut entities, 14, sew_pt, id);
        write_rule(&mut entities, 1, cut_pt, id);
    }

    let dxf_text = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n0\nENDSEC\n\
         0\nSECTION\n2\nBLOCKS\n\
         0\nBLOCK\n8\n0\n2\nCURVED_FRONT_M\n70\n0\n10\n0\n20\n0\n30\n0\n3\nCURVED_FRONT_M\n\
         {entities}\
         0\nTEXT\n8\n1\n10\n40\n20\n180\n30\n0\n40\n5\n1\nPiece Name: CurvedFront\n\
         0\nTEXT\n8\n1\n10\n40\n20\n170\n30\n0\n40\n5\n1\nQuantity: 1,0\n\
         0\nTEXT\n8\n1\n10\n40\n20\n160\n30\n0\n40\n5\n1\nSize: M\n\
         0\nENDBLK\n8\n0\n\
         0\nENDSEC\n\
         0\nSECTION\n2\nENTITIES\n\
         0\nTEXT\n8\n1\n10\n0\n20\n-20\n30\n0\n40\n5\n1\nStyle Name: Curved Grading\n\
         0\nTEXT\n8\n1\n10\n0\n20\n-30\n30\n0\n40\n5\n1\nSample Size: M\n\
         0\nTEXT\n8\n1\n10\n0\n20\n-40\n30\n0\n40\n5\n1\nGrade Rule Table: CURVED_GRADING\n\
         0\nTEXT\n8\n1\n10\n0\n20\n-50\n30\n0\n40\n5\n1\nUnits: METRIC\n\
         0\nINSERT\n8\n1\n2\nCURVED_FRONT_M\n10\n0\n20\n0\n30\n0\n\
         0\nENDSEC\n0\nEOF\n"
    );

    let mut rul_text = String::from(
        "AUTHOR: Handmade;Test;1.0\n\
         CREATION DATE: 12-12-2026\n\
         CREATION TIME: 12:00\n\
         UNITS: METRIC\n\
         GRADE RULE TABLE: CURVED_GRADING\n\
         NUMBER OF SIZES: 3\n\
         SIZE LIST: S M L\n\
         SAMPLE SIZE: M\n",
    );
    for &(_, _, id, (sx, sy), (lx, ly)) in &graded_specs {
        writeln!(
            rul_text,
            "RULE: DELTA {id}\n{sx:.2}, {sy:.2} 0.00, 0.00 {lx:.2}, {ly:.2}"
        )
        .unwrap();
    }
    rul_text.push_str("END\n");

    let file = dxf_aama::read(&dxf_text, ReadOptions::default()).unwrap();
    let table = rul::read(&rul_text).unwrap();

    let mut target = tshirt(&TshirtMeasurements::default(), 0).unwrap();
    target.panels.clear();
    target.seams.clear();
    let fabric = target.fabrics[0].id.clone();
    let edit = dxf_aama::template::prepare_with_rules(
        &target,
        &file,
        &[0],
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
        Some(&table),
    )
    .unwrap();
    let mut imported = edit.template;
    let ids: Vec<String> = imported.panels.iter().map(|p| p.id.clone()).collect();
    dxf::attach(&mut imported, &file, &[0], &ids, &table).unwrap();

    // Map base DXF coordinates to the imported panel's material frame.
    let sew_pts = &file.pieces[0].sew_line().points;
    let lo = sew_pts
        .iter()
        .fold(DVec2::splat(f64::INFINITY), |m, p| m.min(*p));
    let hi = sew_pts
        .iter()
        .fold(DVec2::splat(f64::NEG_INFINITY), |m, p| m.max(*p));
    let to_mat = |(x_mm, y_mm): (f64, f64)| DVec2::new(x_mm * MM - lo.x, hi.y - y_mm * MM);

    let base_poly = polygon(&imported, &ids[0]);
    let group_id = imported.grading.as_ref().unwrap().groups[0].id.clone();

    for (size_name, size_idx) in [("S", 0usize), ("M", 1), ("L", 2)] {
        let sid = size_id(&imported, size_name);
        let sized = template_in_size(&imported, &group_id, &sid).unwrap();
        let graded_poly = polygon(&sized, &ids[0]);
        // Undo any positive-bounds translation applied by `template_in_size` by comparing
        // relative to corner 0 (or via `panel_in_size` shift).
        let unshifted = apply::panel_in_size(&imported, &ids[0], &sid)
            .unwrap()
            .unwrap()
            .polygon;
        let shift = unshifted.points[0] - graded_poly.points[0];

        for &(sew_pt, _, id, s_delta, l_delta) in &graded_specs {
            let base_mat = to_mat(sew_pt);
            let growth_dxf = match size_idx {
                0 => DVec2::new(s_delta.0, s_delta.1) * MM,
                1 => DVec2::ZERO,
                _ => DVec2::new(l_delta.0, l_delta.1) * MM,
            };
            // DXF +Y up -> material +Y down.
            let growth_mat = DVec2::new(growth_dxf.x, -growth_dxf.y);
            let expected = base_mat + growth_mat;

            // The graded point must exist on the graded outline at `base + growth` <= 0.05 mm.
            let graded_outline = outline(graded_poly);
            let nearest_on_outline = (0..graded_outline.len())
                .map(|i| {
                    let a = graded_outline[i] + shift;
                    let b = graded_outline[(i + 1) % graded_outline.len()] + shift;
                    let d = b - a;
                    let t = ((expected - a).dot(d) / d.length_squared().max(1e-300)).clamp(0., 1.);
                    expected.distance(a + d * t)
                })
                .fold(f64::INFINITY, f64::min);
            assert!(
                nearest_on_outline <= 0.05 * MM,
                "size {size_name}, rule #{id}: graded outline missed target by {:.4} mm (limit 0.05 mm)",
                nearest_on_outline / MM
            );

            // And each graded rule point must be an actual boundary vertex of `base_poly`
            // so it moves as a corner to `base + growth` <= 0.05 mm.
            let corner_idx = base_poly
                .points
                .iter()
                .position(|p| p.distance(base_mat) <= 0.05 * MM)
                .unwrap_or_else(|| {
                    panic!(
                        "rule #{id} at {base_mat:?} is not a boundary endpoint of the imported panel"
                    )
                });
            let actual = graded_poly.points[corner_idx] + shift;
            let err = actual.distance(expected);
            assert!(
                err <= 0.05 * MM,
                "size {size_name}, rule #{id}: graded vertex drifted {:.4} mm (limit 0.05 mm)",
                err / MM
            );
        }
    }
}

fn assert_templates_equal(a: &GarmentTemplate, b: &GarmentTemplate, tol: f64, label: &str) {
    assert_eq!(a.panels.len(), b.panels.len(), "{label}: panel count");
    for (pa, pb) in a.panels.iter().zip(&b.panels) {
        assert_eq!(pa.id, pb.id, "{label}: panel id");
        let (Some(ga), Some(gb)) = (&pa.polygon, &pb.polygon) else {
            assert_eq!(pa.polygon.is_some(), pb.polygon.is_some(), "{label}");
            continue;
        };
        assert_eq!(
            ga.points.len(),
            gb.points.len(),
            "{label} {}: points",
            pa.id
        );
        for (i, (p, q)) in ga.points.iter().zip(&gb.points).enumerate() {
            assert!(
                p.distance(*q) < tol,
                "{label} {} point {i} ({}) moved: {p:?} vs {q:?}",
                pa.id,
                ga.edges[i]
            );
        }
        assert_eq!(
            ga.curves.len(),
            gb.curves.len(),
            "{label} {}: curves",
            pa.id
        );
        for (edge, ca) in &ga.curves {
            let cb = gb.curves.get(edge).expect("same curve edge");
            for k in 0..2 {
                assert!(
                    ca[k].distance(cb[k]) < tol,
                    "{label} {} curve {edge}[{k}] moved: {:?} vs {:?}",
                    pa.id,
                    ca[k],
                    cb[k]
                );
            }
        }
        assert_eq!(ga.holes.len(), gb.holes.len(), "{label} {}: holes", pa.id);
        for (ha, hb) in ga.holes.iter().zip(&gb.holes) {
            for (p, q) in ha.points.iter().zip(&hb.points) {
                assert!(p.distance(*q) < tol, "{label} {} hole point moved", pa.id);
            }
        }
        assert_eq!(ga.lines.len(), gb.lines.len(), "{label} {}: lines", pa.id);
        for (la, lb) in ga.lines.iter().zip(&gb.lines) {
            for (p, q) in la.points.iter().zip(&lb.points) {
                assert!(p.distance(*q) < tol, "{label} {} line point moved", pa.id);
            }
        }
        assert_eq!(
            ga.notches.len(),
            gb.notches.len(),
            "{label} {}: notches",
            pa.id
        );
        for (edge, na) in &ga.notches {
            let nb = gb.notches.get(edge).expect("same notch edge");
            assert_eq!(
                na.len(),
                nb.len(),
                "{label} {} notch count on {edge}",
                pa.id
            );
            for (x, y) in na.iter().zip(nb) {
                assert!(
                    (x.at - y.at).abs() < tol,
                    "{label} {} notch on {edge} moved: {} vs {}",
                    pa.id,
                    x.at,
                    y.at
                );
            }
        }
    }
    assert_eq!(a.graphics.len(), b.graphics.len(), "{label}: graphics");
    for (ga, gb) in a.graphics.iter().zip(&b.graphics) {
        assert_eq!(ga.id, gb.id, "{label}: graphic id");
        assert!(
            ga.center_m.distance(gb.center_m) < tol,
            "{label} graphic {} center moved: {:?} vs {:?}",
            ga.id,
            ga.center_m,
            gb.center_m
        );
        assert!(
            ga.size_m.distance(gb.size_m) < tol,
            "{label} graphic {} size moved: {:?} vs {:?}",
            ga.id,
            ga.size_m,
            gb.size_m
        );
    }
}

#[test]
fn removing_a_size_preserves_every_other_size_across_groups_and_step_rules() {
    let mut t = graded_tshirt();
    // Curve on both front and back, plus notches and graphics on both panels.
    for panel in ["front", "back"] {
        let idx = index(&t, panel, "side-right");
        let poly = t
            .panels
            .iter_mut()
            .find(|p| p.id == panel)
            .unwrap()
            .polygon
            .as_mut()
            .unwrap();
        let (u, h) = (poly.points[idx], poly.points[idx + 1]);
        poly.curves.insert(
            "side-right".into(),
            [
                u + (h - u) / 3. - DVec2::new(0.012, 0.),
                u + (h - u) * 2. / 3. - DVec2::new(0.012, 0.),
            ],
        );
        poly.notches.insert(
            "side-right".into(),
            vec![Notch::new(0.5, 0.005, NotchKind::Slit)],
        );
    }
    for (id, panel) in [("logo-front", "front"), ("logo-back", "back")] {
        t.graphics.push(GraphicPlacement {
            id: id.into(),
            panel_id: panel.into(),
            asset_id: "asset".into(),
            center_m: DVec2::new(0.30, 0.30),
            size_m: DVec2::new(0.08, 0.05),
            rotation_degrees: 0.,
            side: GraphicSide::Front,
            opacity: 1.,
        });
    }

    let g = t.grading.as_mut().unwrap();
    let g1 = g.groups[0].id.clone(); // sizes s1(S), s2(M base), s3(L), s4(XL)
    // Add a second group sharing the exact same size IDs s1..s4, assigned to "back".
    let g2 = g.add_group("BackGroup", &["XS", "S", "M", "L"], 1).unwrap();
    g.assign(&["back".into()], &g2).unwrap();

    // Give front (g1) a stepped curve rule, a notch rule, and a graphic rule.
    g.set_step(
        &Target::Curve {
            panel: "front".into(),
            edge: "side-right".into(),
        },
        DVec2::new(-2., 0.5) * MM,
    )
    .unwrap();
    g.set_notch_rule(
        "front",
        NotchRule {
            edge: "side-right".into(),
            at: 0.5,
            mode: NotchMode::FromStart,
            deltas: BTreeMap::from([
                ("s1".into(), -2. * MM),
                ("s3".into(), 3. * MM),
                ("s4".into(), 6. * MM),
            ]),
        },
    )
    .unwrap();
    g.set_graphic_rule(
        "logo-front",
        fashioncraft::garment::grading::GraphicRule {
            offsets: BTreeMap::from([
                ("s1".into(), DVec2::new(-2., 0.) * MM),
                ("s3".into(), DVec2::new(2., 1.) * MM),
                ("s4".into(), DVec2::new(4., 2.) * MM),
            ]),
            scales: BTreeMap::from([("s1".into(), 0.9), ("s3".into(), 1.1), ("s4".into(), 1.2)]),
        },
    )
    .unwrap();

    // Give back (g2) per-size deltas on s3 (the ID we will remove from g1!), a curve rule,
    // a notch rule, and a graphic rule on s3.
    g.set_delta(&point("back", "hem"), "s3", DVec2::new(14., 22.) * MM)
        .unwrap();
    g.set_delta(
        &Target::Curve {
            panel: "back".into(),
            edge: "side-right".into(),
        },
        "s3",
        DVec2::new(-5., 0.) * MM,
    )
    .unwrap();
    g.set_notch_rule(
        "back",
        NotchRule {
            edge: "side-right".into(),
            at: 0.5,
            mode: NotchMode::FromEnd,
            deltas: BTreeMap::from([("s3".into(), 4. * MM), ("s4".into(), 8. * MM)]),
        },
    )
    .unwrap();
    g.set_graphic_rule(
        "logo-back",
        fashioncraft::garment::grading::GraphicRule {
            offsets: BTreeMap::from([
                ("s3".into(), DVec2::new(7., -3.) * MM),
                ("s4".into(), DVec2::new(12., -6.) * MM),
            ]),
            scales: BTreeMap::from([("s3".into(), 1.35), ("s4".into(), 1.5)]),
        },
    )
    .unwrap();

    // Snapshot every (group, size) template before removing s3 from g1.
    let mut before: BTreeMap<(String, String), GarmentTemplate> = BTreeMap::new();
    for group in &t.grading.as_ref().unwrap().groups {
        for size in &group.sizes {
            let snap = template_in_size(&t, &group.id, &size.id).unwrap();
            before.insert((group.id.clone(), size.id.clone()), snap);
        }
    }

    // Remove intermediate size s3 ("L") from g1; XL (s4) in g1 has step rules, and g2 has s3!
    t.grading.as_mut().unwrap().remove_size(&g1, "s3").unwrap();

    // Every remaining size in EVERY group must match point-for-point within 1e-12.
    for group in &t.grading.as_ref().unwrap().groups {
        for size in &group.sizes {
            let after = template_in_size(&t, &group.id, &size.id).unwrap();
            let prev = &before[&(group.id.clone(), size.id.clone())];
            assert_templates_equal(
                prev,
                &after,
                1e-12,
                &format!(
                    "after remove_size({g1}, s3): group {} size {}",
                    group.id, size.id
                ),
            );
        }
    }

    // Also verify after sanitize (as the UI calls sanitize right after remove_size).
    let template_for_sanitize = t.clone();
    t.grading.as_mut().unwrap().sanitize(&template_for_sanitize);
    for group in &t.grading.as_ref().unwrap().groups {
        for size in &group.sizes {
            let after = template_in_size(&t, &group.id, &size.id).unwrap();
            let prev = &before[&(group.id.clone(), size.id.clone())];
            assert_templates_equal(
                prev,
                &after,
                1e-12,
                &format!("after sanitize: group {} size {}", group.id, size.id),
            );
        }
    }

    // Also test removing an intermediate size BELOW base (add XS to g1 with step rules, base M,
    // remove S): XS must keep its -2*step geometry.
    let mut t2 = graded_tshirt();
    let g2_mut = t2.grading.as_mut().unwrap();
    let gid = g2_mut.groups[0].id.clone();
    let xs = g2_mut.insert_size(&gid, "XS", 0).unwrap();
    let s = g2_mut.groups[0]
        .sizes
        .iter()
        .find(|sz| sz.name == "S")
        .unwrap()
        .id
        .clone();
    let before_t2: BTreeMap<String, GarmentTemplate> = t2.grading.as_ref().unwrap().groups[0]
        .sizes
        .iter()
        .map(|sz| (sz.id.clone(), template_in_size(&t2, &gid, &sz.id).unwrap()))
        .collect();
    t2.grading.as_mut().unwrap().remove_size(&gid, &s).unwrap();
    for sz in &t2.grading.as_ref().unwrap().groups[0].sizes {
        let after = template_in_size(&t2, &gid, &sz.id).unwrap();
        assert_templates_equal(
            &before_t2[&sz.id],
            &after,
            1e-12,
            &format!("after removing size below base (XS={xs}): {}", sz.id),
        );
    }
}

/// Build a handmade DXF-ASTM piece (300 x 200 mm) whose top edge is a 100-sample S-curve
/// between two turn points at `(300, 200)` and `(0, 200)`, with `# n` written on EVERY
/// outline vertex (4 corners + 98 interior curve samples):
/// - corners `(0,0)`, `(300,0)`, `(300,200)`, `(0,200)` carry rules `# 1..# 4`
/// - interior curve sample 33 carries rule `# 10`
/// - the other 97 interior curve samples carry rule `# 20`
fn dense_graded_s_curve_dxf() -> (String, Vec<(f64, f64)>) {
    use std::fmt::Write as _;
    let curve: Vec<(f64, f64)> = (0..100)
        .map(|k| {
            let t = k as f64 / 99.0;
            let x = 300.0 * (1.0 - t);
            let y = 200.0 + 25.0 * (std::f64::consts::TAU * t).sin();
            (x, y)
        })
        .collect();
    let mut ring = vec![(0., 0.), (300., 0.)];
    ring.extend_from_slice(&curve);

    let mut entities = String::new();
    writeln!(
        entities,
        "0\nPOLYLINE\n8\n1\n66\n1\n10\n0\n20\n0\n30\n0\n70\n1"
    )
    .unwrap();
    for (x, y) in &ring {
        writeln!(entities, "0\nVERTEX\n8\n1\n10\n{x:.4}\n20\n{y:.4}\n30\n0").unwrap();
    }
    writeln!(entities, "0\nSEQEND\n8\n1").unwrap();
    // Turn points ONLY at the 4 corners.
    for (x, y) in [(0., 0.), (300., 0.), curve[0], *curve.last().unwrap()] {
        writeln!(entities, "0\nPOINT\n8\n2\n10\n{x:.4}\n20\n{y:.4}\n30\n0").unwrap();
    }
    // Curve points on all 98 interior samples.
    for &(x, y) in &curve[1..curve.len() - 1] {
        writeln!(entities, "0\nPOINT\n8\n3\n10\n{x:.4}\n20\n{y:.4}\n30\n0").unwrap();
    }
    // Grain line (7) and horizontal grade reference line (5).
    entities.push_str("0\nLINE\n8\n7\n10\n150\n20\n40\n30\n0\n11\n150\n21\n160\n31\n0\n");
    entities.push_str("0\nLINE\n8\n5\n10\n50\n20\n100\n30\n0\n11\n250\n21\n100\n31\n0\n");

    let write_rule = |out: &mut String, (x, y): (f64, f64), id: i64| {
        writeln!(
            out,
            "0\nTEXT\n8\n1\n10\n{x:.4}\n20\n{y:.4}\n30\n0\n40\n5\n1\n# {id}"
        )
        .unwrap();
    };
    write_rule(&mut entities, (0., 0.), 1);
    write_rule(&mut entities, (300., 0.), 2);
    write_rule(&mut entities, curve[0], 3);
    write_rule(&mut entities, *curve.last().unwrap(), 4);
    for (k, &pt) in curve.iter().enumerate().skip(1).take(curve.len() - 2) {
        let id = if k == 33 { 10 } else { 20 };
        write_rule(&mut entities, pt, id);
    }

    let dxf = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n0\nENDSEC\n\
         0\nSECTION\n2\nBLOCKS\n\
         0\nBLOCK\n8\n0\n2\nDENSE_SCURVE_M\n70\n0\n10\n0\n20\n0\n30\n0\n3\nDENSE_SCURVE_M\n\
         {entities}\
         0\nTEXT\n8\n1\n10\n40\n20\n120\n30\n0\n40\n5\n1\nPiece Name: DenseSCurve\n\
         0\nTEXT\n8\n1\n10\n40\n20\n110\n30\n0\n40\n5\n1\nQuantity: 1,0\n\
         0\nTEXT\n8\n1\n10\n40\n20\n100\n30\n0\n40\n5\n1\nSize: M\n\
         0\nENDBLK\n8\n0\n\
         0\nENDSEC\n\
         0\nSECTION\n2\nENTITIES\n\
         0\nTEXT\n8\n1\n10\n0\n20\n-20\n30\n0\n40\n5\n1\nStyle Name: Dense Curve\n\
         0\nTEXT\n8\n1\n10\n0\n20\n-30\n30\n0\n40\n5\n1\nSample Size: M\n\
         0\nTEXT\n8\n1\n10\n0\n20\n-40\n30\n0\n40\n5\n1\nGrade Rule Table: DENSE_CURVE\n\
         0\nTEXT\n8\n1\n10\n0\n20\n-50\n30\n0\n40\n5\n1\nUnits: METRIC\n\
         0\nINSERT\n8\n1\n2\nDENSE_SCURVE_M\n10\n0\n20\n0\n30\n0\n\
         0\nENDSEC\n0\nEOF\n"
    );
    (dxf, curve)
}

/// With a `.rul` where only one interior curve point (`# 10` at sample 33) moves and the
/// other 97 interior points have zero growth (`# 20`), the curve splits at that moving
/// point without shattering into 99 straight segments, notes the 97 ignored points, and
/// grades every moving point within <= 0.05 mm.
#[test]
fn dense_curve_rules_with_one_moving_interior_point_split_only_there() {
    let (dxf_text, curve) = dense_graded_s_curve_dxf();
    let rul_text = "\
AUTHOR: Handmade;Test;1.0
CREATION DATE: 12-12-2026
CREATION TIME: 12:00
UNITS: METRIC
GRADE RULE TABLE: DENSE_CURVE
NUMBER OF SIZES: 3
SIZE LIST: S M L
SAMPLE SIZE: M
RULE: DELTA 1
-5.00, -5.00 0.00, 0.00 5.00, 5.00
RULE: DELTA 2
5.00, -5.00 0.00, 0.00 -5.00, 5.00
RULE: DELTA 3
6.00, -4.00 0.00, 0.00 -6.00, 4.00
RULE: DELTA 4
-6.00, -4.00 0.00, 0.00 6.00, 4.00
RULE: DELTA 10
2.00, -14.00 0.00, 0.00 -2.00, 14.00
RULE: DELTA 20
0.00, 0.00 0.00, 0.00 0.00, 0.00
END
";
    let file = dxf_aama::read(&dxf_text, ReadOptions::default()).unwrap();
    let table = rul::read(rul_text).unwrap();

    let converted = dxf_aama::template::convert_with_rules(&file.pieces[0], Some(&table)).unwrap();
    let curve_edges = converted.polygon.points.len().saturating_sub(3);
    assert!(
        curve_edges <= 8,
        "curve with only 1 moving interior grade point should stay compact (<= 8 curve edges), got {curve_edges}"
    );
    assert!(
        converted
            .notes
            .iter()
            .any(|n| n.contains("97") && n.to_lowercase().contains("grade")),
        "expected note reporting 97 ignored stationary grade points, got {:?}",
        converted.notes
    );

    let mut target = tshirt(&TshirtMeasurements::default(), 0).unwrap();
    target.panels.clear();
    target.seams.clear();
    let fabric = target.fabrics[0].id.clone();
    let edit = dxf_aama::template::prepare_with_rules(
        &target,
        &file,
        &[0],
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
        Some(&table),
    )
    .unwrap();
    let mut imported = edit.template;
    let ids: Vec<String> = imported.panels.iter().map(|p| p.id.clone()).collect();
    dxf::attach(&mut imported, &file, &[0], &ids, &table).unwrap();

    let sew_pts = &file.pieces[0].sew_line().points;
    let lo = sew_pts
        .iter()
        .fold(DVec2::splat(f64::INFINITY), |m, p| m.min(*p));
    let hi = sew_pts
        .iter()
        .fold(DVec2::splat(f64::NEG_INFINITY), |m, p| m.max(*p));
    let to_mat = |(x_mm, y_mm): (f64, f64)| DVec2::new(x_mm * MM - lo.x, hi.y - y_mm * MM);

    let base_poly = polygon(&imported, &ids[0]);
    let ungraded = dxf_aama::template::convert(&file.pieces[0]).unwrap();
    // Without the rule table, piecewise cubic fitting does NOT split at sample 33.
    assert!(
        ungraded
            .polygon
            .points
            .iter()
            .all(|p| p.distance(to_mat(curve[33])) > 0.5 * MM),
        "expected ungraded fit not to split at sample 33"
    );
    let moving_specs = [
        ((0., 0.), 1i64, (-5., -5.), (5., 5.)),
        ((300., 0.), 2, (5., -5.), (-5., 5.)),
        (curve[0], 3, (6., -4.), (-6., 4.)),
        (curve[33], 10, (2., -14.), (-2., 14.)),
        (*curve.last().unwrap(), 4, (-6., -4.), (6., 4.)),
    ];
    // Sample 33 must be an exact boundary vertex of base_poly.
    let moving_idx = base_poly
        .points
        .iter()
        .position(|p| p.distance(to_mat(curve[33])) <= 1e-6)
        .expect("moving interior point (sample 33) must be an exact boundary split");
    let _ = moving_idx;

    let group_id = imported.grading.as_ref().unwrap().groups[0].id.clone();
    for (size_name, size_idx) in [("S", 0usize), ("M", 1), ("L", 2)] {
        let sid = size_id(&imported, size_name);
        let sized = template_in_size(&imported, &group_id, &sid).unwrap();
        let graded_poly = polygon(&sized, &ids[0]);
        let unshifted = apply::panel_in_size(&imported, &ids[0], &sid)
            .unwrap()
            .unwrap()
            .polygon;
        let shift = unshifted.points[0] - graded_poly.points[0];
        for &(pt, id, s_delta, l_delta) in &moving_specs {
            let base_mat = to_mat(pt);
            let g_dxf = match size_idx {
                0 => DVec2::new(s_delta.0, s_delta.1) * MM,
                1 => DVec2::ZERO,
                _ => DVec2::new(l_delta.0, l_delta.1) * MM,
            };
            let expected = base_mat + DVec2::new(g_dxf.x, -g_dxf.y);
            let corner_idx = base_poly
                .points
                .iter()
                .position(|p| p.distance(base_mat) <= 0.05 * MM)
                .unwrap_or_else(|| panic!("rule #{id} must be an exact corner"));
            let actual = graded_poly.points[corner_idx] + shift;
            let err = actual.distance(expected);
            assert!(
                err <= 0.05 * MM,
                "size {size_name}, rule #{id}: graded vertex drifted {:.4} mm (limit 0.05 mm)",
                err / MM
            );
        }
    }

    // Export and re-import: graded vertices stay identical within <= 0.05 mm.
    let export = dxf::export(
        &imported,
        &PieceOptions::default(),
        Units::Millimetres,
        Dialect::Astm,
    )
    .unwrap();
    let exp_table = export.table.unwrap();
    let exp_bytes = dxf_aama::write(
        &export.pieces,
        &WriteOptions {
            dialect: Dialect::Astm,
            units: Units::Millimetres,
            style: imported.name.clone(),
            sample_size: exp_table.sample.clone(),
            author: "test".into(),
            created: None,
            grade_rule_table: exp_table.name.clone(),
        },
    )
    .unwrap();
    let exp_file = dxf_aama::read(
        &String::from_utf8(exp_bytes).unwrap(),
        ReadOptions::default(),
    )
    .unwrap();
    let exp_rul = rul::read(&rul::write(&exp_table).unwrap()).unwrap();
    let mut reimported = dxf_aama::template::prepare_with_rules(
        &target,
        &exp_file,
        &[0],
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
        Some(&exp_rul),
    )
    .unwrap()
    .template;
    let re_ids: Vec<String> = reimported.panels.iter().map(|p| p.id.clone()).collect();
    dxf::attach(&mut reimported, &exp_file, &[0], &re_ids, &exp_rul).unwrap();
    let re_base = polygon(&reimported, &re_ids[0]);
    let lo_a = outline(base_poly)
        .iter()
        .fold(DVec2::splat(f64::INFINITY), |m, q| m.min(*q));
    let lo_b = outline(re_base)
        .iter()
        .fold(DVec2::splat(f64::INFINITY), |m, q| m.min(*q));
    let frame_shift = lo_a - lo_b;
    let corner_indices: Vec<usize> = base_poly
        .points
        .iter()
        .map(|p| {
            re_base
                .points
                .iter()
                .enumerate()
                .min_by(|(_, x), (_, y)| {
                    p.distance(**x + frame_shift)
                        .total_cmp(&p.distance(**y + frame_shift))
                })
                .map(|(idx, _)| idx)
                .unwrap()
        })
        .collect();
    for size_name in ["S", "M", "L"] {
        let sa = size_id(&imported, size_name);
        let sb = size_id(&reimported, size_name);
        let pa = apply::panel_in_size(&imported, &ids[0], &sa)
            .unwrap()
            .unwrap()
            .polygon;
        let pb = apply::panel_in_size(&reimported, &re_ids[0], &sb)
            .unwrap()
            .unwrap()
            .polygon;
        for (p, &j) in pa.points.iter().zip(&corner_indices) {
            let err = p.distance(pb.points[j] + frame_shift);
            assert!(
                err <= 0.05 * MM,
                "reimported size {size_name} corner drifted {:.4} mm (limit 0.05 mm)",
                err / MM
            );
        }
        // Every vertex of the reimported graded panel also sits within <= 0.05 mm of the
        // true graded cubic curve of `imported` (evaluated at 1 um flatness).
        let mut dense_pa = vec![];
        for i in 0..pa.points.len() {
            let a = pa.points[i];
            let b = pa.points[(i + 1) % pa.points.len()];
            if let Some(&[c1, c2]) = pa.curves.get(&pa.edges[i]) {
                let pts = fashioncraft::garment::curves::flatten([a, c1, c2, b], 1e-6).unwrap();
                dense_pa.extend_from_slice(&pts[..pts.len() - 1]);
            } else {
                dense_pa.push(a);
            }
        }
        let pb_verts: Vec<DVec2> = pb.points.iter().map(|p| *p + frame_shift).collect();
        let d = gap(&pb_verts, &dense_pa);
        assert!(
            d <= 0.05 * MM,
            "reimported size {size_name} vertex drifted {:.4} mm from graded curve (limit 0.05 mm)",
            d / MM
        );
    }
}

/// With a `.rul` where every rule is zero in all sizes, none of the 98 interior curve
/// grade points splits the curve: it keeps the piecewise cubic fit (<= 8 curve edges,
/// <= 0.1 mm from the samples) and notes the 98 ignored stationary points.
#[test]
fn dense_curve_rules_with_zero_growth_do_not_split_curve() {
    let (dxf_text, curve) = dense_graded_s_curve_dxf();
    let rul_text = "\
AUTHOR: Handmade;Test;1.0
CREATION DATE: 12-12-2026
CREATION TIME: 12:00
UNITS: METRIC
GRADE RULE TABLE: DENSE_CURVE
NUMBER OF SIZES: 3
SIZE LIST: S M L
SAMPLE SIZE: M
RULE: DELTA 1
0.00, 0.00 0.00, 0.00 0.00, 0.00
RULE: DELTA 2
0.00, 0.00 0.00, 0.00 0.00, 0.00
RULE: DELTA 3
0.00, 0.00 0.00, 0.00 0.00, 0.00
RULE: DELTA 4
0.00, 0.00 0.00, 0.00 0.00, 0.00
RULE: DELTA 10
0.00, 0.00 0.00, 0.00 0.00, 0.00
RULE: DELTA 20
0.00, 0.00 0.00, 0.00 0.00, 0.00
END
";
    let file = dxf_aama::read(&dxf_text, ReadOptions::default()).unwrap();
    let table = rul::read(rul_text).unwrap();

    let ungraded = dxf_aama::template::convert(&file.pieces[0]).unwrap();
    let converted = dxf_aama::template::convert_with_rules(&file.pieces[0], Some(&table)).unwrap();
    let curve_edges = converted.polygon.points.len().saturating_sub(3);
    assert!(
        curve_edges <= 8,
        "zero-growth rules must not split the S-curve; expected <= 8 curve edges, got {curve_edges}"
    );
    assert_eq!(
        converted.polygon.points.len(),
        ungraded.polygon.points.len(),
        "zero-growth rules must produce the exact same splits as no .rul"
    );
    assert!(
        converted
            .notes
            .iter()
            .any(|n| n.contains("98") && n.to_lowercase().contains("grade")),
        "expected note reporting 98 ignored stationary grade points, got {:?}",
        converted.notes
    );

    // Sample-to-curve distance <= 0.1 mm.
    let sew = &file.pieces[0].cut.points;
    let lo = sew
        .iter()
        .fold(DVec2::splat(f64::INFINITY), |m, p| m.min(*p));
    let hi = sew
        .iter()
        .fold(DVec2::splat(f64::NEG_INFINITY), |m, p| m.max(*p));
    let to_mat = |(x_mm, y_mm): (f64, f64)| DVec2::new(x_mm * MM - lo.x, hi.y - y_mm * MM);
    let curve_mat: Vec<DVec2> = curve.iter().map(|&pt| to_mat(pt)).collect();
    let poly = &converted.polygon;
    let mut dense = vec![];
    for i in 0..poly.points.len() {
        let a = poly.points[i];
        let b = poly.points[(i + 1) % poly.points.len()];
        if let Some(&[c1, c2]) = poly.curves.get(&poly.edges[i]) {
            let pts = fashioncraft::garment::curves::flatten([a, c1, c2, b], 1e-6).unwrap();
            dense.extend_from_slice(&pts[..pts.len() - 1]);
        } else {
            dense.push(a);
        }
    }
    let worst = gap(&curve_mat, &dense);
    assert!(
        worst <= 0.1 * MM,
        "zero-growth S-curve sample error {:.4} mm exceeds 0.1 mm",
        worst / MM
    );

    // Prepare + attach succeeds and every size matches the base size.
    let mut target = tshirt(&TshirtMeasurements::default(), 0).unwrap();
    target.panels.clear();
    target.seams.clear();
    let fabric = target.fabrics[0].id.clone();
    let mut imported = dxf_aama::template::prepare_with_rules(
        &target,
        &file,
        &[0],
        &fabric,
        Default::default(),
        glam::DVec3::ZERO,
        Some(&table),
    )
    .unwrap()
    .template;
    let ids: Vec<String> = imported.panels.iter().map(|p| p.id.clone()).collect();
    dxf::attach(&mut imported, &file, &[0], &ids, &table).unwrap();
    let base_outline = outline(polygon(&imported, &ids[0]));
    for size_name in ["S", "M", "L"] {
        let sid = size_id(&imported, size_name);
        let sized_poly = apply::panel_in_size(&imported, &ids[0], &sid)
            .unwrap()
            .unwrap()
            .polygon;
        let d = gap(&base_outline, &outline(&sized_poly));
        assert!(
            d <= 1e-9,
            "zero-growth size {size_name} moved by {:.6} mm",
            d / MM
        );
    }
}
