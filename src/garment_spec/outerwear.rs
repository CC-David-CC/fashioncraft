//! GarmentSpec v3 outerwear: a jacket (bomber, hoodie, coat, blazer, trench coat, peacoat) and
//! a cape, plus the bands, hood, cuffs, pockets and zipper they share with the jumpsuit, and a
//! tailored jacket's lapels, single- or double-breasted front, upper collar, welt pockets and
//! belt.
//!
//! A jacket is a shell of two front halves and a full back, drafted at the shoulder line from
//! the avatar's girths with a jacket's ease and no waist shaping. Its sleeves are set in (the
//! dress's eased cap, wrapped round the arm) or raglan: the shell is cut along a straight line
//! from the neckline to the underarm and the sleeve takes the shoulder, both diagonal seams
//! exactly as long as each other. Ribbed bands (cuffs, hem, neck) are straight strips shorter
//! than the edge they are eased onto; a waistband or a stand collar is as long as its edge.
//! A hood is two side panels sewn to each half of the neckline and to each other along the
//! crown. A zipped front is sewn shut for draping and a zipper drawn along each half; an open
//! front is left unsewn. Patch and cargo pockets are stitched on through add_detail's engine.
//!
//! A tailored jacket or coat (`collar: lapel` with a `single_breasted` or `double_breasted`
//! front) extends both fronts past the centre line, the over front (the wearer's left) a layer
//! out, and ends each front above the top button along its roll line (from the break point
//! toward the stand's height beyond the neck point). The lapel is a piece of its own, drafted in
//! the roll line's coordinates, turned over onto the chest where it starts, and sewn to the
//! front along the roll line with a fold on the seam. An upper collar is sewn to the lapels'
//! and fronts' gorges and the back neckline, all drawn in straight lines so the seam's lengths
//! agree exactly; buttons and buttonholes are fastened by tacks below the break point. Welt
//! pockets are narrow welts stitched on the lower fronts along internal lines, and a belt starts
//! in three pieces on a ring round the coat at the waist (inside the arms), sewn together at
//! the sides, closed at the front and held by five belt loops on the back and the fronts.
//!
//! A cape is a jacket shell without sleeves or armholes whose shoulder line runs on down the
//! arm to the hem: front and back are sewn along it, the front left open.
//!
//! The construction follows the blueprint in `docs/garment-archetypes-blueprint.md`, which
//! adapts block proportions from FreeSewing and GarmentCode (both MIT; see
//! `THIRD_PARTY_NOTICES.md`). Pieces start flat in front of and behind the body (from the
//! avatar's vertices when given), sleeves and cuffs wrapped round the arms or, for raglan
//! sleeves, flat beside them.
use super::{
    BACK_Z, Block, Body, Collar, Cuffs, Draft, DraftTrim, FRONT_Z, FrontOpening, GarmentSpec,
    HemBand, Kind, LAYER_GAP, LapelStyle, Length, Neckline, Piece, Pocket, Pockets, Seg,
    SleeveStyle, Straps, WRIST_GAP, add_sleeves, curved, lengthen_top, mirror_path, seg, style,
    symmetric, top_right,
};
use crate::garment::{
    domain::InternalLine,
    template::{FASTEN_PREFIX, LineFold, PanelWrap, Placement, SeamFold},
    trims::TrimKind,
};
use glam::{DVec2, DVec3};

/// Ribbed bands: how much shorter than their edge, and how deep (on a 1.75 m body). A rib
/// cuff is stretched to its sleeve's hem rather than gathering it: at 0.85 a jersey hoodie's
/// cuffs were stretched 17.8 %, past jersey's 16 % limit, and kept the drape moving past 8 s.
const RIB_CUFF: (f64, f64) = (0.90, 0.055);
const RIB_HEM: (f64, f64) = (0.90, 0.055);
const RIB_NECK: (f64, f64) = (0.92, 0.028);
/// A stand collar and a jacket's waistband: as long as their edge.
const STAND: (f64, f64) = (1.0, 0.036);
const WAISTBAND: (f64, f64) = (1.0, 0.040);
/// How far a band starts from its edge, metres.
pub(super) const BAND_GAP: f64 = 0.01;
/// How far out from its host's surface a neckline's band over set-in sleeves starts, metres: a
/// layer out ([`LAYER_GAP`]), as a piece sewn on over it, concentric with its host's wrap (a
/// raglan's band, sewn to its sleeves' tops and not across a shoulder seam, keeps its host's
/// surface: started out, a raglan jumpsuit's held a raglan seam 25 mm open on one seeded start
/// of seventeen, none in its host's surface). Started in its
/// host's own surface over the host's top edge, a band's ends lay over the shoulder line, where
/// the front's and the back's shoulder edges (36 to 40 cm apart as they start) meet as they
/// swing over the shoulder, and a band corner could be caught between them (see
/// [`NECK_BAND_JOIN`]).
const NECK_BAND_OUT: f64 = LAYER_GAP;
/// How far past each shoulder a neck band's back piece runs onto the fronts' neckline, metres:
/// its joins to the front pieces (`collar-front-right-plus`, `collar-back-minus`) lie on the
/// fronts, not at the neck point. Cut to end at the shoulder seams, the three band pieces' four
/// corners met the front's and the back's at the neck point, where a shoulder seam closes from
/// 36 to 40 cm apart within two or three steps; which corner ended on which side turned on
/// differences far below the solver's error (a seeded 1e-9 m on the starting positions, or the
/// last binary digit of a platform's sine), and a band corner caught between the shoulder
/// edges held the seam open: the leather bomber's right shoulder 12.4 mm after 0.5 s
/// unperturbed, and 4 of 8 seeded starts over 10 mm (up to 26.9 mm); a stand-collar jacket's
/// 2 of 8 (up to 53.3 mm). A real band is seldom joined at the shoulder either: a bomber's rib
/// is one piece round to the zip. Joined here and started [`NECK_BAND_OUT`] out, 1 start of
/// 17 is still over 10 mm on each of those two (`neck_bands_under_all_seeded_perturbations`).
const NECK_BAND_JOIN: f64 = 0.03;
/// How far a long raglan sleeve's hem hangs below the sides of its tapered wrap, metres (on a
/// 1.75 m body).
const RAGLAN_HEM_HANG: f64 = 0.03;
/// Round a long set-in sleeve's woven cuff (the garment's own fabric) at the least, metres on a
/// 1.75 m body. On the release bench the leather bomber passed at 25 cm; at 23 cm its cuffs were
/// strained 11 %, and at 27 and 29 cm its stand collar 8.4 to 8.6 % (leather's limit is 8 %).
const WOVEN_CUFF_ROUND: f64 = 0.25;
/// A long raglan sleeve's hem round, at the least, as a fraction of its width (see
/// `raglan_sleeves`).
const RAGLAN_LONG_HEM: f64 = 0.70;
/// How far beside the avatar a piece starts, metres.
const CLEARANCE: f64 = 0.03;
/// How far down from the neckline an open cape's fronts are fastened to each other. Open to
/// the neck, a cape started clear of the arms slid back off the shoulders to the floor.
const CLASP: f64 = 0.03;
/// How far beside the torso's sides (the shoulder joints) a wrapped shell's sides start.
const SIDE_CLEARANCE: f64 = 0.02;
/// How much longer than a wrapped piece's half width the quarter of its wrap is: its side
/// stops short of the wrap's side, so a front and a back never start overlapping there.
const WRAP_SPARE: f64 = 0.02;

/// The fields of a v3 spec, defaults resolved and reserved values refused.
pub(super) struct Options {
    pub sleeve_style: SleeveStyle,
    pub collar: Collar,
    pub cuffs: Cuffs,
    pub hem_band: HemBand,
    pub opening: FrontOpening,
    pub pockets: Pockets,
    /// Cut from a knit (jersey, stretch): only a knit's rib cuff is gathered smaller than
    /// the sleeve's hem.
    pub knit: bool,
}

impl Options {
    fn of(spec: &GarmentSpec) -> Result<Self, String> {
        let reserved = |what: &str| {
            Err(format!(
                "{what} is reserved and not built yet: it needs its own geometry and seam \
                 tests. Leave it out, or choose a value the tool lists"
            ))
        };
        let jacket = spec.kind == Kind::Jacket;
        let sleeve_style = spec.sleeve_style.unwrap_or_default();
        if matches!(sleeve_style, SleeveStyle::TwoPiece | SleeveStyle::Kimono) {
            return reserved("sleeve_style two_piece or kimono");
        }
        let collar = spec.collar.unwrap_or_default();
        if collar == Collar::Lapel && !jacket {
            return reserved(&format!("collar lapel on a {}", spec.kind.word()));
        }
        if matches!(
            collar,
            Collar::ShirtCollar | Collar::PoloRib | Collar::Lapel
        ) && sleeve_style == SleeveStyle::Raglan
        {
            return Err(
                "A shirt or polo collar is sewn to a neckline between set-in sleeves: leave \
                 sleeve_style raglan out (or choose band_rib, stand or hood)"
                    .into(),
            );
        }
        let cuffs = spec.cuffs.unwrap_or_default();
        if cuffs == Cuffs::ShirtCuff {
            return reserved("cuffs shirt_cuff");
        }
        let opening = spec.front_opening.unwrap_or(if spec.kind == Kind::Cape {
            FrontOpening::Open
        } else {
            FrontOpening::Closed
        });
        let tailored = matches!(
            opening,
            FrontOpening::SingleBreasted | FrontOpening::DoubleBreasted
        );
        if opening == FrontOpening::Placket || (tailored && !jacket) {
            return Err(format!(
                "A {}'s front is closed, zip or open; a placket and a front buttoned to the \
                 hem (single_breasted) are built on polos and shirts (kind polo or shirt), and \
                 single_breasted and double_breasted fronts with lapels on jackets and coats",
                spec.kind.word()
            ));
        }
        if collar == Collar::Lapel && !tailored {
            return reserved(&format!(
                "collar lapel on a {} front (lapels roll back from a buttoned front: give \
                 front_opening single_breasted or double_breasted)",
                match opening {
                    FrontOpening::Zip => "zipped",
                    FrontOpening::Open => "open",
                    _ => "closed",
                }
            ));
        }
        if tailored && collar != Collar::Lapel {
            return reserved(
                "a buttoned jacket front without lapels (single_breasted and double_breasted \
                 fronts are built with collar lapel)",
            );
        }
        if tailored && spec.hem_band.is_some_and(|h| h != HemBand::None) {
            return Err(
                "A tailored (single or double breasted) front ends in a plain hem: leave \
                 hem_band out (belt: true belts the coat at the waist)"
                    .into(),
            );
        }
        let pockets = spec.pockets.unwrap_or_default();
        if pockets == Pockets::Welt && !jacket {
            return reserved(&format!("pockets welt on a {}", spec.kind.word()));
        }
        Ok(Self {
            sleeve_style,
            collar,
            cuffs,
            hem_band: spec.hem_band.unwrap_or_default(),
            opening,
            pockets,
            knit: spec
                .fabric
                .as_deref()
                .and_then(|f| super::preset_named(f).ok())
                .is_some_and(|p| matches!(p.id, "jersey" | "stretch")),
        })
    }
}

/// Drafts a v3 kind into `d`.
pub(super) fn draft(
    d: &mut Draft,
    spec: &GarmentSpec,
    body: &Body,
    vertices: Option<&[DVec3]>,
) -> Result<(), String> {
    let o = Options::of(spec)?;
    if spec.closure != super::Closure::None {
        return Err(format!(
            "A {} closes with front_opening (closed, zip or open), not closure",
            spec.kind.word()
        ));
    }
    if !spec.style_cuts.is_empty() {
        return Err(
            "style_cuts are drawn on dresses, tops, skirts and bodysuits for now: leave them out \
             of a jacket, trousers, jumpsuit or cape"
                .into(),
        );
    }
    if spec.slit.is_some() || spec.skirt != super::Skirt::Plain {
        return Err(format!(
            "A {} has no skirt or slit: leave skirt and slit out",
            spec.kind.word()
        ));
    }
    let mut ignored: Vec<&str> = Vec::new();
    if spec.bodice.is_some() || spec.ruching.is_some() {
        ignored.push("bodice");
    }
    if spec.leg_cut.is_some() {
        ignored.push("leg_cut");
    }
    if spec.silhouette != super::Silhouette::default() {
        ignored.push("silhouette");
    }
    if !ignored.is_empty() {
        d.notes.push(format!(
            "{} {} not used by a {}: left out",
            ignored.join(", "),
            if ignored.len() == 1 { "is" } else { "are" },
            spec.kind.word()
        ));
    }
    match spec.kind {
        Kind::Jacket => jacket(d, spec, body, vertices, &o),
        Kind::Cape => cape(d, spec, body, vertices, &o),
        Kind::Trousers => super::lower::trousers(d, spec, body, vertices, &o),
        Kind::Jumpsuit => super::lower::jumpsuit(d, spec, body, vertices, &o),
        _ => unreachable!("only v3 kinds are drafted here"),
    }
}

/// The reach of the avatar in front (max z) and behind (min z) between heights `lo` and `hi`
/// within `x_half` of the centre, from its vertices.
pub(super) fn reach(vertices: Option<&[DVec3]>, lo: f64, hi: f64, x_half: f64) -> Option<[f64; 2]> {
    let v = vertices?;
    let [f, b] = v
        .iter()
        .filter(|p| p.y >= lo && p.y <= hi && p.x.abs() <= x_half)
        .fold([f64::NEG_INFINITY, f64::INFINITY], |[f, b], p| {
            [f.max(p.z), b.min(p.z)]
        });
    (f.is_finite() && b.is_finite()).then_some([f, b])
}

/// Where flat front and back pieces spanning heights `lo` to `hi` and `x_half` across start:
/// clear of the avatar's vertices by [`CLEARANCE`], or the dress's planes without them.
pub(super) fn planes(vertices: Option<&[DVec3]>, lo: f64, hi: f64, x_half: f64) -> (f64, f64) {
    match reach(vertices, lo, hi, x_half) {
        Some([f, b]) => (f + CLEARANCE, b - CLEARANCE),
        None => (FRONT_Z, BACK_Z),
    }
}

/// How a jacket's (or jumpsuit's) shell starts wrapped half round the torso: front and back
/// each bent on a half elliptical cylinder about the centre line (as draft_garment's skirts
/// start), the sides meeting beside the torso at `zc`.
///
/// Flat in front of and behind the body, a shell's side seams start out in line with the
/// arms: the mannequin's upper arms slant out from the shoulders, so the underarm corners
/// (at the chest's width, a few centimetres under the armpit) lie over the arm, and front and
/// back closed through it and snagged there (the side, armhole and sleeve seams of the
/// bomber and the jumpsuit stayed 4 to 9 cm open). Wrapped, the corners start beside the torso
/// under the armpit and close in the gap between it and the arm.
#[derive(Clone, Debug)]
pub(super) struct TorsoWrap {
    /// Where the sides meet (z).
    pub zc: f64,
    /// Half the wrap's width: the torso's half width (to the shoulder joints) and a clearance.
    pub a: f64,
    /// The least depth of the front's and the back's wraps from `zc`: the torso's reach and a
    /// clearance.
    pub depth: [f64; 2],
    /// The avatar's vertices near the torso, which a wrapped piece starts clear of.
    near: Vec<DVec3>,
}

/// The wrap of a shell between heights `lo` and `hi`, from the avatar's vertices (its torso
/// within the shoulder joints) or the body's measured reach.
pub(super) fn torso_wrap(body: &Body, vertices: Option<&[DVec3]>, lo: f64, hi: f64) -> TorsoWrap {
    let side = body.arms[0][0].x.abs().min(body.arms[1][0].x.abs());
    let [f, b] = reach(vertices, lo, hi, side)
        .or_else(|| body.z_extent(lo, hi))
        .map_or(body.torso_z, |[f, b]| {
            [f.max(body.torso_z[0]), b.min(body.torso_z[1])]
        });
    let (f, b) = if f.is_finite() && b.is_finite() && f > b {
        (f, b)
    } else {
        (FRONT_Z - 0.2, BACK_Z + 0.1)
    };
    let zc = (f + b) / 2.;
    let a = side + SIDE_CLEARANCE;
    TorsoWrap {
        zc,
        a,
        depth: [f - zc + CLEARANCE, zc - b + CLEARANCE],
        near: vertices
            .unwrap_or_default()
            .iter()
            .filter(|p| p.x.abs() < a + 0.1)
            .copied()
            .collect(),
    }
}

/// A quarter of the ellipse of half width `a` and depth `b`, by its arc length.
fn quarter(a: f64, b: f64) -> f64 {
    let n = 256;
    let h = std::f64::consts::FRAC_PI_2 / f64::from(n);
    (0..n)
        .map(|i| {
            let t = (f64::from(i) + 0.5) * h;
            (a * a * t.cos().powi(2) + b * b * t.sin().powi(2)).sqrt() * h
        })
        .sum()
}

/// Whether `p` lies inside the closed polygon `ring`.
fn inside(ring: &[DVec2], p: DVec2) -> bool {
    let n = ring.len();
    (0..n)
        .filter(|&i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        })
        .count()
        % 2
        == 1
}

impl TorsoWrap {
    /// The wrap of a piece (front or back) whose centre line is its frame's x = 0, placed at
    /// `origin` (its z left to the wrap), and the z of its centre line: as deep as the torso
    /// needs, deeper where its quarter would be shorter than the piece's half width, and deeper
    /// still until the piece starts [`SIDE_CLEARANCE`] clear of the avatar's vertices (the
    /// backs of the arms' roots stand behind the torso's sides).
    fn of(&self, front: bool, outline: &[Seg], origin: DVec3) -> (PanelWrap, f64) {
        let sign = if front { 1. } else { -1. };
        let wrap = |b: f64| PanelWrap {
            axis_x_m: 0.,
            radius_m: sign * b,
            max_angle_degrees: 90.,
            half_width_m: Some(self.a),
            taper_per_m: None,
        };
        // The piece's outline and a grid over its inside, in its frame.
        let ring = style::ring(outline);
        let (lo, hi) = ring.iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(l, h), p| (l.min(*p), h.max(*p)),
        );
        let step = 0.02;
        let (nx, ny) = (
            ((hi.x - lo.x) / step).ceil() as usize,
            ((hi.y - lo.y) / step).ceil() as usize,
        );
        let mut samples = ring.clone();
        for i in 0..=nx {
            for j in 0..=ny {
                let p = lo + DVec2::new(i as f64 * step, j as f64 * step);
                if inside(&ring, p) {
                    samples.push(p);
                }
            }
        }
        let near: Vec<DVec3> = self
            .near
            .iter()
            .filter(|v| v.y > origin.y - hi.y - 0.05 && v.y < origin.y - lo.y + 0.05)
            .copied()
            .collect();
        let clear = |b: f64| {
            let w = wrap(b);
            let z = self.zc + sign * b;
            samples.iter().all(|p| {
                let q = w.bend(DVec3::new(p.x, -p.y, 0.));
                let world = DVec3::new(origin.x + q.x, origin.y + q.y, z + q.z);
                near.iter()
                    .all(|v| v.distance_squared(world) >= SIDE_CLEARANCE * SIDE_CLEARANCE)
            })
        };
        let half = half_width(outline);
        let mut b = self.depth[usize::from(!front)];
        while b < 1. && (quarter(self.a, b) < half + WRAP_SPARE || !clear(b)) {
            b += 0.005;
        }
        (wrap(b), self.zc + sign * b)
    }
}

