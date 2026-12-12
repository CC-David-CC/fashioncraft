//! Manufacturing draft markings: per-boundary seam allowance and notches.
//!
//! These are *draft data* in material coordinates. They are independent of the
//! simulation: a marking never adds area, mass, a hinge or a constraint, and
//! changing one must not reset the drape. The cutting contour they describe is a
//! separate contour from the sewing contour, so cutting and sewing stay distinct.
//!
//! Behaviour follows publicly documented CLO / Marvelous Designer workflows: a
//! seam allowance is a per-boundary outward offset in millimetres; a notch is a
//! marker at a stable position on a named boundary. A slit keeps its center at
//! least 1 mm from either end; a V keeps its whole footprint (center +/- half its
//! length) that far inside, so it cannot cross a corner. The notch marker is a
//! **sewing-line guide**: it starts on the sampled sewing boundary and points
//! outward by `length_m`. The cutting contour
//! is drawn separately and carries no notch marks, so a non-zero allowance leaves
//! a gap between the marker tip and the cut edge. Duplicating a notch onto the
//! cut line needs its own contract and tests (allowance smaller/larger than the
//! marker, curved edges, bevels and hole orientation) and is deferred. See
//! `docs/markings.md` for the sources and the limits.
use super::GarmentTemplate;
use super::domain::Hole;
use super::polygon::PolygonPattern;
use super::seam::SeamSpec;
use super::template::Panel;
use glam::DVec2;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A notch must stay at least this far (metres) from either boundary end. This
/// mirrors the published editor rule ("at least 1 mm of space between the notch
/// and the segment point").
pub const MIN_NOTCH_END_M: f64 = 0.001;
/// Widest accepted allowance, in metres (100 mm).
pub const MAX_ALLOWANCE_M: f64 = 0.1;
/// Longest accepted notch marker, in metres (50 mm).
pub const MAX_NOTCH_LENGTH_M: f64 = 0.05;
/// Standard distance (metres) a dart apex drill hole is backed off from the
/// stitched dart apex into the dart intake (15 mm). Darts shorter than
/// `DART_DRILL_INSET_M / 0.4` (37.5 mm) clamp the inset to 40 % of the dart
/// depth so the punch hole stays strictly inside the dart intake and, on a
/// double-ended diamond dart, the two apex holes stay separated.
pub const DART_DRILL_INSET_M: f64 = 0.015;
/// Distance (metres) from each dart mouth corner along its dart leg where
/// `DartCutSew` places a matching mouth notch (2 mm, safely above
/// [`MIN_NOTCH_END_M`]).
pub const DART_MOUTH_NOTCH_OFFSET_M: f64 = 0.002;
/// Depth (metres) of the mouth slit notches placed by `DartCutSew` (5 mm).
pub const DART_MOUTH_NOTCH_LENGTH_M: f64 = 0.005;
/// A miter longer than this multiple of the local allowance falls back to an
/// explicit bevel instead of producing a spike on the cutting line.
const MAX_MITER_RATIO: f64 = 8.0;
/// Safety bound for `CornerTreatment::Prolonged` against near-parallel offset
/// lines shooting off to infinity.
const MAX_PROLONGED_RATIO: f64 = 64.0;

/// How the cutting contour finishes the corner at the start of a named boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CornerTreatment {
    /// Standard miter join, falling back to a bevel past the miter ratio cap.
    #[default]
    Miter,
    /// Reflects the incoming cut boundary across the outgoing hem fold line
    /// (for the corner where a hem starts).
    MirroredHem,
    /// Reflects the outgoing cut boundary across the incoming hem fold line
    /// (for the corner where a hem ends, keyed by the edge after the hem).
    MirroredHemPrev,
    /// Cuts the allowance corner at 90 degrees perpendicular to the outgoing edge.
    Squared90,
    /// Cuts the allowance corner at 90 degrees perpendicular to the incoming edge.
    Squared90Prev,
    /// Clean chamfered cut across the allowance corner to reduce bulk.
    AngledCut,
    /// Extends adjacent offset lines to their exact intersection without the
    /// standard miter bevel cap, bounded safely against parallel degeneracy.
    Prolonged,
}

impl CornerTreatment {
    pub const ALL: [Self; 7] = [
        Self::Miter,
        Self::MirroredHem,
        Self::MirroredHemPrev,
        Self::Squared90,
        Self::Squared90Prev,
        Self::AngledCut,
        Self::Prolonged,
    ];

    /// The five options offered for the start corner of a selected boundary.
    pub const START_OPTIONS: [Self; 5] = [
        Self::Miter,
        Self::MirroredHem,
        Self::Squared90,
        Self::AngledCut,
        Self::Prolonged,
    ];

    /// The five options offered for the end corner of a selected boundary
    /// (stored on the following boundary in the loop).
    pub const END_OPTIONS: [Self; 5] = [
        Self::Miter,
        Self::MirroredHemPrev,
        Self::Squared90Prev,
        Self::AngledCut,
        Self::Prolonged,
    ];

    /// Swap directional treatments when a contour is reversed (mirroring or unfolding).
    pub fn reversed(self) -> Self {
        match self {
            Self::MirroredHem => Self::MirroredHemPrev,
            Self::MirroredHemPrev => Self::MirroredHem,
            Self::Squared90 => Self::Squared90Prev,
            Self::Squared90Prev => Self::Squared90,
            other => other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Miter => "Miter",
            Self::MirroredHem => "Mirrored hem",
            Self::MirroredHemPrev => "Mirrored hem (prev)",
            Self::Squared90 => "Squared 90°",
            Self::Squared90Prev => "Squared 90° (prev)",
            Self::AngledCut => "Angled cut",
            Self::Prolonged => "Prolonged",
        }
    }

    /// Label when shown in the end-corner selector of a boundary.
    pub fn end_label(self) -> &'static str {
        match self {
            Self::MirroredHemPrev => "Mirrored hem",
            Self::Squared90Prev => "Squared 90°",
            Self::MirroredHem => "Mirrored hem (next)",
            Self::Squared90 => "Squared 90° (next)",
            other => other.label(),
        }
    }
}

/// Marker shape for one notch. The default is a V wedge, matching the published
/// default notch type; a straight slit is the other common marker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotchKind {
    #[default]
    V,
    Slit,
}

/// One notch on a named boundary of a contour.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notch {
    /// Fraction of the boundary's sampled arclength, in the open interval (0, 1).
    pub at: f64,
    /// Marker depth measured outward from the sewing line, in metres.
    pub length_m: f64,
    #[serde(default)]
    pub kind: NotchKind,
}

impl Notch {
    pub fn new(at: f64, length_m: f64, kind: NotchKind) -> Self {
        Self { at, length_m, kind }
    }
}

/// A joined cutting contour: the sewing contour offset outward by the stored
/// per-boundary seam allowances. Holes shrink by their allowance (the cut line
/// moves into the hole), so extra material is added everywhere.
#[derive(Clone, Debug, PartialEq)]
pub struct CuttingContour {
    pub outer: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
}

pub fn polyline_length(points: &[DVec2]) -> f64 {
    points.windows(2).map(|p| p[0].distance(p[1])).sum()
}

