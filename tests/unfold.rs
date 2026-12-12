//! Unfold: a half piece mirrored across a straight boundary into the whole piece, with its
//! curves, markings and internal lines mirrored and the fold boundary gone.
use fashioncraft::{
    authoring::{self, Command},
    garment::{
        GarmentTemplate,
        domain::{Hole, InternalLine},
        dxf_aama::{self, Dialect, ReadOptions, Units, template::PieceOptions},
        graphics::{GraphicPlacement, GraphicSide},
        meshing::MeshingSettings,
        presets::{self, GarmentKind},
        print_pdf::{Paper, PrintLanguage, PrintOptions, print_pattern_pdf},
        shapes::Primitive,
        template::{Tack, TackPoint},
    },
};
use glam::DVec2;

/// A lone half piece: a trapezoid with a curved hem, a seam allowance and an internal line.
fn half() -> GarmentTemplate {
    let mut t = authoring::apply(
        &presets::basic(GarmentKind::Tshirt, 0),
        Command::Primitive {
            kind: Primitive::Rectangle,
            size: DVec2::new(0.3, 0.5),
            sweep_degrees: 180.,
            origin: DVec2::ZERO,
            meshing: MeshingSettings {
                target_edge_m: 0.04,
                ..Default::default()
            },
            fabric: "woven-reference".into(),
            replace: true,
        },
    )
    .unwrap()
    .template;
    let polygon = t.panels[0].polygon.as_mut().unwrap();
    // Narrow one corner so the piece is not symmetric on its own.
    let lo = polygon.points.iter().fold(DVec2::MAX, |m, p| m.min(*p));
    let far = polygon
        .points
        .iter()
        .position(|p| p.distance(lo) > 0.55)
        .unwrap();
    polygon.points[far].x -= 0.08;
    polygon.lines.push(InternalLine {
        id: "dart_line".into(),
        points: vec![lo + DVec2::new(0.05, 0.1), lo + DVec2::new(0.12, 0.2)],
        tangents: vec![DVec2::ZERO; 2],
        closed: false,
        group: None,
    });
    t
}

fn area(points: &[DVec2]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|k| points[k].perp_dot(points[(k + 1) % n]))
        .sum::<f64>()
        .abs()
        / 2.
}

/// The boundary of the half that lies on its left side (smallest x at both ends).
fn left_edge(t: &GarmentTemplate) -> String {
    let polygon = t.panels[0].polygon.as_ref().unwrap();
    let n = polygon.points.len();
    let lo = polygon.points.iter().fold(f64::MAX, |m, p| m.min(p.x));
    (0..n)
        .find(|&k| {
            (polygon.points[k].x - lo).abs() < 1e-9
                && (polygon.points[(k + 1) % n].x - lo).abs() < 1e-9
        })
        .map(|k| polygon.edges[k].clone())
        .expect("a straight left boundary")
}

#[test]
fn a_half_piece_unfolds_into_its_mirror_image() {
    let t = half();
    let before = t.panels[0].polygon.clone().unwrap();
    let edge = left_edge(&t);
    let n = before.points.len();
    let after = authoring::apply(
        &t,
        Command::Unfold {
            panel: t.panels[0].id.clone(),
            edge: edge.clone(),
        },
    )
    .unwrap()
    .template;
    let whole = after.panels[0].polygon.as_ref().unwrap();
    assert_eq!(whole.points.len(), 2 * n - 2);
    assert_eq!(whole.edges.len(), 2 * n - 2);
    assert!(
        !whole.edges.contains(&edge),
        "the fold is inside the piece now"
    );
    assert!(
        (area(&whole.points) - 2. * area(&before.points)).abs() < 1e-9,
        "{} vs twice {}",
        area(&whole.points),
        area(&before.points)
    );
    // The whole piece is symmetric about the old fold line.
    let (a, b) = (whole.points[n - 1], whole.points[0]);
    let d = (b - a).normalize();
    let reflect = |x: DVec2| a + 2. * (x - a).dot(d) * d - (x - a);
    for p in &whole.points {
        assert!(
            whole.points.iter().any(|q| q.distance(reflect(*p)) < 1e-9),
            "{p:?} has no mirror image"
        );
    }
    // Internal lines come in mirrored pairs.
    let line = whole.lines.iter().find(|l| l.id == "dart_line").unwrap();
    let mirrored = whole
        .lines
        .iter()
        .find(|l| l.id == "dart_line_mirror")
        .unwrap();
    for (p, q) in line.points.iter().zip(&mirrored.points) {
        assert!(q.distance(reflect(*p)) < 1e-9);
    }
}

