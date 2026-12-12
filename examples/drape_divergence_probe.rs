//! Platform divergence and sensitivity probe for the tailored trench coat (library `Man · medium`
//! and `Woman · medium`) and the v3 bomber and raglan hoodie (mannequin), draped on the CPU with
//! the settings of their regression tests.
//!
//! `--dump` prints a bitwise FNV-1a hash of every stage (avatar, template rest geometry per
//! panel, compiled mesh, initial positions, then the state after chosen steps) so two machines can
//! find the first stage whose floating-point results differ. `--seed N --amp A` adds seeded
//! uniform noise of at most `A` metres per coordinate to the initial positions before the solver
//! is built, to measure how sensitive the settled state is to perturbations far below the
//! simulation's own error.
//!
//! ```text
//! cargo run --release --example drape_divergence_probe -- trench-man --dump
//! cargo run --release --example drape_divergence_probe -- bomber --seed 2 --amp 1e-6
//! ```
use fashioncraft::{
    avatar::{MeshCollider, SurfaceMesh, diagnostics::check_vbd_initialization},
    avatar_look,
    avatar_maker::MacroTargets,
    fitting::FittingProject,
    garment::{
        CompiledGarment, GarmentTemplate, arrangement::load_sidecar, presets::GarmentKind,
        sdf_arrange,
    },
    garment_spec::{self, Body, GarmentSpec},
    vbd::{VbdSettings, VbdSolver},
};
use glam::{DVec2, DVec3};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Instant};

type Avatar = (SurfaceMesh, BTreeMap<String, DVec3>);

struct Hash(u64);
impl Hash {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn f(&mut self, v: f64) {
        self.u64(v.to_bits());
    }
    fn v2(&mut self, v: DVec2) {
        self.f(v.x);
        self.f(v.y);
    }
    fn v3(&mut self, v: DVec3) {
        self.f(v.x);
        self.f(v.y);
        self.f(v.z);
    }
}

fn hash_v3(xs: &[DVec3]) -> u64 {
    let mut h = Hash::new();
    xs.iter().for_each(|x| h.v3(*x));
    h.0
}

/// splitmix64: a seeded, platform-independent stream.
struct Noise(u64);
impl Noise {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        // Uniform in [-1, 1).
        (z >> 11) as f64 / (1u64 << 52) as f64 - 1.
    }
}

fn mannequin_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/makehuman/mannequin.obj")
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

fn build(v: &Value, avatar: &Avatar) -> GarmentTemplate {
    let body = Body::measure(&avatar.0, &avatar.1).unwrap();
    let spec: GarmentSpec = serde_json::from_value(v.clone()).unwrap();
    garment_spec::compile(&spec, &body, Some(&avatar.0.vertices))
        .unwrap_or_else(|e| panic!("{v}: {e}"))
        .template
}

fn dump_template(t: &GarmentTemplate) {
    let mut all = Hash::new();
    for p in &t.panels {
        let mut h = Hash::new();
        if let Some(poly) = &p.polygon {
            poly.points.iter().for_each(|q| h.v2(*q));
        }
        all.u64(h.0);
        println!("hash template.panel {} {:016x}", p.id, h.0);
    }
    let text = serde_json::to_string(t).unwrap();
    let mut h = Hash::new();
    text.bytes().for_each(|b| h.u64(u64::from(b)));
    println!("hash template.polygons {:016x}", all.0);
    println!("hash template.json {:016x}", h.0);
}