/// A piece's grain line in material coordinates (v down): through the middle of the
/// outline's bounds, 60 % of the outline's extent along the grain, from its tail to its head
/// in the warp's direction `(cos g, sin g)`. The DXF export and the 2D board draw this line.
pub fn grain_line(outline: &[DVec2], degrees: f64) -> [DVec2; 2] {
    let angle = degrees.to_radians();
    let d = DVec2::new(angle.cos(), angle.sin());
    let (lo, hi) = outline.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let centre = (lo + hi) * 0.5;
    let (near, far) = outline
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            let s = (*p - centre).dot(d);
            (a.min(s), b.max(s))
        });
    let half = (far - near) * 0.3;
    [centre - d * half, centre + d * half]
}

/// The point at `distance` along a sampled polyline, measured from the first
/// point. Returns `None` for a non-finite or negative distance. A distance at or
/// beyond the sampled length returns the last point; callers validate the notch
/// span before asking for a base, so an overshoot is a caller error rather than a
/// silent clamp.
fn point_at_arclength(points: &[DVec2], distance: f64) -> Option<DVec2> {
    if !distance.is_finite() || distance < 0. {
        return None;
    }
    let mut consumed = 0.;
    for pair in points.windows(2) {
        let segment = pair[1] - pair[0];
        let length = segment.length();
        if length <= 1e-12 {
            continue;
        }
        if consumed + length >= distance {
            return Some(pair[0] + segment * ((distance - consumed) / length));
        }
        consumed += length;
    }
    points.last().copied()
}

fn cross(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

fn intersects(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let eps = 1e-12;
    if a.min(b).x > c.max(d).x + eps
        || c.min(d).x > a.max(b).x + eps
        || a.min(b).y > c.max(d).y + eps
        || c.min(d).y > a.max(b).y + eps
    {
        return false;
    }
    cross(a, b, c) * cross(a, b, d) <= eps * eps && cross(c, d, a) * cross(c, d, b) <= eps * eps
}

/// A closed contour is simple when no two non-adjacent edges intersect.
fn simple_closed(points: &[DVec2]) -> bool {
    let n = points.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        if a.distance(b) < 1e-9 {
            return false;
        }
        for j in i + 1..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if intersects(a, b, points[j], points[(j + 1) % n]) {
                return false;
            }
        }
    }
    true
}

fn signed_area(points: &[DVec2]) -> f64 {
    (0..points.len())
        .map(|i| points[i].perp_dot(points[(i + 1) % points.len()]))
        .sum::<f64>()
        * 0.5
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

fn segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    p.distance(a + d * ((p - a).dot(d) / d.length_squared().max(1e-30)).clamp(0., 1.))
}

fn distance_to_contour(poly: &[DVec2], p: DVec2) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| segment_distance(p, poly[i], poly[(i + 1) % n]))
        .fold(f64::INFINITY, f64::min)
}

/// Intersection of the infinite lines through `a0..a1` and `b0..b1`, when they are
/// not parallel.
fn line_intersection(a0: DVec2, a1: DVec2, b0: DVec2, b1: DVec2) -> Option<DVec2> {
    let da = a1 - a0;
    let db = b1 - b0;
    let det = da.perp_dot(db);
    if det.abs() < 1e-12 {
        return None;
    }
    let t = (b0 - a0).perp_dot(db) / det;
    Some(a0 + da * t)
}

/// Uniform grid over boundary-edge bounding boxes. Each candidate cut segment
/// only visits the cells its bounding box covers, so a dense panel does not
/// compare every cut segment with every boundary edge. Insertion and queries use
/// bounding boxes, so no crossing can be missed; an edge or query spanning many
/// cells falls back to a linear scan.
struct EdgeGrid {
    min: DVec2,
    cell: f64,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
    wide: Vec<u32>,
    count: usize,
}

impl EdgeGrid {
    fn new(edges: &[(DVec2, DVec2)]) -> Self {
        let mut min = DVec2::splat(f64::INFINITY);
        let mut max = DVec2::splat(f64::NEG_INFINITY);
        for (a, b) in edges {
            min = min.min(*a).min(*b);
            max = max.max(*a).max(*b);
        }
        let extent = (max - min).max(DVec2::ZERO);
        let cols = ((edges.len().max(1) as f64).sqrt().ceil() as usize).clamp(1, 64);
        let aspect = if extent.x > 1e-12 {
            extent.y / extent.x
        } else {
            1.
        };
        let rows = ((cols as f64 * aspect).ceil() as usize).clamp(1, 64);
        let cell = (extent.x / cols as f64)
            .max(extent.y / rows as f64)
            .max(1e-9);
        let mut grid = Self {
            min,
            cell,
            cols,
            rows,
            cells: vec![Vec::new(); cols * rows],
            wide: Vec::new(),
            count: edges.len(),
        };
        for (index, (a, b)) in edges.iter().enumerate() {
            let (x0, x1) = grid.span(min.x, a.x.min(b.x), a.x.max(b.x), cols);
            let (y0, y1) = grid.span(min.y, a.y.min(b.y), a.y.max(b.y), rows);
            if (x1 - x0 + 1).saturating_mul(y1 - y0 + 1) > 64 {
                grid.wide.push(index as u32);
            } else {
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        grid.cells[y * cols + x].push(index as u32);
                    }
                }
            }
        }
        grid
    }

    fn span(&self, origin: f64, low: f64, high: f64, limit: usize) -> (usize, usize) {
        let start = ((low - origin) / self.cell).floor().max(0.) as usize;
        let end = ((high - origin) / self.cell).floor().max(0.) as usize;
        (start.min(limit - 1), end.min(limit - 1))
    }

    fn candidates(
        &self,
        low: DVec2,
        high: DVec2,
        stamp: &mut [u32],
        query: u32,
        out: &mut Vec<u32>,
    ) {
        out.clear();
        let mut push = |index: u32| {
            let slot = &mut stamp[index as usize];
            if *slot != query {
                *slot = query;
                out.push(index);
            }
        };
        let (x0, x1) = self.span(self.min.x, low.x, high.x, self.cols);
        let (y0, y1) = self.span(self.min.y, low.y, high.y, self.rows);
        if (x1 - x0 + 1).saturating_mul(y1 - y0 + 1) > 64 {
            for index in 0..self.count as u32 {
                push(index);
            }
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                for &index in &self.cells[y * self.cols + x] {
                    push(index);
                }
            }
        }
        for &index in &self.wide {
            push(index);
        }
    }
}