/// How far a piece's outline reaches either side of its frame's x = 0.
fn half_width(outline: &[Seg]) -> f64 {
    outline
        .iter()
        .flat_map(|s| std::iter::once(s.at).chain(s.bend.into_iter().flatten()))
        .map(|p| p.x.abs())
        .fold(0., f64::max)
}

/// A point of a flat piece in the world: its frame's x right, y down from its origin.
pub(super) fn world(piece: &Piece, p: DVec2) -> DVec2 {
    DVec2::new(piece.origin.x + p.x, piece.origin.y - p.y)
}

/// Start and end of a flat piece's segment `edge`, in the world (x, y).
fn ends(d: &Draft, piece: &str, edge: &str) -> (DVec2, DVec2) {
    let p = d.piece(piece);
    let i = p
        .outline
        .iter()
        .position(|s| s.name == edge)
        .unwrap_or_else(|| panic!("{piece} has no {edge}"));
    let next = p.outline[(i + 1) % p.outline.len()].at;
    (world(p, p.outline[i].at), world(p, next))
}

/// Start and end of a chain of flat segments as traversed (a reversed one end first).
fn chain_ends(d: &Draft, chain: &[(String, String)]) -> (DVec2, DVec2) {
    let oriented = |(piece, edge): &(String, String)| {
        let (a, b) = ends(d, piece, edge);
        if d.reversed.contains(&(piece.clone(), edge.clone())) {
            (b, a)
        } else {
            (a, b)
        }
    };
    let first = oriented(&chain[0]);
    let last = oriented(&chain[chain.len() - 1]);
    (first.0, last.1)
}

/// Whether chain `b` runs against chain `a`, both flat, judged by where their ends lie.
fn opposite(d: &Draft, a: &[(String, String)], b: &[(String, String)]) -> bool {
    let (a0, a1) = chain_ends(d, a);
    let (b0, b1) = chain_ends(d, b);
    a0.distance(b1) + a1.distance(b0) < a0.distance(b0) + a1.distance(b1)
}

fn r(piece: &str, edge: &str) -> (String, String) {
    (piece.to_owned(), edge.to_owned())
}

/// Sews two flat chains, the direction worked out from where they lie.
pub(super) fn sew_flat(
    d: &mut Draft,
    id: &str,
    a: Vec<(String, String)>,
    b: Vec<(String, String)>,
    ease: bool,
) {
    if a.is_empty() || b.is_empty() {
        return;
    }
    let reverse = opposite(d, &a, &b);
    d.sew(id, a, b, reverse, ease);
}

/// Sews segment `edge` of two flat pieces to each other.
pub(super) fn sew_pair(d: &mut Draft, id: &str, a: &str, b: &str, edge_a: &str, edge_b: &str) {
    sew_flat(d, id, vec![r(a, edge_a)], vec![r(b, edge_b)], false);
}

/// Length of a chain of segments, metres along their curves.
pub(super) fn chain_length(d: &Draft, chain: &[(String, String)]) -> f64 {
    chain
        .iter()
        .map(|(piece, edge)| {
            let p = d.piece(piece);
            let i = p
                .outline
                .iter()
                .position(|s| &s.name == edge)
                .expect("the chain's segments exist");
            style::seg_length(&p.outline, i)
        })
        .sum()
}

/// The highest point of a piece's outline, as its frame's y (smallest).
pub(super) fn top_of(piece: &Piece) -> f64 {
    piece
        .outline
        .iter()
        .flat_map(|s| std::iter::once(s.at).chain(s.bend.into_iter().flatten()))
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min)
}

/// A straight band from x `xa` to `xb` (xa < xb), its top at `y0` and `depth` deep. Its edge
/// along the host is `attach` (the top, or the bottom when `below` is false), the other
/// `free`, its ends `end_a` (at xa) and `end_b` (at xb).
pub(super) fn band(
    xa: f64,
    xb: f64,
    y0: f64,
    depth: f64,
    attach_top: bool,
    ends: [&str; 2],
) -> Vec<Seg> {
    let (top, bottom) = if attach_top {
        ("attach", "free")
    } else {
        ("free", "attach")
    };
    vec![
        seg(xa, y0, top),
        seg(xb, y0, ends[1]),
        seg(xb, y0 + depth, bottom),
        seg(xa, y0 + depth, ends[0]),
    ]
}

/// One band of a band set: its piece id, its host chain (in the order the band runs along
/// it), and where its two ends are (`centre`, `plus`, `minus`).
struct BandSpec {
    id: String,
    host: Vec<(String, String)>,
    /// The piece whose frame and plane the band starts in.
    plane_of: String,
    ends: [&'static str; 2],
}

/// Sews a set of bands, one per host chain, each `ratio` times its host's length and `depth`
/// deep: below its host (a hem) or above it (a neckline), centred along it, each started `out`
/// metres out from its host's surface. Adjacent ends (the same name in two bands) are sewn to
/// each other; `centre` ends only when `close`.
#[allow(clippy::too_many_arguments)]
fn band_set(
    d: &mut Draft,
    bands: Vec<BandSpec>,
    (ratio, depth): (f64, f64),
    below: bool,
    out: f64,
    close: bool,
    what: &str,
) {
    let s_depth = depth;
    for b in &bands {
        let host_len = chain_length(d, &b.host);
        let len = ratio * host_len;
        let host = d.piece(&b.plane_of).clone();
        // The flat part of the host chain (a raglan sleeve's top is placed apart): its x span
        // in the host's frame, and which way it runs.
        let flat: Vec<(String, String)> = b
            .host
            .iter()
            .filter(|(piece, _)| !d.sleeves.iter().any(|(id, ..)| id == piece))
            .cloned()
            .collect();
        let xs: Vec<f64> = flat
            .iter()
            .flat_map(|(piece, edge)| {
                let (a, z) = ends(d, piece, edge);
                [a.x - host.origin.x, z.x - host.origin.x]
            })
            .collect();
        let (lo, hi) = xs
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| {
                (l.min(*x), h.max(*x))
            });
        // Centred on the chain, except a band ending at the centre front, which starts there
        // (two such bands side by side would overlap at the centre).
        let (xa, xb) = if b.ends[0] == "centre" {
            (lo.max(0.) + 0.002, lo.max(0.) + 0.002 + len)
        } else if b.ends[1] == "centre" {
            (hi.min(0.) - 0.002 - len, hi.min(0.) - 0.002)
        } else {
            let mid = (lo + hi) / 2.;
            (mid - len / 2., mid + len / 2.)
        };
        let y0 = if below {
            // Under the lowest point of its host chain.
            let bottom = flat
                .iter()
                .flat_map(|(piece, edge)| {
                    let (a, z) = ends(d, piece, edge);
                    [host.origin.y - a.y, host.origin.y - z.y]
                })
                .fold(f64::NEG_INFINITY, f64::max);
            bottom + BAND_GAP
        } else {
            top_of(&host) - BAND_GAP - s_depth
        };
        let names = b.ends.map(|e| match e {
            "centre" => "end-centre",
            "plus" => "end-plus",
            _ => "end-minus",
        });
        let piece = Piece {
            layer: host.layer,
            ..Piece::new(
                &b.id,
                &format!(
                    "{what} {}",
                    b.id.split('-')
                        .skip_while(|w| !matches!(*w, "front" | "back"))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
                band(xa, xb, y0, s_depth, below, names),
                host.origin,
            )
        };
        d.pieces.push(piece);
        // In its host's frame, so bent round the body as its host starts, `out` further out
        // and concentric with it (see `NECK_BAND_OUT`).
        if let Some(mut wrap) = d
            .wraps
            .iter()
            .find(|(id, _)| *id == b.plane_of)
            .map(|w| w.1)
        {
            if out > 0. {
                let dz = wrap.radius_m.signum() * out;
                wrap.radius_m += dz;
                wrap.half_width_m = wrap.half_width_m.map(|a| a + out);
                if let Some(p) = d.pieces.iter_mut().find(|p| p.id == b.id) {
                    p.origin.z += dz;
                }
            }
            d.wraps.push((b.id.clone(), wrap));
        }
        let ease = (ratio - 1.).abs() > 1e-12 || bent(d, &b.host);
        let attach = vec![r(&b.id, "attach")];
        let reverse = opposite(d, &flat, &attach);
        d.sew(
            &format!("{}-attach", b.id),
            b.host.clone(),
            attach,
            reverse,
            ease,
        );
    }
    // Ends: the same name on two bands meets.
    for end in ["plus", "minus", "centre"] {
        if end == "centre" && !close {
            continue;
        }
        let with: Vec<&BandSpec> = bands.iter().filter(|b| b.ends.contains(&end)).collect();
        if let [x, y] = with[..] {
            let edge = format!("end-{end}");
            sew_pair(d, &format!("{}-{end}", x.id), &x.id, &y.id, &edge, &edge);
        }
    }
}

/// Splits the neckline segment of `piece` that meets its shoulder at the neck point, `j` metres
/// along the neckline from the neck point (its arc length sampled; a curve is split with no
/// change of shape), and
/// names the part at the neck point `neck-join-{side}`: the stretch of the front's neckline a
/// neck band's back piece is sewn to. Returns that part and whether it runs toward the neck
/// point; nothing when the neckline is too short or not drafted from the shoulder.
fn split_neck_join(
    d: &mut Draft,
    piece: &str,
    side: &str,
    j: f64,
) -> Option<((String, String), bool)> {
    let shoulder = format!("shoulder-{side}");
    let join = format!("neck-join-{side}");
    let p = d.pieces.iter_mut().find(|p| p.id == piece)?;
    let o = &mut p.outline;
    let n = o.len();
    let is = o.iter().position(|s| s.name == shoulder)?;
    let (prev, next) = ((is + n - 1) % n, (is + 1) % n);
    // The neck point is where the shoulder meets the neckline: the end of the segment before
    // the shoulder, or the start of the one after it.
    let (i, at_end) = if o[prev].name.starts_with("neck") {
        (prev, true)
    } else if o[next].name.starts_with("neck") {
        (next, false)
    } else {
        return None;
    };
    let (p0, p3) = (o[i].at, o[(i + 1) % n].at);
    let (p1, p2) = o[i]
        .bend
        .map_or((p0.lerp(p3, 1. / 3.), p0.lerp(p3, 2. / 3.)), |[a, b]| {
            (a, b)
        });
    let m = 400;
    let pts: Vec<DVec2> = (0..=m)
        .map(|k| style::cubic(p0, p1, p2, p3, k as f64 / m as f64))
        .collect();
    let total: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if total < 2. * j {
        return None;
    }
    let target = if at_end { total - j } else { j };
    let mut walked = 0.;
    let mut u = 0.5;
    for (k, w) in pts.windows(2).enumerate() {
        let step = w[0].distance(w[1]);
        if walked + step >= target {
            u = (k as f64 + ((target - walked) / step).clamp(0., 1.)) / m as f64;
            break;
        }
        walked += step;
    }
    let (p01, p12, p23) = (p0.lerp(p1, u), p1.lerp(p2, u), p2.lerp(p3, u));
    let (p012, p123) = (p01.lerp(p12, u), p12.lerp(p23, u));
    let t = p012.lerp(p123, u);
    let curved = o[i].bend.is_some();
    let name = o[i].name.clone();
    let (first, second) = if at_end {
        (name, join.clone())
    } else {
        (join.clone(), name)
    };
    o[i].name = first;
    o[i].bend = curved.then_some([p01, p012]);
    o.insert(
        i + 1,
        Seg {
            at: t,
            name: second,
            bend: curved.then_some([p123, p23]),
        },
    );
    Some(((piece.to_owned(), join), at_end))
}

/// Whether any segment of a chain is curved.
fn bent(d: &Draft, chain: &[(String, String)]) -> bool {
    chain.iter().any(|(piece, edge)| {
        d.piece(piece)
            .outline
            .iter()
            .any(|s| &s.name == edge && s.bend.is_some())
    })
}

/// The segments of a piece whose names start with `prefix`, in outline order.
fn named(d: &Draft, piece: &str, prefix: &str) -> Vec<(String, String)> {
    d.piece(piece)
        .outline
        .iter()
        .filter(|s| s.name.starts_with(prefix))
        .map(|s| r(piece, &s.name))
        .collect()
}

/// What the shell's raglan cut moved to the sleeve: the neck lengths and the diagonal
/// seam's length, front and back.
#[derive(Clone, Copy, Debug)]
pub(super) struct Raglan {
    pub nf: f64,
    pub nb: f64,
    pub f: f64,
    pub k: f64,
}

/// Cuts a shell's right half for a raglan sleeve: the neckline is split at `frac` of its
/// length from the centre, and from there a straight `raglan-right` runs to the underarm,
/// replacing the shoulder and the armhole. Returns the neck length moved to the sleeve and
/// the diagonal's length.
fn raglan_cut(right: &mut Vec<Seg>, frac: f64) -> Result<(f64, f64), String> {
    let neck = right
        .iter()
        .position(|s| s.name == "neck-right")
        .ok_or("a raglan needs a neckline")?;
    let side = right
        .iter()
        .position(|s| s.name == "side-right")
        .ok_or("a raglan needs a side seam")?;
    if side != neck + 3 {
        return Err("a raglan is cut from a neckline, a shoulder and an armhole".into());
    }
    let p0 = right[neck].at;
    let p3 = right[neck + 1].at;
    let u_point = right[side].at;
    let (t, removed, first_bend) = match right[neck].bend {
        Some([p1, p2]) => {
            // The parameter at `frac` of the curve's length, by sampling.
            let n = 200;
            let pts: Vec<DVec2> = (0..=n)
                .map(|k| style::cubic(p0, p1, p2, p3, k as f64 / n as f64))
                .collect();
            let total: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
            let mut walked = 0.;
            let mut u = 1.;
            for (k, w) in pts.windows(2).enumerate() {
                let step = w[0].distance(w[1]);
                if walked + step >= frac * total {
                    u = (k as f64 + ((frac * total - walked) / step).clamp(0., 1.)) / n as f64;
                    break;
                }
                walked += step;
            }
            let (p01, p12, p23) = (p0.lerp(p1, u), p1.lerp(p2, u), p2.lerp(p3, u));
            let (p012, p123) = (p01.lerp(p12, u), p12.lerp(p23, u));
            let t = p012.lerp(p123, u);
            let rest: f64 = (0..=n)
                .map(|k| style::cubic(t, p123, p23, p3, k as f64 / n as f64))
                .collect::<Vec<_>>()
                .windows(2)
                .map(|w| w[0].distance(w[1]))
                .sum();
            (t, rest, Some([p01, p012]))
        }
        None => {
            let t = p0.lerp(p3, frac);
            (t, t.distance(p3), None)
        }
    };
    right[neck].bend = first_bend;
    right.splice(neck + 1..side, [seg(t.x, t.y, "raglan-right")]);
    Ok((removed, t.distance(u_point)))
}

/// The jacket's (or jumpsuit's) shell options.
pub(super) struct ShellSpec<'a> {
    /// The spec the neckline and shoulders are drawn from (top_right's).
    pub top: &'a GarmentSpec,
    /// Where the hem (or a band, or the trousers) attaches, below the shoulder line.
    pub e: f64,
    /// Half the hem's width.
    pub hem_x: f64,
    pub raglan: bool,
    /// Front and back planes, where the shell starts flat (a cape).
    pub z: (f64, f64),
    /// The shell starts wrapped round the torso instead (a jacket's, a jumpsuit's).
    pub wrap: Option<TorsoWrap>,
    /// How far a bodice is lengthened above its side seam.
    pub lengthen: f64,
    /// The pieces' frame origin height in the world (the shoulder line).
    pub origin_y: f64,
    /// The shoulder line runs on down the side to the hem (a cape): the side seam is sewn and
    /// there is no armhole.
    pub cape: bool,
}

/// The shell: two front halves (`bodice-front-right`, `bodice-front-left`, sewn together at
/// `front-center` unless the front is open) and a full back, sewn at the shoulders (unless
/// raglan) and the sides.
pub(super) fn shell(
    d: &mut Draft,
    b: &Block,
    sh: &ShellSpec,
    opening: FrontOpening,
) -> Result<Option<Raglan>, String> {
    let mut rag = [(0., 0.); 2];
    for front in [true, false] {
        let (mut right, under) = top_right(sh.top, b, front)?;
        if sh.cape {
            // The shoulder runs on to the hem: no armhole.
            right.retain(|s| s.name != "armhole-right");
            right.push(seg(under.x, under.y, "side-right"));
        } else {
            right.push(seg(under.x, under.y, "side-right"));
        }
        right.push(seg(sh.hem_x, sh.e, "hem-right"));
        lengthen_top(&mut right, sh.lengthen);
        if sh.raglan {
            rag[usize::from(!front)] = raglan_cut(&mut right, if front { 0.8 } else { 0.7 })?;
        }
        let origin = |x: f64, z: f64| DVec3::new(x, sh.origin_y, z);
        // Flat at its plane, or wrapped round the torso from its centre line: both fronts
        // as deep as the one that needs it most.
        let wrapped = |outline: &[Seg], x: f64| {
            sh.wrap
                .as_ref()
                .map(|w| w.of(front, outline, origin(x, 0.)))
        };
        if front {
            let mut outline = right;
            outline.push(seg(0., sh.e, "front-center"));
            if sh.cape && opening == FrontOpening::Open {
                // An open cape is fastened at the throat (a clasp): the top of its front edges.
                let top = outline[0].at.y;
                outline.push(seg(0., top + CLASP, "front-clasp"));
            }
            let start = outline[0].at;
            let left = mirror_path(&outline, start);
            let z = match (wrapped(&outline, 0.005), wrapped(&left, -0.005)) {
                (Some(r), Some(l)) => {
                    let (wrap, z) = if r.1 >= l.1 { r } else { l };
                    d.wraps.push(("bodice-front-right".into(), wrap));
                    d.wraps.push(("bodice-front-left".into(), wrap));
                    z
                }
                _ => sh.z.0,
            };
            d.pieces.push(Piece::new(
                "bodice-front-right",
                "front right",
                outline,
                origin(0.005, z),
            ));
            d.pieces.push(Piece::new(
                "bodice-front-left",
                "front left",
                left,
                origin(-0.005, z),
            ));
        } else {
            let outline = symmetric(right, DVec2::new(0., sh.e));
            let z = match wrapped(&outline, 0.) {
                Some((wrap, z)) => {
                    d.wraps.push(("bodice-back".into(), wrap));
                    z
                }
                None => sh.z.1,
            };
            d.pieces
                .push(Piece::new("bodice-back", "back", outline, origin(0., z)));
        }
    }
    let (fr, fl, bk) = ("bodice-front-right", "bodice-front-left", "bodice-back");
    if !sh.raglan {
        sew_pair(
            d,
            "shoulder-right",
            fr,
            bk,
            "shoulder-right",
            "shoulder-right",
        );
        sew_pair(d, "shoulder-left", fl, bk, "shoulder-left", "shoulder-left");
    }
    sew_pair(d, "side-right", fr, bk, "side-right", "side-right");
    sew_pair(d, "side-left", fl, bk, "side-left", "side-left");
    if opening != FrontOpening::Open {
        sew_pair(d, "front-center", fr, fl, "front-center", "front-center");
    } else if sh.cape {
        sew_pair(d, "front-clasp", fr, fl, "front-clasp", "front-clasp");
    }
    if opening == FrontOpening::Zip {
        d.zippers.push(r(fr, "front-center"));
        d.zippers.push(r(fl, "front-center"));
    }
    Ok(sh.raglan.then_some(Raglan {
        nf: rag[0].0,
        nb: rag[1].0,
        f: rag[0].1,
        k: rag[1].1,
    }))
}