fn dump_compiled(g: &CompiledGarment) {
    let mut uv = Hash::new();
    g.mesh.uv.iter().for_each(|q| uv.v2(*q));
    let mut tri = Hash::new();
    for t in &g.mesh.triangles {
        t.vertices.iter().for_each(|v| tri.u64(*v as u64));
    }
    let mut rest = Hash::new();
    g.mesh.rest_area.iter().for_each(|a| rest.f(*a));
    g.mesh.masses.iter().for_each(|m| rest.f(*m));
    println!(
        "hash compiled.mesh vertices={} triangles={} uv={:016x} topology={:016x} area_mass={:016x}",
        g.mesh.uv.len(),
        g.mesh.triangles.len(),
        uv.0,
        tri.0,
        rest.0
    );
    for p in &g.panels {
        println!(
            "hash compiled.x0 {} {:016x}",
            p.id,
            hash_v3(&g.initial_state.x[p.vertices.clone()])
        );
    }
    println!("hash compiled.x0 all {:016x}", hash_v3(&g.initial_state.x));
}

fn dump_state(step: usize, g: &CompiledGarment, x: &[DVec3], v: &[DVec3]) {
    print!(
        "hash step {step} x={:016x} v={:016x}",
        hash_v3(x),
        hash_v3(v)
    );
    // The panels of the collar, lapels and shoulders, to see where a divergence starts.
    for id in [
        "collar-upper",
        "lapel-right",
        "lapel-left",
        "bodice-front-right",
        "bodice-front-left",
        "bodice-back",
    ] {
        if let Some(p) = g.panels.iter().find(|p| p.id == id) {
            print!(" {id}={:016x}", hash_v3(&x[p.vertices.clone()]));
        }
    }
    println!();
}

/// Minimum 3D V-notch separation (right, left) between the upper collar's front leaf corner and
/// the lapel's outer notch corner, as `tests/garment_spec_tailoring.rs` measures it.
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
        x[notch.iter().copied().find(|v| top.contains(v)).unwrap()]
    };
    [
        c_right.distance(notch_corner("right")),
        c_left.distance(notch_corner("left")),
    ]
}

fn boundary_mean_y(g: &CompiledGarment, x: &[DVec3], panel: &str, edges: &[&str]) -> f64 {
    let p = g.panels.iter().find(|p| p.id == panel).unwrap();
    let ys: Vec<f64> = edges
        .iter()
        .filter_map(|e| p.boundaries.get(*e))
        .flatten()
        .map(|&v| x[v].y)
        .collect();
    ys.iter().sum::<f64>() / ys.len() as f64
}

/// How far the lapel's point (the outline corner farthest from its roll seam) stands off the
/// avatar, metres, and the angle it makes with the chest about the roll line: a quick reading of
/// whether each lapel lies on the chest.
fn lapel_state(t: &GarmentTemplate, g: &CompiledGarment, c: &MeshCollider, x: &[DVec3]) -> String {
    let mut out = Vec::new();
    for side in ["right", "left"] {
        let id = format!("lapel-{side}");
        let poly = t
            .panels
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .polygon
            .as_ref()
            .unwrap();
        let i = poly
            .edges
            .iter()
            .position(|e| *e == format!("lapel-roll-{side}"))
            .unwrap();
        let (a, b) = (poly.points[i], poly.points[(i + 1) % poly.points.len()]);
        let u = (b - a).normalize();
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
        let w: DVec3 = g
            .material_point(&id, tip)
            .unwrap()
            .iter()
            .map(|(v, w)| x[*v] * *w)
            .sum();
        out.push(format!(
            "lapel-{side} tip {:.1}mm off the body",
            c.signed_distance(w) * 1000.
        ));
    }
    out.join(", ")
}

