//! Falsifiable CPU tests for 2D workshop capabilities:
//! 1) Directional hem & seam-allowance corner treatments (`MirroredHem`, `MirroredHemPrev`,
//!    `Squared90`, `Squared90Prev`, `AngledCut`, `Prolonged`, `Miter`), including equal/narrow
//!    allowances, obtuse 120° curved boundaries, mirror/unfold symmetry, and topology edits.
//! 2) Grain lines with double arrowheads in 1:1 PDF (tiled A4, Projector, printer correction,
//!    legend, arrowhead wings) and print SVG (shaft + arrowhead wings).
//! 3) Pure 2D seam walking geometry on curved armhole <-> sleeve cap and M:N chains, chirality
//!    (rotation vs reflection), ghost non-overlap, duplicate notch pair rejection, and single-undo
//!    matched notch pairs.

use fashioncraft::{
    authoring::{self, Command, History, seam_walk::SeamWalk},
    garment::{
        GarmentTemplate,
        dxf_aama::template as dxf_template,
        export,
        markings::{CornerTreatment, Notch, NotchKind},
        meshing::MeshingSettings,
        polygon::PolygonPattern,
        presets::{self, GarmentKind},
        print_pdf::{Paper, PrintLanguage, PrintOptions, print_pattern_pdf},
        seam::{BoundaryRef, DEFAULT_SEAM_STIFFNESS, SeamSpec, Side, audit},
        shapes::{self, MirrorAxis},
    },
};
use glam::DVec2;

fn tapered_sleeve_template() -> GarmentTemplate {
    let mut t = presets::basic(GarmentKind::Tshirt, 0);
    t.panels.truncate(1);
    t.seams.clear();
    let panel = &mut t.panels[0];
    panel.id = "sleeve".into();
    panel.name = "Tapered sleeve".into();
    panel.pins.clear();
    panel.pin_points.clear();
    panel.pattern.width = 0.40;
    panel.pattern.height = 0.50;
    panel.grain_degrees = 37.5;
    // Tapered sleeve: 400 mm wide at top (y = 0), 300 mm wide at hem (y = 0.5).
    // Right side seam slopes inward (dx = -0.05, dy = +0.50); left slopes outward (-0.05, -0.50).
    panel.polygon = Some(PolygonPattern {
        points: vec![
            DVec2::new(0.00, 0.00),
            DVec2::new(0.40, 0.00),
            DVec2::new(0.35, 0.50),
            DVec2::new(0.05, 0.50),
        ],
        edges: vec![
            "top".into(),
            "side_right".into(),
            "hem".into(),
            "side_left".into(),
        ],
        subdivisions: 0,
        meshing: Some(MeshingSettings {
            target_edge_m: 0.08,
            ..Default::default()
        }),
        curves: Default::default(),
        holes: vec![],
        lines: vec![],
        target_lengths: Default::default(),
        seam_allowances: Default::default(),
        notches: Default::default(),
        corner_treatments: Default::default(),
    });
    t
}

/// Assert every point in `ring` has a mirror-symmetric partner across vertical axis `x = axis_x`.
fn assert_mirror_symmetric_x(ring: &[DVec2], axis_x: f64, tol: f64) {
    for &p in ring {
        let mirrored = DVec2::new(2. * axis_x - p.x, p.y);
        let err = ring
            .iter()
            .map(|q| q.distance(mirrored))
            .fold(f64::INFINITY, f64::min);
        assert!(
            err < tol,
            "point {p:?} has no mirror partner {mirrored:?} across x={axis_x} (closest err {:.6} m)",
            err
        );
    }
}

fn point_in_polygon(poly: &[DVec2], p: DVec2) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if x > p.x {
                inside = !inside;
            }
        }
    }
    inside
}

#[test]
fn mirrored_hem_reflects_side_seam_across_hem_fold_line() {
    let base = tapered_sleeve_template();
    let base_json = serde_json::to_string(&base).unwrap();

    // Apply 10 mm side seam allowances and a 40 mm hem allowance.
    let mut t = base.clone();
    for (edge, w) in [("side_right", 0.010), ("hem", 0.040), ("side_left", 0.010)] {
        let edit = authoring::apply(
            &t,
            Command::SeamAllowance {
                panel: "sleeve".into(),
                edge: edge.into(),
                width_m: w,
            },
        )
        .unwrap();
        assert!(!edit.reset_simulation);
        t = edit.template;
    }

    // Apply directional MirroredHem (start of hem) and MirroredHemPrev (end of hem).
    for (corner_edge, treatment) in [
        ("hem", CornerTreatment::MirroredHem),
        ("side_left", CornerTreatment::MirroredHemPrev),
    ] {
        let edit = authoring::apply(
            &t,
            Command::SetCornerTreatment {
                panel: "sleeve".into(),
                edge: corner_edge.into(),
                treatment,
            },
        )
        .unwrap();
        assert!(!edit.reset_simulation);
        assert!(authoring::same_physics(&base, &edit.template));
        assert!(authoring::only_appearance_changed(&t, &edit.template));
        t = edit.template;
    }

    let poly = t.panels[0].polygon.as_ref().unwrap();
    let contour = poly.cutting_contour().unwrap().unwrap();

    // Right side seam runs (0.40, 0) -> (0.35, 0.50); hem fold line is y = 0.50, cut line y = 0.54.
    let d_right = (DVec2::new(0.35, 0.50) - DVec2::new(0.40, 0.00)).normalize();
    let n_right = DVec2::new(d_right.y, -d_right.x);
    let side_cut_start = DVec2::new(0.40, 0.00) + n_right * 0.010;
    let s_fold = (0.50 - side_cut_start.y) / d_right.y;
    let expected_fold_r = side_cut_start + d_right * s_fold;
    let expected_hem_r = DVec2::new(expected_fold_r.x - (0.040 / d_right.y) * d_right.x, 0.54);

    let nearest = |target: DVec2| {
        contour
            .outer
            .iter()
            .map(|p| p.distance(target))
            .fold(f64::INFINITY, f64::min)
    };
    assert!(nearest(expected_fold_r) < 1e-5);
    assert!(nearest(expected_hem_r) < 1e-5);
    assert_mirror_symmetric_x(&contour.outer, 0.20, 1e-6);

    // DXF-AAMA/ASTM export consumes the exact same cutting contour.
    let dxf_piece = dxf_template::piece(&t, &t.panels[0], &Default::default()).unwrap();
    assert_eq!(dxf_piece.cut.points.len(), contour.outer.len());

    // Setting back to Miter removes the entries so serialization omits `corner_treatments`.
    let mut cleared = t.clone();
    for corner_edge in ["hem", "side_left"] {
        cleared = authoring::apply(
            &cleared,
            Command::SetCornerTreatment {
                panel: "sleeve".into(),
                edge: corner_edge.into(),
                treatment: CornerTreatment::Miter,
            },
        )
        .unwrap()
        .template;
    }
    let cleared_json = serde_json::to_string(&cleared).unwrap();
    assert!(!cleared_json.contains("corner_treatments"));
    for edge in ["side_right", "hem", "side_left"] {
        cleared = authoring::apply(
            &cleared,
            Command::SeamAllowance {
                panel: "sleeve".into(),
                edge: edge.into(),
                width_m: 0.0,
            },
        )
        .unwrap()
        .template;
    }
    assert_eq!(serde_json::to_string(&cleared).unwrap(), base_json);
}