#[test]
fn a_sewn_or_missing_fold_is_refused() {
    let t = half();
    let panel = t.panels[0].id.clone();
    assert!(
        authoring::apply(
            &t,
            Command::Unfold {
                panel: panel.clone(),
                edge: "missing".into()
            }
        )
        .is_err()
    );
    // The tee's front is sewn along its sides: unfolding across a sewn boundary is refused.
    let tee = presets::basic(GarmentKind::Tshirt, 0);
    let sewn = tee.seams[0].a.clone();
    assert!(
        authoring::apply(
            &tee,
            Command::Unfold {
                panel: sewn.panel,
                edge: sewn.edge.unwrap()
            }
        )
        .is_err()
    );
}

/// Where a material point of the piece lies on the 2D board.
fn on_board(t: &GarmentTemplate, p: DVec2) -> DVec2 {
    let piece = &t.panels[0];
    piece.layout_2d.unwrap_or_default() + authoring::rotate_2d(p, piece.layout_rotation_degrees)
}

#[test]
fn graphics_tacks_and_holes_stay_put_and_holes_are_mirrored() {
    let mut t = half();
    let id = t.panels[0].id.clone();
    let lo = t.panels[0]
        .polygon
        .as_ref()
        .unwrap()
        .points
        .iter()
        .fold(DVec2::MAX, |m, p| m.min(*p));
    let corner = lo + DVec2::new(0.15, 0.35);
    t.panels[0].polygon.as_mut().unwrap().holes.push(Hole {
        points: vec![
            corner,
            corner + DVec2::new(0., 0.02),
            corner + DVec2::new(0.02, 0.02),
            corner + DVec2::new(0.02, 0.),
        ],
        edges: (0..4).map(|i| format!("eyelet_{i}")).collect(),
    });
    t.graphics.push(GraphicPlacement {
        id: "logo".into(),
        panel_id: id.clone(),
        asset_id: "image_1".into(),
        center_m: lo + DVec2::new(0.2, 0.25),
        size_m: DVec2::splat(0.04),
        rotation_degrees: 10.,
        side: GraphicSide::Front,
        opacity: 1.,
    });
    t.tacks.push(Tack {
        id: "tack".into(),
        a: TackPoint {
            panel: id.clone(),
            uv: lo + DVec2::new(0.1, 0.4),
        },
        b: TackPoint {
            panel: id.clone(),
            uv: lo + DVec2::new(0.2, 0.4),
        },
    });
    let edge = left_edge(&t);
    let board = |t: &GarmentTemplate| {
        [
            on_board(t, t.graphics[0].center_m),
            on_board(t, t.tacks[0].a.uv),
            on_board(t, t.tacks[0].b.uv),
            on_board(t, t.panels[0].polygon.as_ref().unwrap().holes[0].points[0]),
        ]
    };
    let before = board(&t);
    let after = authoring::apply(&t, Command::Unfold { panel: id, edge })
        .unwrap()
        .template;
    for (a, b) in before.iter().zip(board(&after)) {
        assert!(a.distance(b) < 1e-9, "{a} moved to {b}");
    }
    assert_eq!(after.graphics[0].rotation_degrees, 10.);
    // The hole gains its mirror image across the old fold line, with fresh names.
    let whole = after.panels[0].polygon.as_ref().unwrap();
    assert_eq!(whole.holes.len(), 2);
    let fold_x = whole.points.iter().fold(f64::MAX, |m, p| m.min(p.x));
    let fold_x = fold_x + (whole.points.iter().fold(f64::MIN, |m, p| m.max(p.x)) - fold_x) / 2.;
    for p in &whole.holes[0].points {
        let mirrored = DVec2::new(2. * fold_x - p.x, p.y);
        assert!(
            whole.holes[1]
                .points
                .iter()
                .any(|q| q.distance(mirrored) < 1e-9),
            "{p} has no mirror"
        );
    }
    assert!(whole.holes[1].edges.iter().all(|e| e.ends_with("_mirror")));
    after.compile().expect("the unfolded piece compiles");
}