/// For each lapel: its point, the nearest point of its front under it, and the pieces with
/// vertices within 1 cm of the segment between them (what props the lapel off its front).
fn why_lapels(t: &GarmentTemplate, g: &CompiledGarment, x: &[DVec3]) {
    for side in ["right", "left"] {
        let id = format!("lapel-{side}");
        let poly = t
            .panels
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .polygon
            .as_ref()
            .unwrap();
        let i = poly
            .edges
            .iter()
            .position(|e| *e == format!("lapel-roll-{side}"))
            .unwrap();
        let (a, b) = (poly.points[i], poly.points[(i + 1) % poly.points.len()]);
        let u = (b - a).normalize();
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
        let pw: DVec3 = g
            .material_point(&id, tip)
            .unwrap()
            .iter()
            .map(|(v, w)| x[*v] * *w)
            .sum();
        let front = g
            .panels
            .iter()
            .find(|p| p.id == format!("bodice-front-{side}"))
            .unwrap();
        let under = front
            .vertices
            .clone()
            .map(|v| x[v])
            .min_by(|p, q| p.distance(pw).total_cmp(&q.distance(pw)))
            .unwrap();
        let seg = under - pw;
        let mut near: BTreeMap<&str, (usize, f64)> = BTreeMap::new();
        for p in &g.panels {
            if p.id == id || p.id == front.id {
                continue;
            }
            for v in p.vertices.clone() {
                let s = ((x[v] - pw).dot(seg) / seg.length_squared()).clamp(0., 1.);
                let d = x[v].distance(pw + seg * s);
                if d < 0.01 {
                    let e = near.entry(p.id.as_str()).or_insert((0, f64::INFINITY));
                    e.0 += 1;
                    e.1 = e.1.min(d);
                }
            }
        }
        let near: Vec<String> = near
            .iter()
            .map(|(id, (n, d))| format!("{id} {n}v {:.1}mm", d * 1000.))
            .collect();
        println!(
            "why lapel-{side}: point {:.1}mm from its front's nearest vertex; between them: {}",
            seg.length() * 1000.,
            if near.is_empty() {
                "nothing".into()
            } else {
                near.join(", ")
            }
        );
    }
}

