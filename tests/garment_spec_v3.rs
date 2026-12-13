//! GarmentSpec v3: jackets (bomber, hoodie, coat), trousers (cargo, shorts), jumpsuits (bib
//! overalls too) and capes, with their bands, hoods, pockets and zippers; the v2 colour-blocked
//! leotard draped to a passing check; the bomber and the raglan hoodie draped until every
//! seam closes; and a "cyber bomber" built end to end with the trim, graphic and prop tools.
//! Everything here runs on the CPU.
use fashioncraft::{
    agent_build, agent_check, agent_ops,
    authoring::{self, Command},
    avatar::{SurfaceMesh, diagnostics::check_vbd_initialization},
    avatar_shape::{BodyMeasurements, measure, reshape},
    fitting::FittingProject,
    garment::{
        GarmentTemplate, arrangement::load_sidecar, presets::GarmentKind, seam::audit,
        trims::TrimKind,
    },
    garment_spec::{
        self, Body, Collar, Cuffs, FrontOpening, GarmentSpec, HemBand, Kind, Length, Pockets,
        SleeveStyle, Straps,
    },
    vbd::{VbdSettings, VbdSolver},
};
use glam::DVec3;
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

/// The specs of the bench file by id.
fn bench(id: &str) -> Value {
    let text = include_str!("../evals/garment-specs/bench.json");
    let v: Value = serde_json::from_str(text).unwrap();
    v["specs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no bench spec {id}"))["spec"]
        .clone()
}

const V3: [&str; 5] = [
    "bomber-cropped-leather",
    "hoodie-raglan",
    "trousers-cargo",
    "jumpsuit-zip",
    "cape-stand",
];

/// The sewing audit is valid and every seam not allowed to ease joins equal lengths along
/// every span: no length mismatch that is not meant.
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

