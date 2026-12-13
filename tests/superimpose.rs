//! Superimpose (Over, Under and Side) on curved and moved target pieces, starting >= 30 cm off to
//! the side: every vertex of the moved piece lands at the cloth margin on the right side of the
//! target surface, rest geometry is bit-identical, and repeating the operation is idempotent.
use fashioncraft::{
    garment::{
        GarmentTemplate,
        domain::InternalLine,
        polygon::PolygonPattern,
        seam::{BoundaryRef, DEFAULT_SEAM_STIFFNESS, SeamSpec, Side},
        template::{Panel, Placement},
        transfer,
    },
    model::Pattern,
    vbd::VbdSolver,
};
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// Closest point on `triangles` (indexing `x`) to `q`, plus its unit normal oriented consistently
/// with `outward_sign` (the sign that makes triangle cross products point outward).
fn signed_distance_to_surface(
    q: DVec3,
    x: &[DVec3],
    triangles: &[[usize; 3]],
    outward_sign: f64,
) -> (f64, f64) {
    let mut best_d2 = f64::INFINITY;
    let mut best_closest = q;
    let mut best_normal = DVec3::Z;
    for t in triangles {
        let [a, b, c] = t.map(|i| x[i]);
        let p = closest_on_tri(q, [a, b, c]);
        let d2 = p.distance_squared(q);
        if d2 < best_d2 {
            best_d2 = d2;
            best_closest = p;
            best_normal = (b - a).cross(c - a).normalize_or_zero() * outward_sign;
        }
    }
    let dist = best_d2.sqrt();
    let signed = (q - best_closest).dot(best_normal);
    (dist, signed)
}

fn closest_on_tri(q: DVec3, [a, b, c]: [DVec3; 3]) -> DVec3 {
    let (e1, e2) = (b - a, c - a);
    let d = q - a;
    let (g11, g12, g22) = (e1.dot(e1), e1.dot(e2), e2.dot(e2));
    let det = g11 * g22 - g12 * g12;
    if det > 1e-30 {
        let (r1, r2) = (d.dot(e1), d.dot(e2));
        let s = (r1 * g22 - r2 * g12) / det;
        let u = (g11 * r2 - g12 * r1) / det;
        if s >= 0. && u >= 0. && s + u <= 1. {
            return a + e1 * s + e2 * u;
        }
    }
    let seg = |p: DVec3, r: DVec3| {
        let along = r - p;
        let k = ((q - p).dot(along) / along.length_squared().max(1e-30)).clamp(0., 1.);
        p + along * k
    };
    [seg(a, b), seg(b, c), seg(c, a)]
        .into_iter()
        .min_by(|u, v| u.distance_squared(q).total_cmp(&v.distance_squared(q)))
        .unwrap()
}

fn rect_polygon(w: f64, h: f64, subdivisions: u32, lines: Vec<InternalLine>) -> PolygonPattern {
    PolygonPattern {
        points: vec![
            DVec2::new(0., 0.),
            DVec2::new(w, 0.),
            DVec2::new(w, h),
            DVec2::new(0., h),
        ],
        edges: vec!["top".into(), "right".into(), "bottom".into(), "left".into()],
        subdivisions,
        meshing: None,
        curves: Default::default(),
        holes: vec![],
        lines,
        target_lengths: Default::default(),
        seam_allowances: Default::default(),
        notches: Default::default(),
        corner_treatments: Default::default(),
    }
}

fn panel(id: &str, w: f64, h: f64, placement: Placement, lines: Vec<InternalLine>) -> Panel {
    let mut base = GarmentTemplate::two_panel_demo().panels.remove(0);
    base.id = id.into();
    base.name = id.into();
    base.pattern = Pattern {
        width: w,
        height: h,
        nx: 4,
        ny: 4,
    };
    base.polygon = Some(rect_polygon(w, h, 2, lines));
    base.placement = placement;
    base.pins.clear();
    base
}

fn seam(id: &str, a_panel: &str, a_edge: &str, b_panel: &str, b_edge: &str) -> SeamSpec {
    SeamSpec {
        id: id.into(),
        a: BoundaryRef {
            reversed: false,
            panel: a_panel.into(),
            side: Side::Top,
            edge: Some(a_edge.into()),
            range: [0., 1.],
        },
        b: BoundaryRef {
            reversed: false,
            panel: b_panel.into(),
            side: Side::Top,
            edge: Some(b_edge.into()),
            range: [0., 1.],
        },
        a_tail: vec![],
        b_tail: vec![],
        reverse_b: true,
        notches: vec![],
        stiffness: DEFAULT_SEAM_STIFFNESS,
        allow_ease: false,
    }
}

fn two_piece_template(
    target_w: f64,
    target_h: f64,
    target_placement: Placement,
    moved_w: f64,
    moved_h: f64,
    moved_placement: Placement,
    seams: Vec<SeamSpec>,
) -> GarmentTemplate {
    let mut template = GarmentTemplate::two_panel_demo();
    template.version = 2;
    template.panels = vec![
        panel("target", target_w, target_h, target_placement, vec![]),
        panel("moved", moved_w, moved_h, moved_placement, vec![]),
    ];
    template.seams = seams;
    template
}

/// Bend a panel around a vertical cylinder of radius `r` centred on `axis` (with `theta = 0` at
/// `+z`, spanning `[-half_angle, +half_angle]`, `y = y_top - uv.y`).
fn wrap_on_cylinder(
    x: &mut [DVec3],
    uv: &[DVec2],
    vertices: std::ops::Range<usize>,
    width: f64,
    r: f64,
    axis: DVec3,
    y_top: f64,
) {
    for v in vertices {
        let theta = (uv[v].x - width * 0.5) / r;
        x[v] = DVec3::new(
            axis.x + r * theta.sin(),
            y_top - uv[v].y,
            axis.z + r * theta.cos(),
        );
    }
}

fn uv_bits(uv: &[DVec2]) -> Vec<[u64; 2]> {
    uv.iter().map(|p| [p.x.to_bits(), p.y.to_bits()]).collect()
}