/// Add the parameters on `a..b` where it meets the segment `c..d`. Used to split
/// a candidate cut segment at every boundary crossing before testing each
/// interval, so a narrow excursion between endpoints is not missed. A collinear
/// overlap contributes the projected edge endpoints; a tangency contributes one
/// parameter. Both only add interval boundaries, so the caller's midpoint test
/// still decides whether the interval is inside the material.
fn segment_split_parameters(a: DVec2, b: DVec2, c: DVec2, d: DVec2, splits: &mut Vec<f64>) {
    // Most pairs are far apart; reject them before any intersection arithmetic.
    let eps = 1e-12;
    if a.min(b).x > c.max(d).x + eps
        || c.min(d).x > a.max(b).x + eps
        || a.min(b).y > c.max(d).y + eps
        || c.min(d).y > a.max(b).y + eps
    {
        return;
    }
    let direction = b - a;
    let length = direction.length();
    if length <= 1e-15 {
        return;
    }
    let edge = d - c;
    let denominator = direction.perp_dot(edge);
    let tolerance = 1e-12 * length * edge.length().max(1e-30);
    let c_relative = c - a;
    if denominator.abs() > tolerance {
        let t = c_relative.perp_dot(edge) / denominator;
        let u = c_relative.perp_dot(direction) / denominator;
        if (-1e-12..=1. + 1e-12).contains(&t) && (-1e-12..=1. + 1e-12).contains(&u) {
            splits.push(t.clamp(0., 1.));
        }
    } else if c_relative.perp_dot(direction).abs() <= 1e-9 * length {
        // Collinear: the edge projects onto this segment over an interval.
        for point in [c, d] {
            let t = (point - a).dot(direction) / direction.length_squared();
            if (-1e-12..=1. + 1e-12).contains(&t) {
                splits.push(t.clamp(0., 1.));
            }
        }
    }
}

/// Reflect `point` across the infinite line through `origin` with unit direction `unit_dir`.
fn reflect_across_line(point: DVec2, origin: DVec2, unit_dir: DVec2) -> DVec2 {
    let v = point - origin;
    origin + unit_dir * (2.0 * v.dot(unit_dir)) - v
}

/// Push the default miter join (falling back to a two-point bevel `[pb, ca]` when
/// the miter exceeds `max_ratio` or the lines are non-coincident parallel).
fn push_miter_join(
    out: &mut Vec<DVec2>,
    pa: DVec2,
    pb: DVec2,
    ca: DVec2,
    cb: DVec2,
    max_dist: f64,
) {
    match line_intersection(pa, pb, ca, cb) {
        Some(point) if point.is_finite() && point.distance(pb) <= max_dist => {
            out.push(point);
        }
        // Parallel edges: the offset endpoints already coincide.
        None if pb.distance(ca) < 1e-9 => out.push(pb),
        // A spike or a numerical miss becomes an explicit bevel, two points.
        _ => {
            out.push(pb);
            out.push(ca);
        }
    }
}

/// Find the point along `chain` (ordered from the fold line back into the adjacent
/// offset polyline) where signed distance `(p - origin).dot(normal)` reaches `target`.
/// Extrapolates along the last non-degenerate segment if the polyline is shorter than `target`.
fn sample_at_signed_dist(
    chain: &[DVec2],
    origin: DVec2,
    normal: DVec2,
    target: f64,
) -> Option<DVec2> {
    let mut last_seg: Option<(DVec2, DVec2, f64, f64)> = None;
    for pair in chain.windows(2) {
        let (u, v) = (pair[0], pair[1]);
        if u.distance(v) <= 1e-12 {
            continue;
        }
        let su = (u - origin).dot(normal);
        let sv = (v - origin).dot(normal);
        let denom = sv - su;
        if denom.abs() > 1e-12 {
            last_seg = Some((u, v, su, sv));
            if (su >= target - 1e-9 && sv <= target + 1e-9)
                || (sv >= target - 1e-9 && su <= target + 1e-9)
            {
                let t = ((target - su) / denom).clamp(0., 1.);
                let p = u + (v - u) * t;
                if p.is_finite() {
                    return Some(p);
                }
            }
        }
    }
    let (u, v, su, sv) = last_seg?;
    let p = u + (v - u) * ((target - su) / (sv - su));
    p.is_finite().then_some(p)
}

/// Push a point to `out` unless it duplicates the immediately preceding point.
fn push_dedup(out: &mut Vec<DVec2>, p: DVec2) {
    if out.last().is_none_or(|prev| prev.distance(p) >= 1e-9) {
        out.push(p);
    }
}