/// Says which pieces an initialization error's faces belong to.
fn whose(garment: &fashioncraft::garment::CompiledGarment, e: &str) -> String {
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

/// The template starts clear of the avatar, and a few CPU VBD steps keep every vertex finite
/// while the seams start closing.
fn starts_and_steps(t: &GarmentTemplate, surface: &SurfaceMesh, steps: usize, what: &str) {
    let garment = Arc::new(t.compile().unwrap());
    let mut state = garment.initial_state.clone();
    check_vbd_initialization(garment.clone(), surface, &state)
        .unwrap_or_else(|e| panic!("{what}: {}", whose(&garment, &e)));
    let gap = |x: &[DVec3]| {
        garment
            .seams
            .iter()
            .map(|s| s.max_gap(x))
            .fold(0., f64::max)
    };
    let before = gap(&state.x);
    let mut solver = VbdSolver::new(garment.clone(), Some(surface), &state).unwrap();
    let settings = VbdSettings {
        dt: 1. / 120.,
        iterations: 12,
        friction: 0.3,
        ..Default::default()
    };
    for _ in 0..steps {
        solver.step(&mut state, &settings, None).unwrap();
    }
    assert!(
        state.x.iter().chain(&state.v).all(|p| p.is_finite()),
        "{what}"
    );
    assert!(
        gap(&state.x) < before,
        "{what}: {} -> {}",
        before,
        gap(&state.x)
    );
}

#[test]
fn styles_named_as_the_kind_fill_in_their_fields() {
    let bomber = spec(json!({"kind": "bomber"}));
    assert_eq!(bomber.kind, Kind::Jacket);
    assert_eq!(bomber.length, Some(Length::Crop));
    assert_eq!(bomber.front_opening, Some(FrontOpening::Zip));
    assert_eq!(bomber.collar, Some(Collar::BandRib));
    assert_eq!(bomber.cuffs, Some(Cuffs::Rib));
    assert_eq!(bomber.hem_band, Some(HemBand::Rib));
    assert_eq!(bomber.straps, Straps::LongSleeves);
    // What the spec says wins over the style's defaults.
    let open = spec(json!({"kind": "bomber", "front_opening": "open", "straps": "sleeveless"}));
    assert_eq!(open.front_opening, Some(FrontOpening::Open));
    assert_eq!(open.straps, Straps::Sleeveless);
    let hoodie = spec(json!({"kind": "hoodie"}));
    assert_eq!(hoodie.collar, Some(Collar::Hood));
    assert_eq!(hoodie.fabric.as_deref(), Some("jersey"));
    assert_eq!(hoodie.front_opening, Some(FrontOpening::Closed));
    assert_eq!(spec(json!({"kind": "coat"})).length, Some(Length::Knee));
    assert_eq!(spec(json!({"kind": "blazer"})).length, Some(Length::Hip));
    let shorts = spec(json!({"kind": "shorts"}));
    assert_eq!(
        (shorts.kind, shorts.length),
        (Kind::Trousers, Some(Length::Mini))
    );
    let cargo = spec(json!({"kind": "cargo"}));
    assert_eq!(
        (cargo.kind, cargo.pockets),
        (Kind::Trousers, Some(Pockets::Cargo))
    );
    assert_eq!(spec(json!({"kind": "pants"})).kind, Kind::Trousers);
    assert_eq!(spec(json!({"kind": "overalls"})).kind, Kind::Jumpsuit);
    assert_eq!(spec(json!({"kind": "cloak"})).kind, Kind::Cape);
    assert_eq!(
        spec(json!({"sleeve_style": "raglan"})).sleeve_style,
        Some(SleeveStyle::Raglan)
    );
    // Written back canonically, resolved fields and all, and read back the same.
    let back = serde_json::to_value(&bomber).unwrap();
    assert_eq!(back["kind"], "jacket");
    assert_eq!(back["collar"], "band_rib");
    assert_eq!(spec(back), bomber);
    // A dress written back has none of the new fields.
    let dress = serde_json::to_value(spec(json!({}))).unwrap();
    assert!(dress.get("collar").is_none() && dress.get("pockets").is_none());
    // Unknown fields are still refused, named.
    let e = serde_json::from_value::<GarmentSpec>(json!({"kind": "bomber", "lining": true}))
        .unwrap_err()
        .to_string();
    assert!(e.contains("lining"), "{e}");
}

#[test]
fn reserved_and_misplaced_values_say_why() {
    for (v, says) in [
        (json!({"kind": "jacket", "collar": "lapel"}), "reserved"),
        (
            json!({"kind": "jacket", "collar": "shirt_collar", "sleeve_style": "raglan"}),
            "raglan",
        ),
        (
            json!({"kind": "jacket", "sleeve_style": "two_piece"}),
            "reserved",
        ),
        (
            json!({"kind": "jacket", "sleeve_style": "kimono"}),
            "reserved",
        ),
        (
            json!({"kind": "coat", "front_opening": "double_breasted"}),
            "reserved",
        ),
        (json!({"kind": "jacket", "cuffs": "shirt_cuff"}), "reserved"),
        (json!({"kind": "cargo", "pockets": "welt"}), "reserved"),
        (json!({"collar": "hood"}), "collar is for jackets"),
        (
            json!({"kind": "jacket", "closure": "back_zip"}),
            "front_opening",
        ),
        (
            json!({"kind": "jacket", "style_cuts": [{"from_edge": "shoulder", "to_edge": "side"}]}),
            "style_cuts",
        ),
        (
            json!({"kind": "trousers", "length": "hip"}),
            "mini (shorts)",
        ),
        (
            json!({"kind": "jacket", "straps": "spaghetti"}),
            "sleeveless",
        ),
        (
            json!({"kind": "jumpsuit", "hem_band": "waistband"}),
            "waistband",
        ),
        (
            json!({"kind": "jacket", "straps": "sleeveless", "sleeve_style": "raglan"}),
            "raglan",
        ),
    ] {
        let e = compile_error(v.clone());
        assert!(e.contains(says), "{v}: {e}");
    }
}

#[test]
fn every_v3_archetype_compiles_and_is_sewn_cleanly() {
    let avatar = mannequin();
    for id in V3 {
        let built = build(&bench(id), &avatar);
        sewn_cleanly(&built.template, id);
        assert!(!built.summary.is_empty());
    }
    // The other shapes the kinds take.
    for v in [
        json!({"kind": "coat", "fabric": "wool"}),
        json!({"kind": "jacket", "straps": "sleeveless", "pockets": "patch"}),
        json!({"kind": "bomber", "sleeve_style": "raglan", "collar": "stand", "hem_band": "waistband"}),
        json!({"kind": "shorts", "hem_band": "waistband", "pockets": "patch"}),
        json!({"kind": "overalls", "pockets": "patch"}),
        json!({"kind": "jumpsuit", "straps": "short_sleeves", "sleeve_style": "raglan", "collar": "band_rib"}),
        json!({"kind": "cloak", "collar": "hood", "length": "knee", "front_opening": "zip"}),
    ] {
        let built = build(&v, &avatar);
        sewn_cleanly(&built.template, &v.to_string());
    }
}

#[test]
fn every_v3_archetype_starts_clear_of_both_avatars() {
    for (name, avatar) in [("mannequin", mannequin()), ("petite", petite())] {
        for id in V3.iter().chain(&["leotard-colorblock"]) {
            let t = build(&bench(id), &avatar).template;
            let garment = Arc::new(t.compile().unwrap());
            check_vbd_initialization(garment.clone(), &avatar.0, &garment.initial_state)
                .unwrap_or_else(|e| panic!("{id} on the {name}: {}", whose(&garment, &e)));
            sewn_cleanly(&t, &format!("{id} on the {name}"));
        }
    }
}

#[test]
fn every_v3_archetype_drapes_a_few_steps_on_the_cpu() {
    let avatar = mannequin();
    for id in V3 {
        let t = build(&bench(id), &avatar).template;
        starts_and_steps(&t, &avatar.0, 4, id);
    }
}

fn panel<'a>(t: &'a GarmentTemplate, id: &str) -> &'a fashioncraft::garment::template::Panel {
    t.panels
        .iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("no piece {id}"))
}