#[test]
fn superimpose_over_and_under_bring_distant_piece_onto_curved_target() {
    let r = 0.20;
    let target_w = 0.36; // ~103 deg arc on R = 0.20
    let target_h = 0.36;
    let moved_w = 0.12;
    let moved_h = 0.14;
    let axis = DVec3::new(0., 1.0, 0.);
    let margin = 0.006;

    // Moved piece starts 40 cm to the right of the curved target's rightmost edge (~0.16 m).
    let template = two_piece_template(
        target_w,
        target_h,
        Placement::default(),
        moved_w,
        moved_h,
        Placement {
            translation: DVec3::new(0.60, 1.25, 0.10),
            rotation_degrees: DVec3::ZERO,
        },
        vec![],
    );
    let template_before = serde_json::to_string(&template).unwrap();
    let garment = template.compile().unwrap();
    let uv_before = uv_bits(&garment.mesh.uv);
    let target_range = &garment.panels[0];
    let moved_range = &garment.panels[1];

    let mut x = garment.initial_state.x.clone();
    wrap_on_cylinder(
        &mut x,
        &garment.mesh.uv,
        target_range.vertices.clone(),
        target_w,
        r,
        axis,
        1.30,
    );
    let target_triangles: Vec<[usize; 3]> = garment.mesh.triangles[target_range.triangles.clone()]
        .iter()
        .map(|t| t.vertices)
        .collect();

    // Verify precondition: moved starts at least 30 cm away from target.
    let initial_min_dist = x[moved_range.vertices.clone()]
        .iter()
        .map(|&q| signed_distance_to_surface(q, &x, &target_triangles, -1.0).0)
        .fold(f64::INFINITY, f64::min);
    assert!(
        initial_min_dist >= 0.30,
        "precondition: moved must start >= 30 cm away, got {initial_min_dist:.4} m"
    );

    for over in [true, false] {
        let laid = transfer::superimpose_positions(
            &x[moved_range.vertices.clone()],
            &x,
            &target_triangles,
            axis,
            over,
            margin,
        );
        let expected_sign = if over { 1.0 } else { -1.0 };
        for (idx, &p) in laid.iter().enumerate() {
            let (dist, signed) = signed_distance_to_surface(p, &x, &target_triangles, -1.0);
            assert!(
                (dist - margin).abs() <= 0.001,
                "over={over} v={idx}: distance {dist:.6} m != margin {margin:.6} m (p={p})"
            );
            assert!(
                (signed - expected_sign * margin).abs() <= 0.001,
                "over={over} v={idx}: signed distance {signed:.6} m != {:.6} m",
                expected_sign * margin
            );
        }
        // Rest geometry is untouched bit-for-bit.
        assert_eq!(uv_bits(&garment.mesh.uv), uv_before);
        assert_eq!(serde_json::to_string(&template).unwrap(), template_before);

        // Idempotency: repeating the operation does not change the result.
        let repeated =
            transfer::superimpose_positions(&laid, &x, &target_triangles, axis, over, margin);
        let max_diff = laid
            .iter()
            .zip(&repeated)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0_f64, f64::max);
        assert!(
            max_diff <= 1e-12,
            "over={over}: repeating superimpose moved vertices by {max_diff:.3e} m"
        );

        // OGC / solver accepts the resulting placement as intersection-free.
        let mut state = garment.initial_state.clone();
        state.x = x.clone();
        for (v, p) in moved_range.vertices.clone().zip(laid) {
            state.x[v] = p;
        }
        VbdSolver::new(Arc::new(garment.clone()), None, &state)
            .unwrap_or_else(|e| panic!("over={over}: solver rejected superimposed state: {e}"));
    }
}

#[test]
fn superimpose_over_and_under_bring_distant_piece_onto_moved_rotated_target() {
    let margin = 0.006;
    let target_placement = Placement {
        translation: DVec3::new(0.35, 1.25, 0.25),
        rotation_degrees: DVec3::new(15., 35., -10.),
    };
    let moved_placement = Placement {
        translation: DVec3::new(0.95, 1.20, 0.15),
        rotation_degrees: DVec3::new(0., -20., 5.),
    };
    let template = two_piece_template(
        0.34,
        0.34,
        target_placement,
        0.12,
        0.14,
        moved_placement,
        vec![],
    );
    let template_before = serde_json::to_string(&template).unwrap();
    let garment = template.compile().unwrap();
    let uv_before = uv_bits(&garment.mesh.uv);
    let target_range = &garment.panels[0];
    let moved_range = &garment.panels[1];
    let x = &garment.initial_state.x;
    let target_triangles: Vec<[usize; 3]> = garment.mesh.triangles[target_range.triangles.clone()]
        .iter()
        .map(|t| t.vertices)
        .collect();
    let axis = DVec3::new(0., 1.0, 0.);

    // Outward normal of the flat target panel (front face is -cross in ClothCraft's (u, -v, 0) frame).
    let sample_t = target_triangles[0];
    let raw_n = (x[sample_t[1]] - x[sample_t[0]])
        .cross(x[sample_t[2]] - x[sample_t[0]])
        .normalize();
    let target_centre = x[target_range.vertices.clone()]
        .iter()
        .copied()
        .sum::<DVec3>()
        / target_range.vertices.len() as f64;
    let mut away = target_centre - axis;
    away.y = 0.;
    let outward_sign = if raw_n.dot(away) >= 0. { 1.0 } else { -1.0 };

    let initial_min_dist = x[moved_range.vertices.clone()]
        .iter()
        .map(|&q| signed_distance_to_surface(q, x, &target_triangles, outward_sign).0)
        .fold(f64::INFINITY, f64::min);
    assert!(
        initial_min_dist >= 0.30,
        "precondition: moved must start >= 30 cm away, got {initial_min_dist:.4} m"
    );

    for over in [true, false] {
        let laid = transfer::superimpose_positions(
            &x[moved_range.vertices.clone()],
            x,
            &target_triangles,
            axis,
            over,
            margin,
        );
        let expected_sign = if over { 1.0 } else { -1.0 };
        for (idx, &p) in laid.iter().enumerate() {
            let (dist, signed) = signed_distance_to_surface(p, x, &target_triangles, outward_sign);
            assert!(
                (dist - margin).abs() <= 1e-6,
                "over={over} v={idx}: distance {dist:.6} m != margin {margin:.6} m"
            );
            assert!(
                (signed - expected_sign * margin).abs() <= 1e-6,
                "over={over} v={idx}: signed distance {signed:.6} m != {:.6} m",
                expected_sign * margin
            );
        }
        assert_eq!(uv_bits(&garment.mesh.uv), uv_before);
        assert_eq!(serde_json::to_string(&template).unwrap(), template_before);

        let repeated =
            transfer::superimpose_positions(&laid, x, &target_triangles, axis, over, margin);
        let max_diff = laid
            .iter()
            .zip(&repeated)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0_f64, f64::max);
        assert!(
            max_diff <= 1e-12,
            "over={over}: repeating superimpose moved vertices by {max_diff:.3e} m"
        );
    }
}