/// A jacket's block: a jacket's ease at the bust and hip, no waist shaping, an armhole deep
/// enough for its sleeve.
pub(super) fn block(body: &Body, ease: f64, sleeves: bool) -> (Block, f64) {
    let s = body.scale();
    let shoulder = (body.shoulders + 0.04) / 2.;
    let neck = (0.085 * shoulder / 0.22).min(shoulder - 0.04);
    let chest = (body.bust + ease) / 4.;
    // A jacket's sleeve is roomy: 40 cm across at the underarm on a 1.75 m body. At 36 cm the
    // tube wrapped over the slanting upper arm closed under it on one side only (which, the
    // solver's order decided in the first tenth of a second) and the other sleeve's underarm
    // stayed 8 to 9 cm open round the arm.
    let sleeve_width = 0.34 * s + 0.06;
    let mut armhole = (4. * chest * 0.22).max(0.17);
    if sleeves {
        let reach = (chest - shoulder).abs();
        armhole = armhole.max(
            ((sleeve_width / 2. + 0.03).powi(2) - reach * reach)
                .max(0.)
                .sqrt(),
        );
    }
    (
        Block {
            neck,
            shoulder,
            drop: 0.04,
            chest,
            underarm: 0.04 + armhole,
            waist: chest,
            waist_y: body.shoulder_y - body.waist_y,
            bust_y: body.shoulder_y - body.bust_y,
            bust_x: (0.09 * s).min(chest - 0.05),
            hip: (body.hip + 0.8 * ease) / 4.,
            strapless_top: (0., 0.),
            close_knit: false,
            bust_length: 0.,
            shoulder_length: 0.06 * s,
            strap_side: 0.,
            strap_root: 0.,
        },
        sleeve_width,
    )
}

/// The neckline a shell is drawn with: the spec's when it can take a collar or a raglan cut,
/// round otherwise (said in a note).
pub(super) fn shell_top(d: &mut Draft, spec: &GarmentSpec, straps: Straps) -> GarmentSpec {
    let neckline = match spec.neckline {
        Neckline::Round | Neckline::Scoop | Neckline::V | Neckline::Boat => spec.neckline,
        other => {
            d.notes.push(format!(
                "A {} takes a round, scoop, V or boat neckline: drawn round instead of a {}",
                spec.kind.word(),
                super::neckline_word(other)
            ));
            Neckline::Round
        }
    };
    GarmentSpec {
        neckline,
        neckline_depth_cm: spec.neckline_depth_cm,
        straps,
        ..GarmentSpec::default()
    }
}

/// The upper body's sleeves, cuffs, collar (or hood), hem band and pockets on a shell already
/// drafted. `hem_band` is false where the shell's hem is sewn to something else (a
/// jumpsuit's trousers).
#[allow(clippy::too_many_arguments)]
pub(super) fn finish_upper(
    d: &mut Draft,
    body: &Body,
    b: &Block,
    o: &Options,
    rag: Option<Raglan>,
    sleeves: Option<(bool, f64)>,
    vertices: Option<&[DVec3]>,
    top: &GarmentSpec,
    hem_band: Option<(f64, f64)>,
) -> Result<(), String> {
    let s = body.scale();
    let close = o.opening != FrontOpening::Open;
    let cuff = (o.cuffs == Cuffs::Rib).then_some(RIB_CUFF.1 * s);
    // A rib gathers a knit's sleeve in. Cut from a woven (the ribs are the garment's own
    // fabric) a cuff 0.85 of the hem is smaller than the arm near the elbow (a leather bomber's
    // was 26 cm round an arm of 24 to 27) and cannot close round it: it is as long as the hem.
    let cuff_ratio = if o.knit { RIB_CUFF.0 } else { 1. };
    match sleeves {
        Some((long, width)) => match rag {
            None => {
                // A woven cuff cannot stretch: it is cut round a hand's base with ease, as a
                // jacket's is (at the wrist's 23 cm a leather bomber's cuffs slid onto the
                // hands and were strained 11 %, past leather's 8 % limit).
                let least = if cuff.is_some() && !o.knit {
                    WOVEN_CUFF_ROUND * s
                } else {
                    0.
                };
                let (length, hem, depth) = add_sleeves(
                    d,
                    top,
                    body,
                    b,
                    width,
                    vertices,
                    cuff.unwrap_or(0.),
                    least,
                    BAND_GAP,
                )?;
                if cuff.is_some() {
                    for id in ["sleeve-right", "sleeve-left"] {
                        let x = width / 2.;
                        cuff_on(
                            d,
                            id,
                            (
                                DVec2::new(x + hem / 2., length),
                                DVec2::new(x - hem / 2., length),
                            ),
                            depth,
                            cuff_ratio,
                        );
                    }
                }
                d.built.push(format!(
                    "set-in sleeves {}",
                    if long { "to the wrist" } else { "short" }
                ));
            }
            Some(rag) => {
                raglan_sleeves(d, body, rag, long, cuff.map(|c| (c, cuff_ratio)), vertices)?;
                d.built.push(format!(
                    "raglan sleeves {}",
                    if long { "to the wrist" } else { "short" }
                ));
            }
        },
        None => {
            if cuff.is_some() {
                d.notes
                    .push("There are no sleeves, so no cuffs: cuffs was left out".into());
            }
        }
    }
    if cuff.is_some() && sleeves.is_some() {
        d.built.push("ribbed cuffs eased on".into());
    }
    // The neckline, from the front's centre round to the other front's, as chains.
    let (fr, fl, bk) = ("bodice-front-right", "bodice-front-left", "bodice-back");
    // A neck band over set-in sleeves: its back runs on past each shoulder onto the fronts (see
    // `NECK_BAND_JOIN`).
    let joins = if rag.is_none() && matches!(o.collar, Collar::BandRib | Collar::Stand) {
        match (
            split_neck_join(d, fr, "right", NECK_BAND_JOIN),
            split_neck_join(d, fl, "left", NECK_BAND_JOIN),
        ) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        }
    } else {
        None
    };
    // With both fronts split, their joins belong to the back band's chain, not the fronts'.
    let is_join = |e: &(String, String)| joins.is_some() && e.1.starts_with("neck-join");
    let neck_fr: Vec<_> = named(d, fr, "neck")
        .into_iter()
        .filter(|e| !is_join(e))
        .collect();
    let neck_fl: Vec<_> = named(d, fl, "neck")
        .into_iter()
        .filter(|e| !is_join(e))
        .collect();
    let mut back_chain: Vec<(String, String)> = Vec::new();
    // Back neck: its left half then its right, both running toward +x.
    let mut back_neck = named(d, bk, "neck");
    back_neck.sort_by(|x, y| {
        let (a, _) = ends(d, &x.0, &x.1);
        let (c, _) = ends(d, &y.0, &y.1);
        a.x.total_cmp(&c.x)
    });
    let sleeve_tops = |side: &str| -> Vec<(String, String)> {
        vec![
            r(&format!("sleeve-{side}"), "neck-front"),
            r(&format!("sleeve-{side}"), "neck-back"),
        ]
    };
    match o.collar {
        Collar::None => {}
        Collar::BandRib | Collar::Stand => {
            if rag.is_some() {
                // Round the back from the -x front: the left sleeve's top front to back, the
                // back's neck, the right sleeve's top back to front.
                for e in sleeve_tops("left") {
                    d.reversed.insert(e.clone());
                    back_chain.push(e);
                }
                back_chain.extend(back_neck.clone());
                for e in sleeve_tops("right").into_iter().rev() {
                    d.reversed.insert(e.clone());
                    back_chain.push(e);
                }
            } else {
                back_chain = back_neck.clone();
            }
            if let Some(((jr, jr_in), (jl, jl_in))) = &joins {
                // From the left front's join toward its neck point, round the back, then from the
                // right neck point down the right front's join.
                if !*jl_in {
                    d.reversed.insert(jl.clone());
                }
                if *jr_in {
                    d.reversed.insert(jr.clone());
                }
                back_chain.insert(0, jl.clone());
                back_chain.push(jr.clone());
            }
            let (spec_band, what) = if o.collar == Collar::Stand {
                (STAND, "stand collar")
            } else {
                (RIB_NECK, "ribbed neck band")
            };
            band_set(
                d,
                vec![
                    BandSpec {
                        id: "collar-front-right".into(),
                        host: neck_fr,
                        plane_of: fr.into(),
                        ends: ["centre", "plus"],
                    },
                    BandSpec {
                        id: "collar-back".into(),
                        host: back_chain,
                        plane_of: bk.into(),
                        ends: ["minus", "plus"],
                    },
                    BandSpec {
                        id: "collar-front-left".into(),
                        host: neck_fl,
                        plane_of: fl.into(),
                        ends: ["minus", "centre"],
                    },
                ],
                (spec_band.0, spec_band.1 * s),
                false,
                // Joined off the shoulder over set-in sleeves only; a raglan's band meets its
                // sleeves' tops, not a shoulder seam, and starts in its host's surface.
                if rag.is_none() { NECK_BAND_OUT } else { 0. },
                close,
                what,
            );
            d.built.push(what.into());
        }
        Collar::Hood => {
            hood(
                d,
                body,
                rag.is_some(),
                neck_fr,
                neck_fl,
                back_neck,
                vertices,
            )?;
            d.built.push("a two-panel hood".into());
        }
        Collar::ShirtCollar | Collar::PoloRib => {
            let chain = super::polo::neck_chain(d, false);
            super::polo::collar(d, body, o.collar, chain, vertices, &[])?;
        }
        // Drafted with the tailored fronts (see `tailor_fronts` and `lapel_collar`).
        Collar::Lapel => {}
    }
    if let Some((ratio, depth)) = hem_band {
        let hem_fr = named(d, fr, "hem");
        let hem_fl = named(d, fl, "hem");
        let mut hem_bk = named(d, bk, "hem");
        hem_bk.sort_by(|x, y| {
            let (a, _) = ends(d, &x.0, &x.1);
            let (c, _) = ends(d, &y.0, &y.1);
            c.x.total_cmp(&a.x)
        });
        let prefix = if o.hem_band == HemBand::Waistband {
            "waistband"
        } else {
            "hem-band"
        };
        band_set(
            d,
            vec![
                BandSpec {
                    id: format!("{prefix}-front-right"),
                    host: hem_fr,
                    plane_of: fr.into(),
                    ends: ["centre", "plus"],
                },
                BandSpec {
                    id: format!("{prefix}-back"),
                    host: hem_bk,
                    plane_of: bk.into(),
                    ends: ["minus", "plus"],
                },
                BandSpec {
                    id: format!("{prefix}-front-left"),
                    host: hem_fl,
                    plane_of: fl.into(),
                    ends: ["minus", "centre"],
                },
            ],
            (ratio, depth),
            true,
            0.,
            close,
            if prefix == "waistband" {
                "waistband"
            } else {
                "ribbed hem band"
            },
        );
        d.built.push(
            if prefix == "waistband" {
                "a waistband at the hem"
            } else {
                "a ribbed hem band"
            }
            .into(),
        );
    }
    if matches!(o.pockets, Pockets::Patch | Pockets::Cargo) {
        let size = if o.pockets == Pockets::Cargo {
            DVec2::new(0.16, 0.19) * s
        } else {
            DVec2::new(0.14, 0.15) * s
        };
        for (id, sign) in [(fr, 1.), (fl, -1.)] {
            let p = d.piece(id);
            let (hem_x, e) = p
                .outline
                .iter()
                .filter(|q| q.name.starts_with("hem"))
                .map(|q| q.at)
                .fold((0f64, 0f64), |(x, y), a| (x.max(a.x.abs()), y.max(a.y)));
            let centre = DVec2::new(sign * 0.55 * hem_x, e - 0.04 * s - size.y / 2.);
            d.pockets.push(Pocket {
                host: id.into(),
                centre,
                size,
                name: if o.pockets == Pockets::Cargo {
                    "Cargo pocket".into()
                } else {
                    "Patch pocket".into()
                },
                outward: 1.,
            });
        }
        d.built.push(format!(
            "{} pockets on the fronts",
            if o.pockets == Pockets::Cargo {
                "cargo"
            } else {
                "patch"
            }
        ));
    }
    Ok(())
}

/// A ribbed cuff under a sleeve's hem (`hem`: its start and end in the sleeve's frame),
/// `ratio` times its length, starting in the sleeve's own placement (and wrap) a centimetre
/// below it, eased on (when shorter) and closed into a tube.
pub(super) fn cuff_on(d: &mut Draft, sleeve: &str, hem: (DVec2, DVec2), depth: f64, ratio: f64) {
    let (a, b) = hem;
    let len = ratio * a.distance(b);
    let mid = (a + b) / 2.;
    let y0 = a.y.max(b.y) + BAND_GAP;
    let side = sleeve.trim_start_matches("sleeve-");
    let id = format!("cuff-{side}");
    let placement = d
        .sleeves
        .iter()
        .find(|(s, ..)| s == sleeve)
        .map(|(_, p, w)| (p.clone(), *w))
        .expect("the cuff's sleeve is placed");
    d.pieces.push(Piece::new(
        &id,
        &format!("cuff {side}"),
        band(
            mid.x - len / 2.,
            mid.x + len / 2.,
            y0,
            depth,
            true,
            ["end-a", "end-b"],
        ),
        DVec3::ZERO,
    ));
    d.sleeves.push((id.clone(), placement.0, placement.1));
    // The hem runs one way along x, the cuff's top the other or the same.
    let reverse = b.x < a.x;
    d.sew(
        &format!("{id}-attach"),
        vec![r(sleeve, "hem")],
        vec![r(&id, "attach")],
        reverse,
        ratio < 1.,
    );
    d.sew(
        &format!("{id}-closing"),
        vec![r(&id, "end-b")],
        vec![r(&id, "end-a")],
        true,
        false,
    );
}

/// Where a raglan sleeve starts: wrapped over the upper arm (half an ellipse about the centre
/// of its width, the rest of the width hanging straight down in front of and behind the arm),
/// its x across the arm from front to back, its y down the arm from the top, its top centre
/// `t_top` along the arm from the shoulder joint (negative: up toward the neck). Of the
/// ellipses and lifts off the arm's axis that keep `outline` (in its frame, `lowest` deep with
/// its cuff) [`CLEARANCE`] clear of the avatar's vertices: the least lift, then the narrowest,
/// then the shallowest, so the underarm edges hang lowest beside the arm.
///
/// Started flat beside the arm, hanging straight down, a sleeve's hem and cuff began by the
/// wrist and, pulled up over the shoulder, its underarm caught on the elbow (the shell's side
/// seams followed it and stayed 6 cm open). Started flat over the arm, its underarm seam closed
/// straight across the top of the arm. Its edges must start below the arm's axis, so the seam
/// pulls them under it.
///
/// With `hem` (a long sleeve's hem width) the ellipse narrows down the sleeve (a cone, see
/// [`PanelWrap::taper_per_m`]) so that at the cuff's foot the hem still reaches round past the
/// sides of the forearm and its edges hang below it: wrapped as wide at the wrist as at the
/// shoulder, a narrow hem's edges started above the forearm and its seam would close over it.
#[allow(clippy::too_many_arguments)]
fn raglan_placement(
    arm: [DVec3; 2],
    plus_x: bool,
    outline: &[Seg],
    (width, lowest, t_top): (f64, f64, f64),
    hem: Option<f64>,
    vertices: Option<&[DVec3]>,
    scale: f64,
) -> (Placement, PanelWrap) {
    let [joint, elbow] = arm;
    let down = DVec3::new(elbow.x - joint.x, elbow.y - joint.y, 0.).normalize_or(DVec3::NEG_Y);
    // The frame's x runs from the front edge back: across -z on the +x arm, +z on the other
    // (its outline mirrored); y down the arm; the cloth's normal up and out.
    let across = if plus_x { DVec3::NEG_Z } else { DVec3::Z };
    let up = across.cross(-down);
    let rotation = glam::DQuat::from_mat3(&glam::DMat3::from_cols(across, -down, up));
    let (rx, ry, rz) = rotation.to_euler(glam::EulerRot::XYZ);
    let rotation_degrees = DVec3::new(rx, ry, rz) * (180. / std::f64::consts::PI);
    // Half an ellipse `half` across and `depth` deep over the arm, its centre `lift` over the
    // arm's axis; the rest of the width hangs straight down in front of and behind the arm.
    let at = |half: f64, depth: f64, lift: f64| {
        (
            Placement {
                translation: joint + down * t_top + up * (depth + lift) - across * (width / 2.),
                rotation_degrees,
            },
            PanelWrap {
                axis_x_m: width / 2.,
                radius_m: depth,
                max_angle_degrees: 90.,
                half_width_m: Some(half),
                taper_per_m: hem.and_then(|hem| {
                    // A quarter of the ellipse (Ramanujan's perimeter), and what of it the hem's
                    // half takes with RAGLAN_HEM_HANG left to hang below the sides.
                    let (a, b) = (half, depth);
                    let h = ((a - b) / (a + b)).powi(2);
                    let quarter = std::f64::consts::PI * (a + b) / 4.
                        * (1. + 3. * h / (10. + (4. - 3. * h).sqrt()));
                    let keep = ((hem / 2. - RAGLAN_HEM_HANG * scale) / quarter).clamp(0.35, 1.);
                    (keep < 1. && lowest > 0.05).then(|| (1. - keep) / lowest)
                }),
            },
        )
    };
    let Some(v) = vertices else {
        return at(0.08 * scale, 0.08 * scale, 0.);
    };
    // The outline, a grid over its inside and the cuff's strip under it, in its frame.
    let ring = style::ring(outline);
    let below = ring.iter().map(|q| q.y).fold(0., f64::max);
    // The hem's span, which the cuff's strip takes.
    let (h0, h1) = outline
        .iter()
        .position(|sg| sg.name == "hem")
        .map_or((0., width), |i| {
            let (a, b) = (outline[i].at.x, outline[(i + 1) % outline.len()].at.x);
            (a.min(b), a.max(b))
        });
    let step = 0.02;
    let mut samples = ring.clone();
    for i in 0..=(width / step).ceil() as usize {
        for j in 0..=(lowest / step).ceil() as usize {
            let p = DVec2::new(i as f64 * step, j as f64 * step);
            if inside(&ring, p) || (p.y > below && p.x >= h0 - step && p.x <= h1 + step) {
                samples.push(p);
            }
        }
    }
    let base = joint + down * t_top;
    let near: Vec<DVec3> = v
        .iter()
        .filter(|p| {
            let along = (**p - base).dot(down);
            along > -0.15 && along < lowest + 0.15
        })
        .copied()
        .collect();
    let clear = |(pl, wrap): &(Placement, PanelWrap)| {
        samples.iter().all(|p| {
            let w = pl.transform(wrap.bend(DVec3::new(p.x, -p.y, 0.)));
            near.iter()
                .all(|b| b.distance_squared(w) >= CLEARANCE * CLEARANCE)
        })
    };
    // The least lift, then the narrowest, then the shallowest.
    (0..16)
        .flat_map(|h| {
            (0..6).flat_map(move |a| {
                (0..8).map(move |b| {
                    (
                        0.075 + 0.01 * f64::from(a),
                        0.06 + 0.01 * f64::from(b),
                        0.01 * f64::from(h),
                    )
                })
            })
        })
        .map(|(a, b, h)| at(a * scale, b * scale, h))
        .find(clear)
        .unwrap_or_else(|| at(0.08 * scale, 0.08 * scale, 0.2))
}