#[test]
fn equal_and_narrow_rolled_hem_allowances_stay_exact_mirror_images() {
    // Both equal allowances (10 mm everywhere) and narrow rolled hem (15 mm side, 5 mm hem)
    // must produce exact mirror-symmetric cutting contours across x = 0.20 for both
    // MirroredHem/MirroredHemPrev and Squared90/Squared90Prev.
    for (w_side, w_hem) in [(0.010, 0.010), (0.015, 0.005)] {
        for (start_t, end_t) in [
            (
                CornerTreatment::MirroredHem,
                CornerTreatment::MirroredHemPrev,
            ),
            (CornerTreatment::Squared90, CornerTreatment::Squared90Prev),
        ] {
            let mut t = tapered_sleeve_template();
            for (edge, w) in [
                ("top", w_side),
                ("side_right", w_side),
                ("hem", w_hem),
                ("side_left", w_side),
            ] {
                t = authoring::apply(
                    &t,
                    Command::SeamAllowance {
                        panel: "sleeve".into(),
                        edge: edge.into(),
                        width_m: w,
                    },
                )
                .unwrap()
                .template;
            }
            t = authoring::apply(
                &t,
                Command::SetCornerTreatment {
                    panel: "sleeve".into(),
                    edge: "hem".into(),
                    treatment: start_t,
                },
            )
            .unwrap()
            .template;
            t = authoring::apply(
                &t,
                Command::SetCornerTreatment {
                    panel: "sleeve".into(),
                    edge: "side_left".into(),
                    treatment: end_t,
                },
            )
            .unwrap()
            .template;

            let contour = t.panels[0]
                .polygon
                .as_ref()
                .unwrap()
                .cutting_contour()
                .unwrap()
                .unwrap();
            assert_mirror_symmetric_x(&contour.outer, 0.20, 1e-6);

            if start_t == CornerTreatment::Squared90 {
                let hem_y = 0.50 + w_hem;
                let n = contour.outer.len();
                let mut right_angles = 0;
                for i in 0..n {
                    if (contour.outer[i].y - hem_y).abs() < 1e-6 {
                        let prev = (contour.outer[i] - contour.outer[(i + n - 1) % n]).normalize();
                        let next = (contour.outer[(i + 1) % n] - contour.outer[i]).normalize();
                        let angle_deg = (-prev).angle_to(next).abs().to_degrees();
                        assert!(
                            (angle_deg - 90.0).abs() <= 0.01,
                            "w_side={w_side}, w_hem={w_hem}: Squared90 angle was {angle_deg:.5}°"
                        );
                        right_angles += 1;
                    }
                }
                assert_eq!(right_angles, 2);
            }
        }
    }
}