#[test]
fn superimpose_side_follows_curved_target_seam_from_distant_start() {
    let r = 0.20;
    let target_w = 0.32; // ~91 deg arc on R = 0.20
    let target_h = 0.24;
    let moved_w = 0.32;
    let moved_h = 0.14;
    let axis = DVec3::new(0., 1.0, 0.);
    let y_top = 1.30;
    let y_hem = y_top - target_h;
    let margin = 0.006;

    // Horizontal curved seam: moved's top edge sewn to target's bottom hem, starting 40 cm aside.
    let mut s = seam("hem", "target", "bottom", "moved", "top");
    s.reverse_b = true;
    let template = two_piece_template(
        target_w,
        target_h,
        Placement::default(),
        moved_w,
        moved_h,
        Placement {
            translation: DVec3::new(0.60, 1.10, 0.10),
            rotation_degrees: DVec3::ZERO,
        },
        vec![s],
    );
    let template_before = serde_json::to_string(&template).unwrap();
    let garment = template.compile().unwrap();
    let uv_before = uv_bits(&garment.mesh.uv);
    let target_range = &garment.panels[0];
    let moved_range = &garment.panels[1];

    let mut x = garment.initial_state.x.clone();
    wrap_on_cylinder(
        &mut x,
        &garment.mesh.uv,
        target_range.vertices.clone(),
        target_w,
        r,
        axis,
        y_top,
    );

    let target_triangles: Vec<[usize; 3]> = garment.mesh.triangles[target_range.triangles.clone()]
        .iter()
        .map(|t| t.vertices)
        .collect();
    let initial_min_dist = x[moved_range.vertices.clone()]
        .iter()
        .map(|&q| signed_distance_to_surface(q, &x, &target_triangles, -1.0).0)
        .fold(f64::INFINITY, f64::min);
    assert!(
        initial_min_dist >= 0.30,
        "precondition: moved must start >= 30 cm away, got {initial_min_dist:.4} m"
    );

    let placed = transfer::superimpose_side(&template, &garment, &x, "moved", margin).unwrap();
    assert_eq!(placed.len(), moved_range.vertices.len());

    // Every vertex of moved lies on the cylinder continuation (within 2 mm at 14 cm below a
    // 2.5 cm faceted arc; e8b0769 deviated by 25–59 mm across the chord), below the hem by
    // `margin + uv.y`, and every seam-edge vertex sits at exact distance `margin` (<= 1 mm) from
    // target's curved hem on the far side away from target.
    for &(v, p) in &placed {
        let uv = garment.mesh.uv[v];
        let radial = DVec3::new(p.x - axis.x, 0., p.z - axis.z).length();
        assert!(
            (radial - r).abs() <= 0.002,
            "v={v}: radial {radial:.6} m deviates from cylinder radius {r:.6} m (p={p})"
        );
        let expected_y = y_hem - margin - uv.y;
        assert!(
            (p.y - expected_y).abs() <= 0.001,
            "v={v}: y={:.6} m != expected {expected_y:.6} m",
            p.y
        );
        if uv.y.abs() <= 1e-9 {
            let (dist, _) = signed_distance_to_surface(p, &x, &target_triangles, -1.0);
            assert!(
                (dist - margin).abs() <= 0.001,
                "seam-edge v={v}: distance {dist:.6} m != margin {margin:.6} m"
            );
        }
    }

    // Rest geometry is untouched bit-for-bit.
    assert_eq!(uv_bits(&garment.mesh.uv), uv_before);
    assert_eq!(serde_json::to_string(&template).unwrap(), template_before);

    // Repeating superimpose_side gives the exact same positions.
    let mut x2 = x.clone();
    for &(v, p) in &placed {
        x2[v] = p;
    }
    let repeated = transfer::superimpose_side(&template, &garment, &x2, "moved", margin).unwrap();
    let max_diff = placed
        .iter()
        .zip(&repeated)
        .map(|((_, a), (_, b))| a.distance(*b))
        .fold(0.0_f64, f64::max);
    assert!(
        max_diff <= 1e-12,
        "repeating superimpose_side moved vertices by {max_diff:.3e} m"
    );

    let mut state = garment.initial_state.clone();
    state.x = x2;
    VbdSolver::new(Arc::new(garment.clone()), None, &state)
        .expect("solver must accept curved superimpose_side state");
}

#[test]
fn superimpose_side_vertical_seam_on_curved_target_uses_local_tangent_plane() {
    let r = 0.20;
    let target_w = 0.36; // half_angle = 0.9 rad (~51.6 deg)
    let target_h = 0.24;
    let moved_w = 0.14;
    let moved_h = 0.24;
    let axis = DVec3::new(0., 1.0, 0.);
    let y_top = 1.30;
    let margin = 0.006;

    // Vertical seam on the curved target's right edge (theta = +half_angle), moved starts 40 cm away.
    let mut s = seam("side", "target", "right", "moved", "left");
    s.reverse_b = true;
    let template = two_piece_template(
        target_w,
        target_h,
        Placement::default(),
        moved_w,
        moved_h,
        Placement {
            translation: DVec3::new(0.65, 1.25, 0.10),
            rotation_degrees: DVec3::ZERO,
        },
        vec![s],
    );
    let garment = template.compile().unwrap();
    let target_range = &garment.panels[0];
    let moved_range = &garment.panels[1];

    let mut x = garment.initial_state.x.clone();
    wrap_on_cylinder(
        &mut x,
        &garment.mesh.uv,
        target_range.vertices.clone(),
        target_w,
        r,
        axis,
        y_top,
    );

    let placed = transfer::superimpose_side(&template, &garment, &x, "moved", margin).unwrap();
    let half_angle = (target_w * 0.5) / r;
    let edge_pt = DVec3::new(r * half_angle.sin(), y_top, r * half_angle.cos());
    let local_normal = DVec3::new(half_angle.sin(), 0., half_angle.cos());
    let local_across = DVec3::new(half_angle.cos(), 0., -half_angle.sin());

    // Local tangent plane tolerance allows for chordal discretization of the 4-subdivision arc.
    for &(v, p) in &placed {
        let rel = p - edge_pt;
        let normal_err = rel.dot(local_normal).abs();
        let lateral = rel.dot(local_across);
        let expected_lateral = margin + garment.mesh.uv[v].x;
        assert!(
            normal_err <= 0.015,
            "v={v}: deviates {normal_err:.4} m from local tangent plane at curved edge (p={p})"
        );
        assert!(
            (lateral - expected_lateral).abs() <= 0.015,
            "v={v}: lateral {lateral:.4} m != expected {expected_lateral:.4} m"
        );
    }

    let mut x2 = x.clone();
    for &(v, p) in &placed {
        x2[v] = p;
    }
    let repeated = transfer::superimpose_side(&template, &garment, &x2, "moved", margin).unwrap();
    let max_diff = placed
        .iter()
        .zip(&repeated)
        .map(|((_, a), (_, b))| a.distance(*b))
        .fold(0.0_f64, f64::max);
    assert!(max_diff <= 1e-12);
    assert_eq!(placed.len(), moved_range.vertices.len());
}