/// Raglan sleeves: each takes the shoulder from the neckline to the underarm, its diagonal
/// seams exactly as long as the shell's. Placed flat over the upper arm (see
/// [`raglan_placement`]), its front edge forward.
fn raglan_sleeves(
    d: &mut Draft,
    body: &Body,
    rag: Raglan,
    long: bool,
    cuff: Option<(f64, f64)>,
    vertices: Option<&[DVec3]>,
) -> Result<(), String> {
    let s = body.scale();
    let Raglan { nf, nb, f, k } = rag;
    // As roomy as a set-in jacket sleeve (see `block`): at 32 cm across, wrapped round the
    // arm, its underarm edges started only level with the arm's axis and closed over it.
    let width = (0.34 * s + 0.06)
        .max(0.33 * body.bust)
        .max(nf + nb + 0.06 * s);
    let q = (width - nf - nb) / 2.;
    if !(q > 0. && q < f.min(k) - 0.02) {
        return Err("This avatar's shoulders are too narrow for a raglan sleeve".into());
    }
    let df = DVec2::new(-q, (f * f - q * q).sqrt());
    let db = DVec2::new(nf + nb + q, (k * k - q * q).sqrt());
    // The underarm corners start level with the shell's (see `raglan_placement`): how far
    // down each arm from its shoulder joint that is.
    let shell = d.piece("bodice-front-right");
    let under = shell
        .outline
        .iter()
        .find(|sg| sg.name == "side-right")
        .map_or(body.shoulder_y - 0.2 * s, |sg| shell.origin.y - sg.at.y);
    let along = |[joint, elbow]: [DVec3; 2]| {
        let slant = ((joint.y - elbow.y) / joint.distance(elbow)).max(0.3);
        (joint.y - under) / slant
    };
    // Below the underarm, a long sleeve and its cuff run down the straight arm to WRIST_GAP
    // above the wrist (as set-in sleeves do, the cuff giving up depth down to 2 cm first);
    // short ones stop sooner, by the upper arm (measured, as before, from 4 cm above the
    // elbow). Drafted as if the underarm were at the shoulder joint, they ran 5 cm on past the
    // elbow.
    let ends = |k: usize| {
        let [joint, elbow] = body.arms[k];
        if long {
            joint.distance(body.wrists[k]) - WRIST_GAP
        } else {
            joint.distance(elbow) - 0.04
        }
    };
    let room = (0..2)
        .map(|k| ends(k) - along(body.arms[k]))
        .fold(f64::INFINITY, f64::min)
        - (df.y.max(db.y) - df.y);
    let want = cuff.map_or(0., |(c, _)| c + BAND_GAP);
    let m = if long { room } else { room.min(0.08 * s) } - want;
    let m = m.max(0.02 * s);
    let cuff = cuff.map(|(c, ratio)| ((room - m - BAND_GAP).min(c).max(0.02), ratio));
    // The hem: round the wrist with ease on a long sleeve, but at least RAGLAN_LONG_HEM of the
    // width (and at most 0.85); 0.9 of the width on a short one. Started over the arm, the
    // hem's front and back edges must hang below the forearm for the underarm seam to close
    // under it: cut 23 cm round (0.58 of the hoodie's width) they started level with the
    // forearm on either side of it and the seam stayed 7 cm open there; at 0.65 and wider it
    // closed within a tenth of a second.
    let z = if long {
        ((width - body.wrist_hem()) / 2.).clamp(width * 0.075, width * (1. - RAGLAN_LONG_HEM) / 2.)
    } else {
        width * 0.05
    };
    let qf = df + DVec2::new(z, m);
    let qb = db + DVec2::new(-z, m);
    let shift = DVec2::new(q, 0.);
    let right: Vec<Seg> = [
        (DVec2::ZERO, "neck-front"),
        (DVec2::new(nf, 0.), "neck-back"),
        (DVec2::new(nf + nb, 0.), "raglan-back"),
        (db, "underarm-back"),
        (qb, "hem"),
        (qf, "underarm-front"),
        (df, "raglan-front"),
    ]
    .into_iter()
    .map(|(p, name)| seg(p.x + shift.x, p.y, name))
    .collect();
    // The left sleeve is its mirror image, front edge still forward.
    let left: Vec<Seg> = mirror_path(&right, right[0].at)
        .into_iter()
        .map(|mut sg| {
            sg.at.x += width;
            sg
        })
        .collect();
    let lowest =
        right.iter().map(|sg| sg.at.y).fold(0., f64::max) + cuff.map_or(0., |(c, _)| c + BAND_GAP);
    for (k, (side, outline)) in [("right", right), ("left", left)].into_iter().enumerate() {
        let id = format!("sleeve-{side}");
        let t_top = along(body.arms[k]) - df.y;
        let (placement, wrap) = raglan_placement(
            body.arms[k],
            k == 0,
            &outline,
            (width, lowest, t_top),
            long.then_some(width - 2. * z),
            vertices,
            s,
        );
        d.pieces.push(Piece::new(
            &id,
            &format!("sleeve {side}"),
            outline,
            DVec3::ZERO,
        ));
        d.sleeves.push((id.clone(), placement, Some(wrap)));
    }
    // Diagonals: the shell's right halves run neck to underarm, its left halves underarm to
    // neck; the right sleeve's front diagonal runs underarm to neck, its back one neck to
    // underarm, the mirrored left sleeve's the other way.
    let rr = |p: &str, e: &str| vec![r(p, e)];
    d.sew(
        "raglan-front-right",
        rr("bodice-front-right", "raglan-right"),
        rr("sleeve-right", "raglan-front"),
        true,
        false,
    );
    d.sew(
        "raglan-front-left",
        rr("bodice-front-left", "raglan-left"),
        rr("sleeve-left", "raglan-front"),
        true,
        false,
    );
    d.sew(
        "raglan-back-right",
        rr("bodice-back", "raglan-right"),
        rr("sleeve-right", "raglan-back"),
        false,
        false,
    );
    d.sew(
        "raglan-back-left",
        rr("bodice-back", "raglan-left"),
        rr("sleeve-left", "raglan-back"),
        false,
        false,
    );
    for side in ["right", "left"] {
        let id = format!("sleeve-{side}");
        d.sew(
            &format!("{id}-underarm"),
            rr(&id, "underarm-back"),
            rr(&id, "underarm-front"),
            true,
            false,
        );
        if let Some((depth, ratio)) = cuff {
            let p = d.piece(&id);
            let i = p.outline.iter().position(|sg| sg.name == "hem").unwrap();
            let hem = (p.outline[i].at, p.outline[(i + 1) % p.outline.len()].at);
            cuff_on(d, &id, hem, depth, ratio);
        }
    }
    Ok(())
}

/// A two-panel hood: each panel's base sewn to its half of the neckline from the centre front
/// to the centre back, the two crowns sewn to each other, the face edges free. It starts flat
/// behind the head, over the shoulders.
fn hood(
    d: &mut Draft,
    body: &Body,
    raglan: bool,
    neck_fr: Vec<(String, String)>,
    neck_fl: Vec<(String, String)>,
    back_neck: Vec<(String, String)>,
    vertices: Option<&[DVec3]>,
) -> Result<(), String> {
    let s = body.scale();
    // Each side's neckline from the centre front to the centre back.
    let back_plus: Vec<(String, String)> = back_neck
        .iter()
        .filter(|e| e.1.contains("right"))
        .cloned()
        .collect();
    let back_minus: Vec<(String, String)> = back_neck
        .iter()
        .filter(|e| e.1.contains("left"))
        .cloned()
        .collect();
    let mut plus = neck_fr;
    let mut minus: Vec<(String, String)> = neck_fl.into_iter().rev().collect();
    for e in &minus {
        d.reversed.insert(e.clone());
    }
    if raglan {
        plus.push(r("sleeve-right", "neck-front"));
        plus.push(r("sleeve-right", "neck-back"));
        // The left sleeve is mirrored: its top runs back to front.
        for e in [
            r("sleeve-left", "neck-front"),
            r("sleeve-left", "neck-back"),
        ] {
            d.reversed.insert(e.clone());
            minus.push(e);
        }
    }
    for e in back_plus.iter().rev() {
        d.reversed.insert(e.clone());
        plus.push(e.clone());
    }
    minus.extend(back_minus);
    let l = chain_length(d, &plus).max(chain_length(d, &minus));
    let a = (0.30 * s).max(0.24 * body.shoulders + 0.12 * body.bust + 0.08);
    let k = 0.46 * l;
    // Hood-local: the base from F (front) to R (back), T at the top; drawn for the +x side
    // with R near the centre line and F outward.
    let x = |u: f64| l - u + 0.003;
    let f_pt = DVec2::new(x(0.), 0.);
    let r_pt = DVec2::new(x(l), 0.);
    let t_pt = DVec2::new(x(k), -a);
    // Reversed into positive area: F → T (face) → R (crown) → F (base).
    let right = vec![
        curved(
            f_pt,
            "face",
            DVec2::new(x(-0.10 * l), -0.24 * a),
            DVec2::new(x(0.12 * l), -0.98 * a),
        ),
        curved(
            t_pt,
            "crown",
            DVec2::new(x(0.84 * l), -a),
            DVec2::new(x(1.17 * l), -0.57 * a),
        ),
        seg(r_pt.x, r_pt.y, "base"),
    ];
    let area = style::signed_area(&style::ring(&right));
    let right = if area < 0. {
        mirror_path(&right, right[0].at)
            .into_iter()
            .map(|mut sg| {
                sg.at.x = -sg.at.x;
                sg.bend = sg
                    .bend
                    .map(|[p, q]| [DVec2::new(-p.x, p.y), DVec2::new(-q.x, q.y)]);
                sg
            })
            .collect()
    } else {
        right
    };
    let left = mirror_path(&right, right[0].at);
    // Each panel flat beside the head, turned a quarter about the vertical (its face edge
    // forward), its base level with the neckline's top over the shoulders, centred front to
    // back on the head, clear of everything the avatar has there: the crown closes over the
    // head. Started flat behind the head, a base's front end had to come round the neck
    // while the fronts' neckline was dragged back to it, and the hood's base seams and the
    // centre front stayed 5 to 10 cm open.
    let back = d.piece("bodice-back");
    let base = body.shoulder_y - (top_of(back) - 0.02);
    let [hf, hb] = reach(vertices, base, base + a, 0.12 * s).unwrap_or([0.12 * s, -0.10 * s]);
    let z_r = (hf + hb) / 2. - l / 2.;
    let side = vertices.map_or(0.10 * s, |v| {
        v.iter()
            .filter(|p| {
                p.y > base - 0.02
                    && p.y < base + a + 0.02
                    && p.z > z_r - 0.05
                    && p.z < z_r + l + 0.05
            })
            .map(|p| p.x.abs())
            .fold(0., f64::max)
    }) + CLEARANCE;
    // Whether each panel's base runs from F to R.
    let mut f_to_r = Vec::new();
    for (id, name, outline, sign) in [
        ("hood-right", "hood right", right, 1.),
        ("hood-left", "hood left", left, -1.),
    ] {
        // Placed by its own placement, its outline in its frame's positive quarter.
        let lo = outline
            .iter()
            .flat_map(|sg| std::iter::once(sg.at).chain(sg.bend.into_iter().flatten()))
            .fold(DVec2::splat(f64::INFINITY), DVec2::min);
        let shift = DVec2::new(0.01 - lo.x, -lo.y);
        let outline: Vec<Seg> = outline
            .into_iter()
            .map(|mut sg| {
                sg.at += shift;
                sg.bend = sg.bend.map(|[p, q]| [p + shift, q + shift]);
                sg
            })
            .collect();
        let i = outline.iter().position(|sg| sg.name == "base").unwrap();
        let (p0, p1) = (outline[i].at, outline[(i + 1) % outline.len()].at);
        // F is the end further from the centre line (frame x 0 before the shift), R the other.
        let (f, r_end) = if (p0.x - shift.x).abs() > (p1.x - shift.x).abs() {
            (p0, p1)
        } else {
            (p1, p0)
        };
        f_to_r.push(p0 == f);
        // A quarter turn about y takes the frame's x to +z (or −z), so F comes forward.
        let (turn, z) = if f.x > r_end.x {
            (-90., z_r - r_end.x)
        } else {
            (90., z_r + r_end.x)
        };
        d.pieces.push(Piece {
            layer: 1,
            ..Piece::new(id, name, outline, DVec3::ZERO)
        });
        d.sleeves.push((
            id.into(),
            Placement {
                translation: DVec3::new(sign * side, base + r_end.y, z),
                rotation_degrees: DVec3::new(0., turn, 0.),
            },
            None,
        ));
    }
    // The base runs F → R or R → F: the chain runs front to back.
    for ((id, chain), front_to_back) in [("hood-right", plus), ("hood-left", minus)]
        .into_iter()
        .zip(f_to_r)
    {
        d.sew(
            &format!("{id}-base"),
            chain,
            vec![r(id, "base")],
            !front_to_back,
            true,
        );
    }
    sew_pair(d, "hood-crown", "hood-right", "hood-left", "crown", "crown");
    Ok(())
}

/// The jacket: shell, sleeves, collar or hood, bands, pockets.
fn jacket(
    d: &mut Draft,
    spec: &GarmentSpec,
    body: &Body,
    vertices: Option<&[DVec3]>,
    o: &Options,
) -> Result<(), String> {
    let s = body.scale();
    let straps = match spec.straps {
        Straps::Sleeveless | Straps::ShortSleeves | Straps::LongSleeves => spec.straps,
        other => {
            return Err(format!(
                "A jacket is sleeveless or has short or long sleeves, not {}",
                super::straps_word(other)
            ));
        }
    };
    let has_sleeves = straps != Straps::Sleeveless;
    let raglan = o.sleeve_style == SleeveStyle::Raglan;
    if raglan && !has_sleeves {
        return Err("A raglan jacket has sleeves: give short_sleeves or long_sleeves".into());
    }
    let top = shell_top(d, spec, straps);
    let tailored = matches!(
        o.opening,
        FrontOpening::SingleBreasted | FrontOpening::DoubleBreasted
    );
    let ease = if o.opening == FrontOpening::DoubleBreasted {
        0.17
    } else {
        0.14
    };
    let (mut b, sleeve_width) = block(body, ease, has_sleeves);
    if o.opening == FrontOpening::SingleBreasted
        && spec.lapel.unwrap_or_default() == LapelStyle::Notched
        && body.hip > body.bust
    {
        b.hip = b.hip.max((body.hip + 1.30 * ease) / 4.);
    }
    // Widen the neckline modestly when the avatar's neck is broader than the shoulder-scaled
    // block default (e.g. adult male builds), keeping the shoulder seam at least 5.5 cm wide.
    if let Some(verts) = vertices {
        let neck_half_x = verts
            .iter()
            .filter(|v| {
                v.y >= body.shoulder_y + 0.015 * s
                    && v.y <= body.shoulder_y + 0.030 * s
                    && v.x.abs() < 0.14 * s
            })
            .map(|v| v.x.abs())
            .fold(0f64, f64::max);
        if neck_half_x > 0. {
            let max_neck = (b.shoulder - 0.055 * s).max(b.neck);
            b.neck = b.neck.max(neck_half_x + 0.015 * s).min(max_neck);
        }
    }
    let length = spec.length.unwrap_or(Length::Hip);
    // The finished hem, below the shoulder line.
    let finished = match spec.length_cm {
        Some(cm) => (cm / 100.).clamp(b.underarm + 0.08, body.shoulder_y - body.floor_y - 0.02),
        // A cropped jacket ends at the waist, its band (if any) on it: cropped as a top is (7 cm
        // over the waist) it left the body only a few centimetres under the armhole.
        None if length == Length::Crop => body.shoulder_y - body.waist_y + 0.02 * s,
        None => body.shoulder_y - body.hem_y(length),
    };
    let band = match o.hem_band {
        HemBand::None => None,
        HemBand::Rib => Some((RIB_HEM.0, RIB_HEM.1 * s)),
        HemBand::Waistband => Some((WAISTBAND.0, WAISTBAND.1 * s)),
    };
    let e = finished - band.map_or(0., |b| b.1 + BAND_GAP);
    // The underarm, as the shell is lengthened above it.
    if e < b.underarm - b.shoulder_length + 0.04 * s {
        return Err(format!(
            "This jacket is too short: its hem (above any hem band) would be {:.0} cm from the \
             shoulder line, its underarm {:.0} cm",
            e * 100.,
            (b.underarm - b.shoulder_length) * 100.
        ));
    }
    // Half the hem: the chest's width down to the hip, the hip's below, flaring on a coat.
    let hip_y = body.shoulder_y - body.hip_y;
    let hem_x = if e <= hip_y {
        let t = ((e - b.underarm) / (hip_y - b.underarm)).clamp(0., 1.);
        b.chest + (b.hip.max(b.chest) - b.chest) * t
    } else {
        let flared = b.hip.max(b.chest) + 0.16 * (e - hip_y);
        flared.max(body.legs_quarter(body.shoulder_y - e))
    };
    // Wrapped round the torso from below its hem band to over the shoulders, inside the
    // sleeves wrapped round the arms (or a raglan's, flat beside them).
    let wrap = torso_wrap(
        body,
        vertices,
        body.shoulder_y - finished - 0.05,
        body.shoulder_y + 0.05,
    );
    let torso = wrap.clone();
    let sh = ShellSpec {
        top: &top,
        e,
        hem_x,
        raglan,
        z: (FRONT_Z, BACK_Z),
        wrap: Some(wrap),
        lengthen: b.shoulder_length,
        origin_y: body.shoulder_y,
        cape: false,
    };
    // A tailored front is drafted open and then cut over (see `tailor_fronts`).
    let rag = shell(
        d,
        &b,
        &sh,
        if tailored {
            FrontOpening::Open
        } else {
            o.opening
        },
    )?;
    let tailoring = if tailored {
        Some(tailor_fronts(
            d,
            body,
            &b,
            o.opening == FrontOpening::DoubleBreasted,
            spec.lapel.unwrap_or_default(),
            &torso,
            spec.fabric.as_deref(),
        )?)
    } else {
        if spec.lapel.is_some() {
            d.notes
                .push("lapel shapes a lapel collar (collar lapel): it was left out".into());
        }
        None
    };
    d.built.push(format!(
        "{} jacket, {:.0} cm from the shoulder, {}",
        match length {
            Length::Crop => "cropped",
            Length::Waist => "waist-length",
            Length::Hip => "hip-length",
            Length::Knee | Length::Midi | Length::Ankle | Length::Floor => "long",
            Length::Mini => "thigh-length",
        },
        finished * 100.,
        match o.opening {
            FrontOpening::Zip => "zipped at the front (sewn shut, the zipper drawn)",
            FrontOpening::Open => "open at the front",
            FrontOpening::SingleBreasted => "single-breasted",
            FrontOpening::DoubleBreasted => "double-breasted",
            _ => "closed at the front",
        }
    ));
    finish_upper(
        d,
        body,
        &b,
        o,
        rag,
        has_sleeves.then_some((straps == Straps::LongSleeves, sleeve_width)),
        vertices,
        &top,
        band,
    )?;
    if let Some(t) = &tailoring {
        lapel_collar(
            d,
            body,
            vertices,
            t,
            o.opening == FrontOpening::DoubleBreasted,
            spec.lapel.unwrap_or_default(),
            spec.fabric.as_deref(),
        )?;
    }
    if o.pockets == Pockets::Welt {
        welt_pockets(d, body, tailoring.as_ref());
    }
    if spec.belt == Some(true) {
        belt(d, body, &b, vertices, &torso, tailoring.as_ref());
    }
    Ok(())
}