#[test]
fn obtuse_120_degree_curved_bezier_side_seams_with_mirrored_hem() {
    // Symmetric tapered panel with 120° interior angles at BOTH hem corners and curved
    // Bézier side seams (flattened into ~0.87 mm chords). Test across hem widths 10 mm,
    // 40 mm, and 5 mm, and also rotated so "hem" is edge 0 (wrap-around case).
    let half_top = 0.25;
    let height = 0.20;
    // 120° interior angle at hem => side seam approaches hem at 60° from horizontal (dx = height / tan(60°)).
    let taper = height / 3.0_f64.sqrt();
    let half_bot = half_top - taper;
    let cx = half_top;

    for rotate_hem_first in [false, true] {
        for w_hem in [0.010, 0.040, 0.005] {
            let mut pts = vec![
                DVec2::new(cx - half_top, 0.0),
                DVec2::new(cx + half_top, 0.0),
                DVec2::new(cx + half_bot, height),
                DVec2::new(cx - half_bot, height),
            ];
            let mut edges = vec![
                "top".to_string(),
                "side_right".to_string(),
                "hem".to_string(),
                "side_left".to_string(),
            ];
            if rotate_hem_first {
                pts.rotate_left(2);
                edges.rotate_left(2);
            }
            let mut poly = PolygonPattern {
                points: pts,
                edges,
                subdivisions: 0,
                meshing: Some(MeshingSettings {
                    target_edge_m: 0.05,
                    ..Default::default()
                }),
                curves: Default::default(),
                holes: vec![],
                lines: vec![],
                target_lengths: Default::default(),
                seam_allowances: Default::default(),
                notches: Default::default(),
                corner_treatments: Default::default(),
            };
            // Curved Bézier side seams with high curvature entering the hem at 120° interior
            // angle (tangent (-0.5, +0.866) at bottom-right), flattening into fine chords near the corner.
            let p_tr = DVec2::new(cx + half_top, 0.0);
            let p_br = DVec2::new(cx + half_bot, height);
            let dir_r_end = DVec2::new(-0.5, 3.0_f64.sqrt() * 0.5); // 60° down-left => 120° interior with hem (-1,0)
            let c1_r = p_tr + DVec2::new(0.10, 0.04);
            let c2_r = p_br - dir_r_end * 0.025;
            poly.curves.insert("side_right".into(), [c1_r, c2_r]);
            // Mirror curve for side_left (running bottom-left -> top-left).
            let mirror_x = |p: DVec2| DVec2::new(2. * cx - p.x, p.y);
            poly.curves
                .insert("side_left".into(), [mirror_x(c2_r), mirror_x(c1_r)]);

            // Confirm the curved side seam flattens into fine chords near the 120° hem corner
            // so multiple chords genuinely overshoot past the fold line before trimming.
            let right_idx = poly.edges.iter().position(|e| e == "side_right").unwrap();
            let chords = poly.edge_points(right_idx).unwrap();
            let last_chord = chords[chords.len() - 2].distance(chords[chords.len() - 1]);
            assert!(
                chords.len() >= 15 && last_chord < 0.005,
                "expected fine multi-chord curve near corner, got {} points (last chord {:.2} mm)",
                chords.len(),
                last_chord * 1000.
            );

            poly.seam_allowances.insert("top".into(), 0.010);
            poly.seam_allowances.insert("side_right".into(), 0.010);
            poly.seam_allowances.insert("hem".into(), w_hem);
            poly.seam_allowances.insert("side_left".into(), 0.010);
            poly.corner_treatments
                .insert("hem".into(), CornerTreatment::MirroredHem);
            poly.corner_treatments
                .insert("side_left".into(), CornerTreatment::MirroredHemPrev);

            let contour = poly.cutting_contour().unwrap_or_else(|e| {
                panic!(
                    "120° curved MirroredHem failed (w_hem={w_hem}, hem_first={rotate_hem_first}): {e}"
                )
            });
            let outer = contour.expect("cutting contour").outer;
            assert_mirror_symmetric_x(&outer, cx, 1e-5);
            // Verify the contour reaches the exact hem cut line y = height + w_hem cleanly.
            let max_y = outer.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
            assert!(
                (max_y - (height + w_hem)).abs() < 1e-5,
                "max_y={max_y:.6}, expected {:.6}",
                height + w_hem
            );
        }
    }
}

#[test]
fn squared_90_angled_cut_and_prolonged_corner_treatments() {
    let mut t = tapered_sleeve_template();
    for (edge, w) in [("side_right", 0.010), ("hem", 0.040), ("side_left", 0.010)] {
        t = authoring::apply(
            &t,
            Command::SeamAllowance {
                panel: "sleeve".into(),
                edge: edge.into(),
                width_m: w,
            },
        )
        .unwrap()
        .template;
    }

    // Squared90 / Squared90Prev at both hem corners: verify 90.00° ± 0.01°.
    let mut sq = t.clone();
    for (corner_edge, treatment) in [
        ("hem", CornerTreatment::Squared90),
        ("side_left", CornerTreatment::Squared90Prev),
    ] {
        sq = authoring::apply(
            &sq,
            Command::SetCornerTreatment {
                panel: "sleeve".into(),
                edge: corner_edge.into(),
                treatment,
            },
        )
        .unwrap()
        .template;
    }
    let sq_outer = sq.panels[0]
        .polygon
        .as_ref()
        .unwrap()
        .cutting_contour()
        .unwrap()
        .unwrap()
        .outer;
    let n = sq_outer.len();
    let mut right_angles_on_hem = 0usize;
    for i in 0..n {
        if (sq_outer[i].y - 0.54).abs() < 1e-6 {
            let prev = (sq_outer[i] - sq_outer[(i + n - 1) % n]).normalize();
            let next = (sq_outer[(i + 1) % n] - sq_outer[i]).normalize();
            let angle_deg = (-prev).angle_to(next).abs().to_degrees();
            assert!(
                (angle_deg - 90.0).abs() <= 0.01,
                "Squared90 hem corner angle was {angle_deg:.6}°, expected 90.00° ± 0.01°"
            );
            right_angles_on_hem += 1;
        }
    }
    assert_eq!(right_angles_on_hem, 2);

    // AngledCut trims corner bulk compared to Miter.
    let area = |ring: &[DVec2]| -> f64 {
        (0..ring.len())
            .map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()]))
            .sum::<f64>()
            * 0.5
    };
    let miter_outer = t.panels[0]
        .polygon
        .as_ref()
        .unwrap()
        .cutting_contour()
        .unwrap()
        .unwrap()
        .outer;
    let angled = authoring::apply(
        &t,
        Command::SetCornerTreatment {
            panel: "sleeve".into(),
            edge: "hem".into(),
            treatment: CornerTreatment::AngledCut,
        },
    )
    .unwrap()
    .template;
    let angled_outer = angled.panels[0]
        .polygon
        .as_ref()
        .unwrap()
        .cutting_contour()
        .unwrap()
        .unwrap()
        .outer;
    assert!(area(&angled_outer) < area(&miter_outer) - 1e-6);

    // Prolonged extends a sharp acute corner (10°) without the standard 8x miter bevel cap.
    let mut wedge = tapered_sleeve_template();
    let theta = 10.0_f64.to_radians();
    let tip = DVec2::new(0.40, 0.00);
    let p_top = tip + DVec2::new(-0.30, 0.0);
    let p_bot = tip + DVec2::new(-0.30 * theta.cos(), 0.30 * theta.sin());
    let poly = wedge.panels[0].polygon.as_mut().unwrap();
    poly.points = vec![p_top, tip, p_bot];
    poly.edges = vec!["upper".into(), "lower".into(), "base".into()];
    poly.seam_allowances.insert("upper".into(), 0.010);
    poly.seam_allowances.insert("lower".into(), 0.010);
    poly.seam_allowances.insert("base".into(), 0.010);
    let miter_wedge = poly.cutting_contour().unwrap().unwrap().outer;
    assert_eq!(miter_wedge.len(), 4);
    poly.corner_treatments
        .insert("lower".into(), CornerTreatment::Prolonged);
    let prolonged_wedge = poly.cutting_contour().unwrap().unwrap().outer;
    assert_eq!(prolonged_wedge.len(), 3);
}