fn seam<'a>(t: &'a GarmentTemplate, id: &str) -> &'a fashioncraft::garment::seam::SeamSpec {
    t.seams.iter().find(|s| s.id == id).unwrap_or_else(|| {
        panic!(
            "no seam {id} in {:?}",
            t.seams.iter().map(|s| &s.id).collect::<Vec<_>>()
        )
    })
}

#[test]
fn a_bomber_is_zipped_banded_and_eased() {
    let avatar = mannequin();
    let t = build(&bench("bomber-cropped-leather"), &avatar).template;
    for id in [
        "bodice-front-right",
        "bodice-front-left",
        "bodice-back",
        "sleeve-right",
        "sleeve-left",
        "cuff-right",
        "cuff-left",
        "collar-front-right",
        "collar-back",
        "collar-front-left",
        "hem-band-front-right",
        "hem-band-back",
        "hem-band-front-left",
    ] {
        panel(&t, id);
    }
    // Zipped: sewn shut for draping, a zipper drawn down each half of the centre front.
    assert!(!seam(&t, "front-center").allow_ease);
    let zippers: Vec<&str> = t
        .trims
        .iter()
        .filter(|z| matches!(z.kind, TrimKind::Zipper { .. }))
        .map(|z| z.panel_id.as_str())
        .collect();
    assert_eq!(zippers, ["bodice-front-right", "bodice-front-left"]);
    for z in &t.trims {
        z.validate().unwrap();
    }
    // Ribbed bands are shorter than their edge and eased on; their ends meet exactly.
    let report = audit::report(&t).unwrap();
    let lengths = |report: &audit::SewingAudit, id: &str| {
        let s = report.seams.iter().find(|s| s.seam_id == id).unwrap();
        (s.allow_ease, s.lengths_m.unwrap())
    };
    for id in ["hem-band-back-attach", "collar-back-attach"] {
        let (ease, [host, band]) = lengths(&report, id);
        assert!(ease, "{id}");
        assert!(band < host && band > 0.8 * host, "{id}: {host} {band}");
    }
    // A woven's (this leather's) cuff is as long as the sleeve's hem: gathered to 0.85 of it,
    // it was smaller than the arm near the elbow and could not close round it. A knit's is
    // gathered.
    let (ease, [host, band]) = lengths(&report, "cuff-right-attach");
    assert!(!ease && (band - host).abs() < 1e-9, "{host} {band}");
    let hoodie = build(&bench("hoodie-raglan"), &avatar).template;
    let (ease, [host, band]) = lengths(&audit::report(&hoodie).unwrap(), "cuff-right-attach");
    assert!(ease && band < host && band > 0.8 * host, "{host} {band}");
    for id in [
        "cuff-right-closing",
        "hem-band-front-right-plus",
        "collar-back-minus",
    ] {
        assert!(!seam(&t, id).allow_ease, "{id}");
    }
    assert_eq!(t.fabrics[0].id, "leather");
    // An open bomber leaves the centre front and its bands' centre ends unsewn.
    let open = build(&json!({"kind": "bomber", "front_opening": "open"}), &avatar).template;
    assert!(!open.seams.iter().any(|s| s.id == "front-center"));
    assert!(!open.seams.iter().any(|s| s.id.ends_with("-centre")));
    assert!(open.trims.is_empty());
}