#[test]
fn superimpose_panel_follows_seam_onto_curved_target_internal_line_and_outer_edge() {
    use std::collections::BTreeSet;

    let r = 0.20;
    let target_w = 0.36;
    let target_h = 0.36;
    let axis = DVec3::new(0., 1.0, 0.);
    let y_top = 1.30;
    let margin = 0.006;

    // Case 1: a 10 x 12 cm pocket sewn on 3 sides (left, bottom, right) to an open 3-side
    // internal U-line on the LEFT side of the curved bodice, starting 40 cm off to the RIGHT.
    // Bringing it along the seam must land it on the left side over the U-line, not on the
    // nearest (right) edge of the bodice.
    let pocket_u = InternalLine {
        id: "pocket_u".into(),
        points: vec![
            DVec2::new(0.05, 0.12),
            DVec2::new(0.05, 0.24),
            DVec2::new(0.15, 0.24),
            DVec2::new(0.15, 0.12),
        ],
        tangents: vec![DVec2::ZERO; 4],
        closed: false,
        group: None,
    };
    let mut pocket_template = GarmentTemplate::two_panel_demo();
    pocket_template.version = 2;
    pocket_template.panels = vec![
        panel(
            "target",
            target_w,
            target_h,
            Placement::default(),
            vec![pocket_u],
        ),
        panel(
            "pocket",
            0.10,
            0.12,
            Placement {
                translation: DVec3::new(0.60, 1.25, 0.10),
                rotation_degrees: DVec3::ZERO,
            },
            vec![],
        ),
    ];
    // Pocket perimeter edges: top (0->0.10,0), right (0.10,0->0.10,0.12), bottom (0.10,0.12->0,0.12),
    // left (0,0.12->0,0). Reversing left->bottom->right matches pocket_u from (0.05,0.12) down, right, up.
    pocket_template.seams = vec![SeamSpec {
        id: "pocket_seam".into(),
        a: BoundaryRef {
            reversed: false,
            panel: "target".into(),
            side: Side::Top,
            edge: Some("pocket_u".into()),
            range: [0., 1.],
        },
        b: BoundaryRef {
            reversed: true,
            panel: "pocket".into(),
            side: Side::Top,
            edge: Some("left".into()),
            range: [0., 1.],
        },
        a_tail: vec![],
        b_tail: vec![
            BoundaryRef {
                reversed: true,
                panel: "pocket".into(),
                side: Side::Top,
                edge: Some("bottom".into()),
                range: [0., 1.],
            },
            BoundaryRef {
                reversed: true,
                panel: "pocket".into(),
                side: Side::Top,
                edge: Some("right".into()),
                range: [0., 1.],
            },
        ],
        reverse_b: false,
        notches: vec![],
        stiffness: DEFAULT_SEAM_STIFFNESS,
        allow_ease: false,
    }];
    let pocket_before = serde_json::to_string(&pocket_template).unwrap();
    let pocket_garment = pocket_template.compile().unwrap();
    let pocket_uv_before = uv_bits(&pocket_garment.mesh.uv);
    let mut x = pocket_garment.initial_state.x.clone();
    wrap_on_cylinder(
        &mut x,
        &pocket_garment.mesh.uv,
        pocket_garment.panels[0].vertices.clone(),
        target_w,
        r,
        axis,
        y_top,
    );
    let target_triangles: Vec<[usize; 3]> = pocket_garment.mesh.triangles
        [pocket_garment.panels[0].triangles.clone()]
    .iter()
    .map(|t| t.vertices)
    .collect();
    let partners: BTreeSet<&str> = ["target"].into_iter().collect();

    for over in [true, false] {
        let laid = transfer::superimpose_panel(
            &pocket_template,
            &pocket_garment,
            &x,
            "pocket",
            &partners,
            axis,
            over,
            margin,
        )
        .unwrap();
        let expected_sign = if over { 1.0 } else { -1.0 };
        for (idx, &p) in laid.iter().enumerate() {
            let (dist, signed) = signed_distance_to_surface(p, &x, &target_triangles, -1.0);
            assert!(
                (dist - margin).abs() <= 0.001,
                "pocket over={over} v={idx}: distance {dist:.6} m != margin {margin:.6} m"
            );
            assert!(
                (signed - expected_sign * margin).abs() <= 0.001,
                "pocket over={over} v={idx}: signed {signed:.6} m != {:.6} m",
                expected_sign * margin
            );
        }
        // Check that the pocket landed on the left side over the U-line (seam gap near margin).
        let mut x_after = x.clone();
        for (v, p) in pocket_garment.panels[1].vertices.clone().zip(&laid) {
            x_after[v] = *p;
        }
        let max_seam_gap = pocket_garment.seams[0]
            .probes
            .iter()
            .map(|probe| probe.gap(&x_after).length())
            .fold(0.0_f64, f64::max);
        assert!(
            max_seam_gap <= margin + 0.005,
            "pocket over={over}: seam gap {max_seam_gap:.4} m too large (did not land on seam)"
        );
        assert_eq!(uv_bits(&pocket_garment.mesh.uv), pocket_uv_before);
        assert_eq!(
            serde_json::to_string(&pocket_template).unwrap(),
            pocket_before
        );

        // Bit-exact idempotency.
        let repeated = transfer::superimpose_panel(
            &pocket_template,
            &pocket_garment,
            &x_after,
            "pocket",
            &partners,
            axis,
            over,
            margin,
        )
        .unwrap();
        assert_eq!(
            laid, repeated,
            "pocket over={over}: must be bit-identical on repeat"
        );

        let mut state = pocket_garment.initial_state.clone();
        state.x = x_after;
        VbdSolver::new(Arc::new(pocket_garment.clone()), None, &state)
            .unwrap_or_else(|e| panic!("pocket over={over}: solver rejected state: {e}"));
    }

    // Case 2: a 10 x 20 cm facing sewn along one straight outer edge (target's right edge),
    // starting 40 cm to the right. Over/Under must fold it onto the target's interior surface.
    let mut s = seam("facing_edge", "target", "right", "moved", "left");
    s.reverse_b = true;
    let facing_template = two_piece_template(
        target_w,
        0.20,
        Placement::default(),
        0.10,
        0.20,
        Placement {
            translation: DVec3::new(0.65, 1.25, 0.10),
            rotation_degrees: DVec3::ZERO,
        },
        vec![s],
    );
    let facing_garment = facing_template.compile().unwrap();
    let mut fx = facing_garment.initial_state.x.clone();
    wrap_on_cylinder(
        &mut fx,
        &facing_garment.mesh.uv,
        facing_garment.panels[0].vertices.clone(),
        target_w,
        r,
        axis,
        y_top,
    );
    let facing_tris: Vec<[usize; 3]> = facing_garment.mesh.triangles
        [facing_garment.panels[0].triangles.clone()]
    .iter()
    .map(|t| t.vertices)
    .collect();
    for over in [true, false] {
        let laid = transfer::superimpose_panel(
            &facing_template,
            &facing_garment,
            &fx,
            "moved",
            &partners,
            axis,
            over,
            margin,
        )
        .unwrap();
        let expected_sign = if over { 1.0 } else { -1.0 };
        for (idx, &p) in laid.iter().enumerate() {
            let (dist, signed) = signed_distance_to_surface(p, &fx, &facing_tris, -1.0);
            assert!(
                (dist - margin).abs() <= 0.001,
                "facing over={over} v={idx}: distance {dist:.6} m != margin {margin:.6} m"
            );
            assert!(
                (signed - expected_sign * margin).abs() <= 0.001,
                "facing over={over} v={idx}: signed {signed:.6} m != {:.6} m",
                expected_sign * margin
            );
        }
        let mut fx_after = fx.clone();
        for (v, p) in facing_garment.panels[1].vertices.clone().zip(&laid) {
            fx_after[v] = *p;
        }
        let repeated = transfer::superimpose_panel(
            &facing_template,
            &facing_garment,
            &fx_after,
            "moved",
            &partners,
            axis,
            over,
            margin,
        )
        .unwrap();
        assert_eq!(
            laid, repeated,
            "facing over={over}: must be bit-identical on repeat"
        );

        let mut state = facing_garment.initial_state.clone();
        state.x = fx_after;
        VbdSolver::new(Arc::new(facing_garment.clone()), None, &state)
            .unwrap_or_else(|e| panic!("facing over={over}: solver rejected state: {e}"));
    }
}