fn pdf_text(t: &GarmentTemplate, language: PrintLanguage) -> String {
    let (bytes, _) = print_pattern_pdf(
        t,
        &PrintOptions {
            cover: false,
            language,
            ..PrintOptions::on(Paper::Sheet)
        },
    )
    .unwrap();
    bytes
        .iter()
        .map(|b| if *b < 0x80 { *b as char } else { '?' })
        .collect()
}

fn dxf_piece(t: &GarmentTemplate, dialect: Dialect) -> (String, dxf_aama::Piece) {
    let pieces = dxf_aama::template::pieces(t, &PieceOptions::default()).unwrap();
    let bytes = dxf_aama::write(
        &pieces,
        &dxf_aama::WriteOptions {
            dialect,
            units: Units::Millimetres,
            style: "Unfold".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let file = dxf_aama::read(&text, ReadOptions::default()).unwrap();
    (text, file.pieces.into_iter().next().unwrap())
}

#[test]
fn unfolding_clears_fold_edge_from_cutting_data_pdf_and_dxf() {
    let mut t = half();
    let id = t.panels[0].id.clone();
    let edge = left_edge(&t);
    t.panels[0].cutting.fold_edge = Some(edge.clone());

    // Sanity check before unfolding: the half piece prints "on the fold" and writes a mirror line.
    assert!(pdf_text(&t, PrintLanguage::English).contains("on the fold"));
    assert!(pdf_text(&t, PrintLanguage::Spanish).contains("al doblez"));
    assert!(dxf_piece(&t, Dialect::Aama).1.mirror.is_some());

    let after = authoring::apply(
        &t,
        Command::Unfold {
            panel: id.clone(),
            edge: edge.clone(),
        },
    )
    .unwrap()
    .template;
    assert_eq!(after.panels[0].cutting.fold_edge, None);
    assert_eq!(after.panels[0].fold_line(), None);
    assert!(after.panels[0].cutting.is_default());
    assert!(
        !pdf_text(&after, PrintLanguage::English).contains("on the fold"),
        "unfolded piece must not print 'on the fold'"
    );
    assert!(
        !pdf_text(&after, PrintLanguage::Spanish).contains("al doblez"),
        "unfolded piece must not print 'al doblez'"
    );
    for dialect in [Dialect::Aama, Dialect::Astm] {
        let (_, piece) = dxf_piece(&after, dialect);
        assert_eq!(
            piece.mirror, None,
            "{dialect:?}: unfolded piece must not export a mirror line"
        );
    }

    // Even when fold_edge named a different straight edge on the piece, unfolding clears it.
    let other_edge = t.panels[0]
        .polygon
        .as_ref()
        .unwrap()
        .edges
        .iter()
        .find(|e| *e != &edge)
        .unwrap()
        .clone();
    let mut t_other = half();
    t_other.panels[0].cutting.fold_edge = Some(other_edge);
    t_other.panels[0].cutting.right = 2;
    t_other.panels[0].cutting.category = "Lining".into();
    assert!(dxf_piece(&t_other, Dialect::Aama).1.mirror.is_some());
    let mut history = authoring::History::default();
    history.record(t_other.clone());
    let after_other = authoring::apply(&t_other, Command::Unfold { panel: id, edge })
        .unwrap()
        .template;
    assert_eq!(after_other.panels[0].cutting.fold_edge, None);
    assert_eq!(after_other.panels[0].fold_line(), None);
    // Other cutting fields (count, category) stay intact.
    assert_eq!(after_other.panels[0].cutting.right, 2);
    assert_eq!(after_other.panels[0].cutting.category, "Lining");
    assert!(!pdf_text(&after_other, PrintLanguage::English).contains("on the fold"));
    assert_eq!(dxf_piece(&after_other, Dialect::Aama).1.mirror, None);
    // Undo restores the original fold_edge.
    let undone = history.restore(&after_other, false).unwrap().template;
    assert_eq!(undone.panels[0].cutting, t_other.panels[0].cutting);
}