#[test]
fn a_raglan_hoodie_has_exact_diagonals_and_a_hood() {
    let avatar = mannequin();
    let t = build(&bench("hoodie-raglan"), &avatar).template;
    let report = audit::report(&t).unwrap();
    for id in [
        "raglan-front-right",
        "raglan-front-left",
        "raglan-back-right",
        "raglan-back-left",
        "hood-crown",
    ] {
        let s = report.seams.iter().find(|s| s.seam_id == id).unwrap();
        assert!(!s.allow_ease, "{id}");
        let [a, b] = s.lengths_m.unwrap();
        assert!((a - b).abs() < 1e-8 * a.max(b), "{id}: {a} {b}");
    }
    // No shoulder seams: the sleeve takes the shoulder.
    assert!(!t.seams.iter().any(|s| s.id.starts_with("shoulder")));
    // The hood's bases run along each half of the neckline, the sleeves' tops included.
    for side in ["right", "left"] {
        let base = seam(&t, &format!("hood-{side}-base"));
        let host: Vec<&str> = base.side(false).map(|r| r.panel.as_str()).collect();
        assert!(
            host.contains(&format!("sleeve-{side}").as_str()),
            "{host:?}"
        );
        assert!(host.contains(&"bodice-back"), "{host:?}");
    }
    assert_eq!(t.fabrics[0].id, "jersey");
    // Pullover: the front is sewn shut, nothing drawn on it.
    assert!(t.seams.iter().any(|s| s.id == "front-center"));
    assert!(t.trims.is_empty());
}

#[test]
fn cargo_trousers_have_exact_leg_seams_and_thigh_pockets() {
    let avatar = mannequin();
    let built = build(&bench("trousers-cargo"), &avatar);
    let t = &built.template;
    for id in ["front-right", "front-left", "back-right", "back-left"] {
        panel(t, id);
    }
    let report = audit::report(t).unwrap();
    for id in [
        "inseam-right",
        "inseam-left",
        "outseam-upper-right",
        "outseam-lower-left",
        "crotch-front",
        "crotch-back",
        "centre-front",
        "centre-back",
    ] {
        let s = report.seams.iter().find(|s| s.seam_id == id).unwrap();
        assert!(!s.allow_ease, "{id}");
    }
    // Two cargo pockets, each stitched over a front thigh.
    let pockets: Vec<&str> = t
        .panels
        .iter()
        .filter(|p| p.name.contains("Cargo"))
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(pockets.len(), 2, "{}", built.summary);
    // Each 3 cm or more from its outseam all the way down: 1 to 2 cm from it near the bottom
    // (measured from the hip's width), a pocket strained past cotton's 8 % where the leg
    // curves round to the seam.
    let garment = t.compile().unwrap();
    let x = &garment.initial_state.x;
    let range = |id: &str| garment.panels.iter().find(|p| p.id == id).unwrap();
    for id in pockets {
        let pocket: Vec<DVec3> = range(id).vertices.clone().map(|v| x[v]).collect();
        // Over the +x leg's front, or the other's (both start flat, side by side).
        let host = range(if pocket[0].x > 0. {
            "front-right"
        } else {
            "front-left"
        });
        let seam: Vec<DVec3> = host.boundaries["outseam-lower"]
            .iter()
            .map(|&v| x[v])
            .collect();
        for q in &pocket {
            let out = seam
                .iter()
                .min_by(|a, b| (a.y - q.y).abs().total_cmp(&(b.y - q.y).abs()))
                .unwrap();
            assert!(
                out.x.abs() - q.x.abs() > 0.025,
                "{id}: {q} is {:.3} m from the outseam",
                out.x.abs() - q.x.abs()
            );
        }
    }
    // The back is longer from the crotch to the centre than the front: a deeper crotch curve.
    let crotch = |id: &str| {
        let s = report
            .seams
            .iter()
            .find(|s| s.seam_id == format!("crotch-{id}"))
            .unwrap();
        s.lengths_m.unwrap()[0]
    };
    assert!(crotch("back") > crotch("front"));
    // Shorts stop above the knee.
    let body = Body::measure(&avatar.0, &avatar.1).unwrap();
    let shorts = build(&json!({"kind": "shorts"}), &avatar).template;
    let bottom = shorts
        .compile()
        .unwrap()
        .initial_state
        .x
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min);
    assert!(bottom > body.leg[1].y, "{bottom} {}", body.leg[1].y);
}