/// The cape: front halves and a back hanging from a shoulder line raised over the avatar's,
/// sewn along the shoulder and on down the side to the hem; open at the front by default.
fn cape(
    d: &mut Draft,
    spec: &GarmentSpec,
    body: &Body,
    vertices: Option<&[DVec3]>,
    o: &Options,
) -> Result<(), String> {
    let s = body.scale();
    if !matches!(spec.straps, Straps::Sleeveless) {
        d.notes
            .push("A cape has no sleeves or straps: straps was left out".into());
    }
    if o.cuffs != Cuffs::None || o.hem_band != HemBand::None || o.pockets != Pockets::None {
        d.notes
            .push("A cape has no cuffs, hem band or pockets here: they were left out".into());
    }
    let top = shell_top(d, spec, Straps::Sleeveless);
    let (mut b, _) = block(body, 0.20, false);
    // The shoulder line raised 2.5 cm over the avatar's, so the cape starts above it.
    let lift = 0.025;
    let origin_y = body.shoulder_y + lift;
    // Wider than the arms: the shoulder runs on 8 cm past the shoulder point and drops.
    b.shoulder += 0.08 * s;
    b.drop = 0.07 * s;
    let arms = vertices
        .map(|v| {
            v.iter()
                .filter(|p| p.y < body.shoulder_y && p.y > body.hip_y - 0.1)
                .map(|p| p.x.abs())
                .fold(0., f64::max)
        })
        .unwrap_or(0.40 * s);
    b.chest = b.shoulder + 0.01;
    b.underarm = b.drop + 0.005;
    let length = spec.length.unwrap_or(Length::Hip);
    let finished = match spec.length_cm {
        Some(cm) => (cm / 100.).clamp(0.25, origin_y - body.floor_y - 0.02),
        None => origin_y - body.hem_y(length),
    };
    // The side seam runs straight from the shoulder's end to the hem's: it starts outside the
    // arms all the way down, the hands too. Hem as wide as the arms' widest only, the line
    // crossed the forearms (then bent forward to the hands), and front and back closed round
    // a forearm and snagged on it, the side seams left 7 to 8 cm open.
    let (x0, d0) = (b.chest, b.underarm);
    let clear = vertices.map_or(0., |v| {
        v.iter()
            .filter_map(|p| {
                let depth = origin_y - p.y;
                let need = p.x.abs() + CLEARANCE - x0;
                (depth > d0 + 0.02 && depth <= finished && need > 0.)
                    .then(|| x0 + need * (finished - d0) / (depth - d0))
            })
            .fold(0., f64::max)
    });
    let hem_x = (b.chest + 0.25 * finished)
        .max(arms + CLEARANCE + 0.02)
        .max(clear);
    let z = planes(
        vertices,
        origin_y - finished - 0.05,
        origin_y + 0.3,
        hem_x + 0.05,
    );
    let sh = ShellSpec {
        top: &top,
        e: finished,
        hem_x,
        raglan: false,
        z,
        wrap: None,
        lengthen: 0.,
        origin_y,
        cape: true,
    };
    shell(d, &b, &sh, o.opening)?;
    d.built.push(format!(
        "cape {:.0} cm from the shoulder, {:.0} cm round its hem, sewn over the shoulders and \
         down the sides, {}",
        finished * 100.,
        hem_x * 400.,
        if o.opening == FrontOpening::Open {
            "open at the front below a clasp at the throat"
        } else {
            "closed at the front"
        }
    ));
    let collar = match o.collar {
        Collar::Hood | Collar::BandRib | Collar::Stand => o.collar,
        _ => Collar::None,
    };
    let cape_o = Options {
        sleeve_style: SleeveStyle::SetIn,
        collar,
        cuffs: Cuffs::None,
        hem_band: HemBand::None,
        opening: o.opening,
        pockets: Pockets::None,
        knit: o.knit,
    };
    finish_upper(d, body, &b, &cape_o, None, None, vertices, &top, None)
}

// Tailoring: lapels, buttoned overlaps, an upper collar, welt pockets and a belt.

/// How far a single-breasted front extends past the centre line, metres (on a 1.75 m body):
/// 3.5 cm under notched lapels so the overlap stays lapped during initial assembly, and 2.0 cm
/// under high peaked lapels so the steeper roll line keeps the peak tip clear of the front
/// armhole and upper collar leaf.
const SB_EXTENSION: f64 = 0.035;
const SB_PEAKED_EXTENSION: f64 = 0.02;
/// How far a double-breasted front extends past it (a peacoat's or trench coat's 6.5 to 7.5).
const DB_EXTENSION: f64 = 0.07;
/// How far beyond the neck point the roll line crosses the shoulder line: the upper collar's
/// stand, which the lapel rolls round.
const ROLL_STAND: f64 = 0.025;
/// How far below that crossing the gorge (the collar's seam) meets the roll line.
const GORGE_DROP: f64 = 0.03;
/// The lapel's fold along its roll seam: turned out over the chest, 30° from flat against it,
/// as a shirt collar's fall is turned down (above 180° a fold turns away from the side the
/// faces' normal points to, which on a front wrapped round the body is its inside).
const LAPEL_FOLD_ANGLE: f64 = super::polo::ROLL_FOLD_ANGLE;
/// The roll seam's fold, times the fabric's bending stiffness. Cut on the front and folded by
/// an internal line from flat, the lapel rolled out to anywhere from 12° to 85° from the chest in
/// 0.45 s on the CPU, and at 15 the solver rejected a step (zero separation); started turned
/// over as a piece of its own, at 8 both of the trench coat's lapels stay on the chest.
const LAPEL_FOLD_STRENGTH: f64 = 8.;
/// The tailored collar's stand and fall heights, roll-line inset from the front ends,
/// fold stiffness multiplier, and initial 3D clearance from the avatar and coat shells.
const TAILORED_STAND: f64 = 0.028;
const TAILORED_FALL: f64 = 0.045;
/// How far inside the crescent upper collar's front ends `"roll-line"` stops, metres: avoids
/// sliver triangles where the fold crease approaches `end-a` / `end-b`.
const ROLL_LINE_INSET: f64 = 0.010;
/// Reference bending stiffness multiplier along the one-piece crescent collar's internal
/// `"roll-line"`, calibrated for wool (`bend_warp = 1.8e-4`) and scaled linearly by
/// `0.00018 / bend_warp` (up to 90) for lighter cloths such as cotton (`3e-5`, ~6x softer) so
/// both wool and cotton turn down cleanly.
const COLLAR_FOLD_STRENGTH: f64 = 18.;
/// How far the upper collar starts from the avatar and other panels, metres.
const COLLAR_CLEAR: f64 = 0.015;
/// A coat's buttons and buttonholes, metres.
const COAT_BUTTON: f64 = 0.022;
const COAT_BUTTONHOLE: f64 = 0.003;
/// Half-length of the constrained horizontal button bar on each front panel, metres: vertex-exact
/// tacks sit at its two endpoints (`terms.len() == 2 <= 4`, GPU-exact, 10 mm span).
const BUTTON_BAR_HALF: f64 = 0.005;
/// How far apart a tailored front's rows of buttons are (on a 1.75 m body).
const BUTTON_ROWS: f64 = 0.10;
/// A welt, across and deep (on a 1.75 m body), and how far outside its front it starts.
const WELT: (f64, f64) = (0.14, 0.022);
const WELT_OFFSET: f64 = 0.008;
/// A belt's width (on a 1.75 m body), and how far it starts from the avatar and from every
/// piece round it.
const BELT_WIDTH: f64 = 0.048;
const BELT_CLEAR: f64 = 0.015;
/// How far a belt laid between two rows of buttons stays clear of each (on a 1.75 m body).
const BELT_BUTTON_CLEAR: f64 = 0.01;
/// How far apart the belt's front halves start at the centre front, metres.
const BELT_CENTRE_GAP: f64 = 0.01;
/// How far out a front's belt loop is, as a share of the front's half width at the waist:
/// well clear of a double-breasted overlap, short of the side seam.
const FRONT_LOOP: f64 = 0.7;

/// What cutting a tailored front decided, for the pieces drafted on it.
pub(super) struct Tailoring {
    /// How far each front runs on past the centre line.
    ext: f64,
    /// How far from the centre line the buttons reach.
    button_reach: f64,
    /// The rows of buttons, down the front's frame from the shoulder line.
    rows: Vec<f64>,
}

/// Whether a closed ring of points crosses itself.
fn simple(ring: &[DVec2]) -> bool {
    let n = ring.len();
    let crosses = |a: DVec2, b: DVec2, c: DVec2, e: DVec2| {
        let d1 = (b - a).perp_dot(c - a);
        let d2 = (b - a).perp_dot(e - a);
        let d3 = (e - c).perp_dot(a - c);
        let d4 = (e - c).perp_dot(b - c);
        d1 * d2 < 0. && d3 * d4 < 0.
    };
    (0..n).all(|i| {
        (i + 2..n).all(|j| {
            (i == 0 && j == n - 1)
                || !crosses(ring[i], ring[(i + 1) % n], ring[j], ring[(j + 1) % n])
        })
    })
}

/// Start and end of a piece's outline segment, in its frame.
fn seg_ends(d: &Draft, piece: &str, edge: &str) -> (DVec2, DVec2) {
    let o = &d.piece(piece).outline;
    let i = o
        .iter()
        .position(|sg| sg.name == edge)
        .unwrap_or_else(|| panic!("{piece} has no {edge}"));
    (o[i].at, o[(i + 1) % o.len()].at)
}

/// Points of a drafted piece in the world, where it starts: its outline every `step` and a
/// grid over its inside, bent by its wrap and placed by its placement.
pub(super) fn world_points(d: &Draft, id: &str, step: f64) -> Vec<DVec3> {
    let p = d.piece(id);
    let ring = style::ring(&p.outline);
    let n = ring.len();
    let mut pts: Vec<DVec2> = Vec::new();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let k = (a.distance(b) / step).ceil().max(1.) as usize;
        pts.extend((0..k).map(|j| a.lerp(b, j as f64 / k as f64)));
    }
    let (lo, hi) = ring.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(l, h), q| (l.min(*q), h.max(*q)),
    );
    for i in 0..=((hi.x - lo.x) / step).ceil() as usize {
        for j in 0..=((hi.y - lo.y) / step).ceil() as usize {
            let q = lo + DVec2::new(i as f64 * step, j as f64 * step);
            if inside(&ring, q) {
                pts.push(q);
            }
        }
    }
    let placed = d.sleeves.iter().find(|(s, ..)| s == id);
    let wrap = d.wraps.iter().find(|(s, _)| s == id).map(|w| w.1);
    pts.into_iter()
        .map(|q| {
            let local = DVec3::new(q.x, -q.y, 0.);
            match placed {
                Some((_, pl, w)) => pl.transform(w.map_or(local, |w| w.bend(local))),
                None => p.origin + wrap.map_or(local, |w| w.bend(local)),
            }
        })
        .collect()
}