#[test]
fn superimpose_over_and_under_orient_front_and_back_partners_per_piece() {
    // Unrotated front and back panels wrapped around a vertical axis (as presets and
    // garment_spec place them: same local frame, so their triangle cross products point in
    // opposite radial senses). Over must leave every point outside the cylinder within 0.5 mm
    // of the requested margin, and Under inside within 0.5 mm, on both halves and for both
    // centred and shifted axes.
    let (w, h, r) = (0.5, 0.3, 0.16);
    let y_top = 1.40;
    let margin = 0.006;
    let tol = 0.0005;

    let mut template = GarmentTemplate::two_panel_demo();
    template.version = 2;
    template.panels = vec![
        panel("front", w, h, Placement::default(), vec![]),
        panel("back", w, h, Placement::default(), vec![]),
    ];
    template.seams.clear();
    let garment = template.compile().unwrap();
    let uv = &garment.mesh.uv;
    let mut x = garment.initial_state.x.clone();
    for (k, p) in garment.panels.iter().enumerate() {
        let zs = if k == 0 { 1.0 } else { -1.0 };
        for v in p.vertices.clone() {
            let phi = (uv[v].x - w / 2.) / r;
            x[v] = DVec3::new(r * phi.sin(), y_top - uv[v].y, zs * r * phi.cos());
        }
    }
    let tris: Vec<[usize; 3]> = garment.mesh.triangles.iter().map(|t| t.vertices).collect();

    for (label, axis) in [
        ("axis at centre", DVec3::new(0., 1.0, 0.)),
        ("axis 0.1 m behind centre", DVec3::new(0., 1.0, -0.10)),
    ] {
        for (side, zs) in [("near front", 1.0), ("near back", -1.0)] {
            let moved: Vec<DVec3> = (0..9)
                .map(|k| {
                    let phi = -0.3 + 0.3 * (k % 3) as f64;
                    let y = 1.20 + 0.025 * (k / 3) as f64;
                    let rr = r + 0.01;
                    DVec3::new(rr * phi.sin(), y, zs * rr * phi.cos())
                })
                .collect();
            for over in [true, false] {
                let laid = transfer::superimpose_positions(&moved, &x, &tris, axis, over, margin);
                let expected = if over { margin } else { -margin };
                let (lo, hi) = laid
                    .iter()
                    .map(|p| DVec3::new(p.x, 0., p.z).length() - r)
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), d| {
                        (l.min(d), h.max(d))
                    });
                for (idx, p) in laid.iter().enumerate() {
                    let radial_offset = DVec3::new(p.x, 0., p.z).length() - r;
                    assert!(
                        (radial_offset - expected).abs() <= tol,
                        "{label}, {side}, over={over}, v={idx}: radial offset {:.2} mm (range {:.2}..{:.2} mm) differs from expected {:.2} mm by more than {:.2} mm",
                        radial_offset * 1e3,
                        lo * 1e3,
                        hi * 1e3,
                        expected * 1e3,
                        tol * 1e3,
                    );
                }
            }
        }
    }
}

#[test]
fn superimpose_panel_preserves_tubular_cuff_on_ring_seam() {
    use std::collections::BTreeSet;

    let (w, h_sleeve, h_cuff) = (0.30, 0.25, 0.08);
    let span = std::f64::consts::TAU * 0.97;
    let r = w / span;
    // Arm cylinder 30 cm to the side of the body axis.
    let centre = DVec3::new(0.30, 0., 0.);
    let axis = DVec3::new(0., 1.0, 0.);
    let y_top = 1.30;
    let margin = 0.006;

    let mut template = GarmentTemplate::two_panel_demo();
    template.version = 2;
    template.panels = vec![
        panel("sleeve", w, h_sleeve, Placement::default(), vec![]),
        panel("cuff", w, h_cuff, Placement::default(), vec![]),
    ];
    template.seams = vec![seam("cuff-attach", "sleeve", "bottom", "cuff", "top")];
    let garment = template.compile().unwrap();
    let (sleeve, cuff) = (&garment.panels[0], &garment.panels[1]);
    let uv = &garment.mesh.uv;
    let mut x = garment.initial_state.x.clone();
    let wrap = |u: DVec2, top: f64, radius: f64| {
        let theta = u.x / w * span;
        DVec3::new(
            centre.x + radius * theta.sin(),
            top - u.y,
            centre.z + radius * theta.cos(),
        )
    };
    for v in sleeve.vertices.clone() {
        x[v] = wrap(uv[v], y_top, r);
    }
    // The cuff starts as a tube 2 cm below the sleeve hem.
    for v in cuff.vertices.clone() {
        x[v] = wrap(uv[v], y_top - h_sleeve - 0.02, r);
    }
    let cuff_tris: Vec<[usize; 3]> = garment.mesh.triangles[cuff.triangles.clone()]
        .iter()
        .map(|t| t.vertices)
        .collect();
    let partners: BTreeSet<&str> = ["sleeve"].into_iter().collect();

    for over in [true, false] {
        let laid = transfer::superimpose_panel(
            &template, &garment, &x, "cuff", &partners, axis, over, margin,
        )
        .unwrap();
        let mut x2 = x.clone();
        for (v, p) in cuff.vertices.clone().zip(&laid) {
            x2[v] = *p;
        }
        let mut worst_edge_strain = 0.0_f64;
        let mut min_area_ratio = f64::INFINITY;
        for t in &cuff_tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let rest = uv[a].distance(uv[b]);
                let now = x2[a].distance(x2[b]);
                worst_edge_strain = worst_edge_strain.max((now / rest - 1.).abs());
            }
            let rest_area = 0.5 * (uv[t[1]] - uv[t[0]]).perp_dot(uv[t[2]] - uv[t[0]]).abs();
            let now_area = 0.5 * (x2[t[1]] - x2[t[0]]).cross(x2[t[2]] - x2[t[0]]).length();
            min_area_ratio = min_area_ratio.min(now_area / rest_area);
        }
        let max_seam_gap = garment.seams[0]
            .probes
            .iter()
            .map(|p| p.gap(&x2).length())
            .fold(0.0_f64, f64::max);

        let mut state = garment.initial_state.clone();
        state.x = x2;
        VbdSolver::new(Arc::new(garment.clone()), None, &state).unwrap_or_else(|e| {
            panic!(
                "cuff over={over}: VbdSolver::new rejected start state: {e} (worst edge strain {:.1} %, min area ratio {:.3}, seam gap {:.1} mm)",
                worst_edge_strain * 100.,
                min_area_ratio,
                max_seam_gap * 1e3,
            )
        });
        assert!(
            worst_edge_strain <= 0.50,
            "cuff over={over}: worst edge strain {:.1} % exceeds 50 % (min area ratio {:.3}, seam gap {:.1} mm)",
            worst_edge_strain * 100.,
            min_area_ratio,
            max_seam_gap * 1e3,
        );
        assert!(
            min_area_ratio >= 0.5,
            "cuff over={over}: min triangle area ratio {:.3} < 0.5 (worst edge strain {:.1} %, seam gap {:.1} mm)",
            min_area_ratio,
            worst_edge_strain * 100.,
            max_seam_gap * 1e3,
        );
        assert!(
            max_seam_gap <= 0.025,
            "cuff over={over}: max seam gap {:.1} mm > 25 mm (worst edge strain {:.1} %, min area ratio {:.3})",
            max_seam_gap * 1e3,
            worst_edge_strain * 100.,
            min_area_ratio,
        );
    }
}