#[test]
fn mirror_unfold_split_delete_and_validation_preserve_corner_treatments() {
    // 1. shapes::mirror flips directional corner treatments so the mirrored cutting contour
    //    is the exact reflection of the original cutting contour!
    let mut t = tapered_sleeve_template();
    let poly = t.panels[0].polygon.as_mut().unwrap();
    poly.seam_allowances.insert("side_right".into(), 0.010);
    poly.seam_allowances.insert("hem".into(), 0.030);
    poly.seam_allowances.insert("side_left".into(), 0.010);
    // Asymmetric single-corner treatment on right hem corner only.
    poly.corner_treatments
        .insert("hem".into(), CornerTreatment::MirroredHem);
    let orig_cut = poly.cutting_contour().unwrap().unwrap().outer;
    let mut mirrored = poly.clone();
    shapes::mirror(&mut mirrored, MirrorAxis::X, DVec2::new(0.40, 0.50));
    let mir_cut = mirrored.cutting_contour().unwrap().unwrap().outer;
    assert_eq!(orig_cut.len(), mir_cut.len());
    for &p in &orig_cut {
        let expected = DVec2::new(0.40 - p.x, p.y);
        let err = mir_cut
            .iter()
            .map(|q| q.distance(expected))
            .fold(f64::INFINITY, f64::min);
        assert!(err < 1e-6, "mirrored cut point mismatch: {err}");
    }

    // 2. Command::Unfold across a center-front fold line keeps the half's MirroredHem start
    //    corner and mirrors it as MirroredHemPrev onto the unfolded copy's matching corner.
    let mut half = tapered_sleeve_template();
    let hp = half.panels[0].polygon.as_mut().unwrap();
    hp.points = vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(0.20, 0.0),
        DVec2::new(0.16, 0.45),
        DVec2::new(0.0, 0.45),
    ];
    hp.edges = vec![
        "waist".into(),
        "side".into(),
        "hem".into(),
        "center_fold".into(),
    ];
    hp.seam_allowances.insert("side".into(), 0.010);
    hp.seam_allowances.insert("hem".into(), 0.035);
    hp.corner_treatments
        .insert("hem".into(), CornerTreatment::MirroredHem);
    let unfolded = authoring::apply(
        &half,
        Command::Unfold {
            panel: "sleeve".into(),
            edge: "center_fold".into(),
        },
    )
    .unwrap()
    .template;
    let upoly = unfolded.panels[0].polygon.as_ref().unwrap();
    let ucut = upoly.cutting_contour().unwrap().unwrap().outer;
    let axis_x = upoly
        .points
        .iter()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min)
        + 0.5
            * (upoly
                .points
                .iter()
                .map(|p| p.x)
                .fold(f64::NEG_INFINITY, f64::max)
                - upoly
                    .points
                    .iter()
                    .map(|p| p.x)
                    .fold(f64::INFINITY, f64::min));
    assert_mirror_symmetric_x(&ucut, axis_x, 1e-6);

    // 3. SplitBoundary preserves corner_treatments on the original start corner, and
    //    RemovePoint removes the vanished corner's treatment cleanly.
    let split = authoring::apply(
        &t,
        Command::SplitBoundary {
            panel: "sleeve".into(),
            edge: "hem".into(),
            at_m: 0.15,
        },
    )
    .unwrap()
    .template;
    let spoly = split.panels[0].polygon.as_ref().unwrap();
    assert_eq!(
        spoly.corner_treatment_of("hem"),
        CornerTreatment::MirroredHem
    );
    let new_idx = spoly.edges.iter().position(|e| e == "hem").unwrap() + 1;
    let new_edge = spoly.edges[new_idx].clone();
    assert_eq!(spoly.corner_treatment_of(&new_edge), CornerTreatment::Miter);
    // Assign a treatment to the split point, then delete that point and confirm cleanup.
    let with_mid = authoring::apply(
        &split,
        Command::SetCornerTreatment {
            panel: "sleeve".into(),
            edge: new_edge.clone(),
            treatment: CornerTreatment::AngledCut,
        },
    )
    .unwrap()
    .template;
    let removed = authoring::apply(
        &with_mid,
        Command::RemovePoint {
            panel: "sleeve".into(),
            point: new_idx,
        },
    )
    .unwrap()
    .template;
    let rpoly = removed.panels[0].polygon.as_ref().unwrap();
    assert!(!rpoly.corner_treatments.contains_key(&new_edge));
    assert_eq!(
        rpoly.corner_treatment_of("hem"),
        CornerTreatment::MirroredHem
    );

    // 4. validate_markings rejects an unknown boundary in corner_treatments.
    let mut broken = rpoly.clone();
    broken
        .corner_treatments
        .insert("ghost_edge".into(), CornerTreatment::Squared90);
    assert!(broken.validate_markings().is_err());
}