/// Cuts the shell's open fronts over for a tailored front: each runs on `ext` past the centre
/// line to a straight front edge up to the break point (the top button), and above it along the
/// roll line (`roll-*`, from the break point toward the stand's height beyond the neck point) to
/// the gorge (`gorge-*`) and the neck point. The lapel is a piece of its own (`lapel-right`,
/// `lapel-left`), drafted in the roll line's coordinates as the lapel is cut (its edge to its
/// point, its top to the notch, its gorge back to the roll line), then turned over the roll line
/// onto the chest, where it starts, already folded: it is sewn to the front along the roll line
/// with no ease, and the seam carries a fold ([`LAPEL_FOLD_ANGLE`]) that holds it turned out, as
/// a shirt collar's fall is held on its stand.
///
/// Layers, from the body out, each on the under front's wrap made larger (all of them sharing
/// its centre line) and a simulation layer above the one under it: the under front
/// (`bodice-front-left`, layer 0), its lapel ([`LAYER_GAP`] / 2 out, layer 1), the over front
/// (`bodice-front-right`, the wearer's left, lapped as a man's coat, `LAYER_GAP` out, layer 2)
/// and its lapel (2 × `LAYER_GAP` out, layer 3). The under front's lapel cannot start outside
/// the over front: its roll seam runs under the over front from its break point (on the wearer's
/// left, under the overlap) up to where the two roll lines cross, so it starts between the two
/// fronts, as its foot lies on a coat.
///
/// Buttons are sewn below the break point and fastened to buttonholes by tacks (at the centre
/// and round the rim of each button): one column on the centre line, or two (the over front's
/// buttonholes to the under front's buttons on the wearer's right, the over front's buttons to
/// buttonholes in the under front's extension on the wearer's left).
fn tailor_fronts(
    d: &mut Draft,
    body: &Body,
    b: &Block,
    double: bool,
    lapel: LapelStyle,
    torso: &TorsoWrap,
    fabric: Option<&str>,
) -> Result<Tailoring, String> {
    let s = body.scale();
    let ext = if double {
        DB_EXTENSION
    } else if lapel == LapelStyle::Peaked {
        SB_PEAKED_EXTENSION
    } else {
        SB_EXTENSION
    } * s;
    let (fr, fl) = ("bodice-front-right", "bodice-front-left");
    let front = d.piece(fr).clone();
    let o = &front.outline;
    let find = |name: &str| {
        o.iter()
            .position(|sg| sg.name == name)
            .ok_or_else(|| format!("A tailored front is cut from a shell with a {name}"))
    };
    let (i_sh, i_hem) = (find("shoulder-right")?, find("hem-right")?);
    if i_hem < i_sh + 3 {
        return Err("A tailored front is cut from a shoulder, an armhole and a side".into());
    }
    let neck = o[i_sh].at;
    let shoulder = o[i_sh + 1].at;
    let e = o[i_hem].at.y;
    // The break point: the top button, midway between bust and waist on a double-breasted
    // front, just over the waist on a single-breasted one.
    let wanted = if double {
        0.5 * (b.bust_y + b.waist_y)
    } else {
        b.waist_y - 0.02 * s
    };
    let (lo, hi) = (neck.y + 0.15 * s, e - 0.22 * s);
    if lo > hi {
        return Err(
            "This jacket is too short for lapels above a buttoned front: give a longer length"
                .into(),
        );
    }
    let yb = wanted.clamp(lo, hi);
    let bp = DVec2::new(-ext, yb);
    let along = (shoulder - neck).normalize_or(DVec2::X);
    let roll_top = neck - along * ROLL_STAND * s;
    let dir = (roll_top - bp).normalize();
    // The lapel's side of the roll line as it is cut: toward the front's edge (−x) and up.
    let n = DVec2::new(dir.y, -dir.x);
    let l = bp.distance(roll_top) - GORGE_DROP * s;
    let at = |a: f64, c: f64| bp + dir * a + n * c;
    let gorge = at(l, 0.);
    let extra = if double { 0.01 } else { 0. };
    // The lapel's point and the notch, along the roll line and out from it. Keep single-breasted
    // peaked lapels to 7.4 cm lateral width and 4.0 cm gorge width (matching notched lapels'
    // collar reach while rising 5 cm higher toward the shoulder) so the peak stays clear of the
    // front armhole seam on narrow-shouldered builds.
    let ((ap, cp), (aq, cq)) = match lapel {
        LapelStyle::Notched => (
            (l - 0.045 * s, (0.08 + extra) * s),
            (l - 0.01 * s, (0.04 + extra) * s),
        ),
        LapelStyle::Peaked => (
            (l + 0.005 * s, (0.074 + extra) * s),
            (l - 0.018 * s, (0.04 + extra) * s),
        ),
    };
    let (p, q) = (at(ap, cp), at(aq, cq));
    let q_collar = gorge.lerp(q, 0.54);
    let belly = 0.006 * s;
    let mut right: Vec<Seg> = o[i_sh..=i_hem].to_vec();
    right.push(seg(-ext, e, "front-edge-right"));
    right.push(seg(bp.x, bp.y, "roll-right"));
    right.push(seg(gorge.x, gorge.y, "gorge-right"));
    // The lapel as it is cut, on the far side of the roll line, leaving an unsewn outer notch
    // ledge (`lapel-notch-right`, ~1.1-1.4 cm) outside `lapel-gorge-right` for a crisp V-notch.
    let cut = vec![
        curved(
            bp,
            "lapel-edge-right",
            at(ap / 3., cp / 3. + belly),
            at(2. * ap / 3., 2. * cp / 3. + belly),
        ),
        seg(p.x, p.y, "lapel-top-right"),
        seg(q.x, q.y, "lapel-notch-right"),
        seg(q_collar.x, q_collar.y, "lapel-gorge-right"),
        seg(gorge.x, gorge.y, "lapel-roll-right"),
    ];
    if !simple(&style::ring(&right)) || !simple(&style::ring(&cut)) {
        return Err("This avatar's proportions leave no room for lapels on this front".into());
    }
    // Turned over the roll line onto the chest: reflected across it, its points the other way
    // round so the outline keeps its sense.
    let turn = |v: DVec2| {
        let r = v - bp;
        bp + dir * dir.dot(r) - n * n.dot(r)
    };
    let lapel_r: Vec<Seg> = (0..cut.len())
        .rev()
        .map(|i| Seg {
            at: turn(cut[(i + 1) % cut.len()].at),
            name: cut[i].name.clone(),
            bend: cut[i].bend.map(|[c1, c2]| [turn(c2), turn(c1)]),
        })
        .collect();
    let left = mirror_path(&right, right[0].at);
    let lapel_l = mirror_path(&lapel_r, lapel_r[0].at);
    // The fronts and lapels on the torso's wrap from the centre line, as deep as the front that
    // needs it most, each layer further out all round.
    let origin = DVec3::new(0., front.origin.y, 0.);
    let (wr, zr) = torso.of(true, &right, origin);
    let (wl, zl) = torso.of(true, &left, origin);
    let (under, z_under) = if zr >= zl { (wr, zr) } else { (wl, zl) };
    let out = |k: f64| {
        (
            PanelWrap {
                radius_m: under.radius_m + k * LAYER_GAP,
                half_width_m: under.half_width_m.map(|a| a + k * LAYER_GAP),
                ..under
            },
            DVec3::new(0., front.origin.y, z_under + k * LAYER_GAP),
        )
    };
    d.wraps.retain(|(id, _)| id != fr && id != fl);
    for (id, outline, k, layer) in [
        (fl, &left, 0., 0),
        ("lapel-left", &lapel_l, 0.5, 1),
        (fr, &right, 1., 2),
        ("lapel-right", &lapel_r, 2., 3),
    ] {
        let (wrap, at) = out(k);
        d.wraps.push((id.into(), wrap));
        if let Some(piece) = d.pieces.iter_mut().find(|p| p.id == id) {
            piece.outline = outline.clone();
            piece.origin = at;
            piece.layer = layer;
        } else {
            let mut piece = Piece::new(id, &id.replace('-', " "), outline.clone(), at);
            piece.layer = layer;
            piece.grain = front.grain;
            d.pieces.push(piece);
        }
    }
    let bend_warp = fabric
        .and_then(|f| super::preset_named(f).ok())
        .map_or(0.00003, |p| p.bending[0].max(1e-6));
    // Over a contoured bust (`bust_projection > BUST_DART_PROJECTION`), single-breasted peaked
    // wool lapels keep full `LAPEL_FOLD_STRENGTH` (8.0) against outward breast curvature, while
    // notched and double-breasted fronts use `1.55 * sqrt(0.00003 / bend_warp)` (~5.06 wool / 8.0
    // cotton) so stiff wool does not unlap in mid-air; flat/pectoral chests use `sqrt` (~3.27
    // wool / 8.0 cotton).
    let base_lapel_fold = LAPEL_FOLD_STRENGTH * (0.00003 / bend_warp).sqrt();
    let lapel_fold_strength = if body.bust_projection > super::BUST_DART_PROJECTION {
        if !double && lapel == LapelStyle::Peaked {
            LAPEL_FOLD_STRENGTH
        } else {
            (base_lapel_fold * 1.55).clamp(4.0, 8.0)
        }
    } else {
        base_lapel_fold.clamp(3.0, 8.0)
    };
    // Each lapel sewn to its front along the roll line, folded there.
    for (front_id, lapel_id, side) in [(fr, "lapel-right", "right"), (fl, "lapel-left", "left")] {
        let id = format!("{lapel_id}-roll");
        let a = r(front_id, &format!("roll-{side}"));
        let b = r(lapel_id, &format!("lapel-roll-{side}"));
        let reverse = seg_ends(d, &b.0, &b.1)
            .0
            .distance(seg_ends(d, &a.0, &a.1).0)
            > 1e-9;
        d.sew(&id, vec![a], vec![b], reverse, false);
        d.seam_folds.push((
            id.clone(),
            SeamFold {
                angle: LAPEL_FOLD_ANGLE,
                strength: lapel_fold_strength,
            },
        ));
        d.held.insert(id);
    }
    // Buttons, below the break point.
    let rows: Vec<f64> = (0..if double { 3 } else { 2 })
        .map(|k| yb + 0.015 * s + BUTTON_ROWS * s * f64::from(k))
        .filter(|y| *y <= e - 0.08 * s)
        .collect();
    if rows.is_empty() {
        return Err("This jacket is too short for buttons below its lapels".into());
    }
    let c = (ext - 0.025 * s).max(0.);
    // (x, the button's piece, the buttonhole's).
    let columns: Vec<(f64, &str, &str)> = if double {
        vec![(-c, fl, fr), (c, fr, fl)]
    } else {
        vec![(0., fl, fr)]
    };
    let half = COAT_BUTTON / 2. + 0.0015;
    for (j, (x, on, hole_in)) in columns.iter().enumerate() {
        for (k, y) in rows.iter().enumerate() {
            let centre = DVec2::new(*x, *y);
            let button = format!("front-button-{}-{}", j + 1, k + 1);
            let hole = format!("front-buttonhole-{}-{}", j + 1, k + 1);
            d.trims.push(DraftTrim {
                id: button.clone(),
                piece: (*on).into(),
                kind: TrimKind::Button {
                    center_m: centre,
                    diameter_m: COAT_BUTTON,
                },
            });
            d.trims.push(DraftTrim {
                id: hole.clone(),
                piece: (*hole_in).into(),
                kind: TrimKind::Buttonhole {
                    start_m: centre - DVec2::new(half, 0.),
                    end_m: centre + DVec2::new(half, 0.),
                    width_m: COAT_BUTTONHOLE,
                },
            });
            // Three pairs of vertex-exact tacks (6 tacks / 3000 N/m per button) on notched and
            // double-breasted coats, and two pairs (4 tacks / 2000 N/m) on narrower single-breasted
            // peaked fronts, at both endpoints of the constrained horizontal button bar: keeps lossless
            // exact terms (`terms.len() == 2`).
            let bar_a = centre - DVec2::new(BUTTON_BAR_HALF, 0.);
            let bar_b = centre + DVec2::new(BUTTON_BAR_HALF, 0.);
            let bar_id = format!("button-bar-{}-{}", j + 1, k + 1);
            for host in [*on, *hole_in] {
                d.lines.push((
                    host.into(),
                    InternalLine {
                        id: bar_id.clone(),
                        points: vec![bar_a, bar_b],
                        tangents: vec![DVec2::ZERO; 2],
                        closed: false,
                        group: None,
                    },
                ));
            }
            let reps = if double || lapel == LapelStyle::Notched {
                3
            } else {
                2
            };
            for rep in 1..=reps {
                d.named_tacks.push((
                    format!("{FASTEN_PREFIX}{button}:{hole}:a{rep}"),
                    ((*on).into(), bar_a),
                    ((*hole_in).into(), bar_a),
                ));
                d.named_tacks.push((
                    format!("{FASTEN_PREFIX}{button}:{hole}:b{rep}"),
                    ((*on).into(), bar_b),
                    ((*hole_in).into(), bar_b),
                ));
            }
        }
    }
    d.built.push(format!(
        "the fronts lapped {:.1} cm past the centre, {} button{} in {} below {} lapels rolling \
         from the top button {:.0} cm under the shoulder line",
        ext * 100.,
        rows.len() * columns.len(),
        if rows.len() * columns.len() == 1 {
            ""
        } else {
            "s"
        },
        if double { "two columns" } else { "one column" },
        match lapel {
            LapelStyle::Notched => "notched",
            LapelStyle::Peaked => "peaked",
        },
        yb * 100.
    ));
    Ok(Tailoring {
        ext,
        button_reach: if double { c + COAT_BUTTON / 2. } else { ext },
        rows,
    })
}

/// Redraws the back's neckline as straight lines: each half three chords of its curve, so
/// the upper collar's seam measures exactly as long on both sides.
fn straighten_back_neck(d: &mut Draft, back: &str) -> Result<(), String> {
    let piece = d
        .pieces
        .iter_mut()
        .find(|p| p.id == back)
        .ok_or("the shell has a back")?;
    let o = &mut piece.outline;
    for (name, names) in [
        ("neck-left", ["neck-end-left", "neck-mid-left", "neck-left"]),
        (
            "neck-right",
            ["neck-right", "neck-mid-right", "neck-end-right"],
        ),
    ] {
        let i = o
            .iter()
            .position(|sg| sg.name == name)
            .ok_or("the back has a neckline")?;
        let (a, z) = (o[i].at, o[(i + 1) % o.len()].at);
        let point = |t: f64| match o[i].bend {
            Some([c1, c2]) => style::cubic(a, c1, c2, z, t),
            None => a.lerp(z, t),
        };
        let (p1, p2) = (point(1. / 3.), point(2. / 3.));
        o.splice(
            i..=i,
            [
                seg(a.x, a.y, names[0]),
                seg(p1.x, p1.y, names[1]),
                seg(p2.x, p2.y, names[2]),
            ],
        );
    }
    Ok(())
}

/// Sample points of a 2D polygon outline (edges + interior grid) for 3D clearance checks.
fn piece_samples(outline: &[Seg], step: f64) -> Vec<DVec2> {
    let ring = style::ring(outline);
    let n = ring.len();
    let mut pts = Vec::new();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let k = (a.distance(b) / step).ceil().max(1.) as usize;
        pts.extend((0..k).map(|j| a.lerp(b, j as f64 / k as f64)));
    }
    let (lo, hi) = ring.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(l, h), q| (l.min(*q), h.max(*q)),
    );
    for i in 0..=((hi.x - lo.x) / step).ceil() as usize {
        for j in 0..=((hi.y - lo.y) / step).ceil() as usize {
            let q = lo + DVec2::new(i as f64 * step, j as f64 * step);
            if inside(&ring, q) {
                pts.push(q);
            }
        }
    }
    pts
}