#[test]
fn superimpose_panel_brings_distant_large_curved_seams_onto_target() {
    use std::collections::BTreeSet;

    let axis = DVec3::new(0., 1.0, 0.);
    let y_top = 1.30;
    let margin = 0.006;

    // 1..3: single-edge curved top seams (30 cm facing, 36 cm neck/waist facing, 40 cm yoke)
    // on an R = 0.20 m cylinder, each starting flat 40 cm off to the right.
    // Bounds match fbca420 (gap <= fbca420 + 2 mm, min area >= min(0.5, fbca420), strain <= fbca420 + 5%).
    struct EdgeCase {
        name: &'static str,
        w: f64,
        target_h: f64,
        moved_h: f64,
        r: f64,
        gap_lim: f64,
        area_lim: f64,
        strain_lim: f64,
    }
    let edge_cases = [
        EdgeCase {
            name: "facing_30cm",
            w: 0.30,
            target_h: 0.36,
            moved_h: 0.08,
            r: 0.20,
            gap_lim: 0.0166,
            area_lim: 0.50,
            strain_lim: 0.55,
        },
        EdgeCase {
            name: "facing_36cm",
            w: 0.36,
            target_h: 0.36,
            moved_h: 0.08,
            r: 0.20,
            gap_lim: 0.0235,
            area_lim: 0.41,
            strain_lim: 0.58,
        },
        EdgeCase {
            name: "yoke_40cm",
            w: 0.40,
            target_h: 0.36,
            moved_h: 0.12,
            r: 0.20,
            gap_lim: 0.0308,
            area_lim: 0.31,
            strain_lim: 0.73,
        },
    ];

    for EdgeCase {
        name,
        w,
        target_h,
        moved_h,
        r,
        gap_lim,
        area_lim,
        strain_lim,
    } in edge_cases
    {
        let mut s = seam("top_seam", "target", "top", "moved", "top");
        s.reverse_b = false;
        let template = two_piece_template(
            w,
            target_h,
            Placement::default(),
            w,
            moved_h,
            Placement {
                translation: DVec3::new(0.60, 1.25, 0.10),
                rotation_degrees: DVec3::ZERO,
            },
            vec![s],
        );
        let garment = template.compile().unwrap();
        let target_range = &garment.panels[0];
        let moved_range = &garment.panels[1];
        let mut x = garment.initial_state.x.clone();
        wrap_on_cylinder(
            &mut x,
            &garment.mesh.uv,
            target_range.vertices.clone(),
            w,
            r,
            axis,
            y_top,
        );
        let target_tris: Vec<[usize; 3]> = garment.mesh.triangles[target_range.triangles.clone()]
            .iter()
            .map(|t| t.vertices)
            .collect();
        let moved_tris: Vec<[usize; 3]> = garment.mesh.triangles[moved_range.triangles.clone()]
            .iter()
            .map(|t| t.vertices)
            .collect();
        let partners: BTreeSet<&str> = ["target"].into_iter().collect();

        for over in [true, false] {
            let laid = transfer::superimpose_panel(
                &template, &garment, &x, "moved", &partners, axis, over, margin,
            )
            .unwrap();
            let expected_sign = if over { 1.0 } else { -1.0 };
            let wrong_side = laid
                .iter()
                .filter(|&&p| {
                    let (_, signed) = signed_distance_to_surface(p, &x, &target_tris, -1.0);
                    signed * expected_sign <= 0.0
                })
                .count();
            let mut x2 = x.clone();
            for (v, p) in moved_range.vertices.clone().zip(&laid) {
                x2[v] = *p;
            }
            let max_seam_gap = garment.seams[0]
                .probes
                .iter()
                .map(|probe| probe.gap(&x2).length())
                .fold(0.0_f64, f64::max);
            let mut worst_strain = 0.0_f64;
            let mut min_area_ratio = f64::INFINITY;
            for t in &moved_tris {
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let rest = garment.mesh.uv[a].distance(garment.mesh.uv[b]);
                    let now = x2[a].distance(x2[b]);
                    worst_strain = worst_strain.max((now / rest - 1.).abs());
                }
                let rest_a = 0.5
                    * (garment.mesh.uv[t[1]] - garment.mesh.uv[t[0]])
                        .perp_dot(garment.mesh.uv[t[2]] - garment.mesh.uv[t[0]])
                        .abs();
                let now_a = 0.5 * (x2[t[1]] - x2[t[0]]).cross(x2[t[2]] - x2[t[0]]).length();
                min_area_ratio = min_area_ratio.min(now_a / rest_a);
            }
            let mut state = garment.initial_state.clone();
            state.x = x2;
            VbdSolver::new(Arc::new(garment.clone()), None, &state).unwrap_or_else(|e| {
                panic!("{name} over={over}: VbdSolver::new rejected state: {e}")
            });
            assert_eq!(
                wrong_side,
                0,
                "{name} over={over}: {wrong_side}/{} vertices landed on wrong side (seam gap {:.1} mm, strain {:.1} %, min area {:.3})",
                laid.len(),
                max_seam_gap * 1e3,
                worst_strain * 100.,
                min_area_ratio,
            );
            assert!(
                max_seam_gap <= gap_lim,
                "{name} over={over}: seam gap {:.1} mm > {:.1} mm (strain {:.1} %, min area {:.3})",
                max_seam_gap * 1e3,
                gap_lim * 1e3,
                worst_strain * 100.,
                min_area_ratio,
            );
            assert!(
                min_area_ratio >= area_lim,
                "{name} over={over}: min area ratio {:.3} < {:.3} (seam gap {:.1} mm, strain {:.1} %)",
                min_area_ratio,
                area_lim,
                max_seam_gap * 1e3,
                worst_strain * 100.,
            );
            assert!(
                worst_strain <= strain_lim,
                "{name} over={over}: worst edge strain {:.1} % > {:.1} % (seam gap {:.1} mm, min area {:.3})",
                worst_strain * 100.,
                strain_lim * 100.,
                max_seam_gap * 1e3,
                min_area_ratio,
            );
        }
    }

    // 4: 30 x 20 cm U-pocket sewn on 3 sides to an internal U-line on R = 0.17 m, starting 40 cm away.
    let (target_w, target_h, r) = (0.40, 0.36, 0.17);
    let pocket_u = InternalLine {
        id: "pocket_u".into(),
        points: vec![
            DVec2::new(0.05, 0.08),
            DVec2::new(0.05, 0.28),
            DVec2::new(0.35, 0.28),
            DVec2::new(0.35, 0.08),
        ],
        tangents: vec![DVec2::ZERO; 4],
        closed: false,
        group: None,
    };
    let mut pocket_template = GarmentTemplate::two_panel_demo();
    pocket_template.version = 2;
    pocket_template.panels = vec![
        panel(
            "target",
            target_w,
            target_h,
            Placement::default(),
            vec![pocket_u],
        ),
        panel(
            "pocket",
            0.30,
            0.20,
            Placement {
                translation: DVec3::new(0.60, 1.25, 0.10),
                rotation_degrees: DVec3::ZERO,
            },
            vec![],
        ),
    ];
    pocket_template.seams = vec![SeamSpec {
        id: "pocket_seam".into(),
        a: BoundaryRef {
            reversed: false,
            panel: "target".into(),
            side: Side::Top,
            edge: Some("pocket_u".into()),
            range: [0., 1.],
        },
        b: BoundaryRef {
            reversed: true,
            panel: "pocket".into(),
            side: Side::Top,
            edge: Some("left".into()),
            range: [0., 1.],
        },
        a_tail: vec![],
        b_tail: vec![
            BoundaryRef {
                reversed: true,
                panel: "pocket".into(),
                side: Side::Top,
                edge: Some("bottom".into()),
                range: [0., 1.],
            },
            BoundaryRef {
                reversed: true,
                panel: "pocket".into(),
                side: Side::Top,
                edge: Some("right".into()),
                range: [0., 1.],
            },
        ],
        reverse_b: false,
        notches: vec![],
        stiffness: DEFAULT_SEAM_STIFFNESS,
        allow_ease: false,
    }];
    let pocket_garment = pocket_template.compile().unwrap();
    let mut px = pocket_garment.initial_state.x.clone();
    wrap_on_cylinder(
        &mut px,
        &pocket_garment.mesh.uv,
        pocket_garment.panels[0].vertices.clone(),
        target_w,
        r,
        axis,
        y_top,
    );
    let pocket_target_tris: Vec<[usize; 3]> = pocket_garment.mesh.triangles
        [pocket_garment.panels[0].triangles.clone()]
    .iter()
    .map(|t| t.vertices)
    .collect();
    let pocket_tris: Vec<[usize; 3]> = pocket_garment.mesh.triangles
        [pocket_garment.panels[1].triangles.clone()]
    .iter()
    .map(|t| t.vertices)
    .collect();
    let partners: BTreeSet<&str> = ["target"].into_iter().collect();

    for over in [true, false] {
        let laid = transfer::superimpose_panel(
            &pocket_template,
            &pocket_garment,
            &px,
            "pocket",
            &partners,
            axis,
            over,
            margin,
        )
        .unwrap();
        let expected_sign = if over { 1.0 } else { -1.0 };
        let wrong_side = laid
            .iter()
            .filter(|&&p| {
                let (_, signed) = signed_distance_to_surface(p, &px, &pocket_target_tris, -1.0);
                signed * expected_sign <= 0.0
            })
            .count();
        let mut px2 = px.clone();
        for (v, p) in pocket_garment.panels[1].vertices.clone().zip(&laid) {
            px2[v] = *p;
        }
        let max_seam_gap = pocket_garment.seams[0]
            .probes
            .iter()
            .map(|probe| probe.gap(&px2).length())
            .fold(0.0_f64, f64::max);
        let mut worst_strain = 0.0_f64;
        let mut min_area_ratio = f64::INFINITY;
        for t in &pocket_tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let rest = pocket_garment.mesh.uv[a].distance(pocket_garment.mesh.uv[b]);
                let now = px2[a].distance(px2[b]);
                worst_strain = worst_strain.max((now / rest - 1.).abs());
            }
            let rest_a = 0.5
                * (pocket_garment.mesh.uv[t[1]] - pocket_garment.mesh.uv[t[0]])
                    .perp_dot(pocket_garment.mesh.uv[t[2]] - pocket_garment.mesh.uv[t[0]])
                    .abs();
            let now_a = 0.5
                * (px2[t[1]] - px2[t[0]])
                    .cross(px2[t[2]] - px2[t[0]])
                    .length();
            min_area_ratio = min_area_ratio.min(now_a / rest_a);
        }
        let mut state = pocket_garment.initial_state.clone();
        state.x = px2;
        VbdSolver::new(Arc::new(pocket_garment.clone()), None, &state).unwrap_or_else(|e| {
            panic!("u_pocket_30x20 over={over}: VbdSolver::new rejected state: {e}")
        });
        assert_eq!(
            wrong_side,
            0,
            "u_pocket_30x20 over={over}: {wrong_side}/{} vertices on wrong side (seam gap {:.1} mm, strain {:.1} %, min area {:.3})",
            laid.len(),
            max_seam_gap * 1e3,
            worst_strain * 100.,
            min_area_ratio,
        );
        assert!(
            max_seam_gap <= 0.0256,
            "u_pocket_30x20 over={over}: seam gap {:.1} mm > 25.6 mm (strain {:.1} %, min area {:.3})",
            max_seam_gap * 1e3,
            worst_strain * 100.,
            min_area_ratio,
        );
        assert!(
            min_area_ratio >= 0.47,
            "u_pocket_30x20 over={over}: min area ratio {:.3} < 0.47 (seam gap {:.1} mm, strain {:.1} %)",
            min_area_ratio,
            max_seam_gap * 1e3,
            worst_strain * 100.,
        );
        assert!(
            worst_strain <= 1.06,
            "u_pocket_30x20 over={over}: worst edge strain {:.1} % > 106 % (seam gap {:.1} mm, min area {:.3})",
            worst_strain * 100.,
            max_seam_gap * 1e3,
            min_area_ratio,
        );
    }
}