/// For the widest seam: where its widest stitch is, both sides' points, how far each is from
/// the avatar, and the pieces whose vertices lie within 2 cm of the gap's midpoint (what may
/// hold it open).
fn why_open(g: &CompiledGarment, c: &MeshCollider, x: &[DVec3]) {
    let Some(seam) = g
        .seams
        .iter()
        .filter(|s| !s.id.starts_with("tack:"))
        .max_by(|a, b| a.max_gap(x).total_cmp(&b.max_gap(x)))
    else {
        return;
    };
    let Some(probe) = seam
        .probes
        .iter()
        .max_by(|a, b| a.gap(x).length().total_cmp(&b.gap(x).length()))
    else {
        return;
    };
    let side = |positive: bool| {
        let (mut p, mut w) = (DVec3::ZERO, 0.);
        for (v, k) in &probe.terms {
            if (*k > 0.) == positive {
                p += x[*v] * k.abs();
                w += k.abs();
            }
        }
        p / w
    };
    let (a, b) = (side(true), side(false));
    let mid = (a + b) / 2.;
    let panel_of = |v: usize| {
        g.panels
            .iter()
            .find(|p| p.vertices.contains(&v))
            .map_or("?", |p| p.id.as_str())
    };
    let own: Vec<&str> = probe.terms.iter().map(|(v, _)| panel_of(*v)).collect();
    let mut near: BTreeMap<&str, (usize, f64)> = BTreeMap::new();
    for (v, q) in x.iter().enumerate() {
        let d = q.distance(mid);
        if d < 0.02 {
            let e = near.entry(panel_of(v)).or_insert((0, f64::INFINITY));
            e.0 += 1;
            e.1 = e.1.min(d);
        }
    }
    let near: Vec<String> = near
        .iter()
        .map(|(id, (n, d))| format!("{id} {n}v {:.1}mm", d * 1000.))
        .collect();
    println!(
        "why {}: gap {:.2}mm between {:?}; a=({:.4},{:.4},{:.4}) {:.1}mm off the body, b=({:.4},{:.4},{:.4}) {:.1}mm off; within 2 cm of the midpoint: {}",
        seam.id,
        a.distance(b) * 1000.,
        own,
        a.x,
        a.y,
        a.z,
        c.signed_distance(a) * 1000.,
        b.x,
        b.y,
        b.z,
        c.signed_distance(b) * 1000.,
        near.join(", ")
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let case = args.first().cloned().unwrap_or_else(|| {
        eprintln!(
            "usage: drape_divergence_probe trench-man|trench-woman|bomber|hoodie [--dump] [--seed N --amp A] [--seconds S]"
        );
        std::process::exit(2)
    });
    let flag = |name: &str| args.iter().position(|a| a == name);
    let value = |name: &str| flag(name).map(|i| args[i + 1].clone());
    let dump = flag("--dump").is_some();
    let seed: Option<u64> = value("--seed").map(|s| s.parse().unwrap());
    let amp: f64 = value("--amp").map_or(0., |s| s.parse().unwrap());

    let started = Instant::now();
    let (template, garment, avatar_surface, mut state, seconds) = match case.as_str() {
        "trench-man" | "trench-woman" => {
            let name = if case == "trench-man" {
                "Man · medium"
            } else {
                "Woman · medium"
            };
            let avatar = library_avatar(name);
            if dump {
                println!("hash avatar.vertices {:016x}", hash_v3(&avatar.0.vertices));
            }
            let t = build(&json!({"kind": "trench"}), &avatar);
            let g = Arc::new(t.compile().unwrap());
            let state = g.initial_state.clone();
            (t, g, avatar.0, state, 2.2)
        }
        _ if case == "bomber" || case == "hoodie" || case.contains(':') => {
            // `bench:ID` drapes a spec of the bench file, `json:SPEC` any spec, on the mannequin.
            let spec = match case.split_once(':') {
                Some(("bench", id)) => bench(id),
                Some(("json", text)) => serde_json::from_str(text).unwrap(),
                _ if case == "bomber" => bench("bomber-cropped-leather"),
                _ => bench("hoodie-raglan"),
            };
            let avatar = mannequin();
            if dump {
                println!("hash avatar.vertices {:016x}", hash_v3(&avatar.0.vertices));
            }
            let mut t = build(&spec, &avatar);
            // `--inactive PREFIX`: leave every seam whose id starts with PREFIX unsewn.
            if let Some(prefix) = value("--inactive") {
                let ids: Vec<String> = t
                    .seams
                    .iter()
                    .filter(|s| s.id.starts_with(&prefix))
                    .map(|s| s.id.clone())
                    .collect();
                t.inactive_seams.extend(ids);
            }
            let mut project = FittingProject::basic(GarmentKind::Tshirt, 2, mannequin_path());
            project.template = t.clone();
            let scene = project.compile().unwrap();
            let surface = scene.collider.surface.as_ref().clone();
            println!(
                "init {}",
                check_vbd_initialization(scene.garment.clone(), &surface, &scene.state)
                    .map_or_else(|e| format!("FAILED: {e}"), |_| "clear".into())
            );
            (t, scene.garment.clone(), surface, scene.state.clone(), 0.5)
        }
        other => panic!("unknown case {other}"),
    };
    let seconds: f64 = value("--seconds").map_or(seconds, |s| s.parse().unwrap());
    if dump {
        dump_template(&template);
        dump_compiled(&garment);
    }
    if let Some(seed) = seed {
        let mut noise = Noise(seed);
        for x in &mut state.x {
            *x += DVec3::new(noise.next(), noise.next(), noise.next()) * amp;
        }
        println!(
            "perturbed seed={seed} amp={amp:e} x0={:016x}",
            hash_v3(&state.x)
        );
    }
    let collider = MeshCollider::new(Arc::new(avatar_surface.clone()), 1.).unwrap();
    // `--ramp K`: the app's seam ramp (`sdf_arrange::SEAM_RAMP_STAGES`, stiffness 0.25, 0.60,
    // then 1.0 of the seams open wider than 5 cm, as `agent_headless::run_simulation` runs it for
    // a run of `seconds`), its stage times stretched K times. `--ramp-all` ramps those seams on a
    // lapel coat too, which `open_seam_mask` leaves out.
    let ramp: Option<f64> = value("--ramp").map(|s| s.parse().unwrap());
    let base: Vec<f64> = garment.seams.iter().map(|s| s.stiffness).collect();
    let mask: Vec<bool> = if flag("--ramp-all").is_some() {
        garment
            .seams
            .iter()
            .map(|s| {
                !s.id.starts_with("tack:")
                    && !s.id.ends_with("-roll")
                    && s.max_gap(&state.x) > sdf_arrange::SEAM_RAMP_GAP_THRESHOLD_M
            })
            .collect()
    } else {
        sdf_arrange::open_seam_mask(&garment, &state.x)
    };
    // `--ramp-budget S`: the run length the stage times are drawn from (default `seconds`).
    let budget: f64 = value("--ramp-budget").map_or(seconds, |s| s.parse().unwrap());
    let stage_of = |elapsed: f64| -> (usize, f64) {
        let k = ramp.unwrap_or(1.);
        let seconds = budget;
        let stages = sdf_arrange::SEAM_RAMP_STAGES;
        let t1 = stages[1].0.min((seconds * 0.25).max(0.05)) * k;
        let t2 = stages[2].0.min((seconds * 0.55).max(0.10)) * k;
        if elapsed >= t2 {
            (2, stages[2].1)
        } else if elapsed >= t1 {
            (1, stages[1].1)
        } else {
            (0, stages[0].1)
        }
    };
    let ramped = ramp.is_some() && mask.iter().any(|m| *m);
    let mut stage = if ramped { stage_of(0.).0 } else { 2 };
    let first = if ramped {
        Arc::new(sdf_arrange::scale_masked_garment_seams(
            &garment,
            &base,
            &mask,
            stage_of(0.).1,
        ))
    } else {
        garment.clone()
    };
    if ramp.is_some() {
        println!(
            "ramp: {} of {} seams ramped",
            mask.iter().filter(|m| **m).count(),
            mask.len()
        );
    }
    let mut solver = VbdSolver::new(first, Some(&avatar_surface), &state).unwrap();
    let settings = VbdSettings {
        dt: 1. / 120.,
        iterations: 24,
        friction: 0.3,
        ..Default::default()
    };
    let trace: Option<usize> = value("--trace").map(|s| s.parse().unwrap());
    if trace.is_some() {
        let mut gaps: Vec<(&str, f64)> = garment
            .seams
            .iter()
            .filter(|s| !s.id.starts_with("tack:"))
            .map(|s| (s.id.as_str(), s.max_gap(&state.x)))
            .collect();
        gaps.sort_by(|a, b| b.1.total_cmp(&a.1));
        let open: Vec<String> = gaps
            .iter()
            .filter(|(_, g)| *g > 0.02)
            .map(|(id, g)| format!("{id} {:.0}mm", g * 1000.))
            .collect();
        println!("start: seams over 2 cm open: {}", open.join(", "));
    }
    let mut step = 0usize;
    while state.time < seconds {
        solver.step(&mut state, &settings, None).unwrap();
        if stage < 2 {
            let (next, scale) = stage_of(state.time + 1e-9);
            if next > stage {
                stage = next;
                let g = if next == 2 {
                    garment.clone()
                } else {
                    Arc::new(sdf_arrange::scale_masked_garment_seams(
                        &garment, &base, &mask, scale,
                    ))
                };
                solver.set_garment(g).unwrap();
                println!("ramp: stage {next} (x{scale}) at t={:.3}s", state.time);
            }
        }
        step += 1;
        if dump && (step <= 4 || step.is_power_of_two() || step.is_multiple_of(60)) {
            dump_state(step, &garment, &state.x, &state.v);
        }
        if trace.is_some_and(|n| step.is_multiple_of(n)) {
            let mut gaps: Vec<(&str, f64)> = garment
                .seams
                .iter()
                .filter(|s| !s.id.starts_with("tack:"))
                .map(|s| (s.id.as_str(), s.max_gap(&state.x)))
                .collect();
            gaps.sort_by(|a, b| b.1.total_cmp(&a.1));
            let top: Vec<String> = gaps
                .iter()
                .take(3)
                .map(|(id, g)| format!("{id} {:.2}mm", g * 1000.))
                .collect();
            let lapels = if case.starts_with("trench") {
                let notch = v_notch_mouth_m(&garment, &state.x);
                // Speed of each piece of the lapel and collar region, rms and max, cm/s.
                let speeds: Vec<String> = ["lapel-right", "lapel-left", "collar-upper"]
                    .iter()
                    .filter_map(|id| garment.panels.iter().find(|p| p.id == *id))
                    .map(|p| {
                        let v = &state.v[p.vertices.clone()];
                        let rms = (v.iter().map(|q| q.length_squared()).sum::<f64>()
                            / v.len() as f64)
                            .sqrt();
                        let max = v.iter().map(|q| q.length()).fold(0f64, f64::max);
                        format!("{} v={:.1}/{:.1}", p.id, rms * 100., max * 100.)
                    })
                    .collect();
                format!(
                    " | notch=({:.1},{:.1})mm {} | {}",
                    notch[0] * 1000.,
                    notch[1] * 1000.,
                    lapel_state(&template, &garment, &collider, &state.x),
                    speeds.join(" ")
                )
            } else {
                String::new()
            };
            println!("trace t={:.3}s {}{lapels}", state.time, top.join(", "));
        }
    }
    if trace.is_some() {
        why_open(&garment, &collider, &state.x);
        if case.starts_with("trench") {
            why_lapels(&template, &garment, &state.x);
        }
    }
    assert!(state.x.iter().chain(&state.v).all(|q| q.is_finite()));
    if dump {
        dump_state(step, &garment, &state.x, &state.v);
    }

    let mut gaps: Vec<(&str, f64)> = garment
        .seams
        .iter()
        .filter(|s| !s.id.starts_with("tack:"))
        .map(|s| (s.id.as_str(), s.max_gap(&state.x)))
        .collect();
    gaps.sort_by(|a, b| b.1.total_cmp(&a.1));
    let widest: Vec<String> = gaps
        .iter()
        .take(4)
        .map(|(id, g)| format!("{id} {:.2}mm", g * 1000.))
        .collect();
    let rms =
        (state.v.iter().map(|v| v.length_squared()).sum::<f64>() / state.v.len() as f64).sqrt();
    let what = format!(
        "{case} seed={} amp={amp:e}",
        seed.map_or("-".into(), |s| s.to_string())
    );
    if case.starts_with("trench") {
        let notch = v_notch_mouth_m(&garment, &state.x);
        let drop = boundary_mean_y(&garment, &state.x, "collar-upper", &["roll-line"])
            - boundary_mean_y(
                &garment,
                &state.x,
                "collar-upper",
                &[
                    "free-right",
                    "free-back-right",
                    "free-back-left",
                    "free-left",
                ],
            );
        println!(
            "result {what}: notch=({:.1},{:.1})mm collar_drop={:.1}mm {} widest=[{}] rms={:.1}cm/s steps={step} wall={:.0}s",
            notch[0] * 1000.,
            notch[1] * 1000.,
            drop * 1000.,
            lapel_state(&template, &garment, &collider, &state.x),
            widest.join(", "),
            rms * 100.,
            started.elapsed().as_secs_f64()
        );
    } else {
        println!(
            "result {what}: widest=[{}] rms={:.1}cm/s steps={step} wall={:.0}s",
            widest.join(", "),
            rms * 100.,
            started.elapsed().as_secs_f64()
        );
    }
}
