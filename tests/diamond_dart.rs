//! Diamond dart: a diamond hole whose upper legs and lower legs are sewn together closes
//! into a dart; its side corners come together when the cloth settles.
use fashioncraft::{
    authoring::{self, Command},
    avatar::SurfaceMesh,
    garment::{
        GarmentTemplate,
        domain::Hole,
        dxf_aama::{self, Dialect, ReadOptions, Units, template::PieceOptions},
        export,
        meshing::MeshingSettings,
        presets::{self, GarmentKind},
        print_pdf::{Paper, PrintOptions, print_pattern_pdf},
        shapes::Primitive,
    },
    vbd::{VbdSettings, VbdSolver},
};
use glam::{DVec2, DVec3};
use std::sync::Arc;

fn sheet() -> GarmentTemplate {
    authoring::apply(
        &presets::basic(GarmentKind::Tshirt, 0),
        Command::Primitive {
            kind: Primitive::Rectangle,
            size: DVec2::new(0.3, 0.4),
            sweep_degrees: 180.,
            origin: DVec2::ZERO,
            meshing: MeshingSettings {
                target_edge_m: 0.02,
                ..Default::default()
            },
            fabric: "woven-reference".into(),
            replace: true,
        },
    )
    .unwrap()
    .template
}

fn centre(t: &GarmentTemplate) -> DVec2 {
    let p = t.panels[0].polygon.as_ref().unwrap();
    let lo = p.points.iter().fold(DVec2::MAX, |m, q| m.min(*q));
    let hi = p.points.iter().fold(DVec2::MIN, |m, q| m.max(*q));
    (lo + hi) / 2.
}

#[test]
fn a_diamond_hole_is_added_with_two_seams_and_closes_when_settled() {
    let t = sheet();
    let c = centre(&t);
    let width = 0.05;
    let edit = authoring::apply(
        &t,
        Command::DiamondDart {
            panel: t.panels[0].id.clone(),
            center: c,
            width,
            height: 0.2,
        },
    )
    .unwrap();
    let after = edit.template;
    assert_eq!(after.panels[0].polygon.as_ref().unwrap().holes.len(), 1);
    assert_eq!(after.seams.len(), t.seams.len() + 2);

    // Settle without gravity, far from any body.
    let g = Arc::new(after.compile().unwrap());
    let far = SurfaceMesh {
        vertices: vec![
            DVec3::new(50., 0.5, 50.),
            DVec3::new(50.1, 0.5, 50.),
            DVec3::new(50., 0.6, 50.),
        ],
        triangles: vec![[0, 1, 2]],
    };
    let mut s = g.initial_state.clone();
    for (p, uv) in s.x.iter_mut().zip(&g.mesh.uv) {
        p.z += 0.002 * ((uv.x - c.x).abs() + (uv.y - c.y).abs());
    }
    let corner = |at: DVec2| {
        (0..g.mesh.uv.len())
            .min_by(|&a, &b| {
                g.mesh.uv[a]
                    .distance(at)
                    .total_cmp(&g.mesh.uv[b].distance(at))
            })
            .unwrap()
    };
    let (left, right) = (
        corner(c - DVec2::new(width / 2., 0.)),
        corner(c + DVec2::new(width / 2., 0.)),
    );
    let gap_before = s.x[left].distance(s.x[right]);
    let mut solver = VbdSolver::new(g.clone(), Some(&far), &s).unwrap();
    let settings = VbdSettings {
        dt: 1. / 240.,
        iterations: 16,
        damping: 3.,
        gravity: DVec3::ZERO,
        ..Default::default()
    };
    for _ in 0..240 {
        solver.step(&mut s, &settings, None).unwrap();
    }
    let gap_after = s.x[left].distance(s.x[right]);
    assert!(
        gap_after < 0.25 * gap_before,
        "the dart closed from {gap_before} to {gap_after}"
    );
}

#[test]
fn diamond_darts_that_do_not_fit_are_refused() {
    let t = sheet();
    let c = centre(&t);
    let panel = t.panels[0].id.clone();
    for (center, width, height) in [
        (c, 0.05, 0.06),           // not at least twice as tall as wide
        (c, 0.001, 0.1),           // too narrow
        (c + DVec2::X, 0.03, 0.1), // outside the piece
        (c, 0.03, 0.6),            // taller than the piece
    ] {
        assert!(
            authoring::apply(
                &t,
                Command::DiamondDart {
                    panel: panel.clone(),
                    center,
                    width,
                    height
                }
            )
            .is_err(),
            "{center:?} {width} {height}"
        );
    }
}