#[test]
fn superimpose_panel_brings_tubular_cuff_from_30_60_100_mm_below_hem() {
    use std::collections::BTreeSet;

    let (w, h_sleeve, h_cuff) = (0.30, 0.25, 0.08);
    let span = std::f64::consts::TAU * 0.97;
    let r = w / span;
    let centre = DVec3::new(0.30, 0., 0.);
    let axis = DVec3::new(0., 1.0, 0.);
    let y_top = 1.30;
    let margin = 0.006;

    let mut template = GarmentTemplate::two_panel_demo();
    template.version = 2;
    template.panels = vec![
        panel("sleeve", w, h_sleeve, Placement::default(), vec![]),
        panel("cuff", w, h_cuff, Placement::default(), vec![]),
    ];
    template.seams = vec![seam("cuff-attach", "sleeve", "bottom", "cuff", "top")];
    let garment = template.compile().unwrap();
    let (sleeve, cuff) = (&garment.panels[0], &garment.panels[1]);
    let uv = &garment.mesh.uv;
    let wrap = |u: DVec2, top: f64, radius: f64| {
        let theta = u.x / w * span;
        DVec3::new(
            centre.x + radius * theta.sin(),
            top - u.y,
            centre.z + radius * theta.cos(),
        )
    };
    let cuff_tris: Vec<[usize; 3]> = garment.mesh.triangles[cuff.triangles.clone()]
        .iter()
        .map(|t| t.vertices)
        .collect();
    let partners: BTreeSet<&str> = ["sleeve"].into_iter().collect();

    for drop_mm in [30.0_f64, 60.0, 100.0] {
        let mut x = garment.initial_state.x.clone();
        for v in sleeve.vertices.clone() {
            x[v] = wrap(uv[v], y_top, r);
        }
        for v in cuff.vertices.clone() {
            x[v] = wrap(uv[v], y_top - h_sleeve - drop_mm * 1e-3, r);
        }
        for over in [true, false] {
            let laid = transfer::superimpose_panel(
                &template, &garment, &x, "cuff", &partners, axis, over, margin,
            )
            .unwrap();
            let mut x2 = x.clone();
            for (v, p) in cuff.vertices.clone().zip(&laid) {
                x2[v] = *p;
            }
            let mut worst_edge_strain = 0.0_f64;
            let mut min_area_ratio = f64::INFINITY;
            for t in &cuff_tris {
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let rest = uv[a].distance(uv[b]);
                    let now = x2[a].distance(x2[b]);
                    worst_edge_strain = worst_edge_strain.max((now / rest - 1.).abs());
                }
                let rest_area = 0.5 * (uv[t[1]] - uv[t[0]]).perp_dot(uv[t[2]] - uv[t[0]]).abs();
                let now_area = 0.5 * (x2[t[1]] - x2[t[0]]).cross(x2[t[2]] - x2[t[0]]).length();
                min_area_ratio = min_area_ratio.min(now_area / rest_area);
            }
            let max_seam_gap = garment.seams[0]
                .probes
                .iter()
                .map(|p| p.gap(&x2).length())
                .fold(0.0_f64, f64::max);

            let mut state = garment.initial_state.clone();
            state.x = x2;
            VbdSolver::new(Arc::new(garment.clone()), None, &state).unwrap_or_else(|e| {
                panic!(
                    "cuff drop={drop_mm:.0}mm over={over}: VbdSolver::new rejected start state: {e} (strain {:.1} %, min area {:.3}, seam gap {:.1} mm)",
                    worst_edge_strain * 100.,
                    min_area_ratio,
                    max_seam_gap * 1e3,
                )
            });
            assert!(
                worst_edge_strain <= 0.50,
                "cuff drop={drop_mm:.0}mm over={over}: worst edge strain {:.1} % > 50 %",
                worst_edge_strain * 100.,
            );
            assert!(
                min_area_ratio >= 0.5,
                "cuff drop={drop_mm:.0}mm over={over}: min triangle area ratio {:.3} < 0.5",
                min_area_ratio,
            );
            assert!(
                max_seam_gap <= 0.025,
                "cuff drop={drop_mm:.0}mm over={over}: max seam gap {:.1} mm > 25 mm",
                max_seam_gap * 1e3,
            );
        }
    }
}