#[test]
fn seam_walk_matches_audit_checks_chirality_non_overlap_and_duplicate_notches() {
    // 1. Curved armhole <-> sleeve cap with ease and two correspondence notches.
    let mut t = presets::basic(GarmentKind::Tshirt, 0);
    t.panels.truncate(2);
    t.seams.clear();
    t.panels[0].id = "bodice".into();
    t.panels[0].name = "Bodice".into();
    t.panels[0].pins.clear();
    t.panels[0].pin_points.clear();
    t.panels[0].layout_2d = Some(DVec2::new(0.0, 0.0));
    t.panels[0].layout_rotation_degrees = 12.0;
    let mut bodice_poly = PolygonPattern {
        points: vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(0.22, 0.0),
            DVec2::new(0.28, 0.24),
            DVec2::new(0.28, 0.50),
            DVec2::new(0.0, 0.50),
        ],
        edges: vec![
            "shoulder".into(),
            "armhole".into(),
            "side".into(),
            "hem".into(),
            "center".into(),
        ],
        subdivisions: 0,
        meshing: Some(MeshingSettings {
            target_edge_m: 0.08,
            ..Default::default()
        }),
        curves: Default::default(),
        holes: vec![],
        lines: vec![],
        target_lengths: Default::default(),
        seam_allowances: Default::default(),
        notches: Default::default(),
        corner_treatments: Default::default(),
    };
    bodice_poly.curves.insert(
        "armhole".into(),
        [DVec2::new(0.21, 0.12), DVec2::new(0.23, 0.21)],
    );
    t.panels[0].polygon = Some(bodice_poly);

    t.panels[1].id = "sleeve".into();
    t.panels[1].name = "Sleeve".into();
    t.panels[1].pins.clear();
    t.panels[1].pin_points.clear();
    t.panels[1].layout_2d = Some(DVec2::new(0.45, 0.0));
    let mut sleeve_poly = PolygonPattern {
        points: vec![
            DVec2::new(0.16, 0.0),
            DVec2::new(0.32, 0.16),
            DVec2::new(0.26, 0.45),
            DVec2::new(0.06, 0.45),
            DVec2::new(0.0, 0.16),
        ],
        edges: vec![
            "cap_front".into(),
            "under_front".into(),
            "cuff".into(),
            "under_back".into(),
            "cap_back".into(),
        ],
        subdivisions: 0,
        meshing: Some(MeshingSettings {
            target_edge_m: 0.08,
            ..Default::default()
        }),
        curves: Default::default(),
        holes: vec![],
        lines: vec![],
        target_lengths: Default::default(),
        seam_allowances: Default::default(),
        notches: Default::default(),
        corner_treatments: Default::default(),
    };
    sleeve_poly.curves.insert(
        "cap_back".into(),
        [DVec2::new(0.04, 0.05), DVec2::new(0.10, -0.02)],
    );
    sleeve_poly.curves.insert(
        "cap_front".into(),
        [DVec2::new(0.22, -0.02), DVec2::new(0.28, 0.05)],
    );
    t.panels[1].polygon = Some(sleeve_poly);

    // Curved 1:1 armhole <-> cap_back seam with reverse_b = true (pure rotation, det > 0).
    t.seams.push(SeamSpec {
        id: "armhole_seam".into(),
        a: BoundaryRef {
            reversed: false,
            panel: "bodice".into(),
            side: Side::Top,
            edge: Some("armhole".into()),
            range: [0., 1.],
        },
        b: BoundaryRef {
            reversed: false,
            panel: "sleeve".into(),
            side: Side::Top,
            edge: Some("cap_back".into()),
            range: [0., 1.],
        },
        a_tail: vec![],
        b_tail: vec![],
        reverse_b: true,
        notches: vec![[0.35, 0.30], [0.75, 0.72]],
        stiffness: DEFAULT_SEAM_STIFFNESS,
        allow_ease: true,
    });

    // 2. 1:2 M:N seam (bodice hem <-> sleeve under_front + cuff, trimmed) with reverse_b = true.
    t.seams.push(SeamSpec {
        id: "mn_seam".into(),
        a: BoundaryRef {
            reversed: false,
            panel: "bodice".into(),
            side: Side::Top,
            edge: Some("hem".into()),
            range: [0.05, 0.95],
        },
        b: BoundaryRef {
            reversed: false,
            panel: "sleeve".into(),
            side: Side::Top,
            edge: Some("under_front".into()),
            range: [0.5, 1.0],
        },
        a_tail: vec![],
        b_tail: vec![BoundaryRef {
            reversed: false,
            panel: "sleeve".into(),
            side: Side::Top,
            edge: Some("cuff".into()),
            range: [0.0, 0.8],
        }],
        reverse_b: true,
        notches: vec![[0.50, 0.45]],
        stiffness: DEFAULT_SEAM_STIFFNESS,
        allow_ease: true,
    });

    let before_json = serde_json::to_string(&t).unwrap();
    let report = audit::report(&t).unwrap();
    assert!(report.valid, "audit errors: {:?}", report.seams);

    let bodice_board_outline: Vec<DVec2> = t.panels[0]
        .polygon
        .as_ref()
        .unwrap()
        .outer_points()
        .unwrap()
        .into_iter()
        .map(|p| {
            authoring::layout(&t, 0) + authoring::rotate_2d(p, t.panels[0].layout_rotation_degrees)
        })
        .collect();

    for seam_id in ["armhole_seam", "mn_seam"] {
        let audited = report
            .seams
            .iter()
            .find(|s| s.seam_id == seam_id)
            .expect("audited seam");
        let walk = SeamWalk::new(&t, seam_id).unwrap();
        let intervals = walk.intervals();
        assert_eq!(intervals.len(), audited.intervals.len());
        for (wi, ai) in intervals.iter().zip(&audited.intervals) {
            assert!((wi.a_length_m - ai.lengths_m[0]).abs() < 1e-5);
            assert!((wi.b_length_m - ai.lengths_m[1]).abs() < 1e-5);
            assert!((wi.difference_m - ai.difference_m).abs() < 1e-5);
        }
        for frac in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let s = frac * walk.max_walk_m();
            let readout = walk.walk(&t, s);
            assert!((readout.difference_m - audited.difference_m.unwrap()).abs() < 1e-5);
            assert!(
                ((readout.remaining_b_m - readout.remaining_a_m) - audited.difference_m.unwrap())
                    .abs()
                    < 1e-5
            );
            // Position, tangent, and opposing outward normal alignment at s.
            let p_b = readout
                .transform_b
                .map_point(readout.transform_b.pos_b_local);
            let t_b = readout
                .transform_b
                .map_dir(readout.transform_b.tangent_b_local);
            let n_b = readout
                .transform_b
                .map_dir(readout.transform_b.normal_b_local);
            assert!(p_b.distance(readout.contact_a_board) < 1e-12);
            assert!((t_b - readout.tangent_a_board).length() < 1e-12);
            assert!((n_b + readout.normal_a_board).length() < 1e-12);
            // For reverse_b = true on two CCW pieces, the transform is a pure rigid rotation (det = +1).
            let ex = readout.transform_b.map_dir(DVec2::X);
            let ey = readout.transform_b.map_dir(DVec2::Y);
            let det = ex.perp_dot(ey);
            assert!(
                (det - 1.0).abs() < 1e-12,
                "{seam_id}: expected det=+1 for reverse_b=true, got {det}"
            );
        }
    }

    // Verify ghost piece B's interior centroid sits OUTSIDE stationary piece A (non-overlap)
    // and that walked contact separation along the curved seam depends on walk fraction `t`.
    let arm_walk = SeamWalk::new(&t, "armhole_seam").unwrap();
    let r_mid = arm_walk.walk(&t, arm_walk.max_walk_m() * 0.5);
    let ghost_centroid = r_mid.ghost_outline_board.iter().copied().sum::<DVec2>()
        / r_mid.ghost_outline_board.len() as f64;
    assert!(
        !point_in_polygon(&bodice_board_outline, ghost_centroid),
        "ghost sleeve centroid must sit outside stationary bodice"
    );
    let r_start = arm_walk.walk(&t, 0.0);
    let r_end = arm_walk.walk(&t, arm_walk.max_walk_m());
    // Because the armhole and sleeve cap have different curvatures, the distance between the
    // end of side A and the transformed end of side B changes as we roll from start to end.
    let end_a = *r_start.seam_a_board.last().unwrap().last().unwrap();
    let end_b_at_start = *r_start.ghost_seam_b_board.last().unwrap().last().unwrap();
    let end_b_at_end = *r_end.ghost_seam_b_board.last().unwrap().last().unwrap();
    let gap_start = end_a.distance(end_b_at_start);
    let gap_end = end_a.distance(end_b_at_end);
    assert!(
        (gap_start - gap_end).abs() > 0.005,
        "rolling along asymmetric curves must move B's far end relative to A (start={gap_start:.4}, end={gap_end:.4})"
    );

    // Check chirality when reverse_b == false: transform reflects (det = -1) to keep B outside A.
    let mut unreversed = t.clone();
    unreversed.seams[0].reverse_b = false;
    let rev_false_walk = SeamWalk::new(&unreversed, "armhole_seam").unwrap();
    let r_false = rev_false_walk.walk(&unreversed, rev_false_walk.max_walk_m() * 0.5);
    let det_false = r_false
        .transform_b
        .map_dir(DVec2::X)
        .perp_dot(r_false.transform_b.map_dir(DVec2::Y));
    assert!(
        (det_false + 1.0).abs() < 1e-12,
        "expected det=-1 for reverse_b=false, got {det_false}"
    );
    let ghost_false_centroid = r_false.ghost_outline_board.iter().copied().sum::<DVec2>()
        / r_false.ghost_outline_board.len() as f64;
    assert!(
        !point_in_polygon(&bodice_board_outline, ghost_false_centroid),
        "reflected ghost piece must also sit outside stationary bodice"
    );

    // Walking is strictly read-only on the template JSON.
    assert_eq!(serde_json::to_string(&t).unwrap(), before_json);

    // Matched notch pair commits in one undoable transaction and rejects duplicates at same spot.
    let s = arm_walk.max_walk_m() * 0.5;
    let cmd = arm_walk
        .matched_notch_command(&t, s, 0.005, NotchKind::V)
        .unwrap();
    let mut history = History::default();
    history.record(t.clone());
    let edit = authoring::apply(&t, cmd.clone()).unwrap();
    assert!(!edit.reset_simulation);
    assert!(authoring::only_appearance_changed(&t, &edit.template));
    assert_eq!(
        edit.template.panels[0]
            .polygon
            .as_ref()
            .unwrap()
            .notches
            .get("armhole")
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(
        edit.template.panels[1]
            .polygon
            .as_ref()
            .unwrap()
            .notches
            .get("cap_back")
            .map(Vec::len),
        Some(1)
    );
    // Repeating SetNotchPair at the exact same walked position must be rejected cleanly.
    let dup_err = authoring::apply(&edit.template, cmd)
        .err()
        .expect("duplicate matched notch pair must be rejected");
    assert!(dup_err.contains("already"), "{dup_err}");

    let undone = history.restore(&edit.template, false).unwrap();
    assert_eq!(
        serde_json::to_string(&undone.template).unwrap(),
        before_json
    );
}