/// Offset one closed loop of directed segments outward (to the right of each
/// segment direction) and join adjacent edges according to each corner's
/// [`CornerTreatment`]. Each segment carries a logical boundary-group index so
/// curved boundaries flattened into multiple chords are trimmed and mirrored as
/// one continuous offset polyline. With the default [`CornerTreatment::Miter`],
/// adjacent offset lines meet at their intersection and fall back to an explicit
/// two-point bevel when the miter would exceed `MAX_MITER_RATIO`.
fn joined_offset(
    segments: &[(DVec2, DVec2, f64, CornerTreatment, usize)],
) -> Result<Vec<DVec2>, String> {
    if segments.len() < 3 {
        return Err("A cutting contour needs at least three edges".into());
    }
    let dirs: Vec<DVec2> = segments
        .iter()
        .map(|(a, b, _, _, _)| (*b - *a).normalize_or_zero())
        .collect();
    if dirs.iter().any(|d| *d == DVec2::ZERO || !d.is_finite()) {
        return Err("Degenerate boundary in a seam allowance offset".into());
    }
    let offsets: Vec<(DVec2, DVec2)> = segments
        .iter()
        .zip(&dirs)
        .map(|((a, b, width, _, _), dir)| {
            let normal = DVec2::new(dir.y, -dir.x);
            (*a + normal * *width, *b + normal * *width)
        })
        .collect();
    if offsets
        .iter()
        .any(|(a, b)| !a.is_finite() || !b.is_finite())
    {
        return Err("Degenerate boundary in a seam allowance offset".into());
    }

    // Stage 1: build each logical boundary group's continuous offset polyline.
    struct Group {
        start: usize,
        end: usize,
        width: f64,
        treatment: CornerTreatment,
        corner: DVec2,
        poly: Vec<DVec2>,
    }
    let mut groups: Vec<Group> = Vec::new();
    let count = segments.len();
    let mut idx = 0;
    while idx < count {
        let group_id = segments[idx].4;
        let start = idx;
        while idx < count && segments[idx].4 == group_id {
            idx += 1;
        }
        let end = idx;
        let width = segments[start].2;
        let miter_limit = MAX_MITER_RATIO * width.abs().max(1e-6);
        let mut poly = Vec::with_capacity(end - start + 1);
        poly.push(offsets[start].0);
        for k in (start + 1)..end {
            push_miter_join(
                &mut poly,
                offsets[k - 1].0,
                offsets[k - 1].1,
                offsets[k].0,
                offsets[k].1,
                miter_limit,
            );
        }
        poly.push(offsets[end - 1].1);
        groups.push(Group {
            start,
            end,
            width,
            treatment: segments[start].3,
            corner: segments[start].0,
            poly,
        });
    }

    // Stage 2: resolve every boundary-to-boundary corner symmetrically (avoiding
    // wrap-around hazards when a curved group meets a MirroredHem corner at g = 0).
    let g_count = groups.len();
    let mut trim_start: Vec<usize> = vec![1; g_count];
    let mut trim_end: Vec<usize> = groups.iter().map(|g| g.poly.len() - 1).collect();
    let mut corner_pts: Vec<Vec<DVec2>> = vec![Vec::new(); g_count];

    for g in 0..g_count {
        let prev_g = (g + g_count - 1) % g_count;
        let prev_seg = groups[prev_g].end - 1;
        let curr_seg = groups[g].start;
        let (pa, pb) = offsets[prev_seg];
        let (ca, cb) = offsets[curr_seg];
        let corner = groups[g].corner;
        let w_prev = groups[prev_g].width;
        let w_curr = groups[g].width;
        let width = w_prev.abs().max(w_curr.abs());
        let out = &mut corner_pts[g];
        if width == 0. {
            out.push(corner);
            continue;
        }
        let d_prev = dirs[prev_seg];
        let d_curr = dirs[curr_seg];
        let n_prev = DVec2::new(d_prev.y, -d_prev.x);
        let n_curr = DVec2::new(d_curr.y, -d_curr.x);
        let convex = d_prev.perp_dot(d_curr) > 1e-12;
        let orthogonal = d_prev.dot(d_curr).abs() < 1e-12;
        let treatment = groups[g].treatment;
        let miter_limit = MAX_MITER_RATIO * width.max(1e-6);

        match treatment {
            CornerTreatment::Miter => push_miter_join(out, pa, pb, ca, cb, miter_limit),
            CornerTreatment::Prolonged => {
                let prolonged_limit = MAX_PROLONGED_RATIO * width.max(1e-6);
                push_miter_join(out, pa, pb, ca, cb, prolonged_limit);
            }
            CornerTreatment::AngledCut if convex => {
                if pb.distance(ca) < 1e-9 {
                    out.push(pb);
                } else {
                    out.push(pb);
                    out.push(ca);
                }
            }
            CornerTreatment::Squared90 if convex => {
                let s = ca + d_curr * (pb - ca).dot(d_curr);
                if (s - pb).dot(n_curr) > 1e-9 {
                    if pb.distance(s) < 1e-9 || orthogonal {
                        out.push(s);
                    } else {
                        out.push(pb);
                        out.push(s);
                    }
                } else {
                    push_miter_join(out, pa, pb, ca, cb, miter_limit);
                }
            }
            CornerTreatment::Squared90Prev if convex => {
                let s = pb + d_prev * (ca - pb).dot(d_prev);
                if (s - ca).dot(n_prev) > 1e-9 {
                    if ca.distance(s) < 1e-9 || orthogonal {
                        out.push(s);
                    } else {
                        out.push(s);
                        out.push(ca);
                    }
                } else {
                    push_miter_join(out, pa, pb, ca, cb, miter_limit);
                }
            }
            CornerTreatment::MirroredHem if convex => {
                // Incoming group `prev_g` is reflected across outgoing hem line `(corner, d_curr)`.
                let prev_poly = &groups[prev_g].poly;
                let r = prev_poly.len() - 1;
                let sd = |p: DVec2| (p - corner).dot(n_curr);
                let fold_and_keep: Option<(DVec2, usize, Option<usize>)> = if sd(prev_poly[r])
                    > 1e-9
                {
                    // Obtuse corner: walk backward to trim chords that crossed past the fold line.
                    (0..r).rev().find_map(|k| {
                        let s0 = sd(prev_poly[k]);
                        let s1 = sd(prev_poly[k + 1]);
                        if s0 <= 1e-9 && (s1 - s0).abs() > 1e-12 {
                            let t = ((0. - s0) / (s1 - s0)).clamp(0., 1.);
                            let f = prev_poly[k].lerp(prev_poly[k + 1], t);
                            Some((f, k, Some(k + 1)))
                        } else {
                            None
                        }
                    })
                } else {
                    line_intersection(prev_poly[r - 1], prev_poly[r], corner, corner + d_curr)
                        .filter(|f| {
                            (f.to_owned() - prev_poly[r - 1]).dot(prev_poly[r] - prev_poly[r - 1])
                                >= -1e-9
                        })
                        .map(|f| (f, r, None))
                };
                let resolved = fold_and_keep.and_then(|(fold, keep_last, new_end)| {
                    if !fold.is_finite() || fold.distance(corner) > miter_limit {
                        return None;
                    }
                    let hem = if w_curr == 0. {
                        fold
                    } else {
                        let mut chain = Vec::with_capacity(keep_last + 2);
                        chain.push(fold);
                        chain.extend(prev_poly[..=keep_last].iter().rev().copied());
                        let source = sample_at_signed_dist(&chain, corner, n_curr, -w_curr)?;
                        reflect_across_line(source, corner, d_curr)
                    };
                    if !hem.is_finite() || hem.distance(corner) > miter_limit {
                        return None;
                    }
                    Some((fold, hem, new_end))
                });
                match resolved {
                    Some((fold, hem, new_end)) => {
                        if let Some(end_idx) = new_end {
                            trim_end[prev_g] = trim_end[prev_g].min(end_idx);
                        }
                        if fold.distance(hem) < 1e-9 || (orthogonal && new_end.is_none()) {
                            out.push(hem);
                        } else {
                            out.push(fold);
                            out.push(hem);
                        }
                    }
                    None => push_miter_join(out, pa, pb, ca, cb, miter_limit),
                }
            }
            CornerTreatment::MirroredHemPrev if convex => {
                // Outgoing group `g` is reflected across incoming hem line `(corner - d_prev, corner)`.
                let curr_poly = &groups[g].poly;
                let s_end = curr_poly.len() - 1;
                let sd = |p: DVec2| (p - corner).dot(n_prev);
                let fold_and_keep: Option<(DVec2, usize, Option<usize>)> = if sd(curr_poly[0])
                    > 1e-9
                {
                    // Obtuse corner: skip leading chords of `g` that lie past the fold line.
                    (0..s_end).find_map(|k| {
                        let s0 = sd(curr_poly[k]);
                        let s1 = sd(curr_poly[k + 1]);
                        if s1 <= 1e-9 && (s1 - s0).abs() > 1e-12 {
                            let t = ((0. - s0) / (s1 - s0)).clamp(0., 1.);
                            let f = curr_poly[k].lerp(curr_poly[k + 1], t);
                            Some((f, k + 1, Some(k + 1)))
                        } else {
                            None
                        }
                    })
                } else {
                    line_intersection(curr_poly[0], curr_poly[1], corner - d_prev, corner)
                        .filter(|f| {
                            (f.to_owned() - curr_poly[1]).dot(curr_poly[0] - curr_poly[1]) >= -1e-9
                        })
                        .map(|f| (f, 0, None))
                };
                let resolved = fold_and_keep.and_then(|(fold, keep_first, new_start)| {
                    if !fold.is_finite() || fold.distance(corner) > miter_limit {
                        return None;
                    }
                    let hem = if w_prev == 0. {
                        fold
                    } else {
                        let mut chain = Vec::with_capacity(s_end - keep_first + 2);
                        chain.push(fold);
                        chain.extend_from_slice(&curr_poly[keep_first..=s_end]);
                        let source = sample_at_signed_dist(&chain, corner, n_prev, -w_prev)?;
                        reflect_across_line(source, corner, d_prev)
                    };
                    if !hem.is_finite() || hem.distance(corner) > miter_limit {
                        return None;
                    }
                    Some((hem, fold, new_start))
                });
                match resolved {
                    Some((hem, fold, new_start)) => {
                        if let Some(start_idx) = new_start {
                            trim_start[g] = trim_start[g].max(start_idx);
                        }
                        if hem.distance(fold) < 1e-9 || (orthogonal && new_start.is_none()) {
                            out.push(hem);
                        } else {
                            out.push(hem);
                            out.push(fold);
                        }
                    }
                    None => push_miter_join(out, pa, pb, ca, cb, miter_limit),
                }
            }
            _ => push_miter_join(out, pa, pb, ca, cb, miter_limit),
        }
    }

    // Stage 3: emit each resolved corner followed by the surviving interior vertices of its group.
    let mut out = Vec::with_capacity(count + 8);
    for g in 0..g_count {
        for &p in &corner_pts[g] {
            push_dedup(&mut out, p);
        }
        let poly = &groups[g].poly;
        let lo = trim_start[g].max(1);
        let hi = trim_end[g].min(poly.len() - 1);
        if lo < hi {
            for &p in &poly[lo..hi] {
                push_dedup(&mut out, p);
            }
        }
    }
    if out.len() >= 2 && out.first().unwrap().distance(*out.last().unwrap()) < 1e-9 {
        out.pop();
    }
    Ok(out)
}