/// Outward-flaring upright elliptical ring round the neck for the one-piece crescent tailored
/// `collar-upper`. Returns `(placement, wrap)` keeping every sample of `upper_outline` at least
/// [`COLLAR_CLEAR`] from the avatar and `others` (`bodice-*`, `lapel-*`, `sleeve-*`), while
/// leaning the top `free` edge slightly outward via `taper_per_m` so the internal `"roll-line"`
/// folds smoothly down onto the shoulders and lapels without OGC pinch.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn tailored_collar_ring(
    body: &Body,
    vertices: Option<&[DVec3]>,
    others: &[DVec3],
    upper_outline: &[Seg],
    upper_axis: f64,
    upper_width: f64,
    upper_max_v: f64,
    top: f64,
) -> (Placement, PanelWrap) {
    let s = body.scale();
    // Conical outward tilt: bottom `attach` edge (`v ≈ upper_max_v`) is slightly narrower than the
    // upper `free` edge (`v = 0..`), pre-leaning the fall outward without excessive shrink at the
    // crescent wings.
    let taper = 1.4_f64;
    let k_min = (1. - taper * upper_max_v).clamp(0.75, 1.0);
    let make = |a: f64, b: f64, zc: f64, ring_top: f64| {
        (
            Placement {
                translation: DVec3::new(upper_axis, ring_top, zc - b),
                rotation_degrees: DVec3::new(0., 180., 0.),
            },
            PanelWrap {
                axis_x_m: upper_axis,
                radius_m: b,
                max_angle_degrees: 180.,
                half_width_m: Some(a),
                taper_per_m: Some(taper),
            },
        )
    };
    let base = body.shoulder_y;
    let neck: Vec<DVec3> = vertices
        .unwrap_or_default()
        .iter()
        .filter(|v| v.y > base && v.y < base + 0.12 * s && v.x.abs() < 0.09 * s)
        .copied()
        .collect();
    let (ax, front, back) = if neck.is_empty() {
        let zc = (body.torso_z[0] + body.torso_z[1]) / 2.;
        let zc = if zc.is_finite() { zc } else { 0. };
        (0.06 * s, zc + 0.06 * s, zc - 0.06 * s)
    } else {
        neck.iter()
            .fold((0f64, f64::NEG_INFINITY, f64::INFINITY), |(x, f, k), v| {
                (x.max(v.x.abs()), f.max(v.z), k.min(v.z))
            })
    };
    let perimeter = |a: f64, b: f64| {
        let h = ((a - b) / (a + b)).powi(2);
        std::f64::consts::PI * (a + b) * (1. + 3. * h / (10. + (4. - 3. * h).sqrt()))
    };
    let near: Vec<DVec3> = vertices
        .unwrap_or_default()
        .iter()
        .chain(others)
        .filter(|v| v.y > base - 0.12 && v.y < top + upper_max_v + 0.18 && v.x.abs() < 0.42)
        .copied()
        .collect();
    let upper_pts = piece_samples(upper_outline, 0.010);
    let clear = |(placement, wrap): &(Placement, PanelWrap)| {
        let least = COLLAR_CLEAR * COLLAR_CLEAR;
        upper_pts.iter().all(|p| {
            let w = placement.transform(wrap.bend(DVec3::new(p.x, -p.y, 0.)));
            near.iter().all(|v| v.distance_squared(w) >= least)
        })
    };
    let a0 = ax + COLLAR_CLEAR + 0.008;
    let b0 = (front - back) / 2. + COLLAR_CLEAR + 0.008;
    let zc0 = (front + back) / 2.;
    for lift in [0.014, 0.024, 0.036, 0.050, 0.066, 0.084] {
        for grow in 0..24 {
            let g = 0.005 * f64::from(grow);
            let (mut a, mut b) = (a0 + g, b0 + g);
            while perimeter(a * k_min, b * k_min) < upper_width + 0.02 {
                a += 0.002;
                b += 0.002;
            }
            for forward in [0, 1, -1, 2, -2, 3, 4] {
                let candidate = make(
                    a,
                    b,
                    zc0 + 0.008 * f64::from(forward),
                    top + upper_max_v + lift,
                );
                if clear(&candidate) {
                    return candidate;
                }
            }
        }
    }
    make(a0 + 0.035, b0 + 0.035, zc0, top + upper_max_v + 0.09)
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn tailored_collar_ring_notched(
    body: &Body,
    vertices: Option<&[DVec3]>,
    others: &[DVec3],
    upper_outline: &[Seg],
    upper_axis: f64,
    upper_width: f64,
    upper_max_v: f64,
    top: f64,
) -> (Placement, PanelWrap) {
    let s = body.scale();
    let taper = 1.5_f64;
    let k_min = (1. - taper * upper_max_v).clamp(0.75, 1.0);
    let make = |a: f64, b: f64, zc: f64, ring_top: f64| {
        (
            Placement {
                translation: DVec3::new(upper_axis, ring_top, zc - b),
                rotation_degrees: DVec3::new(0., 180., 0.),
            },
            PanelWrap {
                axis_x_m: upper_axis,
                radius_m: b,
                max_angle_degrees: 180.,
                half_width_m: Some(a),
                taper_per_m: Some(taper),
            },
        )
    };
    let base = body.shoulder_y;
    let neck: Vec<DVec3> = vertices
        .unwrap_or_default()
        .iter()
        .filter(|v| v.y > base && v.y < base + 0.12 * s && v.x.abs() < 0.09 * s)
        .copied()
        .collect();
    let (ax, front, back) = if neck.is_empty() {
        let zc = (body.torso_z[0] + body.torso_z[1]) / 2.;
        let zc = if zc.is_finite() { zc } else { 0. };
        (0.06 * s, zc + 0.06 * s, zc - 0.06 * s)
    } else {
        neck.iter()
            .fold((0f64, f64::NEG_INFINITY, f64::INFINITY), |(x, f, k), v| {
                (x.max(v.x.abs()), f.max(v.z), k.min(v.z))
            })
    };
    let perimeter = |a: f64, b: f64| {
        let h = ((a - b) / (a + b)).powi(2);
        std::f64::consts::PI * (a + b) * (1. + 3. * h / (10. + (4. - 3. * h).sqrt()))
    };
    let near: Vec<DVec3> = vertices
        .unwrap_or_default()
        .iter()
        .chain(others)
        .filter(|v| v.y > base - 0.12 && v.y < top + upper_max_v + 0.18 && v.x.abs() < 0.42)
        .copied()
        .collect();
    let upper_pts = piece_samples(upper_outline, 0.010);
    let clear = |(placement, wrap): &(Placement, PanelWrap)| {
        let least = COLLAR_CLEAR * COLLAR_CLEAR;
        upper_pts.iter().all(|p| {
            let w = placement.transform(wrap.bend(DVec3::new(p.x, -p.y, 0.)));
            near.iter().all(|v| v.distance_squared(w) >= least)
        })
    };
    let a0 = ax + COLLAR_CLEAR + 0.008;
    let b0 = (front - back) / 2. + COLLAR_CLEAR + 0.008;
    let zc0 = (front + back) / 2.;
    for lift in [0.014, 0.024, 0.036, 0.050, 0.066, 0.084] {
        for grow in 0..24 {
            let g = 0.005 * f64::from(grow);
            let (mut a, mut b) = (a0 + g, b0 + g);
            while perimeter(a * k_min, b * k_min) < upper_width + 0.02 {
                a += 0.002;
                b += 0.002;
            }
            for forward in [0, 1, -1, 2, -2, 3, 4] {
                let candidate = make(
                    a,
                    b,
                    zc0 + 0.008 * f64::from(forward),
                    top + upper_max_v + lift,
                );
                if clear(&candidate) {
                    return candidate;
                }
            }
        }
    }
    make(a0 + 0.035, b0 + 0.035, zc0, top + upper_max_v + 0.09)
}

#[inline(never)]
fn lapel_collar_double(
    d: &mut Draft,
    body: &Body,
    vertices: Option<&[DVec3]>,
    _t: &Tailoring,
    fabric: Option<&str>,
) -> Result<(), String> {
    let s = body.scale();
    let (fr, fl, bk) = ("bodice-front-right", "bodice-front-left", "bodice-back");
    straighten_back_neck(d, bk)?;
    // Full neckline + inner gorge chain from the left lapel's notch ledge round the back to the right's.
    let mut chain = vec![r("lapel-left", "lapel-gorge-left"), r(fl, "gorge-left")];
    let neck_l = seg_ends(d, bk, "neck-end-left").0;
    let neck_r = seg_ends(d, bk, "neck-end-right").1;
    let (g0, g1) = seg_ends(d, fl, "gorge-left");
    let gorge_l = if g1.distance(neck_l) < 1e-9 {
        g0
    } else {
        d.reversed.insert(r(fl, "gorge-left"));
        g1
    };
    if seg_ends(d, "lapel-left", "lapel-gorge-left")
        .0
        .distance(gorge_l)
        < 1e-9
    {
        d.reversed.insert(r("lapel-left", "lapel-gorge-left"));
    }
    for edge in [
        "neck-end-left",
        "neck-mid-left",
        "neck-left",
        "neck-right",
        "neck-mid-right",
        "neck-end-right",
    ] {
        chain.push(r(bk, edge));
    }
    chain.push(r(fr, "gorge-right"));
    chain.push(r("lapel-right", "lapel-gorge-right"));
    let (g0, g1) = seg_ends(d, fr, "gorge-right");
    let gorge_r = if g0.distance(neck_r) < 1e-9 {
        g1
    } else {
        d.reversed.insert(r(fr, "gorge-right"));
        g0
    };
    if seg_ends(d, "lapel-right", "lapel-gorge-right")
        .1
        .distance(gorge_r)
        < 1e-9
    {
        d.reversed.insert(r("lapel-right", "lapel-gorge-right"));
    }
    let length = chain_length(d, &chain);
    let lg_l = chain_length(d, &[r("lapel-left", "lapel-gorge-left")]);
    let lg_r = chain_length(d, &[r("lapel-right", "lapel-gorge-right")]);
    let neck_len = (length - lg_l - lg_r).max(0.01);
    let stand = TAILORED_STAND * s;
    let fall = TAILORED_FALL * s;
    let depth = stand + fall;
    // Construct the crescent around center (0, 0) in `(x, y)` with `y = -r * cos(theta)` so CB
    // (`theta = 0`) sits highest and `attach` sits at smaller radius `r_in` than `free` (`r_out`),
    // automatically expanding the outer fall circumference round the shoulders.
    let half_neck_angle = 26f64.to_radians();
    let step_n = half_neck_angle / 2.;
    let r_in = (neck_len / 4.) / (2. * (step_n / 2.).sin());
    let r_roll = r_in + stand;
    let r_out = r_in + depth;
    let d_l = 2. * (lg_l / (2. * r_in)).min(0.45).asin();
    let d_r = 2. * (lg_r / (2. * r_in)).min(0.45).asin();
    let th_l = half_neck_angle + d_l;
    let th_r = -(half_neck_angle + d_r);
    let notch_cut = 0.030 * s;
    let d_free_l = (th_l - notch_cut / r_out).max(step_n + 0.02);
    let d_free_r = (th_r + notch_cut / r_out).min(-(step_n + 0.02));
    let polar = |r: f64, th: f64| DVec2::new(r * th.sin(), -r * th.cos());
    let raw_outline = vec![
        (polar(r_out, d_free_r), "free-right"),
        (polar(r_out, 0.5 * d_free_r), "free-back-right"),
        (polar(r_out, 0.), "free-back-left"),
        (polar(r_out, 0.5 * d_free_l), "free-left"),
        (polar(r_out, d_free_l), "end-b"),
        (polar(r_in, th_l), "attach-left"),
        (polar(r_in, 2. * step_n), "attach-back-l2"),
        (polar(r_in, step_n), "attach-back-l1"),
        (polar(r_in, 0.), "attach-back-r1"),
        (polar(r_in, -step_n), "attach-back-r2"),
        (polar(r_in, -2. * step_n), "attach-right"),
        (polar(r_in, th_r), "end-a"),
    ];
    let roll_a_th = th_r + (stand / depth) * (d_free_r - th_r);
    let roll_b_th = th_l + (stand / depth) * (d_free_l - th_l);
    let inset_th = ROLL_LINE_INSET / r_roll;
    let roll_lo = roll_a_th + inset_th;
    let roll_hi = roll_b_th - inset_th;
    let roll_pts: Vec<DVec2> = (0..7)
        .map(|k| {
            let t = f64::from(k) / 6.;
            polar(r_roll, roll_lo + (roll_hi - roll_lo) * t)
        })
        .collect();
    let (lo, hi) = raw_outline
        .iter()
        .map(|(p, _)| *p)
        .chain(roll_pts.iter().copied())
        .fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(l, h), p| (l.min(p), h.max(p)),
        );
    let shift = DVec2::new(0.01 - lo.x, -lo.y);
    let upper_axis = shift.x;
    let upper_width = (hi.x - lo.x).max(length);
    let upper_max_v = hi.y + shift.y;
    let upper_outline: Vec<Seg> = raw_outline
        .into_iter()
        .map(|(p, name)| {
            let q = p + shift;
            seg(q.x, q.y, name)
        })
        .collect();
    if !simple(&style::ring(&upper_outline)) {
        return Err("This avatar's proportions leave no room for a tailored collar".into());
    }
    let top = [fr, fl, bk, "lapel-right", "lapel-left"]
        .iter()
        .map(|id| {
            let p = d.piece(id);
            p.origin.y - top_of(p)
        })
        .fold(f64::NEG_INFINITY, f64::max);
    let other_ids: Vec<String> = d
        .sleeves
        .iter()
        .map(|(id, ..)| id.clone())
        .chain(d.wraps.iter().map(|(id, _)| id.clone()))
        .collect();
    let others: Vec<DVec3> = other_ids
        .iter()
        .flat_map(|id| world_points(d, id, 0.015))
        .collect();
    let (upper_pl, upper_wrap) = tailored_collar_ring(
        body,
        vertices,
        &others,
        &upper_outline,
        upper_axis,
        upper_width,
        upper_max_v,
        top,
    );
    let upper_id = "collar-upper";
    let mut upper_piece = Piece::new(upper_id, "upper collar", upper_outline, DVec3::ZERO);
    // Keep the one-piece collar on layer 3 (above fronts and flush with the outer lapel) so
    // neither wing traps under the over front.
    upper_piece.layer = 3;
    d.pieces.push(upper_piece);
    d.sleeves
        .push((upper_id.into(), upper_pl, Some(upper_wrap)));
    d.sew(
        "collar-upper-attach",
        chain,
        vec![
            r(upper_id, "attach-left"),
            r(upper_id, "attach-back-l2"),
            r(upper_id, "attach-back-l1"),
            r(upper_id, "attach-back-r1"),
            r(upper_id, "attach-back-r2"),
            r(upper_id, "attach-right"),
        ],
        false,
        false,
    );
    d.lines.push((
        upper_id.into(),
        InternalLine {
            id: "roll-line".into(),
            points: roll_pts.into_iter().map(|p| p + shift).collect(),
            tangents: vec![DVec2::ZERO; 7],
            closed: false,
            group: None,
        },
    ));
    let bend_warp = fabric
        .and_then(|f| super::preset_named(f).ok())
        .map_or(0.00003, |p| p.bending[0].max(1e-6));
    let fold_strength = (COLLAR_FOLD_STRENGTH * (0.00018 / bend_warp)).clamp(16.0, 90.0);
    d.line_folds.push(LineFold {
        panel: upper_id.into(),
        line: "roll-line".into(),
        angle: LAPEL_FOLD_ANGLE,
        strength: fold_strength,
    });
    d.meshing_edge.insert(upper_id.into(), 0.012);
    for seam in ["collar-upper-attach", "shoulder-right", "shoulder-left"] {
        d.held.insert(seam.into());
    }
    for seam in ["side-right", "side-left"] {
        d.snug.insert(seam.into());
    }
    d.built.push(format!(
        "a curved crescent tailored collar ({:.1} cm stand, {:.1} cm fall folded along an \
         internal roll line, {:.0} cm along the neckline and gorges)",
        stand * 100.,
        fall * 100.,
        length * 100.
    ));
    Ok(())
}

/// One-piece curved crescent tailored collar (`collar-upper`, `layer = 3`) with an internal curved
/// `"roll-line"` [`LineFold`] (`330°`, [`COLLAR_FOLD_STRENGTH`]): shares exact mesh vertices across
/// the fold crease so OGC topologically excludes adjacent triangles across the stand/fall bend.
/// Front free corners step back slightly from `attach-*` above `lapel-notch-*`, opening a visible
/// V-notch above each lapel while arching outward along `"free-*"` so wool and cotton lie flat
/// over the shoulders without circumferential compression.
fn lapel_collar(
    d: &mut Draft,
    body: &Body,
    vertices: Option<&[DVec3]>,
    _t: &Tailoring,
    double: bool,
    lapel: LapelStyle,
    fabric: Option<&str>,
) -> Result<(), String> {
    if double {
        return lapel_collar_double(d, body, vertices, _t, fabric);
    }
    let s = body.scale();
    let (fr, fl, bk) = ("bodice-front-right", "bodice-front-left", "bodice-back");
    straighten_back_neck(d, bk)?;
    // Full neckline + inner gorge chain from the left lapel's notch ledge round the back to the right's.
    let mut chain = vec![r("lapel-left", "lapel-gorge-left"), r(fl, "gorge-left")];
    let neck_l = seg_ends(d, bk, "neck-end-left").0;
    let neck_r = seg_ends(d, bk, "neck-end-right").1;
    let (g0, g1) = seg_ends(d, fl, "gorge-left");
    let gorge_l = if g1.distance(neck_l) < 1e-9 {
        g0
    } else {
        d.reversed.insert(r(fl, "gorge-left"));
        g1
    };
    if seg_ends(d, "lapel-left", "lapel-gorge-left")
        .0
        .distance(gorge_l)
        < 1e-9
    {
        d.reversed.insert(r("lapel-left", "lapel-gorge-left"));
    }
    for edge in [
        "neck-end-left",
        "neck-mid-left",
        "neck-left",
        "neck-right",
        "neck-mid-right",
        "neck-end-right",
    ] {
        chain.push(r(bk, edge));
    }
    chain.push(r(fr, "gorge-right"));
    chain.push(r("lapel-right", "lapel-gorge-right"));
    let (g0, g1) = seg_ends(d, fr, "gorge-right");
    let gorge_r = if g0.distance(neck_r) < 1e-9 {
        g1
    } else {
        d.reversed.insert(r(fr, "gorge-right"));
        g0
    };
    if seg_ends(d, "lapel-right", "lapel-gorge-right")
        .1
        .distance(gorge_r)
        < 1e-9
    {
        d.reversed.insert(r("lapel-right", "lapel-gorge-right"));
    }
    let length = chain_length(d, &chain);
    let lg_l = chain_length(d, &[r("lapel-left", "lapel-gorge-left")]);
    let lg_r = chain_length(d, &[r("lapel-right", "lapel-gorge-right")]);
    let neck_len = (length - lg_l - lg_r).max(0.01);
    let notched_sb = lapel == LapelStyle::Notched;
    let stand_back = (if notched_sb { 0.026 } else { TAILORED_STAND }) * s;
    let stand_front = (if notched_sb { 0.017 } else { 0.024 }) * s;
    // Construct the crescent around center (0, 0): single-breasted notched coats use a gentle `30°`
    // sweep with tapered stand (`2.6 -> 1.7 cm`, fall `4.5 -> 4.9 cm`) so front collar wings lie
    // flat over the collarbones; single-breasted peaked (`2.8 -> 2.4 cm`, `3.2 cm` notch cut) coats
    // keep the `26°` arc (`4.5 cm` fall) so front wings drop cleanly without catching peaked tips.
    let half_neck_angle = (if notched_sb { 30.0_f64 } else { 26.0_f64 }).to_radians();
    let step_n = half_neck_angle / 2.;
    let r_in = (neck_len / 4.) / (2. * (step_n / 2.).sin());
    let d_l = 2. * (lg_l / (2. * r_in)).min(0.45).asin();
    let d_r = 2. * (lg_r / (2. * r_in)).min(0.45).asin();
    let th_l = half_neck_angle + d_l;
    let th_r = -(half_neck_angle + d_r);
    let th_end = (half_neck_angle + d_l.max(d_r)).max(1e-6);
    let stand_at = |th: f64| {
        let u = (th.abs() / th_end).clamp(0., 1.);
        stand_front + (stand_back - stand_front) * 0.5 * (1. + (std::f64::consts::PI * u).cos())
    };
    let fall_extra = if notched_sb { 0.004 } else { 0.0 };
    let fall_at = |th: f64| {
        if fall_extra == 0.0 {
            TAILORED_FALL * s
        } else {
            let u = (th.abs() / th_end).clamp(0., 1.);
            (TAILORED_FALL + fall_extra * u) * s
        }
    };
    let notch_cut = (if notched_sb { 0.029 } else { 0.032 }) * s;
    let out_r = |th: f64| r_in + stand_at(th) + fall_at(th);
    let d_free_l = (th_l - notch_cut / out_r(th_l)).max(step_n + 0.02);
    let d_free_r = (th_r + notch_cut / out_r(th_r)).min(-(step_n + 0.02));
    let polar = |r: f64, th: f64| DVec2::new(r * th.sin(), -r * th.cos());
    let out_pt = |th: f64| polar(out_r(th), th);
    let raw_outline = vec![
        (out_pt(d_free_r), "free-right"),
        (out_pt(0.5 * d_free_r), "free-back-right"),
        (out_pt(0.), "free-back-left"),
        (out_pt(0.5 * d_free_l), "free-left"),
        (out_pt(d_free_l), "end-b"),
        (polar(r_in, th_l), "attach-left"),
        (polar(r_in, 2. * step_n), "attach-back-l2"),
        (polar(r_in, step_n), "attach-back-l1"),
        (polar(r_in, 0.), "attach-back-r1"),
        (polar(r_in, -step_n), "attach-back-r2"),
        (polar(r_in, -2. * step_n), "attach-right"),
        (polar(r_in, th_r), "end-a"),
    ];
    let stand_l = stand_at(th_l);
    let stand_r = stand_at(th_r);
    let roll_a_th = th_r + (stand_r / (stand_r + fall_at(th_r))) * (d_free_r - th_r);
    let roll_b_th = th_l + (stand_l / (stand_l + fall_at(th_l))) * (d_free_l - th_l);
    let inset_th = ROLL_LINE_INSET / (r_in + 0.5 * (stand_back + stand_front));
    let roll_lo = roll_a_th + inset_th;
    let roll_hi = roll_b_th - inset_th;
    let roll_pts: Vec<DVec2> = (0..7)
        .map(|k| {
            let t = f64::from(k) / 6.;
            let th = roll_lo + (roll_hi - roll_lo) * t;
            polar(r_in + stand_at(th), th)
        })
        .collect();
    let (lo, hi) = raw_outline
        .iter()
        .map(|(p, _)| *p)
        .chain(roll_pts.iter().copied())
        .fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(l, h), p| (l.min(p), h.max(p)),
        );
    let shift = DVec2::new(0.01 - lo.x, -lo.y);
    let upper_axis = shift.x;
    let upper_width = (hi.x - lo.x).max(length);
    let upper_max_v = hi.y + shift.y;
    let upper_outline: Vec<Seg> = raw_outline
        .into_iter()
        .map(|(p, name)| {
            let q = p + shift;
            seg(q.x, q.y, name)
        })
        .collect();
    if !simple(&style::ring(&upper_outline)) {
        return Err("This avatar's proportions leave no room for a tailored collar".into());
    }
    let top = [fr, fl, bk, "lapel-right", "lapel-left"]
        .iter()
        .map(|id| {
            let p = d.piece(id);
            p.origin.y - top_of(p)
        })
        .fold(f64::NEG_INFINITY, f64::max);
    let other_ids: Vec<String> = d
        .sleeves
        .iter()
        .map(|(id, ..)| id.clone())
        .chain(d.wraps.iter().map(|(id, _)| id.clone()))
        .collect();
    let others: Vec<DVec3> = other_ids
        .iter()
        .flat_map(|id| world_points(d, id, 0.015))
        .collect();
    let (upper_pl, upper_wrap) = if notched_sb {
        tailored_collar_ring_notched(
            body,
            vertices,
            &others,
            &upper_outline,
            upper_axis,
            upper_width,
            upper_max_v,
            top,
        )
    } else {
        tailored_collar_ring(
            body,
            vertices,
            &others,
            &upper_outline,
            upper_axis,
            upper_width,
            upper_max_v,
            top,
        )
    };
    let upper_id = "collar-upper";
    let mut upper_piece = Piece::new(upper_id, "upper collar", upper_outline, DVec3::ZERO);
    // Keep the one-piece collar on layer 3 (above fronts and flush with the outer lapel) so
    // neither wing traps under the over front.
    upper_piece.layer = 3;
    d.pieces.push(upper_piece);
    d.sleeves
        .push((upper_id.into(), upper_pl, Some(upper_wrap)));
    d.sew(
        "collar-upper-attach",
        chain,
        vec![
            r(upper_id, "attach-left"),
            r(upper_id, "attach-back-l2"),
            r(upper_id, "attach-back-l1"),
            r(upper_id, "attach-back-r1"),
            r(upper_id, "attach-back-r2"),
            r(upper_id, "attach-right"),
        ],
        false,
        false,
    );
    d.lines.push((
        upper_id.into(),
        InternalLine {
            id: "roll-line".into(),
            points: roll_pts.into_iter().map(|p| p + shift).collect(),
            tangents: vec![DVec2::ZERO; 7],
            closed: false,
            group: None,
        },
    ));
    let bend_warp = fabric
        .and_then(|f| super::preset_named(f).ok())
        .map_or(0.00003, |p| p.bending[0].max(1e-6));
    let fold_strength = (COLLAR_FOLD_STRENGTH * (0.00018 / bend_warp)).clamp(16.0, 90.0);
    d.line_folds.push(LineFold {
        panel: upper_id.into(),
        line: "roll-line".into(),
        angle: LAPEL_FOLD_ANGLE,
        strength: fold_strength,
    });
    d.meshing_edge.insert(upper_id.into(), 0.012);
    for seam in ["collar-upper-attach", "shoulder-right", "shoulder-left"] {
        d.held.insert(seam.into());
    }
    for seam in ["side-right", "side-left"] {
        d.snug.insert(seam.into());
    }
    if notched_sb {
        for seam in [
            "sleeve-right-front",
            "sleeve-left-front",
            "sleeve-right-back",
            "sleeve-left-back",
        ] {
            d.snug.insert(seam.into());
        }
    }
    d.built.push(format!(
        "a curved crescent tailored collar ({:.1}-{:.1} cm tapered stand, {:.1} cm fall folded \
         along an internal roll line, {:.0} cm along the neckline and gorges)",
        stand_front * 100.,
        stand_back * 100.,
        fall_at(0.) * 100.,
        length * 100.
    ));
    Ok(())
}

