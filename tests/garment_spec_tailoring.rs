//! Coat tailoring in GarmentSpec: notched and peaked lapels cut on the fronts and folded back
//! along a roll line, single- and double-breasted overlaps buttoned by tacks, an upper collar
//! sewn exactly to the gorges and the back neckline, welt pockets and a waist belt. A trench
//! coat, a blazer and a peacoat are compiled and audited on the 1.75 m mannequin and on the
//! mannequin reshaped to 1.61 m, start clear of both, and the trench coat is draped briefly on
//! the CPU. Everything here runs on the CPU.
use fashioncraft::{
    avatar::{MeshCollider, SurfaceMesh, diagnostics::check_vbd_initialization},
    avatar_look,
    avatar_maker::MacroTargets,
    avatar_shape::{BodyMeasurements, measure, reshape},
    fitting::FittingProject,
    garment::{
        CompiledGarment, GarmentTemplate, arrangement::load_sidecar, presets::GarmentKind,
        seam::audit, template::FASTEN_PREFIX, trims::TrimKind,
    },
    garment_spec::{
        self, Body, Collar, FrontOpening, GarmentSpec, Kind, LapelStyle, Length, Pockets,
    },
    ogc::OgcSettings,
    vbd::{VbdSettings, VbdSolver},
};
use glam::{DVec2, DVec3};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

type Avatar = (SurfaceMesh, BTreeMap<String, DVec3>);

fn mannequin_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/makehuman/mannequin.obj")
}

fn mannequin() -> Avatar {
    let path = mannequin_path();
    let joints = load_sidecar(&path)
        .unwrap()
        .unwrap()
        .landmarks
        .into_iter()
        .map(|l| (l.id, l.position_m))
        .collect();
    (SurfaceMesh::load_obj(&path).unwrap(), joints)
}

/// The mannequin reshaped to a 1.61 m woman's proportions, as the library's first avatar.
fn petite() -> Avatar {
    let (surface, joints) = mannequin();
    let now = measure(&surface, &joints).unwrap();
    reshape(
        &surface,
        &joints,
        &BodyMeasurements {
            height_m: 1.61,
            bust_m: now.bust_m - 0.02,
            waist_m: now.waist_m - 0.03,
            hip_m: now.hip_m,
            arm_m: now.arm_m - 0.05,
            inseam_m: now.inseam_m * 1.61 / 1.75,
        },
    )
    .unwrap()
}

fn spec(v: Value) -> GarmentSpec {
    serde_json::from_value(v).unwrap()
}

/// (a) a trench coat: double-breasted, notched lapels, a belt, welt pockets.
fn trench() -> Value {
    json!({"kind": "trench", "front_opening": "double_breasted", "collar": "lapel",
           "lapel": "notched", "belt": true, "pockets": "welt"})
}

/// (b) a blazer: single-breasted, peaked lapels, welt pockets, to the hip.
fn blazer() -> Value {
    json!({"kind": "blazer", "length": "hip", "front_opening": "single_breasted",
           "collar": "lapel", "lapel": "peaked", "pockets": "welt"})
}

/// (c) a peacoat: double-breasted.
fn peacoat() -> Value {
    json!({"kind": "peacoat", "front_opening": "double_breasted"})
}

fn build(v: &Value, avatar: &Avatar) -> garment_spec::Compiled {
    let body = Body::measure(&avatar.0, &avatar.1).unwrap();
    garment_spec::compile(&spec(v.clone()), &body, Some(&avatar.0.vertices))
        .unwrap_or_else(|e| panic!("{v}: {e}"))
}

fn compile_error(v: Value) -> String {
    let avatar = mannequin();
    let body = Body::measure(&avatar.0, &avatar.1).unwrap();
    match serde_json::from_value::<GarmentSpec>(v.clone()) {
        Err(e) => e.to_string(),
        Ok(s) => garment_spec::compile(&s, &body, None)
            .err()
            .unwrap_or_default(),
    }
}

/// The sewing audit is valid and every seam not allowed to ease joins equal lengths along
/// every span.
fn sewn_cleanly(t: &GarmentTemplate, what: &str) {
    let report = audit::report(t).unwrap();
    assert!(
        report.valid,
        "{what}: {}",
        serde_json::to_string(&report.seams).unwrap()
    );
    for s in &report.seams {
        assert!(s.errors.is_empty(), "{what}: {} {:?}", s.seam_id, s.errors);
        if !s.allow_ease {
            assert!(
                s.intervals.iter().all(|i| !i.requires_easing),
                "{what}: {} would need easing",
                s.seam_id
            );
        }
    }
}

/// A seam of the audit that must join exactly equal lengths, not eased.
fn exact(report: &audit::SewingAudit, id: &str, what: &str) -> [f64; 2] {
    let s = report
        .seams
        .iter()
        .find(|s| s.seam_id == id)
        .unwrap_or_else(|| panic!("{what}: no seam {id}"));
    assert!(!s.allow_ease, "{what}: {id} is eased");
    let [a, b] = s.lengths_m.unwrap();
    assert!(
        (a - b).abs() <= 1e-8 * a.max(b),
        "{what}: {id} joins {a} and {b} m"
    );
    [a, b]
}

/// Says which pieces an initialization error's faces belong to.
fn whose(garment: &CompiledGarment, e: &str) -> String {
    let faces: Vec<usize> = e
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|w| w.parse().ok())
        .collect();
    let names: Vec<String> = faces
        .iter()
        .map(|f| {
            garment
                .panels
                .iter()
                .find(|p| p.triangles.contains(f))
                .map_or("the avatar".to_owned(), |p| p.id.clone())
        })
        .collect();
    format!("{e} ({})", names.join(", "))
}