/// Check the parts of a hole that marking offsets index together. A hand-edited
/// empty or mismatched edge list must fail here rather than panic in
/// `cutting_contour`; domain validation repeats the full geometric checks later.
fn validate_hole_structure(hole: &Hole) -> Result<(), String> {
    if !(3..=4096).contains(&hole.points.len())
        || hole.edges.len() != hole.points.len()
        || hole.points.iter().any(|p| !p.is_finite())
    {
        return Err("Invalid hole: a clockwise outline and named edges are required".into());
    }
    Ok(())
}

impl PolygonPattern {
    /// Sample points of one named marking boundary: an outer edge, a hole edge or
    /// an internal line. Internal lines are open paths.
    pub fn named_boundary(&self, name: &str) -> Option<Vec<DVec2>> {
        if self.validate_outer_structure().is_err() {
            return None;
        }
        if let Some(i) = self.edges.iter().position(|n| n == name) {
            return self.edge_points(i).ok();
        }
        for hole in &self.holes {
            if validate_hole_structure(hole).is_err() {
                continue;
            }
            if let Some(i) = hole.edges.iter().position(|n| n == name) {
                return Some(vec![
                    hole.points[i],
                    hole.points[(i + 1) % hole.points.len()],
                ]);
            }
        }
        self.lines
            .iter()
            .find(|l| l.id == name)
            .and_then(|l| l.samples().ok())
    }

    /// Sample points of one closed marking boundary: an outer edge or a hole rim.
    /// An open internal line has two sides and is not a cutting boundary.
    pub fn closed_boundary(&self, name: &str) -> Option<Vec<DVec2>> {
        if self.validate_outer_structure().is_err() {
            return None;
        }
        if let Some(i) = self.edges.iter().position(|n| n == name) {
            return self.edge_points(i).ok();
        }
        for hole in &self.holes {
            if validate_hole_structure(hole).is_err() {
                continue;
            }
            if let Some(i) = hole.edges.iter().position(|n| n == name) {
                return Some(vec![
                    hole.points[i],
                    hole.points[(i + 1) % hole.points.len()],
                ]);
            }
        }
        None
    }

    /// Allowance width (metres) stored for a boundary, or zero when none is set.
    pub fn allowance_of(&self, edge: &str) -> f64 {
        self.seam_allowances.get(edge).copied().unwrap_or(0.)
    }

    /// Corner treatment stored for the corner at the start of `edge`, or
    /// [`CornerTreatment::Miter`] when none is set.
    pub fn corner_treatment_of(&self, edge: &str) -> CornerTreatment {
        self.corner_treatments
            .get(edge)
            .copied()
            .unwrap_or_default()
    }

    /// A seam allowance applies to a closed boundary of the material (an outer
    /// edge or a hole rim). An open internal line has two sides, so it is not a
    /// cutting-contour boundary.
    fn marking_edge_exists(&self, name: &str) -> bool {
        self.closed_boundary(name).is_some()
    }

    /// Position and orientation of a notch, plus the marker polyline in material
    /// coordinates. The outward direction is to the right of the directed
    /// boundary, so it points away from the material for both the outer contour
    /// and a clockwise hole.
    pub fn notch_marker(&self, edge: &str, notch: &Notch) -> Result<Vec<DVec2>, String> {
        let points = self
            .closed_boundary(edge)
            .ok_or_else(|| format!("Notch references unknown boundary {edge}"))?;
        let total = polyline_length(&points);
        if total <= 1e-9 {
            return Err("Notch boundary has zero length".into());
        }
        validate_notch(notch, total)?;
        let distance = total * notch.at;
        let mut consumed = 0.;
        for pair in points.windows(2) {
            let segment = pair[1] - pair[0];
            let length = segment.length();
            if length <= 1e-12 {
                continue;
            }
            if consumed + length >= distance {
                let base = pair[0] + segment * ((distance - consumed) / length);
                let tangent = segment / length;
                let outward = DVec2::new(tangent.y, -tangent.x);
                return Ok(match notch.kind {
                    NotchKind::Slit => vec![base, base + outward * notch.length_m],
                    NotchKind::V => {
                        // Each base sits on the sampled sewing boundary at half
                        // the marker length on either side of the center. A
                        // tangent offset would float off a curved boundary; the
                        // arclength walk keeps both bases on the flattened edge.
                        let half = notch.length_m * 0.5;
                        let left = point_at_arclength(&points, distance - half)
                            .ok_or_else(|| "Notch cannot be placed on this boundary".to_string())?;
                        let right = point_at_arclength(&points, distance + half)
                            .ok_or_else(|| "Notch cannot be placed on this boundary".to_string())?;
                        vec![left, base + outward * notch.length_m, right, left]
                    }
                });
            }
            consumed += length;
        }
        Err("Notch cannot be placed on this boundary".into())
    }