/// Convert a DXF piece point back into panel material coordinates using the piece's sew-line
/// bounds (DXF flips Y and shifts the cut-line minimum to the block origin).
fn dxf_to_material(piece: &dxf_aama::Piece, outline: &[DVec2], p: DVec2) -> DVec2 {
    let mat_lo = outline
        .iter()
        .fold(DVec2::splat(f64::INFINITY), |m, q| m.min(*q));
    let sew = &piece.sew_line().points;
    let dxf_lo_x = sew.iter().fold(f64::INFINITY, |m, q| m.min(q.x));
    let dxf_hi_y = sew.iter().fold(f64::NEG_INFINITY, |m, q| m.max(q.y));
    DVec2::new(p.x - dxf_lo_x, dxf_hi_y - p.y) + mat_lo
}

fn pdf_content_streams(pdf: &[u8]) -> String {
    let text: String = pdf
        .iter()
        .map(|b| if *b < 0x80 { *b as char } else { '?' })
        .collect();
    let mut streams = String::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("stream\n") {
        rest = &rest[start + 7..];
        let Some(end) = rest.find("\nendstream") else {
            break;
        };
        streams.push_str(&rest[..end]);
        streams.push('\n');
        rest = &rest[end + 10..];
    }
    streams
}

#[test]
fn diamond_dart_exports_as_internal_lines_and_drill_holes_not_cutout() {
    let mut t = sheet();
    let c = centre(&t);
    let width = 0.05;
    let height = 0.2;
    let panel_id = t.panels[0].id.clone();
    // Add a 10 mm seam allowance on every outer edge so cutting contours are exercised too.
    let outer_edges = t.panels[0].polygon.as_ref().unwrap().edges.clone();
    for edge in outer_edges {
        t.panels[0]
            .polygon
            .as_mut()
            .unwrap()
            .seam_allowances
            .insert(edge, 0.01);
    }
    let after = authoring::apply(
        &t,
        Command::DiamondDart {
            panel: panel_id.clone(),
            center: c,
            width,
            height,
        },
    )
    .unwrap()
    .template;
    let poly = after.panels[0].polygon.as_ref().unwrap();
    let outline = poly.outer_points().unwrap();
    let expected_diamond = poly.holes[0].points.clone();
    // Documented inset: 15 mm inward from each apex along the dart centerline.
    let expected_drills = [
        c + DVec2::new(0., -height / 2. + 0.015),
        c + DVec2::new(0., height / 2. - 0.015),
    ];

    // 1. DXF-AAMA and DXF-ASTM: no cutout (layer 11), closed internal line (layer 8),
    //    and two drill holes (layer 13) backed off 15 mm from the apexes.
    for dialect in [Dialect::Aama, Dialect::Astm] {
        let pieces = dxf_aama::template::pieces(&after, &PieceOptions::default()).unwrap();
        let bytes = dxf_aama::write(
            &pieces,
            &dxf_aama::WriteOptions {
                dialect,
                units: Units::Millimetres,
                style: "DiamondDart".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let file = dxf_aama::read(&text, ReadOptions::default()).unwrap();
        assert!(file.issues.is_empty(), "{dialect:?}: {:?}", file.issues);
        let piece = &file.pieces[0];
        assert!(
            piece.cutouts.is_empty(),
            "{dialect:?}: diamond dart must not export as a cutout"
        );
        assert!(
            piece.cutout_sews.is_empty(),
            "{dialect:?}: diamond dart must not export as a cutout sew line"
        );
        assert_eq!(
            piece.internal.len(),
            1,
            "{dialect:?}: diamond dart stitching outline must export as an internal line"
        );
        assert!(piece.internal[0].closed);
        assert_eq!(piece.internal[0].points.len(), 4);
        let back_pts: Vec<DVec2> = piece.internal[0]
            .points
            .iter()
            .map(|p| dxf_to_material(piece, &outline, *p))
            .collect();
        for expected in &expected_diamond {
            assert!(
                back_pts.iter().any(|p| p.distance(*expected) < 2e-5),
                "{dialect:?}: missing diamond corner {expected:?} in {back_pts:?}"
            );
        }
        assert_eq!(
            piece.drill_holes.len(),
            2,
            "{dialect:?}: diamond dart must export two apex drill holes on layer 13"
        );
        let back_drills: Vec<DVec2> = piece
            .drill_holes
            .iter()
            .map(|p| dxf_to_material(piece, &outline, *p))
            .collect();
        for expected in &expected_drills {
            assert!(
                back_drills.iter().any(|p| p.distance(*expected) < 2e-5),
                "{dialect:?}: missing drill hole {expected:?} in {back_drills:?}"
            );
        }
    }

    // 2. 1:1 SVG: outer contour only in sewing-outline and cutting-contour, diamond as
    //    internal-line, and two drill-hole marks.
    let svg = export::print_pattern_svg(&after).unwrap();
    let sew_path = svg
        .split("<path data-role=\"sewing-outline\" d=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(
        sew_path.matches("M ").count(),
        1,
        "diamond dart must not appear as a sewing cutout loop in SVG: {sew_path}"
    );
    let cut_path = svg
        .split("<path data-role=\"cutting-contour\" fill-rule=\"evenodd\" d=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(
        cut_path.matches("M ").count(),
        1,
        "diamond dart must not appear as a cutting cutout loop in SVG: {cut_path}"
    );
    assert_eq!(svg.matches("data-role=\"internal-line\"").count(), 1);
    assert_eq!(svg.matches("data-role=\"drill-hole\"").count(), 2);

    // 3. 1:1 PDF: one closed cutting contour (outer), one closed sewing contour (outer),
    //    one closed dashed internal loop (diamond), and two drill-hole marks.
    let (pdf_bytes, _) = print_pattern_pdf(
        &after,
        &PrintOptions {
            cover: false,
            ..PrintOptions::on(Paper::Sheet)
        },
    )
    .unwrap();
    let stream = pdf_content_streams(&pdf_bytes);
    let cutting_loops = stream
        .lines()
        .filter(|l| l.starts_with("0.776 0.157 0.157 RG 0.35 w [3 2] 0 d") && l.ends_with(" h S"))
        .count();
    let sewing_loops = stream
        .lines()
        .filter(|l| l.starts_with("0.000 0.000 0.000 RG 0.3 w [] 0 d") && l.ends_with(" h S"))
        .count();
    let internal_loops = stream
        .lines()
        .filter(|l| l.starts_with("0.333 0.333 0.333 RG 0.3 w [2 2] 0 d") && l.ends_with(" h S"))
        .count();
    let drill_circles = stream
        .lines()
        .filter(|l| l.starts_with("0.333 0.333 0.333 RG 0.3 w [] 0 d") && l.ends_with(" h S"))
        .count();
    assert_eq!(
        cutting_loops, 1,
        "diamond dart must not print as a cutting loop"
    );
    assert_eq!(
        sewing_loops, 1,
        "diamond dart must not print as a solid cutout"
    );
    assert_eq!(
        internal_loops, 1,
        "diamond dart must print as a closed internal line"
    );
    assert_eq!(
        drill_circles, 2,
        "diamond dart must print two drill-hole circles"
    );

    // 3b. Same check without any seam allowance: diamond dart still exports as internal
    //     lines + drill holes (no cutout) in DXF, SVG and PDF.
    let no_allowance = authoring::apply(
        &sheet(),
        Command::DiamondDart {
            panel: panel_id.clone(),
            center: c,
            width,
            height,
        },
    )
    .unwrap()
    .template;
    let pieces_no_sa = dxf_aama::template::pieces(&no_allowance, &PieceOptions::default()).unwrap();
    assert!(pieces_no_sa[0].cutouts.is_empty());
    assert_eq!(pieces_no_sa[0].internal.len(), 1);
    assert_eq!(pieces_no_sa[0].drill_holes.len(), 2);
    let svg_no_sa = export::print_pattern_svg(&no_allowance).unwrap();
    let sew_no_sa = svg_no_sa
        .split("<path data-role=\"sewing-outline\" d=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(sew_no_sa.matches("M ").count(), 1);
    assert_eq!(svg_no_sa.matches("data-role=\"internal-line\"").count(), 1);
    assert_eq!(svg_no_sa.matches("data-role=\"drill-hole\"").count(), 2);

    // 3c. Short diamond dart (20 mm tall, 10 mm half-height < 37.5 mm): inset clamps to
    //     40% of half-height (4 mm from each apex) so the two drill holes stay distinct.
    let short_dart = authoring::apply(
        &sheet(),
        Command::DiamondDart {
            panel: panel_id,
            center: c,
            width: 0.006,
            height: 0.02,
        },
    )
    .unwrap()
    .template;
    let short_drills = fashioncraft::garment::markings::panel_dart_drill_points(
        &short_dart,
        &short_dart.panels[0],
    );
    assert_eq!(short_drills.len(), 2);
    for expected in [
        c + DVec2::new(0., -0.01 + 0.004),
        c + DVec2::new(0., 0.01 - 0.004),
    ] {
        assert!(
            short_drills.iter().any(|p| p.distance(expected) < 1e-12),
            "expected clamped drill {expected:?} in {short_drills:?}"
        );
    }

    // 4. Control: an unsewn cutout hole on a panel STILL exports as a cutout in DXF, SVG and PDF,
    //    including when it shares the same panel with a diamond dart.
    let mut with_both = after.clone();
    let hole_pts = vec![
        DVec2::new(0.03, 0.03),
        DVec2::new(0.03, 0.06),
        DVec2::new(0.06, 0.06),
        DVec2::new(0.06, 0.03),
    ];
    with_both.panels[0]
        .polygon
        .as_mut()
        .unwrap()
        .holes
        .push(Hole {
            points: hole_pts.clone(),
            edges: (1..=4).map(|i| format!("cutout_{i}")).collect(),
        });
    with_both.compile().unwrap();
    let pieces = dxf_aama::template::pieces(&with_both, &PieceOptions::default()).unwrap();
    let bytes = dxf_aama::write(
        &pieces,
        &dxf_aama::WriteOptions {
            dialect: Dialect::Aama,
            units: Units::Millimetres,
            style: "DartAndCutout".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let file = dxf_aama::read(&String::from_utf8(bytes).unwrap(), ReadOptions::default()).unwrap();
    let piece = &file.pieces[0];
    assert_eq!(
        piece.cutouts.len(),
        1,
        "unsewn hole must remain a cutout while diamond dart stays out of cutouts"
    );
    assert_eq!(piece.internal.len(), 1);
    assert_eq!(piece.drill_holes.len(), 2);

    let mut with_cutout = t.clone();
    with_cutout.panels[0]
        .polygon
        .as_mut()
        .unwrap()
        .holes
        .push(Hole {
            points: hole_pts,
            edges: (1..=4).map(|i| format!("cutout_{i}")).collect(),
        });
    with_cutout.compile().unwrap();
    let pieces = dxf_aama::template::pieces(&with_cutout, &PieceOptions::default()).unwrap();
    let bytes = dxf_aama::write(
        &pieces,
        &dxf_aama::WriteOptions {
            dialect: Dialect::Aama,
            units: Units::Millimetres,
            style: "RealCutout".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let file = dxf_aama::read(&String::from_utf8(bytes).unwrap(), ReadOptions::default()).unwrap();
    let piece = &file.pieces[0];
    assert_eq!(
        piece.cutouts.len(),
        1,
        "unsewn hole must remain a cutout in DXF"
    );
    assert!(piece.internal.is_empty());
    assert!(piece.drill_holes.is_empty());

    let cutout_svg = export::print_pattern_svg(&with_cutout).unwrap();
    let cutout_path = cutout_svg
        .split("<path data-role=\"cutting-contour\" fill-rule=\"evenodd\" d=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(
        cutout_path.matches("M ").count(),
        2,
        "unsewn hole must remain in SVG cutting-contour"
    );
    let (cutout_pdf, _) = print_pattern_pdf(
        &with_cutout,
        &PrintOptions {
            cover: false,
            ..PrintOptions::on(Paper::Sheet)
        },
    )
    .unwrap();
    let cutout_stream = pdf_content_streams(&cutout_pdf);
    let cutout_pdf_loops = cutout_stream
        .lines()
        .filter(|l| l.starts_with("0.776 0.157 0.157 RG 0.35 w [3 2] 0 d") && l.ends_with(" h S"))
        .count();
    assert_eq!(
        cutout_pdf_loops, 2,
        "unsewn hole must remain in PDF cutting lines"
    );
}