#[test]
fn superimpose_positions_coaxial_ring_around_sleeve_refines_interior_creases() {
    let (w, h_sleeve) = (0.30, 0.25);
    let span = std::f64::consts::TAU * 0.97;
    let r = w / span; // ~4.92 cm
    let centre = DVec3::new(0.30, 0., 0.);
    let axis = DVec3::new(0., 1.0, 0.);
    let y_top = 1.30;
    let margin = 0.006;

    let mut template = GarmentTemplate::two_panel_demo();
    template.version = 2;
    template.panels = vec![
        panel("sleeve", w, h_sleeve, Placement::default(), vec![]),
        panel("ring", w, 0.08, Placement::default(), vec![]),
    ];
    template.seams.clear();
    let garment = template.compile().unwrap();
    let (sleeve, ring) = (&garment.panels[0], &garment.panels[1]);
    let uv = &garment.mesh.uv;
    let mut x = garment.initial_state.x.clone();
    for v in sleeve.vertices.clone() {
        let theta = uv[v].x / w * span;
        x[v] = DVec3::new(
            centre.x + r * theta.sin(),
            y_top - uv[v].y,
            centre.z + r * theta.cos(),
        );
    }
    let sleeve_tris: Vec<[usize; 3]> = garment.mesh.triangles[sleeve.triangles.clone()]
        .iter()
        .map(|t| t.vertices)
        .collect();

    // Coaxial ring of the 88-vertex cuff panel centered around the sleeve mid-height at 30, 60,
    // and 100 mm radial clearance from the sleeve wall (no-seam path).
    for radial_gap_mm in [30.0_f64, 60.0, 100.0] {
        let rr = r + radial_gap_mm * 1e-3;
        let moved: Vec<DVec3> = ring
            .vertices
            .clone()
            .map(|v| {
                let theta = uv[v].x / w * span;
                DVec3::new(
                    centre.x + rr * theta.sin(),
                    y_top - 0.08 - uv[v].y,
                    centre.z + rr * theta.cos(),
                )
            })
            .collect();
        for over in [true, false] {
            let laid =
                transfer::superimpose_positions(&moved, &x, &sleeve_tris, axis, over, margin);
            let expected_sign = if over { 1.0 } else { -1.0 };
            let mut max_err = 0.0_f64;
            let mut wrong_side = 0usize;
            for &p in &laid {
                let (dist, signed) = signed_distance_to_surface(p, &x, &sleeve_tris, -1.0);
                max_err = max_err.max((dist - margin).abs());
                if signed * expected_sign <= 0.0 {
                    wrong_side += 1;
                }
            }
            assert_eq!(
                wrong_side,
                0,
                "coaxial ring gap={radial_gap_mm:.0}mm over={over}: {wrong_side}/{} vertices on wrong side (max |dist-margin| {:.2} mm)",
                laid.len(),
                max_err * 1e3,
            );
            assert!(
                max_err <= 0.0017,
                "coaxial ring gap={radial_gap_mm:.0}mm over={over}: max |dist-margin| {:.2} mm > 1.70 mm",
                max_err * 1e3,
            );
        }
    }
}

#[test]
fn superimpose_horizontal_target_uses_front_face_convention() {
    use std::collections::BTreeSet;

    let margin = 0.006;
    let axis = DVec3::new(0., 1.0, 0.);

    // An exactly horizontal panel rotated -90 deg around X maps local front face (0, 0, +1)
    // (i.e. `-cross` in ClothCraft's `(u, -v, 0)` frame) to +y; +90 deg maps front face to -y.
    // Its vote against the vertical axis is identically zero (inconclusive), so Over must still
    // place points on the front-face side and Under on the back-face side, matching fbca420.
    for (rot_x, expected_front_y) in [(-90.0_f64, 1.0_f64), (90.0_f64, -1.0_f64)] {
        let target_placement = Placement {
            translation: DVec3::new(0.0, 1.0, 0.0),
            rotation_degrees: DVec3::new(rot_x, 0., 0.),
        };
        let moved_placement = Placement {
            translation: DVec3::new(0.05, 1.02, 0.05),
            rotation_degrees: DVec3::new(rot_x, 0., 0.),
        };
        let mut s = seam("horiz_seam", "target", "left", "moved", "left");
        s.reverse_b = false;
        let template = two_piece_template(
            0.30,
            0.30,
            target_placement,
            0.12,
            0.30,
            moved_placement,
            vec![s],
        );
        let garment = template.compile().unwrap();
        let x = &garment.initial_state.x;
        let target_tris: Vec<[usize; 3]> = garment.mesh.triangles
            [garment.panels[0].triangles.clone()]
        .iter()
        .map(|t| t.vertices)
        .collect();
        let moved_verts = garment.panels[1].vertices.clone();
        let partners: BTreeSet<&str> = ["target"].into_iter().collect();

        for over in [true, false] {
            let expected_y = 1.0 + expected_front_y * if over { margin } else { -margin };

            let laid_pos = transfer::superimpose_positions(
                &x[moved_verts.clone()],
                x,
                &target_tris,
                axis,
                over,
                margin,
            );
            for (idx, p) in laid_pos.iter().enumerate() {
                assert!(
                    (p.y - expected_y).abs() <= 1e-9,
                    "superimpose_positions rot_x={rot_x} over={over} v={idx}: y={:.6} != expected {expected_y:.6}",
                    p.y,
                );
            }

            let laid_panel = transfer::superimpose_panel(
                &template, &garment, x, "moved", &partners, axis, over, margin,
            )
            .unwrap();
            for (idx, p) in laid_panel.iter().enumerate() {
                assert!(
                    (p.y - expected_y).abs() <= 1e-9,
                    "superimpose_panel rot_x={rot_x} over={over} v={idx}: y={:.6} != expected {expected_y:.6}",
                    p.y,
                );
            }
        }
    }
}