#[test]
fn a_jumpsuit_joins_its_shell_to_the_trousers_at_the_waist() {
    let avatar = mannequin();
    let t = build(&bench("jumpsuit-zip"), &avatar).template;
    let report = audit::report(&t).unwrap();
    for id in [
        "waist-front-right",
        "waist-front-left",
        "waist-back-right",
        "waist-back-left",
    ] {
        let s = report.seams.iter().find(|s| s.seam_id == id).unwrap();
        assert!(!s.allow_ease, "{id}");
        let [a, b] = s.lengths_m.unwrap();
        assert!((a - b).abs() < 1e-8, "{id}: {a} {b}");
    }
    assert_eq!(t.trims.len(), 2);
    // Bib overalls: a bib on the front's waist, straps to the back's.
    let overalls = build(&json!({"kind": "overalls"}), &avatar).template;
    for id in ["bib", "strap-right", "strap-left"] {
        panel(&overalls, id);
    }
    for id in [
        "strap-right-front",
        "strap-right-back",
        "bib-right",
        "bib-left",
    ] {
        assert!(!seam(&overalls, id).allow_ease, "{id}");
    }
}

#[test]
fn a_cape_hangs_from_over_the_shoulders_open_in_front() {
    let avatar = mannequin();
    let body = Body::measure(&avatar.0, &avatar.1).unwrap();
    let t = build(&bench("cape-stand"), &avatar).template;
    assert!(!t.seams.iter().any(|s| s.id == "front-center"));
    // Fastened at the throat: open to the neck, it slid off the shoulders to the floor.
    for id in [
        "shoulder-right",
        "side-left",
        "collar-back-attach",
        "front-clasp",
    ] {
        seam(&t, id);
    }
    // Every piece of the cape proper starts over the shoulder line and outside the body.
    let garment = t.compile().unwrap();
    for p in &garment.panels {
        if !p.id.starts_with("bodice") {
            continue;
        }
        let top = p
            .vertices
            .clone()
            .map(|v| garment.initial_state.x[v].y)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(top > body.shoulder_y + 0.02, "{}: {top}", p.id);
    }
}