/// The point of the triangle `t` closest to `p`.
fn closest_on_triangle(p: DVec3, [a, b, c]: [DVec3; 3]) -> DVec3 {
    // Ericson, Real-Time Collision Detection, 5.1.5.
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && (d4 - d3) >= 0. && (d5 - d6) >= 0. {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1. / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// The least distance between the surfaces of two panels as they start (each vertex of
/// either to each triangle of the other).
fn panel_gap(g: &CompiledGarment, x: &[DVec3], a: &str, b: &str) -> f64 {
    let range = |id: &str| g.panels.iter().find(|p| p.id == id).unwrap();
    let one_way = |from: &str, to: &str| {
        let (f, t) = (range(from), range(to));
        let tris: Vec<[DVec3; 3]> = g.mesh.triangles[t.triangles.clone()]
            .iter()
            .map(|tri| tri.vertices.map(|v| x[v]))
            .collect();
        f.vertices
            .clone()
            .flat_map(|v| {
                tris.iter()
                    .map(move |tri| x[v].distance(closest_on_triangle(x[v], *tri)))
            })
            .fold(f64::INFINITY, f64::min)
    };
    one_way(a, b).min(one_way(b, a))
}

/// Where a material point of a panel is, from its compiled mesh.
fn at(g: &CompiledGarment, x: &[DVec3], panel: &str, uv: DVec2) -> DVec3 {
    g.material_point(panel, uv)
        .unwrap_or_else(|| panic!("{panel} has no point {uv}"))
        .iter()
        .map(|(v, w)| x[*v] * *w)
        .sum()
}

/// A panel's outline segment, start and end, in its material coordinates.
fn segment(t: &GarmentTemplate, panel: &str, edge: &str) -> (DVec2, DVec2) {
    let p = t.panels.iter().find(|p| p.id == panel).unwrap();
    let poly = p.polygon.as_ref().unwrap();
    let i = poly
        .edges
        .iter()
        .position(|e| e == edge)
        .unwrap_or_else(|| panic!("{panel} has no {edge}"));
    (poly.points[i], poly.points[(i + 1) % poly.points.len()])
}

/// A lapel's point: the corner of its outline farthest from its roll seam, in its material
/// coordinates, and how far above (−v) the roll seam's top end it lies.
fn lapel_point(t: &GarmentTemplate, side: &str) -> (DVec2, f64) {
    let lapel = format!("lapel-{side}");
    let (a, b) = segment(t, &lapel, &format!("lapel-roll-{side}"));
    let u = (b - a).normalize();
    let poly = t
        .panels
        .iter()
        .find(|p| p.id == lapel)
        .unwrap()
        .polygon
        .as_ref()
        .unwrap();
    let tip = poly
        .points
        .iter()
        .copied()
        .max_by(|p, q| {
            (*p - a)
                .perp_dot(u)
                .abs()
                .total_cmp(&(*q - a).perp_dot(u).abs())
        })
        .unwrap();
    // The roll seam's top: its end higher on the piece (smaller v).
    let top = if a.y < b.y { a } else { b };
    (tip, top.y - tip.y)
}

#[test]
fn trench_blazer_and_peacoat_fill_in_their_tailoring() {
    let t = spec(json!({"kind": "trench"}));
    assert_eq!(t.kind, Kind::Jacket);
    assert_eq!(t.front_opening, Some(FrontOpening::DoubleBreasted));
    assert_eq!(t.collar, Some(Collar::Lapel));
    assert_eq!(t.lapel, Some(LapelStyle::Notched));
    assert_eq!(t.belt, Some(true));
    assert_eq!(t.pockets, Some(Pockets::Welt));
    assert_eq!(t.length, Some(Length::Knee));
    let p = spec(json!({"kind": "peacoat"}));
    assert_eq!(p.front_opening, Some(FrontOpening::DoubleBreasted));
    assert_eq!(p.collar, Some(Collar::Lapel));
    assert_eq!(p.fabric.as_deref(), Some("wool"));
    assert_eq!(p.belt, None);
    let b = spec(json!({"kind": "blazer"}));
    assert_eq!(b.front_opening, Some(FrontOpening::SingleBreasted));
    assert_eq!(b.collar, Some(Collar::Lapel));
    assert_eq!(b.length, Some(Length::Hip));
    // What the spec says wins: a trench without its belt, peaked lapels.
    let plain = spec(json!({"kind": "trench", "belt": false, "lapel": "peaked"}));
    assert_eq!(
        (plain.belt, plain.lapel),
        (Some(false), Some(LapelStyle::Peaked))
    );
    // Written back under the canonical kind and read back the same.
    let back = serde_json::to_value(&t).unwrap();
    assert_eq!(back["kind"], "jacket");
    assert_eq!(back["lapel"], "notched");
    assert_eq!(back["belt"], true);
    assert_eq!(spec(back), t);
    // A coat is still zipped, with neither lapels nor a belt written back.
    let coat = serde_json::to_value(spec(json!({"kind": "coat"}))).unwrap();
    assert!(coat.get("lapel").is_none() && coat.get("belt").is_none());
    assert_eq!(coat["front_opening"], "zip");
    // Asked for what a tailored front is not built with, a blazer, trench or peacoat is the
    // zipped coat a blazer was before: no lapels, no welts, no belt added.
    for v in [
        json!({"kind": "blazer", "front_opening": "zip"}),
        json!({"kind": "blazer", "front_opening": "open"}),
        json!({"kind": "blazer", "collar": "stand"}),
        json!({"kind": "blazer", "collar": "none"}),
        json!({"kind": "blazer", "sleeve_style": "raglan"}),
        json!({"kind": "blazer", "hem_band": "rib"}),
        json!({"kind": "trench", "collar": "hood"}),
        json!({"kind": "peacoat", "front_opening": "closed"}),
    ] {
        let s = spec(v.clone());
        assert_ne!(s.collar, Some(Collar::Lapel), "{v}");
        assert!(
            !matches!(
                s.front_opening,
                Some(FrontOpening::SingleBreasted | FrontOpening::DoubleBreasted)
            ),
            "{v}"
        );
        assert_eq!((s.lapel, s.belt, s.pockets), (None, None, None), "{v}");
    }
    let zipped = spec(json!({"kind": "blazer", "collar": "stand"}));
    assert_eq!(zipped.front_opening, Some(FrontOpening::Zip));
    let raglan = spec(json!({"kind": "blazer", "sleeve_style": "raglan"}));
    assert_eq!(
        (raglan.front_opening, raglan.collar),
        (Some(FrontOpening::Zip), Some(Collar::None))
    );
}

#[test]
fn tailoring_is_refused_where_it_is_not_built() {
    for (v, says) in [
        (json!({"kind": "dress", "lapel": "notched"}), "lapel"),
        (json!({"kind": "trousers", "belt": true}), "belt"),
        (json!({"kind": "trousers", "pockets": "welt"}), "reserved"),
        (
            json!({"kind": "jumpsuit", "front_opening": "double_breasted"}),
            "jackets and coats",
        ),
        (
            json!({"kind": "cape", "collar": "lapel", "front_opening": "single_breasted"}),
            "reserved",
        ),
        (json!({"kind": "jacket", "collar": "lapel"}), "reserved"),
        (
            json!({"kind": "jacket", "front_opening": "single_breasted"}),
            "collar lapel",
        ),
        (
            json!({"kind": "trench", "collar": "lapel", "sleeve_style": "raglan"}),
            "raglan",
        ),
        (
            json!({"kind": "peacoat", "front_opening": "double_breasted", "collar": "lapel",
                   "hem_band": "rib"}),
            "hem_band",
        ),
    ] {
        let e = compile_error(v.clone());
        assert!(e.contains(says), "{v}: {e}");
    }
    // Saying there is no belt is no error on anything.
    assert_eq!(
        compile_error(json!({"kind": "trousers", "belt": false})),
        ""
    );
}

/// A blazer, trench coat or peacoat asked for a zipped front, another collar, raglan sleeves
/// or a hem band compiles as the zipped coat it was before tailoring, sewn cleanly and clear of
/// the avatar.
#[test]
fn untailored_blazers_compile_as_before() {
    let avatar = mannequin();
    for v in [
        json!({"kind": "blazer", "front_opening": "zip"}),
        json!({"kind": "blazer", "collar": "stand"}),
        json!({"kind": "blazer", "sleeve_style": "raglan"}),
        json!({"kind": "blazer", "hem_band": "rib"}),
    ] {
        let what = v.to_string();
        let t = build(&v, &avatar).template;
        sewn_cleanly(&t, &what);
        assert!(
            !t.panels
                .iter()
                .any(|p| p.id.starts_with("lapel") || p.id.starts_with("welt") || p.id == "belt"),
            "{what}"
        );
        let garment = Arc::new(t.compile().unwrap());
        check_vbd_initialization(garment.clone(), &avatar.0, &garment.initial_state)
            .unwrap_or_else(|e| panic!("{what}: {}", whose(&garment, &e)));
    }
}

/// The default (knee-length) blazer and the peacoat load as a fitting project's garment (the
/// window's scene) and pass the sewing audit there.
#[test]
fn a_default_blazer_and_a_peacoat_load_in_a_fitting_project() {
    let avatar = mannequin();
    for v in [json!({"kind": "blazer"}), json!({"kind": "peacoat"})] {
        let what = v.to_string();
        let t = build(&v, &avatar).template;
        let mut project = FittingProject::basic(GarmentKind::Tshirt, 2, mannequin_path());
        project.template = t.clone();
        let scene = project.compile().unwrap_or_else(|e| panic!("{what}: {e}"));
        sewn_cleanly(&project.template, &what);
        check_vbd_initialization(scene.garment.clone(), &scene.collider.surface, &scene.state)
            .unwrap_or_else(|e| panic!("{what}: {}", whose(&scene.garment, &e)));
        for side in ["right", "left"] {
            assert!(
                t.panels.iter().any(|p| p.id == format!("lapel-{side}")),
                "{what}"
            );
        }
    }
}

/// A peaked lapel's point lies higher than a notched one's, by more than 3 cm, against the
/// top of its roll seam (where the gorge meets it), the lapels as they start (turned over onto
/// the chest): the peak rises toward the shoulder, the notched point sits under the notch.
#[test]
fn peaked_lapels_rise_past_the_gorge_and_notched_ones_do_not() {
    let avatar = mannequin();
    let shape = |lapel: &str| {
        let t = build(
            &json!({"kind": "blazer", "length": "hip", "lapel": lapel}),
            &avatar,
        )
        .template;
        ["right", "left"].map(|side| lapel_point(&t, side).1)
    };
    let (peaked, notched) = (shape("peaked"), shape("notched"));
    for k in 0..2 {
        assert!(
            peaked[k] - notched[k] > 0.03 && notched[k] < 0.,
            "peaked {peaked:?}, notched {notched:?} (metres above the roll seam's top)"
        );
    }
}

/// Each coat compiles on both avatars, is sewn cleanly (the lapels to the fronts, the upper
/// collar to the gorges and the back neckline, the welts to their stitching lines and the
/// belt's three pieces' ends exactly), has its folds, buttons fastened by tacks and layers,
/// and starts clear: no initial OGC intersection, the over front at least 8 mm outside the
/// under front, its lapel 8 mm outside it, the under front's lapel 4 mm or more (over the 3 mm
/// contact radius) from both fronts, the welts and the belt's pieces outside the fronts, and
/// nothing within 8 mm of the avatar.
#[test]
fn coats_compile_sew_and_start_clear_on_both_avatars() {
    let cases: [(&str, Value, usize, bool, bool); 3] = [
        ("trench", trench(), 6, true, true),
        ("blazer", blazer(), 2, false, true),
        ("peacoat", peacoat(), 6, false, false),
    ];
    for (name, avatar) in [
        ("mannequin", mannequin()),
        ("petite", petite()),
        ("Man · medium", library_avatar("Man · medium")),
        ("Woman · medium", library_avatar("Woman · medium")),
    ] {
        let collider =
            fashioncraft::avatar::MeshCollider::new(Arc::new(avatar.0.clone()), 1.).unwrap();
        for (id, v, buttons, belted, welts) in &cases {
            let what = format!("{id} on the {name}");
            let built = build(v, &avatar);
            let t = &built.template;
            sewn_cleanly(t, &what);
            let report = audit::report(t).unwrap();
            let [gorges, collar] = exact(&report, "collar-upper-attach", &what);
            assert!(gorges > 0.15 && collar > 0.15, "{what}: {gorges}");
            for side in ["right", "left"] {
                let [front, lapel] = exact(&report, &format!("lapel-{side}-roll"), &what);
                assert!(front > 0.15 && lapel > 0.15, "{what}: {front}");
                let fold = &t.seam_folds[&format!("lapel-{side}-roll")];
                assert!(fold.angle > 300. && fold.angle < 360., "{what}: {fold:?}");
            }
            let collar_fold = t
                .line_folds
                .iter()
                .find(|f| f.panel == "collar-upper" && f.line == "roll-line")
                .unwrap_or_else(|| panic!("{what}: no roll-line fold on collar-upper"));
            assert!(
                collar_fold.angle > 300. && collar_fold.angle < 360.,
                "{what}: {collar_fold:?}"
            );
            // The collar attaches from the left lapel's inner gorge round the back neck to the right's,
            // leaving an unsewn `lapel-notch-*` outer ledge on both lapels for a crisp V-notch.
            let collar_attach = t
                .seams
                .iter()
                .find(|s| s.id == "collar-upper-attach")
                .unwrap();
            let host: Vec<&str> = collar_attach
                .side(false)
                .map(|r| r.panel.as_str())
                .collect();
            assert_eq!(host.first(), Some(&"lapel-left"), "{what}: {host:?}");
            assert_eq!(host.last(), Some(&"lapel-right"), "{what}: {host:?}");
            for side in ["right", "left"] {
                let (na, nb) = segment(t, &format!("lapel-{side}"), &format!("lapel-notch-{side}"));
                assert!(
                    na.distance(nb) >= 0.008,
                    "{what}: lapel-notch-{side} too short ({:.1} mm)",
                    na.distance(nb) * 1000.
                );
            }
            if *welts {
                for side in ["right", "left"] {
                    exact(&report, &format!("welt-{side}-stitch"), &what);
                }
            } else {
                assert!(!t.panels.iter().any(|p| p.id.starts_with("welt")), "{what}");
            }
            if *belted {
                for seam in ["belt-closing", "belt-side-right", "belt-side-left"] {
                    exact(&report, seam, &what);
                }
                for loop_id in [
                    "belt-loop-back",
                    "belt-loop-right",
                    "belt-loop-left",
                    "belt-loop-front-right",
                    "belt-loop-front-left",
                ] {
                    assert!(t.tacks.iter().any(|k| k.id == loop_id), "{what}: {loop_id}");
                }
            } else {
                assert!(!t.panels.iter().any(|p| p.id == "belt"), "{what}");
            }
            // Buttons and buttonholes, each pair fastened by tacks.
            let count = |k: fn(&TrimKind) -> bool| t.trims.iter().filter(|z| k(&z.kind)).count();
            let actual_buttons = count(|k| matches!(k, TrimKind::Button { .. }));
            if matches!(name, "mannequin" | "petite") {
                assert_eq!(actual_buttons, *buttons, "{what}");
            } else {
                assert!(
                    actual_buttons >= 2 && actual_buttons <= *buttons,
                    "{what}: expected 2..={buttons} buttons, got {actual_buttons}"
                );
            }
            assert_eq!(
                count(|k| matches!(k, TrimKind::Buttonhole { .. })),
                actual_buttons,
                "{what}"
            );
            for z in &t.trims {
                z.validate().unwrap();
            }
            // Vertex-exact tacks at the 2 endpoints of each button's constrained horizontal bar:
            // 4 tacks on narrower single-breasted peaked `blazer()` fronts and 6 on notched and
            // double-breasted coats, all unfastened together via FASTEN_PREFIX.
            let tacks_per_button = if *id == "blazer" { 4 } else { 6 };
            let fastened = t
                .tacks
                .iter()
                .filter(|k| k.id.starts_with(FASTEN_PREFIX))
                .count();
            assert_eq!(fastened, tacks_per_button * actual_buttons, "{what}");
            for z in t
                .trims
                .iter()
                .filter(|z| matches!(z.kind, TrimKind::Button { .. }))
            {
                let count_for_btn = t
                    .tacks
                    .iter()
                    .filter(|k| k.id.starts_with(&format!("{FASTEN_PREFIX}{}:", z.id)))
                    .count();
                assert_eq!(
                    count_for_btn, tacks_per_button,
                    "{what}: {} should have {tacks_per_button} vertex-exact bar tacks",
                    z.id
                );
            }
            // Layers, from the body out.
            let layer = |p: &str| t.panel_layers.get(p).copied().unwrap_or(0);
            for (piece, l) in [
                ("bodice-front-left", 0),
                ("lapel-left", 1),
                ("bodice-front-right", 2),
                ("lapel-right", 3),
                ("collar-upper", 3),
            ] {
                assert_eq!(layer(piece), l, "{what}: {piece}");
            }
            if *belted {
                for belt in ["belt", "belt-right", "belt-left"] {
                    assert_eq!(layer(belt), 4, "{what}: {belt}");
                }
            }
            if *welts {
                assert_eq!(layer("welt-right"), 3, "{what}");
                assert_eq!(layer("welt-left"), 1, "{what}");
            }
            // No front is sewn shut at the centre and no zipper is drawn.
            assert!(!t.seams.iter().any(|s| s.id == "front-center"), "{what}");
            assert!(
                !t.trims
                    .iter()
                    .any(|z| matches!(z.kind, TrimKind::Zipper { .. })),
                "{what}"
            );
            // It starts clear, every compiled tack is GPU-lossless (`terms.len() <= 4`), and the
            // 2D board layout wraps multi-piece coats into compact rows without overlap.
            let garment = Arc::new(t.compile().unwrap());
            for s in garment.seams.iter().filter(|s| s.id.starts_with("tack:")) {
                assert!(
                    s.probes[0].terms.len() <= 4,
                    "{what}: {} has {} terms (> 4, would lose exactness on GPU)",
                    s.id,
                    s.probes[0].terms.len()
                );
            }
            let board_max_x = t
                .panels
                .iter()
                .map(|p| p.layout_2d.expect("layout_2d set").x + p.pattern.width)
                .fold(0f64, f64::max);
            let board_max_y = t
                .panels
                .iter()
                .map(|p| p.layout_2d.expect("layout_2d set").y)
                .fold(0f64, f64::max);
            assert!(
                board_max_x <= 2.15 && board_max_y > 0.05,
                "{what}: 2D layout did not wrap compactly (max_x={board_max_x:.2}m, max_y={board_max_y:.2}m)"
            );
            let x = &garment.initial_state.x;
            check_vbd_initialization(garment.clone(), &avatar.0, &garment.initial_state)
                .unwrap_or_else(|e| panic!("{what}: {}", whose(&garment, &e)));
            for (a, b, least) in [
                ("bodice-front-right", "bodice-front-left", 0.008),
                ("lapel-right", "bodice-front-right", 0.008),
                ("lapel-left", "bodice-front-left", 0.004),
                ("lapel-left", "bodice-front-right", 0.004),
                ("lapel-right", "lapel-left", 0.004),
            ] {
                let gap = panel_gap(&garment, x, a, b);
                assert!(gap >= least, "{what}: {a} starts {gap:.4} m from {b}");
            }
            for side in ["right", "left"] {
                let host = format!("bodice-front-{side}");
                if *welts {
                    let gap = panel_gap(&garment, x, &format!("welt-{side}"), &host);
                    assert!(gap >= 0.006, "{what}: welt-{side} starts {gap:.4} m out");
                }
                // The belt's three pieces: the back's and the fronts' halves.
                for belt in ["belt", "belt-right", "belt-left"]
                    .into_iter()
                    .filter(|_| *belted)
                {
                    let gap = panel_gap(&garment, x, belt, &host);
                    assert!(gap >= 0.008, "{what}: {belt} starts {gap:.4} m from {host}");
                    for sleeve in ["sleeve-right", "sleeve-left"] {
                        let gap = panel_gap(&garment, x, belt, sleeve);
                        assert!(
                            gap >= 0.008,
                            "{what}: {belt} starts {gap:.4} m from {sleeve}"
                        );
                    }
                }
            }
            let closest = x
                .iter()
                .map(|p| collider.signed_distance(*p))
                .fold(f64::INFINITY, f64::min);
            assert!(
                closest >= 0.008,
                "{what}: cloth starts {closest:.4} m from the body"
            );
        }
    }
}

/// The trench coat draped on the CPU for 1.2 simulated seconds (giving single-pair 1000 N/m
/// vertex-exact button tacks time to draw the skirt overlap together without multi-tack OGC pinch):
/// both lapels, started turned over onto the chest, stay turned out over their fronts, their roll
/// seams close, the buttons' tacks hold the double-breasted overlap closed, the belt and the rest
/// of the coat stay out of the body, and every position is finite.
#[test]
fn a_trench_coat_holds_its_lapels_and_its_overlap_on_the_cpu() {
    let avatar = mannequin();
    let t = build(&trench(), &avatar).template;
    let mut project = FittingProject::basic(GarmentKind::Tshirt, 2, mannequin_path());
    project.template = t.clone();
    let scene = project.compile().unwrap();
    let garment = scene.garment.clone();
    let mut state = scene.state.clone();
    let mut solver =
        VbdSolver::new(garment.clone(), Some(&scene.collider.surface), &state).unwrap();
    let settings = VbdSettings {
        dt: 1. / 120.,
        iterations: 24,
        friction: 0.3,
        ..Default::default()
    };
    // Per side: the lapel's opening angle about its roll seam, degrees (0 lying on the chest,
    // 180 standing out flat, as cut), and how far its point lies outside its front: from the
    // nearest point of the front's triangles on the chest's side of the roll line, along their
    // normal turned away from the body (positive: over the front; negative: under it).
    struct Side {
        front: String,
        b: DVec2,
        g: DVec2,
        chest: DVec2,
        tip: DVec2,
        lapel: String,
        body_side: Vec<[usize; 3]>,
    }
    let sides: Vec<Side> = ["right", "left"]
        .into_iter()
        .map(|side| {
            let front = format!("bodice-front-{side}");
            let (b, g) = segment(&t, &front, &format!("roll-{side}"));
            let dir = (g - b).normalize();
            // Toward the chest: the side of the roll line the armhole is on.
            let (armhole, _) = segment(&t, &front, &format!("armhole-{side}"));
            let mut inward = DVec2::new(-dir.y, dir.x);
            if (armhole - b).dot(inward) < 0. {
                inward = -inward;
            }
            let range = garment.panels.iter().find(|r| r.id == front).unwrap();
            let body_side = garment.mesh.triangles[range.triangles.clone()]
                .iter()
                .map(|t| t.vertices)
                .filter(|t| {
                    t.iter()
                        .all(|v| (garment.mesh.uv[*v] - b).dot(inward) > 0.02)
                })
                .collect();
            Side {
                chest: (b + g) / 2. + inward * 0.06,
                tip: lapel_point(&t, side).0,
                lapel: format!("lapel-{side}"),
                front,
                b,
                g,
                body_side,
            }
        })
        .collect();
    let fold = |x: &[DVec3], s: &Side| {
        let (bw, gw, pw, mw) = (
            at(&garment, x, &s.front, s.b),
            at(&garment, x, &s.front, s.g),
            at(&garment, x, &s.lapel, s.tip),
            at(&garment, x, &s.front, s.chest),
        );
        let u = (gw - bw).normalize();
        let (vm, vp) = ((mw - bw).reject_from(u), (pw - bw).reject_from(u));
        let angle = vm.angle_between(vp).to_degrees();
        let (tri, under) = s
            .body_side
            .iter()
            .map(|t| {
                let tri = t.map(|v| x[v]);
                (tri, closest_on_triangle(pw, tri))
            })
            .min_by(|a, c| a.1.distance(pw).total_cmp(&c.1.distance(pw)))
            .unwrap();
        let mut normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize();
        let sd = |q: DVec3| scene.collider.signed_distance(q);
        if sd(under + normal * 0.01) < sd(under - normal * 0.01) {
            normal = -normal;
        }
        (angle, (pw - under).dot(normal))
    };
    let start: Vec<(f64, f64)> = sides.iter().map(|s| fold(&state.x, s)).collect();
    for (s, (angle, outside)) in sides.iter().zip(&start) {
        assert!(
            *angle < 45. && *outside > 0.,
            "{} starts at {angle:.0}°, {outside:.3} m out",
            s.lapel
        );
    }
    while state.time < 1.2 {
        solver.step(&mut state, &settings, None).unwrap();
    }
    assert!(state.x.iter().chain(&state.v).all(|q| q.is_finite()));
    for (s, (a0, o0)) in sides.iter().zip(&start) {
        let (angle, outside) = fold(&state.x, s);
        eprintln!(
            "trench at {:.2} s: {} {a0:.0}° -> {angle:.0}°, its point {:.1} -> {:.1} mm over \
             its front",
            state.time,
            s.lapel,
            o0 * 1000.,
            outside * 1000.
        );
        assert!(
            angle < 90. && outside > 0.,
            "{} opened to {angle:.0}°, its point {outside:.3} m over its front",
            s.lapel
        );
    }
    // The roll seams and the one-piece collar's neck seam close.
    for id in ["lapel-right-roll", "lapel-left-roll", "collar-upper-attach"] {
        let s = garment.seams.iter().find(|s| s.id == id).unwrap();
        let (from, to) = (s.max_gap(&scene.state.x), s.max_gap(&state.x));
        eprintln!("{id}: {:.1} -> {:.1} mm open", from * 1000., to * 1000.);
        assert!(to < 0.01, "{id} is {:.1} mm open", to * 1000.);
    }
    // The fastened buttons (6 vertex-exact bar tacks per button) hold the overlap closed.
    let fastened: Vec<_> = garment
        .seams
        .iter()
        .filter(|s| s.id.starts_with(&format!("tack:{FASTEN_PREFIX}")))
        .collect();
    assert_eq!(fastened.len(), 6 * 6);
    let mut worst_btn = 0f64;
    for s in fastened {
        assert!(
            s.probes[0].terms.len() <= 4,
            "{} has {} terms",
            s.id,
            s.probes[0].terms.len()
        );
        let (from, to) = (s.max_gap(&scene.state.x), s.max_gap(&state.x));
        worst_btn = worst_btn.max(to);
        assert!(
            from > 0.008 && to < 0.75 * from && to < 0.008,
            "{} went from {:.1} to {:.1} mm open",
            s.id,
            from * 1000.,
            to * 1000.
        );
    }
    eprintln!("button bar tacks: at most {:.1} mm open", worst_btn * 1000.);
    // Nothing went inside the body, the belt included; how close the belt came, and to what.
    let inside: Vec<&str> = garment
        .panels
        .iter()
        .filter(|p| {
            p.vertices
                .clone()
                .any(|v| scene.collider.signed_distance(state.x[v]) < 0.)
        })
        .map(|p| p.id.as_str())
        .collect();
    assert!(inside.is_empty(), "inside the body: {inside:?}");
    let belt = garment.panels.iter().find(|p| p.id == "belt").unwrap();
    let start_gap = belt
        .vertices
        .clone()
        .map(|v| scene.collider.signed_distance(scene.state.x[v]))
        .fold(f64::INFINITY, f64::min);
    let (nearest, lowest) = belt
        .vertices
        .clone()
        .map(|v| (v, scene.collider.signed_distance(state.x[v])))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    let p = state.x[nearest];
    let between = garment
        .panels
        .iter()
        .filter(|r| r.id != "belt")
        .flat_map(|r| r.vertices.clone().map(move |v| (r.id.as_str(), v)))
        .min_by(|a, b| {
            state.x[a.1]
                .distance(p)
                .total_cmp(&state.x[b.1].distance(p))
        })
        .map(|(id, v)| {
            (
                id,
                state.x[v].distance(p),
                scene.collider.signed_distance(state.x[v]),
            )
        })
        .unwrap();
    eprintln!(
        "the belt: nearest the body {:.1} mm at the start, {:.1} mm after, at ({:.3}, {:.3}, \
         {:.3}); the nearest other cloth there is {} {:.1} mm from it and {:.1} mm from the body",
        start_gap * 1000.,
        lowest * 1000.,
        p.x,
        p.y,
        p.z,
        between.0,
        between.1 * 1000.,
        between.2 * 1000.
    );
    assert!(
        start_gap >= 0.03,
        "the belt starts {start_gap:.4} m from the body"
    );
    assert!(lowest > 0., "the belt is {lowest:.4} m from the body");

    // The belt closing closes cleanly and the upper collar sits without a gorge hairpin crease.
    let belt_closing = garment
        .seams
        .iter()
        .find(|s| s.id == "belt-closing")
        .unwrap();
    let belt_gap = belt_closing.max_gap(&state.x);
    eprintln!("belt-closing: {:.1} mm open", belt_gap * 1000.);
    assert!(
        belt_gap < 0.025,
        "belt-closing remained {:.1} mm open",
        belt_gap * 1000.
    );
    let collar_strain = panel_max_membrane_strain(&garment, &state.x, "collar-upper");
    eprintln!(
        "collar-upper max membrane strain: {:.1} %",
        collar_strain * 100.
    );
    assert!(
        collar_strain < 0.35,
        "collar-upper max membrane strain was {:.1} %",
        collar_strain * 100.
    );
}

#[test]
fn blazer_drapes_to_hip_length_with_wrist_length_sleeves() {
    let avatar = mannequin();
    let body = Body::measure(&avatar.0, &avatar.1).unwrap();
    let spec = spec(json!({"kind": "blazer"}));
    let built = garment_spec::compile(&spec, &body, Some(&avatar.0.vertices)).unwrap();
    let mut project = FittingProject::basic(GarmentKind::Tshirt, 1, mannequin_path());
    project.template = built.template;
    let scene = project.compile().unwrap();
    let garment = scene.garment.clone();
    let mut state = scene.state.clone();
    let mut solver =
        VbdSolver::new(garment.clone(), Some(&scene.collider.surface), &state).unwrap();
    let settings = VbdSettings::default();
    while state.time < 0.35 {
        solver.step(&mut state, &settings, None).unwrap();
    }
    assert!(state.x.iter().chain(&state.v).all(|q| q.is_finite()));

    // Body falls to hip height, well above the knees (~0.49 m on the 1.75 m mannequin).
    let back = garment
        .panels
        .iter()
        .find(|p| p.id == "bodice-back")
        .unwrap();
    let hem_y = back
        .vertices
        .clone()
        .map(|v| state.x[v].y)
        .fold(f64::INFINITY, f64::min);
    let body_drop = body.shoulder_y - hem_y;
    eprintln!(
        "blazer hip-length back drop: {:.1} cm (hem y={hem_y:.3})",
        body_drop * 100.
    );
    assert!(
        body_drop < 0.80,
        "blazer back drop {:.1} cm is too long for hip length",
        body_drop * 100.
    );

    // Sleeves stay near the wrist after draping rather than riding up to mid-forearm.
    for (k, side) in [(0, "right"), (1, "left")] {
        let [shoulder, _] = body.arms[k];
        let wrist = body.wrists[k];
        let along = (wrist - shoulder).normalize();
        let to_wrist = wrist.distance(shoulder);
        let sleeve = garment
            .panels
            .iter()
            .find(|p| p.id == format!("sleeve-{side}"))
            .unwrap();
        let reach = sleeve
            .vertices
            .clone()
            .map(|i| (state.x[i] - shoulder).dot(along))
            .fold(f64::NEG_INFINITY, f64::max);
        eprintln!(
            "blazer sleeve-{side}: reaches {:.1} cm of {:.1} cm to wrist",
            reach * 100.,
            to_wrist * 100.
        );
        assert!(
            reach > to_wrist - 0.06,
            "blazer sleeve-{side} rode up to {:.1} cm (wrist {:.1} cm)",
            reach * 100.,
            to_wrist * 100.
        );
    }
}

fn library_avatar(name: &str) -> Avatar {
    let preset = avatar_look::PRESETS
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no preset named {name}"));
    let made = MacroTargets::bundled()
        .unwrap()
        .make(&(preset.body)())
        .unwrap();
    (made.surface, made.joints)
}

fn panel_max_edge_strain(g: &CompiledGarment, x: &[DVec3], panel_id: &str) -> f64 {
    let Some(panel) = g.panels.iter().find(|p| p.id == panel_id) else {
        return 0.;
    };
    let mut max_strain = 0f64;
    for tri in &g.mesh.triangles[panel.triangles.clone()] {
        let [v0, v1, v2] = tri.vertices;
        let u = [g.mesh.uv[v0], g.mesh.uv[v1], g.mesh.uv[v2]];
        let x3 = [x[v0], x[v1], x[v2]];
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let rest = u[a].distance(u[b]);
            if rest > 1e-6 {
                let strain = (x3[a].distance(x3[b]) / rest - 1.).max(0.);
                max_strain = max_strain.max(strain);
            }
        }
    }
    max_strain
}

fn panel_min_y(g: &CompiledGarment, x: &[DVec3], panel_id: &str) -> f64 {
    let panel = g.panels.iter().find(|p| p.id == panel_id).unwrap();
    panel
        .vertices
        .clone()
        .map(|v| x[v].y)
        .fold(f64::INFINITY, f64::min)
}

fn lapel_fold_angles(
    t: &GarmentTemplate,
    garment: &CompiledGarment,
    collider: &MeshCollider,
    x: &[DVec3],
) -> [(&'static str, f64, f64); 2] {
    ["right", "left"].map(|side| {
        let front = format!("bodice-front-{side}");
        let lapel = format!("lapel-{side}");
        let (b, g) = segment(t, &front, &format!("roll-{side}"));
        let dir = (g - b).normalize();
        let (armhole, _) = segment(t, &front, &format!("armhole-{side}"));
        let mut inward = DVec2::new(-dir.y, dir.x);
        if (armhole - b).dot(inward) < 0. {
            inward = -inward;
        }
        let range = garment.panels.iter().find(|r| r.id == front).unwrap();
        let body_side: Vec<[usize; 3]> = garment.mesh.triangles[range.triangles.clone()]
            .iter()
            .map(|tri| tri.vertices)
            .filter(|tri| {
                tri.iter()
                    .all(|v| (garment.mesh.uv[*v] - b).dot(inward) > 0.02)
            })
            .collect();
        let chest = (b + g) / 2. + inward * 0.06;
        let tip = lapel_point(t, side).0;
        let (bw, gw, pw, mw) = (
            at(garment, x, &front, b),
            at(garment, x, &front, g),
            at(garment, x, &lapel, tip),
            at(garment, x, &front, chest),
        );
        let u = (gw - bw).normalize();
        let (vm, vp) = ((mw - bw).reject_from(u), (pw - bw).reject_from(u));
        let angle = vm.angle_between(vp).to_degrees();
        let (tri, under) = body_side
            .iter()
            .map(|tri| {
                let tri3 = tri.map(|v| x[v]);
                (tri3, closest_on_triangle(pw, tri3))
            })
            .min_by(|a, c| a.1.distance(pw).total_cmp(&c.1.distance(pw)))
            .unwrap();
        let mut normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize();
        if collider.signed_distance(under + normal * 0.01)
            < collider.signed_distance(under - normal * 0.01)
        {
            normal = -normal;
        }
        (side, angle, (pw - under).dot(normal))
    })
}

fn boundary_mean_y(g: &CompiledGarment, x: &[DVec3], panel_id: &str, edges: &[&str]) -> f64 {
    let panel = g.panels.iter().find(|p| p.id == panel_id).unwrap();
    let (mut sum, mut count) = (0f64, 0usize);
    for edge in edges {
        if let Some(verts) = panel.boundaries.get(*edge) {
            for &v in verts {
                sum += x[v].y;
                count += 1;
            }
        }
    }
    assert!(count > 0, "{panel_id} missing boundaries {edges:?}");
    sum / count as f64
}

fn collar_turn_down_drop(g: &CompiledGarment, x: &[DVec3]) -> f64 {
    let roll_y = boundary_mean_y(g, x, "collar-upper", &["roll-line"]);
    let free_y = boundary_mean_y(
        g,
        x,
        "collar-upper",
        &[
            "free-right",
            "free-back-right",
            "free-back-left",
            "free-left",
        ],
    );
    roll_y - free_y
}

fn collar_front_wing_drop(g: &CompiledGarment, x: &[DVec3]) -> [f64; 2] {
    let collar = g.panels.iter().find(|p| p.id == "collar-upper").unwrap();
    let roll = &collar.boundaries["roll-line"];
    let wing_drop = |edge: &str| {
        let free = &collar.boundaries[edge];
        let free_uv = free.iter().map(|&v| g.mesh.uv[v]).sum::<DVec2>() / free.len() as f64;
        let mut by_dist: Vec<(f64, usize)> = roll
            .iter()
            .map(|&v| (g.mesh.uv[v].distance(free_uv), v))
            .collect();
        by_dist.sort_by(|a, b| a.0.total_cmp(&b.0));
        let k = (by_dist.len() / 3).max(2).min(by_dist.len());
        let roll_y = by_dist[..k].iter().map(|&(_, v)| x[v].y).sum::<f64>() / k as f64;
        let free_y = free.iter().map(|&v| x[v].y).sum::<f64>() / free.len() as f64;
        roll_y - free_y
    };
    [wing_drop("free-right"), wing_drop("free-left")]
}

/// Minimum 3D V-notch separation (right and left sides) between the upper collar's front leaf
/// corner and the lapel's outer notch corner (`q`).
fn v_notch_mouth_m(g: &CompiledGarment, x: &[DVec3]) -> [f64; 2] {
    let collar = g.panels.iter().find(|p| p.id == "collar-upper").unwrap();
    let c_right = x[collar.boundaries["free-right"][0]];
    let c_left = x[collar.boundaries["end-b"][0]];
    let notch_corner = |side: &str| {
        let lapel = g
            .panels
            .iter()
            .find(|p| p.id == format!("lapel-{side}"))
            .unwrap();
        let notch = &lapel.boundaries[&format!("lapel-notch-{side}")];
        let top = &lapel.boundaries[&format!("lapel-top-{side}")];
        let q_v = notch
            .iter()
            .copied()
            .find(|v| top.contains(v))
            .expect("lapel-notch shares corner q with lapel-top");
        x[q_v]
    };
    let l_right = notch_corner("right");
    let l_left = notch_corner("left");
    [c_right.distance(l_right), c_left.distance(l_left)]
}

fn neck_clavicle_p95_pa(comfort: &fashioncraft::body_comfort::ComfortReport) -> f64 {
    comfort
        .hotspots
        .iter()
        .filter(|h| h.zone == fashioncraft::body_comfort::Zone::NeckClavicle)
        .map(|h| h.p95_pa)
        .fold(0f64, f64::max)
}

/// Peak tensile membrane strain (larger warp/weft fibre stretch beyond rest, matching
/// `agent_check::check_garment`) on one panel.
fn panel_max_membrane_strain(g: &CompiledGarment, x: &[DVec3], panel_id: &str) -> f64 {
    let Some(panel) = g.panels.iter().find(|p| p.id == panel_id) else {
        return 0.;
    };
    let mut best = 0f64;
    for tri in &g.mesh.triangles[panel.triangles.clone()] {
        let m = &g.materials[tri.material];
        let s = fashioncraft::energy::stretches(x, tri, m)
            .into_iter()
            .map(|v| v - 1.)
            .fold(0f64, f64::max);
        best = best.max(s);
    }
    best
}

/// Whole-garment tensile membrane strain summary:
/// returns `(worst_panel, peak_strain, p99_strain, garment_share_over_30_pct)`.
fn garment_membrane_strain_summary(g: &CompiledGarment, x: &[DVec3]) -> (String, f64, f64, f64) {
    let mut worst = (String::new(), 0f64);
    let mut over30_total = 0f64;
    let mut samples: Vec<(f64, f64)> = Vec::new();
    let mut total_area = 0f64;
    for panel in &g.panels {
        let mut best = 0f64;
        for tri in &g.mesh.triangles[panel.triangles.clone()] {
            let m = &g.materials[tri.material];
            let s = fashioncraft::energy::stretches(x, tri, m)
                .into_iter()
                .map(|v| v - 1.)
                .fold(0f64, f64::max);
            best = best.max(s);
            total_area += tri.area;
            if s > 0.30 {
                over30_total += tri.area;
            }
            samples.push((s, tri.area));
        }
        if best > worst.1 {
            worst = (panel.id.clone(), best);
        }
    }
    let share_over_30 = 100. * over30_total / total_area.max(1e-12);
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let target = 0.99 * total_area;
    let (mut acc, mut p99) = (0f64, 0f64);
    for (s, a) in samples {
        acc += a;
        if acc >= target {
            p99 = s;
            break;
        }
    }
    (worst.0, worst.1, p99, share_over_30)
}

/// Regression guard: on real `Man · medium` and `Woman · medium` library avatars, a hip-length
/// blazer keeps both front hems flat near the back hem (never rolling up toward the chest),
/// turns its collar down cleanly over the stand, holds welt pocket and upper collar strain well
/// below limits, keeps lapels folded outward, closes all seams cleanly, and avoids neck/clavicle
/// pressure spikes.
#[test]
fn blazer_front_hem_stays_unrolled_with_low_welt_strain_on_library_avatars() {
    let settings = VbdSettings {
        dt: 1. / 60.,
        iterations: 16,
        friction: 0.3,
        ..Default::default()
    };
    for avatar_name in ["Man · medium", "Woman · medium"] {
        let avatar = library_avatar(avatar_name);
        let body = Body::measure(&avatar.0, &avatar.1).unwrap();
        let built = build(&json!({"kind": "blazer"}), &avatar);
        let t = built.template;
        sewn_cleanly(&t, &format!("blazer on {avatar_name}"));
        let garment = Arc::new(t.compile().unwrap());
        check_vbd_initialization(garment.clone(), &avatar.0, &garment.initial_state)
            .unwrap_or_else(|e| panic!("blazer on {avatar_name}: {}", whose(&garment, &e)));
        let collider = MeshCollider::new(Arc::new(avatar.0.clone()), 1.).unwrap();
        let mut state = garment.initial_state.clone();
        let mut solver = VbdSolver::new(garment.clone(), Some(&avatar.0), &state).unwrap();
        while state.time < 3.0 {
            solver.step(&mut state, &settings, None).unwrap();
        }
        assert!(state.x.iter().chain(&state.v).all(|q| q.is_finite()));

        let back_drop = body.shoulder_y - panel_min_y(&garment, &state.x, "bodice-back");
        let fr_drop = body.shoulder_y - panel_min_y(&garment, &state.x, "bodice-front-right");
        let fl_drop = body.shoulder_y - panel_min_y(&garment, &state.x, "bodice-front-left");
        assert!(
            (back_drop - fr_drop).abs() < 0.08 && (back_drop - fl_drop).abs() < 0.08,
            "blazer on {avatar_name}: front hem rolled up (back={:.1}cm fr={:.1}cm fl={:.1}cm)",
            back_drop * 100.,
            fr_drop * 100.,
            fl_drop * 100.
        );

        let drop_m = collar_turn_down_drop(&garment, &state.x);
        let wing_drops = collar_front_wing_drop(&garment, &state.x);
        eprintln!(
            "blazer on {avatar_name}: collar turn-down drop = {:.1} mm, wings = ({:.1}, {:.1}) mm",
            drop_m * 1000.,
            wing_drops[0] * 1000.,
            wing_drops[1] * 1000.,
        );
        assert!(
            drop_m > 0.015,
            "blazer on {avatar_name}: collar-upper failed to turn down (roll_y - free_y = {:.1} mm)",
            drop_m * 1000.
        );
        assert!(
            wing_drops[0] > 0.0 && wing_drops[1] > 0.0,
            "blazer on {avatar_name}: front collar wings standing up ({:.1}, {:.1} mm)",
            wing_drops[0] * 1000.,
            wing_drops[1] * 1000.
        );

        let wr_strain = panel_max_edge_strain(&garment, &state.x, "welt-right");
        let wl_strain = panel_max_edge_strain(&garment, &state.x, "welt-left");
        let cu_strain = panel_max_membrane_strain(&garment, &state.x, "collar-upper");
        let (worst_panel, peak_strain, p99_strain, share_over_30) =
            garment_membrane_strain_summary(&garment, &state.x);
        let max_gap = garment
            .seams
            .iter()
            .filter(|s| !s.id.starts_with("tack:"))
            .map(|s| (s.id.as_str(), s.max_gap(&state.x)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let max_speed = state.v.iter().map(|v| v.length()).fold(0f64, f64::max);
        let rms_speed =
            (state.v.iter().map(|v| v.length_squared()).sum::<f64>() / state.v.len() as f64).sqrt();
        let notch = v_notch_mouth_m(&garment, &state.x);
        eprintln!(
            "blazer on {avatar_name}: max_gap={} {:.2}mm, strain p99={:.1}% peak={} {:.1}% (over30={:.2}%), collar-upper={:.1}%, notch=({:.1},{:.1})mm, speed rms={:.1} max={:.1} cm/s",
            max_gap.0,
            max_gap.1 * 1000.,
            p99_strain * 100.,
            worst_panel,
            peak_strain * 100.,
            share_over_30,
            cu_strain * 100.,
            notch[0] * 1000.,
            notch[1] * 1000.,
            rms_speed * 100.,
            max_speed * 100.
        );
        assert!(
            wr_strain < 0.25 && wl_strain < 0.25,
            "blazer on {avatar_name}: welt strain too high (right={:.1}% left={:.1}%)",
            wr_strain * 100.,
            wl_strain * 100.
        );
        assert!(
            cu_strain < 0.25,
            "blazer on {avatar_name}: collar-upper strain too high ({:.1}%)",
            cu_strain * 100.,
        );
        assert!(
            notch[0] >= 0.006 && notch[1] >= 0.006,
            "blazer on {avatar_name}: V-notch mouth too narrow ({:.1} mm, {:.1} mm)",
            notch[0] * 1000.,
            notch[1] * 1000.
        );
        assert!(
            p99_strain <= 0.20 && share_over_30 < 1.0,
            "blazer on {avatar_name}: strain too high (p99={:.1}%, {worst_panel} peak={:.1}%, over30={share_over_30:.2}%)",
            p99_strain * 100.,
            peak_strain * 100.
        );
        assert!(
            max_gap.1 <= 0.004,
            "blazer on {avatar_name}: seam {} remained {:.2} mm open (> 4 mm)",
            max_gap.0,
            max_gap.1 * 1000.
        );

        for (side, angle, outside) in lapel_fold_angles(&t, &garment, &collider, &state.x) {
            eprintln!(
                "blazer on {avatar_name}: lapel-{side} {angle:.1}°, {:.1}mm out",
                outside * 1000.
            );
            assert!(
                angle < 90. && outside > 0.,
                "blazer on {avatar_name}: lapel-{side} opened to {angle:.0}° ({outside:.3} m out)"
            );
        }

        let trims = fashioncraft::body_comfort::trim_sites(&t, &garment, &state.x);
        let comfort = fashioncraft::body_comfort::evaluate_static(
            &garment,
            &state.x,
            &collider.surface,
            &OgcSettings::default(),
            &trims,
            true,
        )
        .unwrap();
        let neck_p95 = neck_clavicle_p95_pa(&comfort);
        let peak_spot = comfort
            .hotspots
            .iter()
            .max_by(|a, b| a.p95_pa.total_cmp(&b.p95_pa))
            .map(|h| format!("{:?}/{:?}", h.zone, h.cause))
            .unwrap_or_else(|| "none".into());
        eprintln!(
            "blazer on {avatar_name}: neck_clavicle p95={:.2} kPa, peak_p95={:.2} kPa ({peak_spot})",
            neck_p95 / 1000.,
            comfort.peak_p95_pa() / 1000.
        );
        assert!(
            neck_p95 < 12_000.,
            "blazer on {avatar_name}: neck/clavicle p95 {:.1} kPa >= 12 kPa",
            neck_p95 / 1000.
        );
        assert!(
            comfort.peak_p95_pa() < 50_000.,
            "blazer on {avatar_name}: comfort peak_p95 {:.1} kPa indicates neck/lapel pinch",
            comfort.peak_p95_pa() / 1000.
        );
    }
}

/// Seeded noise (splitmix64): uniform in [−1, 1), the same stream on every platform.
struct Noise(u64);
impl Noise {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 52) as f64 - 1.
    }
}

/// What the trench coat's regression guard measures after 2.2 s on the CPU on a library avatar,
/// its starting positions moved by seeded noise of at most `amp` metres per coordinate when
/// given `Some((seed, amp))`.
struct TrenchDrape {
    what: String,
    drop_m: f64,
    wing_drops: [f64; 2],
    max_gap: (String, f64),
    cu_strain: f64,
    wr_strain: f64,
    wl_strain: f64,
    worst_panel: String,
    peak_strain: f64,
    p99_strain: f64,
    share_over_30: f64,
    rms_speed: f64,
    notch: [f64; 2],
    lapels: [(&'static str, f64, f64); 2],
    inside: Vec<String>,
    neck_p95: f64,
    peak_p95: f64,
}

fn drape_trench(avatar_name: &str, noise: Option<(u64, f64)>) -> TrenchDrape {
    let settings = VbdSettings {
        dt: 1. / 120.,
        iterations: 24,
        friction: 0.3,
        ..Default::default()
    };
    let what = match noise {
        None => format!("trench on {avatar_name}"),
        Some((seed, amp)) => format!("trench on {avatar_name} (seed {seed}, {amp:e} m)"),
    };
    let avatar = library_avatar(avatar_name);
    let built = build(&json!({"kind": "trench"}), &avatar);
    let t = built.template;
    sewn_cleanly(&t, &what);
    let garment = Arc::new(t.compile().unwrap());
    check_vbd_initialization(garment.clone(), &avatar.0, &garment.initial_state)
        .unwrap_or_else(|e| panic!("{what}: {}", whose(&garment, &e)));
    let collider = MeshCollider::new(Arc::new(avatar.0.clone()), 1.).unwrap();
    let mut state = garment.initial_state.clone();
    if let Some((seed, amp)) = noise {
        let mut n = Noise(seed);
        for x in &mut state.x {
            *x += DVec3::new(n.next(), n.next(), n.next()) * amp;
        }
    }
    let mut solver = VbdSolver::new(garment.clone(), Some(&avatar.0), &state).unwrap();
    while state.time < 2.2 {
        solver.step(&mut state, &settings, None).unwrap();
    }
    assert!(state.x.iter().chain(&state.v).all(|q| q.is_finite()));

    let drop_m = collar_turn_down_drop(&garment, &state.x);
    let wing_drops = collar_front_wing_drop(&garment, &state.x);
    let max_gap = garment
        .seams
        .iter()
        .filter(|s| !s.id.starts_with("tack:"))
        .map(|s| (s.id.clone(), s.max_gap(&state.x)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    let cu_strain = panel_max_membrane_strain(&garment, &state.x, "collar-upper");
    let wr_strain = panel_max_edge_strain(&garment, &state.x, "welt-right");
    let wl_strain = panel_max_edge_strain(&garment, &state.x, "welt-left");
    let (worst_panel, peak_strain, p99_strain, share_over_30) =
        garment_membrane_strain_summary(&garment, &state.x);
    let max_speed = state.v.iter().map(|v| v.length()).fold(0f64, f64::max);
    let rms_speed =
        (state.v.iter().map(|v| v.length_squared()).sum::<f64>() / state.v.len() as f64).sqrt();
    let notch = v_notch_mouth_m(&garment, &state.x);
    eprintln!(
        "{what}: collar_drop={:.1}mm, wings=({:.1},{:.1})mm, notch=({:.1},{:.1})mm, max_gap={} {:.2}mm, strain p99={:.1}% peak={} {:.1}% (over30={:.2}%), collar-upper={:.1}%, speed rms={:.1} max={:.1} cm/s",
        drop_m * 1000.,
        wing_drops[0] * 1000.,
        wing_drops[1] * 1000.,
        notch[0] * 1000.,
        notch[1] * 1000.,
        max_gap.0,
        max_gap.1 * 1000.,
        p99_strain * 100.,
        worst_panel,
        peak_strain * 100.,
        share_over_30,
        cu_strain * 100.,
        rms_speed * 100.,
        max_speed * 100.
    );
    let lapels = lapel_fold_angles(&t, &garment, &collider, &state.x);
    for (side, angle, outside) in lapels {
        eprintln!(
            "{what}: lapel-{side} {angle:.1}°, {:.1}mm out",
            outside * 1000.
        );
    }
    let inside: Vec<String> = garment
        .panels
        .iter()
        .filter(|p| {
            p.vertices
                .clone()
                .any(|v| collider.signed_distance(state.x[v]) < 0.)
        })
        .map(|p| p.id.clone())
        .collect();
    let trims = fashioncraft::body_comfort::trim_sites(&t, &garment, &state.x);
    let comfort = fashioncraft::body_comfort::evaluate_static(
        &garment,
        &state.x,
        &collider.surface,
        &OgcSettings::default(),
        &trims,
        true,
    )
    .unwrap();
    let neck_p95 = neck_clavicle_p95_pa(&comfort);
    let peak_p95 = comfort.peak_p95_pa();
    eprintln!(
        "{what}: neck_clavicle p95={:.2} kPa, peak_p95={:.2} kPa",
        neck_p95 / 1000.,
        peak_p95 / 1000.
    );
    TrenchDrape {
        what,
        drop_m,
        wing_drops,
        max_gap,
        cu_strain,
        wr_strain,
        wl_strain,
        worst_panel,
        peak_strain,
        p99_strain,
        share_over_30,
        rms_speed,
        notch,
        lapels,
        inside,
        neck_p95,
        peak_p95,
    }
}

impl TrenchDrape {
    /// The regression guard's checks, in its order.
    fn assert_holds(&self) {
        let what = &self.what;
        assert!(
            self.drop_m > 0.015,
            "{what}: collar-upper failed to turn down (roll_y - free_y = {:.1} mm)",
            self.drop_m * 1000.
        );
        assert!(
            self.wing_drops[0] > 0.0 && self.wing_drops[1] > 0.0,
            "{what}: front collar wings standing up ({:.1}, {:.1} mm)",
            self.wing_drops[0] * 1000.,
            self.wing_drops[1] * 1000.
        );
        assert!(
            self.max_gap.1 <= 0.004,
            "{what}: seam {} remained {:.2} mm open (> 4 mm)",
            self.max_gap.0,
            self.max_gap.1 * 1000.
        );
        assert!(
            self.cu_strain < 0.25,
            "{what}: collar-upper strain too high ({:.1}%)",
            self.cu_strain * 100.,
        );
        assert!(
            self.notch[0] >= 0.010 && self.notch[1] >= 0.010,
            "{what}: V-notch mouth too narrow ({:.1} mm, {:.1} mm)",
            self.notch[0] * 1000.,
            self.notch[1] * 1000.
        );
        assert!(
            self.wr_strain < 0.25 && self.wl_strain < 0.25,
            "{what}: welt strain too high (right={:.1}% left={:.1}%)",
            self.wr_strain * 100.,
            self.wl_strain * 100.
        );
        assert!(
            self.peak_strain <= 0.30 && self.p99_strain <= 0.20 && self.share_over_30 < 1.0,
            "{what}: strain too high (p99={:.1}%, {} peak={:.1}%, over30={:.2}%)",
            self.p99_strain * 100.,
            self.worst_panel,
            self.peak_strain * 100.,
            self.share_over_30
        );
        // Transient 2.2 s skirt-swing bound; gpu_vbd_25s enforces < 16 cm/s once settled.
        assert!(
            self.rms_speed < 0.30,
            "{what}: cloth failed to settle (rms speed {:.1} cm/s)",
            self.rms_speed * 100.
        );
        for (side, angle, outside) in self.lapels {
            assert!(
                angle < 90. && outside > 0.,
                "{what}: lapel-{side} opened to {angle:.0}° ({outside:.3} m out)"
            );
        }
        assert!(
            self.inside.is_empty(),
            "{what}: inside the body: {:?}",
            self.inside
        );
        assert!(
            self.neck_p95 < 12_000.,
            "{what}: neck/clavicle p95 {:.1} kPa >= 12 kPa",
            self.neck_p95 / 1000.
        );
        assert!(
            self.peak_p95 < 50_000.,
            "{what}: comfort peak_p95 {:.1} kPa indicates neck/lapel pinch",
            self.peak_p95 / 1000.
        );
    }

    /// The checks [`Self::assert_holds`] makes that fail, by name, and nothing when it holds.
    fn failures(&self) -> Vec<&'static str> {
        let mut out = vec![];
        let mut check = |ok: bool, name: &'static str| {
            if !ok {
                out.push(name);
            }
        };
        check(self.drop_m > 0.015, "collar_drop");
        check(self.wing_drops.iter().all(|w| *w > 0.), "wings");
        check(self.max_gap.1 <= 0.004, "max_gap");
        check(self.cu_strain < 0.25, "collar_strain");
        check(self.notch.iter().all(|n| *n >= 0.010), "notch");
        check(
            self.wr_strain < 0.25 && self.wl_strain < 0.25,
            "welt_strain",
        );
        check(
            self.peak_strain <= 0.30 && self.p99_strain <= 0.20 && self.share_over_30 < 1.0,
            "strain",
        );
        check(self.rms_speed < 0.30, "rms_speed");
        check(
            self.lapels.iter().all(|(_, a, o)| *a < 90. && *o > 0.),
            "lapels",
        );
        check(self.inside.is_empty(), "inside");
        check(self.neck_p95 < 12_000., "neck_p95");
        check(self.peak_p95 < 50_000., "peak_p95");
        out
    }
}

/// Regression guard: on `Man · medium` and `Woman · medium`, the trench coat starts clear, closes
/// all seams under 4 mm, turns its collar down cleanly over the stand, keeps collar strain under
/// 25 % and peak strain under 30 %, holds both lapels folded outward, avoids neck/clavicle
/// pressure spikes, and settles cleanly with vertex-exact button tacks.
#[test]
fn trench_closes_seams_and_holds_collar_on_man_medium() {
    for avatar_name in ["Man · medium", "Woman · medium"] {
        drape_trench(avatar_name, None).assert_holds();
    }
}

/// Seeded perturbations of a drape's starting positions, uniform per coordinate, fixed before
/// any of them was draped (12 December 2026): seeds 1 to 8 at 1e-9 m and at 1e-6 m, far below
/// the solver's own error and the size of the last-binary-digit differences between platforms'
/// sines.
const PERTURBATIONS: [(u64, f64); 16] = [
    (1, 1e-9),
    (2, 1e-9),
    (3, 1e-9),
    (4, 1e-9),
    (5, 1e-9),
    (6, 1e-9),
    (7, 1e-9),
    (8, 1e-9),
    (1, 1e-6),
    (2, 1e-6),
    (3, 1e-6),
    (4, 1e-6),
    (5, 1e-6),
    (6, 1e-6),
    (7, 1e-6),
    (8, 1e-6),
];

/// The trench coat's lapels and upper collar (interfaced) settle into the same state from
/// starts that differ by far less than the solver's error, on `Man · medium` and
/// `Woman · medium`: from the unperturbed start and each of [`PERTURBATIONS`], the collar turns
/// down (> 15 mm), its wings drop, both V-notch mouths stay at least 10 mm open and both
/// lapels lie folded outward (< 90°, outside their front), as the regression guard asks. The
/// guard's other checks are printed for every start, not asserted here: some starts still close
/// a sleeve's front seam or the belt's side joint more than 4 mm apart (`docs/handoff.md`).
/// Without the interfacing the V-notch mouths ranged 3.3 to 59 mm over such starts.
#[test]
#[ignore = "slow: 34 CPU drapes of 2.2 s; prints a table"]
fn trench_lapels_and_collar_hold_under_seeded_perturbations() {
    let noise: Vec<_> = std::iter::once(None)
        .chain(PERTURBATIONS.iter().copied().map(Some))
        .collect();
    let mut bad = vec![];
    for avatar_name in ["Man · medium", "Woman · medium"] {
        let drapes: Vec<TrenchDrape> = std::thread::scope(|scope| {
            let runs: Vec<_> = noise
                .iter()
                .map(|n| scope.spawn(move || drape_trench(avatar_name, *n)))
                .collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        for d in &drapes {
            let failed = d.failures();
            println!(
                "table {}: notch=({:.1},{:.1})mm collar_drop={:.1}mm lapels=({:.1}°, {:.1}mm; {:.1}°, {:.1}mm) widest {} {:.2}mm peak_p95={:.1}kPa failed={failed:?}",
                d.what,
                d.notch[0] * 1000.,
                d.notch[1] * 1000.,
                d.drop_m * 1000.,
                d.lapels[0].1,
                d.lapels[0].2 * 1000.,
                d.lapels[1].1,
                d.lapels[1].2 * 1000.,
                d.max_gap.0,
                d.max_gap.1 * 1000.,
                d.peak_p95 / 1000.,
            );
            let held = ["collar_drop", "wings", "notch", "lapels"];
            for f in failed.iter().filter(|f| held.contains(f)) {
                bad.push(format!("{}: {f}", d.what));
            }
        }
    }
    assert!(bad.is_empty(), "lapel and collar state not held: {bad:?}");
}

#[test]
fn open_seam_mask_skips_tailored_lapel_coats_and_ramps_unwrapped_open_seams() {
    use fashioncraft::garment::template::{Tack, TackPoint};

    let avatar = library_avatar("Woman · medium");
    for coat in [blazer(), json!({"kind": "blazer"}), trench()] {
        let g = build(&coat, &avatar).template.compile().unwrap();
        let mask = fashioncraft::garment::sdf_arrange::open_seam_mask(&g, &g.initial_state.x);
        assert!(
            !fashioncraft::garment::sdf_arrange::needs_seam_ramp(&g, &g.initial_state.x),
            "pre-layered tailored lapel coat must settle at 1.0x from t=0: {coat}"
        );
        assert!(
            mask.iter().all(|&b| !b),
            "tailored lapel coat seams must all stay unmasked: {coat}"
        );
    }

    let mut flat = GarmentTemplate::two_panel_demo();
    flat.panels[1].placement.translation.z = 0.20;
    flat.tacks.push(Tack {
        id: "test".into(),
        a: TackPoint {
            panel: "right".into(),
            uv: DVec2::new(0.2, 0.3),
        },
        b: TackPoint {
            panel: "left".into(),
            uv: DVec2::new(0.2, 0.3),
        },
    });
    let compiled = flat.compile().unwrap();
    let mask =
        fashioncraft::garment::sdf_arrange::open_seam_mask(&compiled, &compiled.initial_state.x);
    assert!(fashioncraft::garment::sdf_arrange::needs_seam_ramp(
        &compiled,
        &compiled.initial_state.x
    ));
    let centre_idx = compiled
        .seams
        .iter()
        .position(|s| s.id == "centre-seam")
        .expect("demo has centre-seam");
    let tack_idx = compiled
        .seams
        .iter()
        .position(|s| s.id == "tack:test")
        .expect("demo has tack:test");
    assert!(mask[centre_idx], "open >5cm seam should ramp");
    assert!(!mask[tack_idx], "tack:* seam must stay at 1.0x");
}

/// Authorized hardware GPU (`GpuVbd`, `f32`) 25-second stability & tailoring verification across
/// Round-2 blazer (both notched and peaked) and trench on `Man · medium` and `Woman · medium`,
/// plus clean state reset and re-step verification.
#[cfg(feature = "desktop")]
#[test]
#[ignore = "requires an explicitly authorized hardware GPU"]
fn gpu_vbd_25s_blazer_and_trench_man_and_woman_medium_settle_cleanly() {
    use eframe::wgpu;
    use fashioncraft::{agent_headless::editor_settings, gpu_vbd::GpuVbd};

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .unwrap();
    assert_ne!(adapter.get_info().device_type, wgpu::DeviceType::Cpu);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("tailoring 25s GPU test"),
        required_features: adapter.features()
            & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::SUBGROUP),
        ..Default::default()
    }))
    .unwrap();
    let gpu = GpuVbd::new(device, queue);
    let settings = editor_settings();

    let garments = [
        (
            "blazer-notched",
            json!({
                "kind": "blazer",
                "length": "hip",
                "front_opening": "single_breasted",
                "collar": "lapel",
                "lapel": "notched",
                "pockets": "welt",
                "fabric": "wool",
                "straps": "long_sleeves",
                "color_rgb": [58, 66, 84]
            }),
        ),
        ("blazer-peaked", blazer()),
        ("trench", trench()),
    ];

    let mut failures = Vec::new();
    for avatar_name in ["Man · medium", "Woman · medium"] {
        let avatar = library_avatar(avatar_name);
        let collider = MeshCollider::new(Arc::new(avatar.0.clone()), 1.).unwrap();
        for (label, g_spec) in &garments {
            let built = build(g_spec, &avatar);
            let full = Arc::new(built.template.compile().unwrap());
            let mut garment = full.clone();
            let mask =
                fashioncraft::garment::sdf_arrange::open_seam_mask(&full, &full.initial_state.x);
            let ramp =
                fashioncraft::garment::sdf_arrange::needs_seam_ramp(&full, &full.initial_state.x);
            let base: Vec<f64> = full.seams.iter().map(|s| s.stiffness).collect();
            let final_stage = fashioncraft::garment::sdf_arrange::SEAM_RAMP_STAGES.len() - 1;
            let mut stage = 0usize;
            if ramp {
                let (_, s0) = fashioncraft::garment::sdf_arrange::seam_ramp_stage(0.0, 3.2);
                garment = Arc::new(
                    fashioncraft::garment::sdf_arrange::scale_masked_garment_seams(
                        &full, &base, &mask, s0,
                    ),
                );
            } else {
                stage = final_stage;
            }
            let mut state = full.initial_state.clone();
            let mut solver = VbdSolver::new(garment.clone(), Some(&avatar.0), &state)
                .unwrap_or_else(|e| {
                    panic!("GPU init {label} on {avatar_name}: {}", whose(&full, &e))
                });
            let mut step = 0usize;
            let mut logged_3s = false;
            while state.time < 25.0 {
                gpu.step(&mut solver, &mut state, &settings, None)
                    .unwrap_or_else(|e| {
                        panic!(
                            "GPU 25s OGC/step error on {label} ({avatar_name}) at t={:.2}s step={step}: {}",
                            state.time,
                            whose(&full, &e)
                        )
                    });
                step += 1;
                if stage < final_stage {
                    let (next, scale) =
                        fashioncraft::garment::sdf_arrange::seam_ramp_stage(state.time + 1e-9, 3.2);
                    if next > stage {
                        stage = next;
                        let next_garment = if next >= final_stage {
                            full.clone()
                        } else {
                            Arc::new(
                                fashioncraft::garment::sdf_arrange::scale_masked_garment_seams(
                                    &full, &base, &mask, scale,
                                ),
                            )
                        };
                        solver.set_garment(next_garment).unwrap_or_else(|e| {
                            panic!(
                                "GPU 25s ramp transition on {label} ({avatar_name}) at t={:.2}s: {e}",
                                state.time
                            )
                        });
                    }
                }
                if !logged_3s && state.time >= 3.2 - 1e-6 {
                    logged_3s = true;
                    let gap_3s = full
                        .seams
                        .iter()
                        .filter(|s| !s.id.starts_with("tack:"))
                        .map(|s| (s.id.as_str(), s.max_gap(&state.x)))
                        .max_by(|a, b| a.1.total_cmp(&b.1))
                        .unwrap();
                    let drop_3s = collar_turn_down_drop(&full, &state.x);
                    let wings_3s = collar_front_wing_drop(&full, &state.x);
                    eprintln!(
                        "GPU 3.2s [{label} | {avatar_name}]: t={:.2}s collar_drop={:.1}mm wings=({:.1},{:.1})mm max_gap={} {:.2}mm",
                        state.time,
                        drop_3s * 1000.,
                        wings_3s[0] * 1000.,
                        wings_3s[1] * 1000.,
                        gap_3s.0,
                        gap_3s.1 * 1000.,
                    );
                }
            }
            assert!(state.x.iter().chain(&state.v).all(|p| p.is_finite()));

            let garment = full;
            let drop_m = collar_turn_down_drop(&garment, &state.x);
            let wing_drops = collar_front_wing_drop(&garment, &state.x);
            let notch = v_notch_mouth_m(&garment, &state.x);
            let max_gap = garment
                .seams
                .iter()
                .filter(|s| !s.id.starts_with("tack:"))
                .map(|s| (s.id.as_str(), s.max_gap(&state.x)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            let cu_strain = panel_max_membrane_strain(&garment, &state.x, "collar-upper");
            let (worst_panel, peak_strain, p99_strain, share_over_30) =
                garment_membrane_strain_summary(&garment, &state.x);
            let rms_speed = (state.v.iter().map(|v| v.length_squared()).sum::<f64>()
                / state.v.len() as f64)
                .sqrt();
            let fr_min = panel_min_y(&garment, &state.x, "bodice-front-right");
            let fl_min = panel_min_y(&garment, &state.x, "bodice-front-left");
            let bk_min = panel_min_y(&garment, &state.x, "bodice-back");

            let trims = fashioncraft::body_comfort::trim_sites(&built.template, &garment, &state.x);
            let comfort = fashioncraft::body_comfort::evaluate_static(
                &garment,
                &state.x,
                &collider.surface,
                &OgcSettings::default(),
                &trims,
                true,
            )
            .unwrap();
            let neck_p95 = neck_clavicle_p95_pa(&comfort);
            let peak_spot = comfort
                .hotspots
                .iter()
                .max_by(|a, b| a.p95_pa.total_cmp(&b.p95_pa))
                .map(|h| format!("{:?}/{:?}", h.zone, h.cause))
                .unwrap_or_else(|| "none".into());
            eprintln!(
                "GPU 25s [{label} | {avatar_name}]: t={:.2}s collar_drop={:.1}mm wings=({:.1},{:.1})mm notch=({:.1},{:.1})mm max_gap={} {:.2}mm strain_p99={:.1}% peak={} {:.1}% (over30={:.2}%) collar-upper={:.1}% neck_p95={:.2}kPa peak_p95={:.2}kPa ({peak_spot}) rms={:.1}cm/s hems(R/L/B)=({:.1},{:.1},{:.1})cm",
                state.time,
                drop_m * 1000.,
                wing_drops[0] * 1000.,
                wing_drops[1] * 1000.,
                notch[0] * 1000.,
                notch[1] * 1000.,
                max_gap.0,
                max_gap.1 * 1000.,
                p99_strain * 100.,
                worst_panel,
                peak_strain * 100.,
                share_over_30,
                cu_strain * 100.,
                neck_p95 / 1000.,
                comfort.peak_p95_pa() / 1000.,
                rms_speed * 100.,
                fr_min * 100.,
                fl_min * 100.,
                bk_min * 100.,
            );

            if drop_m < 0.015 {
                failures.push(format!(
                    "GPU 25s {label} on {avatar_name}: collar failed to turn down ({:.1} mm < 15 mm)",
                    drop_m * 1000.
                ));
            }
            if wing_drops[0] <= 0.0 || wing_drops[1] <= 0.0 {
                failures.push(format!(
                    "GPU 25s {label} on {avatar_name}: front collar wings standing up ({:.1},{:.1} mm)",
                    wing_drops[0] * 1000.,
                    wing_drops[1] * 1000.
                ));
            }
            for (side, angle, outside) in
                lapel_fold_angles(&built.template, &garment, &collider, &state.x)
            {
                if angle >= 90. || outside <= 0. {
                    failures.push(format!(
                        "GPU 25s {label} on {avatar_name}: lapel-{side} unfolded ({angle:.1} deg, {:.1} mm out)",
                        outside * 1000.
                    ));
                }
            }
            if notch[0] < 0.008 || notch[1] < 0.008 {
                failures.push(format!(
                    "GPU 25s {label} on {avatar_name}: V-notch mouth too narrow ({:.1},{:.1} mm)",
                    notch[0] * 1000.,
                    notch[1] * 1000.
                ));
            }
            if max_gap.1 > 0.004 {
                failures.push(format!(
                    "GPU 25s {label} on {avatar_name}: seam {} {:.2}mm open (>4mm)",
                    max_gap.0,
                    max_gap.1 * 1000.
                ));
            }
            if p99_strain > 0.20 || share_over_30 >= 1.0 || cu_strain >= 0.25 {
                failures.push(format!(
                    "GPU 25s {label} on {avatar_name}: strain too high (p99={:.1}%, {worst_panel} peak={:.1}%, over30={share_over_30:.2}%, collar-upper={:.1}%)",
                    p99_strain * 100.,
                    peak_strain * 100.,
                    cu_strain * 100.
                ));
            }
            if neck_p95 >= 10_000. {
                failures.push(format!(
                    "GPU 25s {label} on {avatar_name}: neck/clavicle p95 {:.2} kPa >= 10 kPa",
                    neck_p95 / 1000.
                ));
            }
            if comfort.peak_p95_pa() >= 15_000. {
                failures.push(format!(
                    "GPU 25s {label} on {avatar_name}: peak_p95 {:.2} kPa ({peak_spot}) >= 15 kPa",
                    comfort.peak_p95_pa() / 1000.
                ));
            }
            if rms_speed >= 0.16 {
                failures.push(format!(
                    "GPU 25s {label} on {avatar_name}: failed to settle (rms={:.1} cm/s)",
                    rms_speed * 100.
                ));
            }
            if (fr_min - bk_min).abs() >= 0.08
                || (fl_min - bk_min).abs() >= 0.08
                || (fr_min - fl_min).abs() >= 0.05
            {
                failures.push(format!(
                    "GPU 25s {label} on {avatar_name}: hem uneven/rolled (R={:.1} L={:.1} B={:.1}cm)",
                    fr_min * 100.,
                    fl_min * 100.,
                    bk_min * 100.
                ));
            }

            // Reset back to flat `initial_state` and verify clean re-step on GPU `f32`.
            let mut reset_state = garment.initial_state.clone();
            let mut reset_solver = VbdSolver::new(garment.clone(), Some(&avatar.0), &reset_state)
                .unwrap_or_else(|e| {
                    panic!(
                        "GPU reset init {label} on {avatar_name}: {}",
                        whose(&garment, &e)
                    )
                });
            for _ in 0..10 {
                gpu.step(&mut reset_solver, &mut reset_state, &settings, None)
                    .unwrap_or_else(|e| {
                        panic!("GPU post-reset step {label} on {avatar_name}: {e}")
                    });
            }
        }
    }
    assert!(
        failures.is_empty(),
        "GPU 25s failures:\n{}",
        failures.join("\n")
    );
}