/// Extract open polyline paths matching a given RGB stroke prefix from all PDF streams.
fn pdf_polylines_with_rgb(pdf: &[u8], rgb_prefix: &str) -> Vec<Vec<DVec2>> {
    let text: String = pdf
        .iter()
        .map(|b| if *b < 0x80 { *b as char } else { '?' })
        .collect();
    let mut out = Vec::new();
    for line in text.lines() {
        if !line.starts_with(rgb_prefix) || !line.ends_with(" l S") {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(m_pos) = tokens.iter().position(|&t| t == "m") else {
            continue;
        };
        if m_pos < 2 {
            continue;
        }
        let mut pts = Vec::new();
        if let (Ok(x), Ok(y)) = (
            tokens[m_pos - 2].parse::<f64>(),
            tokens[m_pos - 1].parse::<f64>(),
        ) {
            pts.push(DVec2::new(x, y));
        }
        let mut i = m_pos + 1;
        while i + 2 < tokens.len() {
            if tokens[i + 2] == "l"
                && let (Ok(x), Ok(y)) = (tokens[i].parse::<f64>(), tokens[i + 1].parse::<f64>())
            {
                pts.push(DVec2::new(x, y));
                i += 3;
            } else {
                break;
            }
        }
        if pts.len() >= 2 {
            out.push(pts);
        }
    }
    out
}

/// Verify that `wings` (3-point open chevrons) contain arrowheads attached to BOTH `shaft[0]`
/// and `shaft[1]`, with barbs angled at 25° ± 0.5° back along the shaft.
fn assert_double_arrowheads(shaft: [DVec2; 2], wings: &[Vec<DVec2>]) {
    let dir = (shaft[1] - shaft[0]).normalize();
    for (tip, expected_back) in [(shaft[0], dir), (shaft[1], -dir)] {
        let head = wings
            .iter()
            .find(|pts| pts.len() == 3 && pts[1].distance(tip) < 0.01)
            .unwrap_or_else(|| panic!("missing arrowhead at shaft endpoint {tip:?}"));
        for &barb_end in &[head[0], head[2]] {
            let v = (barb_end - head[1]).normalize();
            let angle = v.angle_to(expected_back).abs().to_degrees();
            assert!(
                (angle - 25.0).abs() <= 0.5,
                "arrowhead barb angle was {angle:.3}°, expected 25.0° ± 0.5°"
            );
        }
    }
}

#[test]
fn print_pdf_and_svg_include_grain_line_and_arrowheads_aligned_to_panel_grain_degrees() {
    let mut t = tapered_sleeve_template();
    t.panels[0].grain_degrees = 37.5;

    // 1. A4 tiled PDF: cover legend + grain shaft aligned to 37.5° ± 0.01° + double arrowheads.
    let (a4_pdf, summary) = print_pattern_pdf(&t, &PrintOptions::on(Paper::A4)).unwrap();
    assert!(summary.cover);
    assert!(summary.pattern_pages >= 1);
    let a4_text = String::from_utf8_lossy(&a4_pdf);
    assert!(a4_text.contains("(Grain line)"));
    let a4_paths = pdf_polylines_with_rgb(&a4_pdf, "0.120 0.360 0.480 RG");
    let longest_a4 = a4_paths
        .iter()
        .filter(|p| p.len() == 2)
        .max_by(|a, b| a[0].distance(a[1]).total_cmp(&b[0].distance(b[1])))
        .expect("grain line shaft in A4 PDF");
    assert!(longest_a4[0].distance(longest_a4[1]) > 100.0);
    let a4_angle = (longest_a4[1] - longest_a4[0])
        .y
        .atan2((longest_a4[1] - longest_a4[0]).x)
        .to_degrees()
        .rem_euclid(180.0);
    assert!((a4_angle - 37.5).abs() <= 0.01);
    let a4_wings: Vec<Vec<DVec2>> = a4_paths.iter().filter(|p| p.len() == 3).cloned().collect();
    assert_double_arrowheads([longest_a4[0], longest_a4[1]], &a4_wings);

    // Spanish cover page legend includes "Línea de hilo".
    let (es_pdf, _) = print_pattern_pdf(
        &t,
        &PrintOptions {
            language: PrintLanguage::Spanish,
            ..PrintOptions::on(Paper::A4)
        },
    )
    .unwrap();
    assert!(
        es_pdf
            .windows(b"(L\xednea de hilo)".len())
            .any(|w| w == b"(L\xednea de hilo)")
    );

    // 2. Projector PDF: grain shaft + double arrowheads aligned to 37.5° ± 0.01°.
    let (proj_pdf, proj_summary) =
        print_pattern_pdf(&t, &PrintOptions::on(Paper::Projector)).unwrap();
    assert!(!proj_summary.cover);
    assert_eq!(proj_summary.pattern_pages, 1);
    let proj_paths = pdf_polylines_with_rgb(&proj_pdf, "0.450 0.880 0.950 RG");
    let longest_proj = proj_paths
        .iter()
        .filter(|p| p.len() == 2)
        .max_by(|a, b| a[0].distance(a[1]).total_cmp(&b[0].distance(b[1])))
        .expect("grain line shaft in Projector PDF");
    assert!(longest_proj[0].distance(longest_proj[1]) > 100.0);
    let proj_angle = (longest_proj[1] - longest_proj[0])
        .y
        .atan2((longest_proj[1] - longest_proj[0]).x)
        .to_degrees()
        .rem_euclid(180.0);
    assert!((proj_angle - 37.5).abs() <= 0.01);
    let proj_wings: Vec<Vec<DVec2>> = proj_paths
        .iter()
        .filter(|p| p.len() == 3)
        .cloned()
        .collect();
    assert_double_arrowheads([longest_proj[0], longest_proj[1]], &proj_wings);

    // 3. Printer check scale correction stretches the grain line accordingly.
    let (scaled_pdf, _) = print_pattern_pdf(
        &t,
        &PrintOptions {
            paper: Paper::Projector,
            cover: false,
            measured_check_mm: [98.0, 100.0],
            language: PrintLanguage::English,
            size: None,
        },
    )
    .unwrap();
    let scaled_grain = pdf_polylines_with_rgb(&scaled_pdf, "0.450 0.880 0.950 RG")
        .into_iter()
        .filter(|p| p.len() == 2)
        .max_by(|a, b| a[0].distance(a[1]).total_cmp(&b[0].distance(b[1])))
        .expect("scaled grain line shaft");
    let dx_ratio =
        (scaled_grain[1].x - scaled_grain[0].x) / (longest_proj[1].x - longest_proj[0].x);
    assert!((dx_ratio - 100.0 / 98.0).abs() < 1e-3);

    // 4. Print SVG: parse the `data-role="grain-line"` path `d` attribute and verify shaft
    //    angle AND both 3-point arrowhead wing subpaths.
    let svg = export::print_pattern_svg(&t).unwrap();
    let tag_start = svg
        .find("data-role=\"grain-line\" d=\"")
        .expect("print_pattern_svg must emit grain-line path");
    let d_start = tag_start + "data-role=\"grain-line\" d=\"".len();
    let d_end = d_start + svg[d_start..].find('"').unwrap();
    let d_attr = &svg[d_start..d_end];
    let mut subpaths: Vec<Vec<DVec2>> = Vec::new();
    let tokens: Vec<&str> = d_attr.split_whitespace().collect();
    let mut idx = 0;
    while idx < tokens.len() {
        match tokens[idx] {
            "M" => {
                let x: f64 = tokens[idx + 1].parse().unwrap();
                let y: f64 = tokens[idx + 2].parse().unwrap();
                subpaths.push(vec![DVec2::new(x, y)]);
                idx += 3;
            }
            "L" => {
                let x: f64 = tokens[idx + 1].parse().unwrap();
                let y: f64 = tokens[idx + 2].parse().unwrap();
                subpaths.last_mut().unwrap().push(DVec2::new(x, y));
                idx += 3;
            }
            _ => idx += 1,
        }
    }
    assert_eq!(
        subpaths.len(),
        3,
        "SVG grain line needs shaft + 2 arrowheads"
    );
    let svg_shaft = [subpaths[0][0], subpaths[0][1]];
    let svg_angle = (svg_shaft[1] - svg_shaft[0])
        .y
        .atan2((svg_shaft[1] - svg_shaft[0]).x)
        .to_degrees()
        .rem_euclid(180.0);
    assert!((svg_angle - 37.5).abs() <= 0.01);
    assert_double_arrowheads(svg_shaft, &subpaths[1..]);
}

/// A matched notch pair where one side already has its notch adds only the missing one, never a
/// second notch at the same place; a pair present on both sides is rejected.
#[test]
fn matched_notch_pair_adds_only_the_side_that_lacks_it() {
    let mut t = tapered_sleeve_template();
    let near = |at: f64| Notch::new(at, 0.005, NotchKind::V);
    // The right side seam already has a notch 0.3 mm from where the pair goes (within 0.5 mm).
    let side_m = DVec2::new(0.40, 0.0).distance(DVec2::new(0.35, 0.50));
    t.panels[0]
        .polygon
        .as_mut()
        .unwrap()
        .notches
        .insert("side_right".into(), vec![near(0.4 + 0.0003 / side_m)]);
    let pair = Command::SetNotchPair {
        panel_a: "sleeve".into(),
        edge_a: "side_right".into(),
        notch_a: near(0.4),
        panel_b: "sleeve".into(),
        edge_b: "side_left".into(),
        notch_b: near(0.6),
    };
    let edit = authoring::apply(&t, pair.clone()).unwrap();
    let notches = &edit.template.panels[0].polygon.as_ref().unwrap().notches;
    assert_eq!(notches["side_right"], vec![near(0.4 + 0.0003 / side_m)]);
    assert_eq!(notches["side_left"], vec![near(0.6)]);
    // Both sides have it now: the same pair again is refused.
    let err = authoring::apply(&edit.template, pair.clone())
        .err()
        .expect("a pair present on both sides is rejected");
    assert_eq!(err, "A matched notch pair is already at this seam position");
    // The other way round: only the left side has it, so only the right side gets one.
    let mut left_only = tapered_sleeve_template();
    left_only.panels[0]
        .polygon
        .as_mut()
        .unwrap()
        .notches
        .insert("side_left".into(), vec![near(0.6)]);
    let edit = authoring::apply(&left_only, pair).unwrap();
    let notches = &edit.template.panels[0].polygon.as_ref().unwrap().notches;
    assert_eq!(notches["side_right"], vec![near(0.4)]);
    assert_eq!(notches["side_left"], vec![near(0.6)]);
}