/// Welt pockets on the lower fronts, a little above the hip: each welt ([`WELT`]) is cut in
/// the front's frame where it lies, starts [`WELT_OFFSET`] outside it on its wrap made that
/// much larger and on the simulation layer above it, is stitched along its ends and bottom
/// to an internal line on the front (exactly as long), and is meshed near its own height
/// (one row of triangles, open at the top like a patch pocket). Clear of the buttons and the
/// over front's edge, and 3 cm in from the side seam; a front with no room is left without
/// one, with a note.
fn welt_pockets(d: &mut Draft, body: &Body, t: Option<&Tailoring>) {
    let s = body.scale();
    let (ww, wh) = (WELT.0 * s, WELT.1 * s);
    // On the under front, the over front's edge lies `ext` past the centre: a welt within a
    // couple of centimetres of it held the edge (and the buttons near it) off the under front.
    let inner = t.map_or(0.02 * s, |t| t.button_reach.max(t.ext) + 0.04 * s);
    let mut made = 0;
    for (host, side, sign) in [
        ("bodice-front-right", "right", 1.),
        ("bodice-front-left", "left", -1.),
    ] {
        let p = d.piece(host).clone();
        let wrap = d.wraps.iter().find(|(id, _)| id == host).map(|w| w.1);
        let side_seg = p
            .outline
            .iter()
            .position(|q| q.name == format!("side-{side}"));
        let (Some(wrap), Some(i)) = (wrap, side_seg) else {
            continue;
        };
        let (a, z) = (p.outline[i].at, p.outline[(i + 1) % p.outline.len()].at);
        let side_x = |y: f64| {
            let u = ((y - a.y) / (z.y - a.y)).clamp(0., 1.);
            (a.x + (z.x - a.x) * u).abs()
        };
        let e = a.y.max(z.y);
        let yc = (body.shoulder_y - body.hip_y - 0.02 * s).min(e - 0.07 * s);
        let (y0, y1) = (yc - wh / 2., yc + wh / 2.);
        let outer = side_x(y0).min(side_x(y1)) - 0.03 * s;
        if outer - inner < ww {
            d.notes.push(format!(
                "There is no room for a welt pocket on the {} front: left out",
                if sign > 0. { "left" } else { "right" }
            ));
            continue;
        }
        let xc = (0.55 * side_x(yc)).clamp(inner + ww / 2., outer - ww / 2.);
        let (x0, x1) = if sign > 0. {
            (xc - ww / 2., xc + ww / 2.)
        } else {
            (-xc - ww / 2., -xc + ww / 2.)
        };
        let id = format!("welt-{side}");
        let mut welt = Piece::new(
            &id,
            &format!("welt {side}"),
            vec![
                seg(x0, y0, "top"),
                seg(x1, y0, "end-b"),
                seg(x1, y1, "bottom"),
                seg(x0, y1, "end-a"),
            ],
            p.origin + DVec3::Z * WELT_OFFSET,
        );
        welt.layer = p.layer + 1;
        welt.grain = p.grain;
        d.pieces.push(welt);
        d.wraps.push((
            id.clone(),
            PanelWrap {
                radius_m: wrap.radius_m + WELT_OFFSET,
                half_width_m: wrap.half_width_m.map(|a| a + WELT_OFFSET),
                ..wrap
            },
        ));
        // The stitching on the front: the welt's right end, bottom and left end.
        let line = format!("{id}-line");
        d.lines.push((
            host.into(),
            InternalLine {
                id: line.clone(),
                points: vec![
                    DVec2::new(x1, y0),
                    DVec2::new(x1, y1),
                    DVec2::new(x0, y1),
                    DVec2::new(x0, y0),
                ],
                tangents: vec![DVec2::ZERO; 4],
                closed: false,
                group: None,
            },
        ));
        d.sew(
            &format!("{id}-stitch"),
            vec![r(&id, "end-b"), r(&id, "bottom"), r(&id, "end-a")],
            vec![r(host, &line)],
            false,
            false,
        );
        // Mesh the welt near its own height (one row of triangles, no interior vertices) and
        // leave its top edge open like a patch pocket: at 7 mm with top tacks the fine interior
        // vertices fought OGC self-contact against the coarser front and rolled hip-length
        // blazer fronts upward onto the chest.
        d.meshing_edge.insert(id, 0.018);
        made += 1;
    }
    if made > 0 {
        d.built.push(format!(
            "{} welt pocket{} {:.0} × {:.1} cm on the lower fronts",
            made,
            if made == 1 { "" } else { "s" },
            ww * 100.,
            wh * 100.
        ));
    }
}

/// A belt round the coat at the waist: as long as the closed shell is round there (the back's
/// and the fronts' half widths, twice) plus `2π` × [`LAYER_GAP`] for the over front it rides
/// on, [`BELT_WIDTH`] wide, at the waist or, on a buttoned front, midway between the two rows
/// of buttons round it. It is cut in three interfaced pieces: the back's (`belt`), its middle
/// at the centre back, and a half for each front, closed at the centre front
/// (`belt-closing`) and sewn to the back's piece at the sides (`belt-side-*`), each piece as
/// long as the shell is round under it. They start on an upright elliptical ring round the
/// coat, grown from round the outermost front and the back until it is [`BELT_CLEAR`] from
/// the avatar and from every piece drafted (sleeves and cuffs too), on the simulation layer
/// above the fronts: the shell starts far wider than its waist, and a belt cut to the waist
/// covers the ring's front and back but not its sides, so its gaps are there, outside the
/// shell's open side seams. (Cut in one piece, its middle at the centre back, its closing
/// pulled its ends across the front through the side seams before they closed, and the belt
/// ended under the fronts.) It is tacked to the back at its centre and near its sides and to
/// each front outside the overlap (belt loops). Where the arms leave no room for it, it is
/// left out with a note.
fn belt(
    d: &mut Draft,
    body: &Body,
    b: &Block,
    vertices: Option<&[DVec3]>,
    torso: &TorsoWrap,
    t: Option<&Tailoring>,
) {
    let s = body.scale();
    let w = BELT_WIDTH * s;
    // Its middle line, down the fronts' frame from the shoulder line: at the waist, or midway
    // between the two rows of buttons round it where the belt clears both buttons by
    // [`BELT_BUTTON_CLEAR`] (lying on a button's edge, it pried that button's layers apart).
    let waist = body.shoulder_y - body.waist_y;
    let room = w + COAT_BUTTON + 2. * BELT_BUTTON_CLEAR * s;
    let yf = t
        .into_iter()
        .flat_map(|t| t.rows.windows(2))
        .filter(|r| r[1] - r[0] >= room && r[0] <= waist && waist <= r[1])
        .map(|r| (r[0] + r[1]) / 2.)
        .next()
        .unwrap_or(waist);
    let top = body.shoulder_y - yf + w / 2.;
    // A piece's half width at the belt's middle line: how far out its `side-right` edge is.
    let half_width = |id: &str| {
        let o = &d.piece(id).outline;
        o.iter()
            .position(|q| q.name == "side-right")
            .map_or(b.chest, |i| {
                let (p, q) = (o[i].at, o[(i + 1) % o.len()].at);
                let u = ((yf - p.y) / (q.y - p.y)).clamp(0., 1.);
                (p.x + (q.x - p.x) * u).abs()
            })
    };
    let (xs, xf) = (half_width("bodice-back"), half_width("bodice-front-right"));
    // Round the closed shell at the waist (the back's and the fronts' half widths there, twice:
    // the coat has no waist shaping) with one layer's gap of ease, as the belt rides over the
    // over front.
    let shell_waist = 2. * (xs + xf);
    let length = shell_waist + std::f64::consts::TAU * LAYER_GAP;
    let (lo, hi) = (top - w - BELT_CLEAR - 0.01, top + BELT_CLEAR + 0.01);
    let fr = "bodice-front-right";
    let front_z = d.piece(fr).origin.z;
    let back_z = d.piece("bodice-back").origin.z;
    let front_a = d
        .wraps
        .iter()
        .find(|(id, _)| id == fr)
        .and_then(|w| w.1.half_width_m)
        .unwrap_or(torso.a);
    let a0 = front_a.max(torso.a) + BELT_CLEAR;
    let zm = (front_z + back_z) / 2.;
    let b0 = (front_z - back_z) / 2. + BELT_CLEAR;
    let band = |v: &DVec3| v.y > lo && v.y < hi;
    // What the ring must close round, near its height: the shell's wrapped pieces (fronts, back,
    // lapels, welts) and the avatar's torso, leaving out what lies deep inside the ring it
    // starts from. What it must pass inside of: the pieces placed round the arms (sleeves,
    // cuffs; their samples are taken whether or not the avatar's vertices are given) and the
    // rest of the avatar (the arms). A ring that closed round a sleeve would trap the arm.
    let deep = |v: &DVec3| (v.x / a0).powi(2) + ((v.z - zm) / b0).powi(2) < 0.64;
    let wrapped: Vec<String> = d.wraps.iter().map(|(id, _)| id.clone()).collect();
    let placed: Vec<String> = d.sleeves.iter().map(|(id, ..)| id.clone()).collect();
    let avatar = vertices.unwrap_or_default();
    let inner: Vec<DVec3> = avatar
        .iter()
        .copied()
        .filter(|v| v.x.abs() < torso.a)
        .chain(wrapped.iter().flat_map(|id| world_points(d, id, 0.01)))
        .filter(|v| band(v) && !deep(v))
        .collect();
    let outer: Vec<DVec3> = avatar
        .iter()
        .copied()
        .filter(|v| v.x.abs() >= torso.a)
        .chain(placed.iter().flat_map(|id| world_points(d, id, 0.01)))
        .filter(band)
        .collect();
    let perimeter = |a: f64, b: f64| {
        let h = ((a - b) / (a + b)).powi(2);
        std::f64::consts::PI * (a + b) * (1. + 3. * h / (10. + (4. - 3. * h).sqrt()))
    };
    const N: usize = 720;
    // Whether every inner point is inside the ring (a, bz) and every outer one outside it,
    // each BELT_CLEAR from it: `Some(true)` when an inner one is not (grow the ring),
    // `Some(false)` when an outer one is not (there is no room).
    let fails = |a: f64, bz: f64| -> Option<bool> {
        let ring: Vec<DVec2> = (0..N)
            .map(|k| {
                let th = std::f64::consts::TAU * k as f64 / N as f64;
                DVec2::new(a * th.sin(), zm + bz * th.cos())
            })
            .collect();
        let wrong = |v: &DVec3, within: bool| {
            let rho = (v.x / a).powi(2) + ((v.z - zm) / bz).powi(2);
            if (rho < 1.) != within {
                return true;
            }
            let th = (v.x / a)
                .atan2((v.z - zm) / bz)
                .rem_euclid(std::f64::consts::TAU);
            let k0 = (th / std::f64::consts::TAU * N as f64).round() as i64;
            let p = DVec2::new(v.x, v.z);
            (-30..=30).any(|dk| {
                let k = (k0 + dk).rem_euclid(N as i64) as usize;
                ring[k].distance_squared(p) < BELT_CLEAR * BELT_CLEAR
            })
        };
        if outer.iter().any(|v| wrong(v, false)) {
            Some(false)
        } else if inner.iter().any(|v| wrong(v, true)) {
            Some(true)
        } else {
            None
        }
    };
    let (mut a, mut bz) = (a0, b0);
    let mut placed = false;
    for _ in 0..200 {
        while perimeter(a, bz) < length + 0.02 {
            a += 0.003;
            bz += 0.003;
        }
        match fails(a, bz) {
            None => {
                placed = true;
                break;
            }
            // Something inside it too close (the shell): grow it.
            Some(true) => {
                a += 0.003;
                bz += 0.003;
            }
            // Something outside it (an arm): there is no room.
            Some(false) => break,
        }
    }
    if !placed {
        d.notes.push(
            "There is no room between the arms and the coat for a belt to start clear of both: \
             the belt was left out"
                .into(),
        );
        return;
    }
    // Three pieces on the ring: the back's, its middle at the centre back, and a half for each
    // front, their ends [`BELT_CENTRE_GAP`] apart at the centre front. Each is as long as the shell is round
    // under it (its share of the ease with it), so the start's gaps are at the sides, where the
    // ring runs outside the shell's open side seams and the belt's own side seams close along
    // the outside of the coat's.
    let ease = length / shell_waist;
    let (back_len, half_len) = (ease * 2. * xs, ease * xf);
    let gap = BELT_CENTRE_GAP / 2.;
    let layer = d.pieces.iter().map(|p| p.layer).max().unwrap_or(0) + 1;
    let ring = |axis: f64| PanelWrap {
        axis_x_m: axis,
        radius_m: bz,
        max_angle_degrees: 180.,
        half_width_m: Some(a),
        taper_per_m: None,
    };
    let (id, right, left) = ("belt", "belt-right", "belt-left");
    for (piece_id, name, outline, placement, axis) in [
        (
            id,
            "belt",
            vec![
                seg(0., 0., "top"),
                seg(back_len, 0., "end-b"),
                seg(back_len, w, "bottom"),
                seg(0., w, "end-a"),
            ],
            Placement {
                translation: DVec3::new(back_len / 2., top, zm - bz),
                rotation_degrees: DVec3::new(0., 180., 0.),
            },
            back_len / 2.,
        ),
        (
            right,
            "belt right",
            vec![
                seg(gap, 0., "top"),
                seg(gap + half_len, 0., "end-side"),
                seg(gap + half_len, w, "bottom"),
                seg(gap, w, "end-front"),
            ],
            Placement {
                translation: DVec3::new(0., top, zm + bz),
                rotation_degrees: DVec3::ZERO,
            },
            0.,
        ),
        (
            left,
            "belt left",
            vec![
                seg(0., 0., "top"),
                seg(half_len, 0., "end-front"),
                seg(half_len, w, "bottom"),
                seg(0., w, "end-side"),
            ],
            Placement {
                translation: DVec3::new(-half_len - gap, top, zm + bz),
                rotation_degrees: DVec3::ZERO,
            },
            half_len + gap,
        ),
    ] {
        let mut piece = Piece::new(piece_id, name, outline, DVec3::ZERO);
        piece.layer = layer;
        d.pieces.push(piece);
        d.sleeves
            .push((piece_id.into(), placement, Some(ring(axis))));
        d.meshing_edge.insert(piece_id.into(), 0.012);
    }
    // The fronts' halves closed at the centre front, and the halves sewn to the back's piece at
    // the sides, each pair of ends running opposite ways.
    for (seam, a_ref, b_ref) in [
        ("belt-closing", r(right, "end-front"), r(left, "end-front")),
        ("belt-side-right", r(right, "end-side"), r(id, "end-a")),
        ("belt-side-left", r(left, "end-side"), r(id, "end-b")),
    ] {
        d.sew(seam, vec![a_ref], vec![b_ref], true, false);
        d.held.insert(seam.into());
    }
    // Belt loops: tacked to the back at its centre and near its side seams, and to each front
    // well outside the overlap (held only at the back, the belt's front sagged), each at the
    // belt's middle line where the belt has gone as far from the centre back (or the centre
    // front) as the shell has, its ease shared out evenly. The back's piece runs toward the
    // pattern's left (−x) from its right end and the left half toward the centre front; the
    // back's and the right front's x run toward the pattern's right, the left front's
    // (mirrored) toward its left.
    let x_front = FRONT_LOOP * xf;
    for (name, piece_id, u, host, x) in [
        ("belt-loop-back", id, back_len / 2., "bodice-back", 0.),
        (
            "belt-loop-right",
            id,
            back_len / 2. - ease * 0.8 * xs,
            "bodice-back",
            0.8 * xs,
        ),
        (
            "belt-loop-left",
            id,
            back_len / 2. + ease * 0.8 * xs,
            "bodice-back",
            -0.8 * xs,
        ),
        (
            "belt-loop-front-right",
            right,
            gap + ease * x_front,
            fr,
            x_front,
        ),
        (
            "belt-loop-front-left",
            left,
            half_len - ease * x_front,
            "bodice-front-left",
            -x_front,
        ),
    ] {
        let belt_pt = DVec2::new(u, w / 2.);
        let host_pt = DVec2::new(x, yf);
        // Pin each belt-loop tack to an exact mesh vertex on both pieces via a constrained
        // internal line matching the belt's 12 mm mesh size so `gpu_vbd::four_terms` stays
        // lossless (`terms.len() == 2 <= 4`).
        let bar_delta = DVec2::new(0., 0.010);
        let clear_of_lines = |panel_id: &str, a: DVec2, b: DVec2| {
            let lo = a.min(b) - DVec2::splat(0.004);
            let hi = a.max(b) + DVec2::splat(0.004);
            !d.lines.iter().any(|(pid, line)| {
                pid == panel_id
                    && line
                        .points
                        .iter()
                        .any(|q| q.x >= lo.x && q.x <= hi.x && q.y >= lo.y && q.y <= hi.y)
            })
        };
        let belt_ring = style::ring(&d.piece(piece_id).outline);
        let host_ring = style::ring(&d.piece(host).outline);
        if inside(&belt_ring, belt_pt)
            && inside(&belt_ring, belt_pt + bar_delta)
            && inside(&host_ring, host_pt)
            && inside(&host_ring, host_pt + bar_delta)
            && clear_of_lines(piece_id, belt_pt, belt_pt + bar_delta)
            && clear_of_lines(host, host_pt, host_pt + bar_delta)
        {
            let bar_id = format!("{name}-bar");
            for (pid, p) in [(piece_id, belt_pt), (host, host_pt)] {
                d.lines.push((
                    pid.into(),
                    InternalLine {
                        id: bar_id.clone(),
                        points: vec![p, p + bar_delta],
                        tangents: vec![DVec2::ZERO; 2],
                        closed: false,
                        group: None,
                    },
                ));
            }
        }
        d.named_tacks.push((
            name.into(),
            (piece_id.into(), belt_pt),
            (host.into(), host_pt),
        ));
    }
    d.built.push(format!(
        "a belt {:.0} cm long and {:.1} cm wide round the waist, closed at the front and held by \
         five belt loops",
        length * 100.,
        w * 100.
    ));
}