    /// The joined cutting contour implied by the stored allowances, or `None` when
    /// no allowance is set. A boundary that cannot be offset without the contour
    /// intruding into the material or self-intersecting is refused explicitly.
    pub fn cutting_contour(&self) -> Result<Option<CuttingContour>, String> {
        self.validate_outer_structure()?;
        for hole in &self.holes {
            validate_hole_structure(hole)?;
        }
        if self.seam_allowances.is_empty() {
            return Ok(None);
        }
        let material = self.outer_points()?;
        let mut outer_segments = vec![];
        for i in 0..self.points.len() {
            let width = self.allowance_of(&self.edges[i]);
            let corner_treatment = self.corner_treatment_of(&self.edges[i]);
            for (seg_idx, pair) in self.edge_points(i)?.windows(2).enumerate() {
                let treatment = if seg_idx == 0 {
                    corner_treatment
                } else {
                    CornerTreatment::Miter
                };
                outer_segments.push((pair[0], pair[1], width, treatment, i));
            }
        }
        let outer = joined_offset(&outer_segments)?;
        if !simple_closed(&outer)
            || signed_area(&outer) <= 1e-8
            || self.intrudes_into_material(&outer, &material)?
        {
            return Err(
                "Seam allowance self-intersects on this contour; reduce the width or edit the boundary"
                    .into(),
            );
        }
        let mut holes = vec![];
        for hole in &self.holes {
            let mut segments = vec![];
            for i in 0..hole.points.len() {
                let width = self.allowance_of(&hole.edges[i]);
                let treatment = self.corner_treatment_of(&hole.edges[i]);
                segments.push((
                    hole.points[i],
                    hole.points[(i + 1) % hole.points.len()],
                    width,
                    treatment,
                    i,
                ));
            }
            if segments.iter().all(|s| s.2 == 0.) {
                // An unchanged hole is still part of the complete cutting contour.
                // Omitting it would make the printed cut line indistinguishable
                // from a solid panel once any outer allowance exists.
                holes.push(hole.points.clone());
                continue;
            }
            let offset = joined_offset(&segments)?;
            if !simple_closed(&offset) || signed_area(&offset) >= -1e-8 {
                return Err("Seam allowance closes or overlaps at a hole; reduce the width".into());
            }
            // A square hole offset by more than half its width can cross both
            // opposite edges and re-form a simple, positively wound square. The
            // winding test alone therefore misses the first collapse. Compare
            // each offset segment with the nearest original hole edge: a valid
            // inward offset is never closer to that edge than its own allowance.
            let n = offset.len();
            for i in 0..n {
                let midpoint = offset[i].lerp(offset[(i + 1) % n], 0.5);
                if let Some((distance, width)) = segments
                    .iter()
                    .map(|(a, b, w, _, _)| (segment_distance(midpoint, *a, *b), w.abs()))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    && width > 0.
                    && distance + 1e-9 < width
                {
                    return Err(
                        "Seam allowance closes or overlaps at a hole; reduce the width".into(),
                    );
                }
            }
            if self.intrudes_into_material(&offset, &material)? {
                return Err("Seam allowance closes or overlaps at a hole; reduce the width".into());
            }
            holes.push(offset);
        }
        Ok(Some(CuttingContour { outer, holes }))
    }