/// Drapes `t` on the mannequin as the spec bench does (the window's scene, collider and
/// settings) for `seconds` on the CPU; returns each seam's widest gap, metres, and the check's
/// report.
fn drape_and_check(t: &GarmentTemplate, seconds: f64) -> (Vec<(String, f64)>, Value) {
    drape_and_check_from(t, seconds, None)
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

/// [`drape_and_check`], its starting positions first moved by seeded noise of at most `amp`
/// metres per coordinate when given `Some((seed, amp))`; the start must still be clear.
fn drape_and_check_from(
    t: &GarmentTemplate,
    seconds: f64,
    noise: Option<(u64, f64)>,
) -> (Vec<(String, f64)>, Value) {
    let avatar = mannequin();
    let body = Body::measure(&avatar.0, &avatar.1).unwrap();
    let mut project = FittingProject::basic(GarmentKind::Tshirt, 2, mannequin_path());
    project.template = t.clone();
    let scene = project.compile().unwrap();
    let garment = scene.garment.clone();
    let mut state = scene.state.clone();
    if let Some((seed, amp)) = noise {
        let mut n = Noise(seed);
        for x in &mut state.x {
            *x += DVec3::new(n.next(), n.next(), n.next()) * amp;
        }
        check_vbd_initialization(garment.clone(), &scene.collider.surface, &state).unwrap();
    }
    let mut solver =
        VbdSolver::new(garment.clone(), Some(&scene.collider.surface), &state).unwrap();
    let settings = VbdSettings {
        dt: 1. / 120.,
        iterations: 24,
        friction: 0.3,
        ..Default::default()
    };
    while state.time < seconds {
        solver.step(&mut state, &settings, None).unwrap();
    }
    assert!(state.x.iter().chain(&state.v).all(|p| p.is_finite()));
    let gaps = garment
        .seams
        .iter()
        .map(|s| (s.id.clone(), s.max_gap(&state.x)))
        .collect();
    let report = agent_check::check(&agent_check::Input {
        template: t,
        live: agent_ops::Live {
            garment: &garment,
            x: &state.x,
            simulated: true,
        },
        v: &state.v,
        body: Some(&scene.collider),
        pressure: None,
        body_cm: Some([
            body.height * 100.,
            body.bust * 100.,
            body.waist * 100.,
            body.hip * 100.,
            body.arm * 100.,
            0.,
        ]),
    });
    (gaps, report)
}

/// The bomber and the raglan hoodie close every seam (sides, armholes or raglans, sleeves'
/// underarms, cuffs, hood) within half a simulated second on the CPU, no cloth inside the
/// body. Started flat in front of and behind the body (their sleeves 36 and 32 cm across, the
/// leather cuffs gathered to 0.85 of the hem, the hood flat behind the head), their side and
/// underarm seams snagged on the slanting upper arms and stayed 6 to 9 cm open. With sleeves
/// down to the wrist (twice as long, so the leather shell carries twice the sleeve) the
/// bomber's right shoulder, its weak corner, is still closing at a third of a second (10.8 mm,
/// then 9.8 at 0.4 s and 8.9 at 0.6 s; 4.1 mm at rest on the release bench).
#[test]
fn the_bomber_and_the_raglan_hoodie_close_every_seam_on_the_cpu() {
    for id in ["bomber-cropped-leather", "hoodie-raglan"] {
        let t = build(&bench(id), &mannequin()).template;
        let (gaps, report) = drape_and_check(&t, 0.5);
        for (seam, gap) in &gaps {
            assert!(*gap < 0.01, "{id}: {seam} is {:.1} mm open", gap * 1000.);
        }
        assert_eq!(
            report["inside_body"].as_array().map_or(0, Vec::len),
            0,
            "{id}: {report:#}"
        );
    }
}

/// The colour-blocked leotard of GarmentSpec v2, draped on the CPU until it rests (at most 10
/// simulated seconds; it rested after 7 in the release spec bench), passes the check: every seam closed, no cloth in the
/// body, no strained area past the stretch knit's limit.
/// Seeded perturbations of a drape's starting positions, uniform per coordinate, fixed before
/// any of them was draped (12 December 2026): seeds 1 to 8 at 1e-9 m and at 1e-6 m, far below
/// the solver's own error and the size of the last-binary-digit differences between platforms'
/// sines. The default suite drapes the first only: each 0.5 s drape costs about a minute of
/// CPU in the dev profile.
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
const DEFAULT_PERTURBATIONS: [(u64, f64); 1] = [(1, 1e-9)];

/// The widest seam of `spec` draped 0.5 s on the mannequin from each start (unperturbed and each
/// of `noise`), draped side by side: `(what, seam, gap in metres)` per start.
fn widest_seams(
    what: &str,
    spec: &Value,
    noise: &[Option<(u64, f64)>],
) -> Vec<(String, String, f64)> {
    let t = build(spec, &mannequin()).template;
    std::thread::scope(|scope| {
        let runs: Vec<_> = noise
            .iter()
            .map(|n| {
                let t = &t;
                scope.spawn(move || {
                    let (gaps, _) = drape_and_check_from(t, 0.5, *n);
                    let (seam, gap) = gaps.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                    let start = n.map_or("unperturbed".into(), |(seed, amp)| {
                        format!("seed {seed}, {amp:e} m")
                    });
                    (format!("{what} ({start})"), seam, gap)
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    })
}

/// A nylon bomber's neck band does not hold a shoulder open on starts that differ by far less
/// than the solver's error: it closes every seam under 10 mm after 0.5 s (as
/// `the_bomber_and_the_raglan_hoodie_close_every_seam_on_the_cpu` asks of the leather bomber
/// unperturbed) from each of [`DEFAULT_PERTURBATIONS`]; it did from all of [`PERTURBATIONS`]
/// (3.39 to 3.62 mm). With its band cut to end at the shoulder seams and started in its host's
/// surface, the same bomber's widest seam was 12.4 mm on one of eight such starts.
#[test]
fn a_nylon_bomber_closes_every_seam_under_seeded_perturbations() {
    let noise: Vec<_> = DEFAULT_PERTURBATIONS.iter().copied().map(Some).collect();
    let spec = json!({"kind": "bomber", "fabric": "nylon"});
    for (what, seam, gap) in widest_seams("nylon bomber", &spec, &noise) {
        eprintln!("{what}: widest {seam} {:.2} mm", gap * 1000.);
        assert!(gap < 0.01, "{what}: {seam} is {:.1} mm open", gap * 1000.);
    }
}

/// Every garment with a neck band over set-in or raglan sleeves, draped from the unperturbed start
/// and each of [`PERTURBATIONS`]: prints the widest seam of each, and asserts the nylon bomber
/// closes every seam under 10 mm from all of them. The others are printed. On 12 December 2026
/// one start in seventeen still held a seam over 10 mm open on the leather bomber
/// (`shoulder-right` 14.2 mm, seed 7 at 1e-6 m) and on the stand-collar jacket
/// (`shoulder-left` 93.5 mm, seed 4 at 1e-9 m), an open limitation (`docs/handoff.md`); with
/// the bands cut to end at the shoulder seams and started in their host's surface, five and four
/// did. The raglans draped as before, none over 10 mm.
#[test]
#[ignore = "slow: 85 CPU drapes of 0.5 s; prints a table"]
fn neck_bands_under_all_seeded_perturbations() {
    let noise: Vec<_> = std::iter::once(None)
        .chain(PERTURBATIONS.iter().copied().map(Some))
        .collect();
    let mut bad = vec![];
    for (what, spec, asserted) in [
        ("leather bomber", bench("bomber-cropped-leather"), false),
        (
            "nylon bomber",
            json!({"kind": "bomber", "fabric": "nylon"}),
            true,
        ),
        (
            "stand-collar jacket",
            json!({"kind": "blazer", "collar": "stand"}),
            false,
        ),
        (
            "raglan stand-collar bomber",
            json!({"kind": "bomber", "sleeve_style": "raglan", "collar": "stand", "hem_band": "waistband"}),
            false,
        ),
        (
            "raglan rib-necked jumpsuit",
            json!({"kind": "jumpsuit", "straps": "short_sleeves", "sleeve_style": "raglan", "collar": "band_rib"}),
            false,
        ),
    ] {
        for (what, seam, gap) in widest_seams(what, &spec, &noise) {
            println!("table {what}: widest {seam} {:.2} mm", gap * 1000.);
            if asserted && gap >= 0.01 {
                bad.push(format!("{what}: {seam} {:.1} mm", gap * 1000.));
            }
        }
    }
    assert!(bad.is_empty(), "open seams: {bad:?}");
}

#[test]
fn the_colour_blocked_leotard_passes_its_check_on_the_cpu() {
    let avatar = mannequin();
    let body = Body::measure(&avatar.0, &avatar.1).unwrap();
    let t = build(&bench("leotard-colorblock"), &avatar).template;
    sewn_cleanly(&t, "leotard-colorblock");
    // As the spec bench drapes it: the window's scene, its collider and settings.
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
    let mut steps = 0;
    while state.time < 10. {
        solver.step(&mut state, &settings, None).unwrap();
        steps += 1;
        if steps % 30 == 0 && state.time >= 1. {
            let (sum, max) = state.v.iter().fold((0., 0f64), |(s, m), v| {
                (s + v.length_squared(), m.max(v.length()))
            });
            let rms = (sum / state.v.len() as f64).sqrt();
            if max < agent_check::SETTLED_MAX_SPEED && rms < agent_check::SETTLED_RMS_SPEED {
                break;
            }
        }
    }
    assert!(state.x.iter().all(|p| p.is_finite()));
    let report = agent_check::check(&agent_check::Input {
        template: &t,
        live: agent_ops::Live {
            garment: &garment,
            x: &state.x,
            simulated: true,
        },
        v: &state.v,
        body: Some(&scene.collider),
        pressure: None,
        body_cm: Some([
            body.height * 100.,
            body.bust * 100.,
            body.waist * 100.,
            body.hip * 100.,
            body.arm * 100.,
            0.,
        ]),
    });
    assert_eq!(report["ok"], json!(true), "{report:#}");
}

/// A cyber bomber: the bomber spec, three piping stripes down each sleeve and over each
/// shoulder, a chest patch, a screen on the back and a speaker on each sleeve, all applied as
/// undoable edits that compile and validate.
#[test]
fn a_cyber_bomber_is_built_end_to_end() {
    let avatar = mannequin();
    let t0 = build(
        &json!({"kind": "bomber", "fabric": "nylon", "color_rgb": [18, 18, 24]}),
        &avatar,
    )
    .template;
    let mut t = t0.clone();
    let mut all: Vec<Command> = Vec::new();
    let mut apply = |t: &mut GarmentTemplate, b: agent_build::Build| {
        all.extend(b.commands.iter().cloned());
        *t = agent_build::applied(t, &b).unwrap();
    };
    let zippers = t.trims.len();
    for (piece, segment) in [
        ("sleeve-right", "cap-right"),
        ("sleeve-left", "cap-left"),
        ("bodice-front-right", "shoulder-right"),
        ("bodice-front-left", "shoulder-left"),
    ] {
        let stripes = agent_build::add_trim(
            &t,
            &json!({"piece": piece, "kind": "piping", "segment": segment, "count": 3,
                    "spacing_cm": 1.2, "diameter_cm": 0.4}),
        )
        .unwrap_or_else(|e| panic!("{piece}.{segment}: {e}"));
        assert_eq!(stripes.commands.len(), 3);
        apply(&mut t, stripes);
    }
    let patch = agent_build::place_graphic(
        &t,
        &json!({"piece": "bodice-front-left", "anchor": "upper_centre", "width_cm": 7}),
        "image_1",
        (256, 256),
    )
    .unwrap();
    apply(&mut t, patch);
    let screen = agent_build::attach_prop(
        &t,
        &json!({"piece": "bodice-back", "primitive": "screen_bezel", "anchor": "centre",
                "name": "Back screen", "width_cm": 16, "height_cm": 10, "depth_cm": 2}),
        None,
    )
    .unwrap();
    apply(&mut t, screen);
    for side in ["right", "left"] {
        let speaker = agent_build::attach_prop(
            &t,
            &json!({"piece": format!("sleeve-{side}"), "primitive": "speaker_cone",
                    "anchor": "centre", "name": format!("Sleeve speaker {side}"),
                    "diameter_cm": 6, "depth_cm": 2}),
            None,
        )
        .unwrap();
        apply(&mut t, speaker);
    }
    assert_eq!(t.trims.len(), zippers + 12 + 3);
    assert_eq!(t.graphics.len(), 1);
    for trim in &t.trims {
        trim.validate().unwrap();
    }
    for g in &t.graphics {
        g.validate().unwrap();
        g.validate_panel(&t).unwrap();
    }
    let objects = t
        .trims
        .iter()
        .filter(|trim| matches!(trim.kind, TrimKind::Object { .. }))
        .count();
    assert_eq!(objects, 3);
    // It compiles, starts clear of the avatar and is sewn as the bomber was.
    let garment = Arc::new(t.compile().unwrap());
    check_vbd_initialization(garment.clone(), &avatar.0, &garment.initial_state).unwrap();
    sewn_cleanly(&t, "cyber bomber");
    // The same edits are one undoable change, and each is accepted alone in order.
    let edit = agent_build::compose(&t0, &all).unwrap();
    assert_eq!(edit.template.trims, t.trims);
    let mut step = t0.clone();
    for c in &all {
        step = authoring::apply(&step, c.clone()).unwrap().template;
    }
    assert_eq!(step.trims, t.trims);
    assert_eq!(step.graphics.len(), 1);
}