    /// True when an offset contour passes through the interior of the material.
    /// A per-segment offset can overshoot a thin feature and close over on itself
    /// while still tracing a simple loop; the overshoot always enters the
    /// material, so this catches a closed gap that `simple_closed` cannot.
    ///
    /// Endpoints and a midpoint are not enough: a cut segment can dip into the
    /// material between samples and return without crossing at an endpoint. Each
    /// segment is therefore split at every intersection with the original
    /// outline (and hole rims), and every interval is tested at its midpoint.
    /// Tangencies and collinear overlaps only add interval boundaries, so a cut
    /// line that merely touches the material is not rejected.
    fn intrudes_into_material(&self, offset: &[DVec2], outer: &[DVec2]) -> Result<bool, String> {
        let mut boundary = Vec::with_capacity(outer.len());
        for i in 0..outer.len() {
            boundary.push((outer[i], outer[(i + 1) % outer.len()]));
        }
        for hole in &self.holes {
            let points = &hole.points;
            for i in 0..points.len() {
                boundary.push((points[i], points[(i + 1) % points.len()]));
            }
        }
        let grid = EdgeGrid::new(&boundary);
        let mut stamp = vec![0u32; boundary.len()];
        let mut query = 0u32;
        let mut candidates = Vec::new();
        let mut splits = Vec::new();
        for i in 0..offset.len() {
            let (a, b) = (offset[i], offset[(i + 1) % offset.len()]);
            query = query.wrapping_add(1);
            if query == 0 {
                stamp.fill(0);
                query = 1;
            }
            grid.candidates(a.min(b), a.max(b), &mut stamp, query, &mut candidates);
            splits.clear();
            splits.extend([0., 1.]);
            for &index in &candidates {
                let (c, d) = boundary[index as usize];
                segment_split_parameters(a, b, c, d, &mut splits);
            }
            splits.sort_by(f64::total_cmp);
            splits.dedup_by(|left, right| (*left - *right).abs() < 1e-12);
            for interval in splits.windows(2) {
                let sample = a.lerp(b, (interval[0] + interval[1]) * 0.5);
                if point_in_polygon(outer, sample)
                    && distance_to_contour(outer, sample) > 1e-9
                    && !self
                        .holes
                        .iter()
                        .any(|h| point_in_polygon(&h.points, sample))
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Validate every stored marking against the current geometry. Dangling
    /// references are errors so a rename, split or mirror that forgets to migrate
    /// a marking fails loudly instead of silently dropping it.
    pub fn validate_markings(&self) -> Result<(), String> {
        self.validate_outer_structure()?;
        for hole in &self.holes {
            validate_hole_structure(hole)?;
        }
        for (edge, notches) in &self.notches {
            if !self.marking_edge_exists(edge) {
                return Err(format!("Notch references unknown boundary {edge}"));
            }
            let points = self
                .closed_boundary(edge)
                .ok_or_else(|| format!("Notch references unknown boundary {edge}"))?;
            let total = polyline_length(&points);
            if total <= 1e-9 {
                return Err(format!("Notch boundary {edge} has zero length"));
            }
            for notch in notches {
                validate_notch(notch, total).map_err(|e| format!("Notch on {edge}: {e}"))?;
            }
        }
        for (edge, width) in &self.seam_allowances {
            if !self.marking_edge_exists(edge) {
                return Err(format!("Seam allowance references unknown boundary {edge}"));
            }
            if !width.is_finite() || *width <= 0. || *width > MAX_ALLOWANCE_M {
                return Err(format!(
                    "Seam allowance on {edge} must be in (0, {} mm]",
                    MAX_ALLOWANCE_M * 1000.
                ));
            }
        }
        for edge in self.corner_treatments.keys() {
            if !self.marking_edge_exists(edge) {
                return Err(format!(
                    "Corner treatment references unknown boundary {edge}"
                ));
            }
        }
        self.cutting_contour()?;
        Ok(())
    }
}

/// One notch must be finite, in the open interval, short enough, and at least
/// `MIN_NOTCH_END_M` from either end of its boundary.
pub fn validate_notch(notch: &Notch, boundary_length_m: f64) -> Result<(), String> {
    if !notch.at.is_finite() || notch.at <= 0. || notch.at >= 1. {
        return Err("Notch position must be inside the boundary".into());
    }
    if !notch.length_m.is_finite() || notch.length_m <= 0. || notch.length_m > MAX_NOTCH_LENGTH_M {
        return Err(format!(
            "Notch length must be in (0, {} mm]",
            MAX_NOTCH_LENGTH_M * 1000.
        ));
    }
    if !boundary_length_m.is_finite() || boundary_length_m <= 0. {
        return Err("Notch boundary has no usable length".into());
    }
    let distance = notch.at * boundary_length_m;
    let clearance = end_clearance(notch);
    if distance.min(boundary_length_m - distance) < clearance {
        return Err(match notch.kind {
            NotchKind::Slit => "A notch must be at least 1 mm from each boundary end".into(),
            NotchKind::V => {
                "A V notch must keep its full span at least 1 mm from each boundary end".into()
            }
        });
    }
    Ok(())
}

/// Distance a notch must keep from a boundary end. A slit is a single outward
/// segment, so the published 1 mm rule constrains its center. A V spans half its
/// length on either side of the center, so the whole footprint must keep 1 mm.
/// Requiring only the center let the two bases cross a corner or a new boundary
/// end after a split.
pub(crate) fn end_clearance(notch: &Notch) -> f64 {
    let half = if notch.length_m.is_finite() && notch.length_m > 0. {
        notch.length_m * 0.5
    } else {
        0.
    };
    MIN_NOTCH_END_M
        + match notch.kind {
            NotchKind::Slit => 0.,
            NotchKind::V => half,
        }
}

fn full_unit_range(range: [f64; 2]) -> bool {
    range[0].is_finite()
        && range[1].is_finite()
        && range[0].abs() <= 1e-6
        && (1. - range[1]).abs() <= 1e-6
}

fn covers_unit_interval(intervals: &mut [[f64; 2]]) -> bool {
    if intervals.is_empty() {
        return false;
    }
    intervals.sort_by(|a, b| a[0].total_cmp(&b[0]));
    if intervals[0][0] > 1e-6 {
        return false;
    }
    let mut covered = 0.0f64;
    for &[lo, hi] in intervals.iter() {
        if lo > covered + 1e-6 {
            return false;
        }
        covered = covered.max(hi);
    }
    covered >= 1. - 1e-6
}

/// Drill-hole point backed off from `apex` toward the midpoint of `mouth_a` and
/// `mouth_b` by [`DART_DRILL_INSET_M`] (clamped to 40 % of the dart depth for
/// very short darts).
fn dart_drill_point(apex: DVec2, mouth_a: DVec2, mouth_b: DVec2) -> Option<DVec2> {
    let mid = (mouth_a + mouth_b) * 0.5;
    let delta = mid - apex;
    let depth = delta.length();
    if !depth.is_finite() || depth <= 1e-9 {
        return None;
    }
    let inset = DART_DRILL_INSET_M.min(depth * 0.4);
    Some(apex + delta * (inset / depth))
}

/// When `seam` joins two adjacent full edges of the loop `(points, edges)` on
/// `panel_id` such that their shared corner sews to itself, returns
/// `(prev_corner, shared_apex, next_corner)` in loop order.
fn shared_apex_for_seam(
    points: &[DVec2],
    edges: &[String],
    seam: &SeamSpec,
    panel_id: &str,
) -> Option<(DVec2, DVec2, DVec2)> {
    let n = points.len();
    if n < 3
        || edges.len() != n
        || !seam.a_tail.is_empty()
        || !seam.b_tail.is_empty()
        || seam.a.panel != panel_id
        || seam.b.panel != panel_id
        || !full_unit_range(seam.a.range)
        || !full_unit_range(seam.b.range)
    {
        return None;
    }
    let (Some(ea), Some(eb)) = (seam.a.edge.as_deref(), seam.b.edge.as_deref()) else {
        return None;
    };
    if ea == eb {
        return None;
    }
    let ia = edges.iter().position(|e| e == ea)?;
    let ib = edges.iter().position(|e| e == eb)?;
    let k = if ib == (ia + 1) % n {
        ia
    } else if ia == (ib + 1) % n {
        ib
    } else {
        return None;
    };
    let next_k = (k + 1) % n;
    let prev = points[k];
    let apex = points[next_k];
    let next = points[(next_k + 1) % n];
    let edge_ends = |idx: usize, rev: bool| {
        let p0 = points[idx];
        let p1 = points[(idx + 1) % n];
        if rev { (p1, p0) } else { (p0, p1) }
    };
    let (a0, a1) = edge_ends(ia, seam.a.reversed);
    let (b0, b1) = edge_ends(ib, seam.b.reversed ^ seam.reverse_b);
    let apex_joined = (a0.distance(apex) < 1e-9 && b0.distance(apex) < 1e-9)
        || (a1.distance(apex) < 1e-9 && b1.distance(apex) < 1e-9);
    apex_joined.then_some((prev, apex, next))
}

/// True when every edge of `hole` on `panel_id` is fully sewn to another edge of
/// the same hole on the same panel (for example, an internal diamond dart) and
/// no seam connects the hole to any external edge or panel. Such holes are
/// stitched internal darts rather than physical cutouts in production outputs.
pub fn is_dart_hole(template: &GarmentTemplate, panel_id: &str, hole: &Hole) -> bool {
    if validate_hole_structure(hole).is_err() {
        return false;
    }
    let hole_edges: BTreeSet<&str> = hole.edges.iter().map(String::as_str).collect();
    let mut coverage: BTreeMap<&str, Vec<[f64; 2]>> = BTreeMap::new();
    for seam in &template.seams {
        if template.inactive_seams.contains(&seam.id) {
            continue;
        }
        let touches = seam.references().any(|r| {
            r.panel == panel_id && r.edge.as_deref().is_some_and(|e| hole_edges.contains(e))
        });
        if !touches {
            continue;
        }
        let all_inside = seam.references().all(|r| {
            r.panel == panel_id && r.edge.as_deref().is_some_and(|e| hole_edges.contains(e))
        });
        if !all_inside {
            return false;
        }
        for r in seam.references() {
            if let Some(e) = r.edge.as_deref() {
                coverage
                    .entry(e)
                    .or_default()
                    .push([r.range[0].min(r.range[1]), r.range[0].max(r.range[1])]);
            }
        }
    }
    hole.edges.iter().all(|e| {
        coverage
            .get_mut(e.as_str())
            .is_some_and(|intervals| covers_unit_interval(intervals))
    })
}

/// Drill-hole positions (in material metres) for the apexes of a self-sewn dart
/// hole, backed off into the dart intake by [`DART_DRILL_INSET_M`] (clamped to
/// 40 % of the dart depth). Empty for non-dart holes.
pub fn dart_hole_drill_points(
    template: &GarmentTemplate,
    panel_id: &str,
    hole: &Hole,
) -> Vec<DVec2> {
    if !is_dart_hole(template, panel_id, hole) {
        return vec![];
    }
    let mut out = vec![];
    for seam in &template.seams {
        if template.inactive_seams.contains(&seam.id) {
            continue;
        }
        if let Some((prev, apex, next)) =
            shared_apex_for_seam(&hole.points, &hole.edges, seam, panel_id)
            && let Some(drill) = dart_drill_point(apex, prev, next)
        {
            out.push(drill);
        }
    }
    out
}

/// Drill-hole positions (in material metres) for open contour darts on `polygon`
/// (two consecutive outer edges sewn to each other at a concave shared apex),
/// backed off into the dart intake by [`DART_DRILL_INSET_M`] (clamped to 40 % of
/// the dart depth).
pub fn contour_dart_drill_points(
    template: &GarmentTemplate,
    panel_id: &str,
    polygon: &PolygonPattern,
) -> Vec<DVec2> {
    if polygon.validate_outer_structure().is_err() {
        return vec![];
    }
    let mut out = vec![];
    for seam in &template.seams {
        if template.inactive_seams.contains(&seam.id) {
            continue;
        }
        if let Some((prev, apex, next)) =
            shared_apex_for_seam(&polygon.points, &polygon.edges, seam, panel_id)
            // Only an inward (concave) V on the CCW outer contour is a contour dart.
            && (apex - prev).perp_dot(next - apex) < -1e-9
            && let Some(drill) = dart_drill_point(apex, prev, next)
        {
            out.push(drill);
        }
    }
    out
}

/// Every dart apex drill-hole position on `panel` (in material metres), covering
/// both open contour darts and internal self-sewn dart holes.
pub fn panel_dart_drill_points(template: &GarmentTemplate, panel: &Panel) -> Vec<DVec2> {
    let Some(polygon) = &panel.polygon else {
        return vec![];
    };
    let mut out = contour_dart_drill_points(template, &panel.id, polygon);
    for hole in &polygon.holes {
        out.extend(dart_hole_drill_points(template, &panel.id, hole));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> PolygonPattern {
        PolygonPattern {
            points: vec![
                DVec2::ZERO,
                DVec2::new(1., 0.),
                DVec2::ONE,
                DVec2::new(0., 1.),
            ],
            edges: vec!["bottom".into(), "right".into(), "top".into(), "left".into()],
            subdivisions: 0,
            meshing: None,
            curves: Default::default(),
            holes: vec![],
            lines: vec![],
            target_lengths: Default::default(),
            notches: Default::default(),
            seam_allowances: Default::default(),
            corner_treatments: Default::default(),
        }
    }

    #[test]
    fn allowance_expands_a_square_outward_and_joins_corners() {
        let mut poly = square();
        for name in &poly.edges {
            poly.seam_allowances.insert(name.clone(), 0.01);
        }
        let contour = poly.cutting_contour().unwrap().unwrap();
        assert!((signed_area(&contour.outer) - 1.02 * 1.02).abs() < 1e-9);
        // The outer contour is the square grown by 10 mm on every side.
        assert!(contour.outer.iter().all(|p| {
            (-0.01 - 1e-9..=1.01 + 1e-9).contains(&p.x)
                && (-0.01 - 1e-9..=1.01 + 1e-9).contains(&p.y)
        }));
        assert!(contour.holes.is_empty());
    }

    #[test]
    fn only_allowanced_edges_move() {
        let mut poly = square();
        poly.seam_allowances.insert("bottom".into(), 0.01);
        let contour = poly.cutting_contour().unwrap().unwrap();
        // The bottom edge moves down by 10 mm; the corners are mitred with the
        // un-allowanced neighbours.
        assert!(contour.outer.iter().any(|p| (p.y + 0.01).abs() < 1e-9));
        assert!(contour.outer.iter().any(|p| (p.y - 1.0).abs() < 1e-9));
    }

    #[test]
    fn a_closed_gap_is_rejected_instead_of_silently_folding() {
        // A horseshoe with 4 mm arms and a 2 mm gap: a 3 mm allowance expands both
        // inner walls by 6 mm, so the gap must close. The naive offset folds into a
        // spurious slot that enters the arms; the check must refuse it.
        let mut poly = square();
        poly.points = vec![
            DVec2::new(0., 0.),
            DVec2::new(0.010, 0.),
            DVec2::new(0.010, 0.02),
            DVec2::new(0.006, 0.02),
            DVec2::new(0.006, 0.004),
            DVec2::new(0.004, 0.004),
            DVec2::new(0.004, 0.02),
            DVec2::new(0., 0.02),
        ];
        poly.edges = (0..8).map(|i| format!("edge{i}")).collect();
        for name in poly.edges.clone() {
            poly.seam_allowances.insert(name, 0.003);
        }
        assert!(poly.cutting_contour().is_err());
        // A 0.5 mm allowance fits the gap.
        for width in poly.seam_allowances.values_mut() {
            *width = 0.0005;
        }
        assert!(poly.cutting_contour().unwrap().is_some());
    }

    #[test]
    fn notch_is_a_v_wedge_pointing_outward() {
        let mut poly = square();
        poly.notches
            .insert("bottom".into(), vec![Notch::new(0.5, 0.005, NotchKind::V)]);
        let marker = poly
            .notch_marker("bottom", &poly.notches["bottom"][0])
            .unwrap();
        assert_eq!(marker.len(), 4);
        assert!((marker[1] - DVec2::new(0.5, -0.005)).length() < 1e-12);
        assert!((marker[0] - DVec2::new(0.4975, 0.)).length() < 1e-12);
        assert!((marker[2] - DVec2::new(0.5025, 0.)).length() < 1e-12);
        poly.notches.clear();
        poly.notches.insert(
            "bottom".into(),
            vec![Notch::new(0.5, 0.005, NotchKind::Slit)],
        );
        assert_eq!(
            poly.notch_marker("bottom", &poly.notches["bottom"][0])
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn a_notch_must_clear_the_boundary_ends() {
        let mut poly = square();
        // 0.5 mm from an end on a 1 m boundary is too close.
        assert!(
            poly.notches
                .insert(
                    "bottom".into(),
                    vec![Notch::new(0.0005, 0.005, NotchKind::V)]
                )
                .is_none()
        );
        assert!(poly.validate_markings().is_err());
        poly.notches
            .insert("bottom".into(), vec![Notch::new(0.5, 0.005, NotchKind::V)]);
        assert!(poly.validate_markings().is_ok());
    }

    #[test]
    fn unknown_boundaries_and_bad_widths_are_rejected() {
        let mut poly = square();
        poly.notches
            .insert("ghost".into(), vec![Notch::new(0.5, 0.005, NotchKind::V)]);
        assert!(poly.validate_markings().is_err());
        poly.notches.clear();
        poly.seam_allowances.insert("ghost".into(), 0.01);
        assert!(poly.validate_markings().is_err());
        poly.seam_allowances.insert("bottom".into(), 0.2);
        assert!(poly.validate_markings().is_err());
    }

    #[test]
    fn corner_treatment_reversed_is_involutive_and_round_trips_snake_case() {
        for t in CornerTreatment::ALL {
            assert_eq!(t.reversed().reversed(), t);
            let json = serde_json::to_string(&t).unwrap();
            let decoded: CornerTreatment = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, t);
        }
        assert_eq!(
            CornerTreatment::MirroredHem.reversed(),
            CornerTreatment::MirroredHemPrev
        );
        assert_eq!(
            CornerTreatment::Squared90.reversed(),
            CornerTreatment::Squared90Prev
        );
        assert_eq!(
            serde_json::to_string(&CornerTreatment::MirroredHemPrev).unwrap(),
            "\"mirrored_hem_prev\""
        );
        assert_eq!(
            serde_json::to_string(&CornerTreatment::Squared90Prev).unwrap(),
            "\"squared90_prev\""
        );
    }
}
