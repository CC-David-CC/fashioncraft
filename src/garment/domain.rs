//! Optional holes and material-space sewing paths; no persisted mesh indices.
use super::{curves, polygon::PolygonPattern};
use glam::DVec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hole {
    /// Clockwise, with one stable directed boundary name per segment.
    pub points: Vec<DVec2>,
    pub edges: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InternalLine {
    pub id: String,
    pub points: Vec<DVec2>,
    /// Symmetric pen tangents at each anchor, in material metres.
    pub tangents: Vec<DVec2>,
    /// A closed internal shape (rectangle, ellipse): the last anchor joins back to the first.
    /// Absent in older documents, which only have open lines.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// Lines sharing a group name are selected and moved together. Absent when ungrouped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}
impl InternalLine {
    /// Flattened path. A closed shape returns its loop with the first point repeated at the
    /// end, so consecutive pairs cover every segment including the closing one.
    pub fn samples(&self) -> Result<Vec<DVec2>, String> {
        if self.closed && self.points.len() < 3 {
            return Err("A closed internal shape needs at least 3 points".into());
        }
        if !(2..=64).contains(&self.points.len())
            || self.tangents.len() != self.points.len()
            || self
                .points
                .iter()
                .chain(&self.tangents)
                .any(|p| !p.is_finite())
        {
            return Err(
                "Internal line requires 2..64 finite points and matching finite tangents".into(),
            );
        }
        let mut out = vec![self.points[0]];
        let n = self.points.len();
        let spans = if self.closed { n } else { n - 1 };
        for i in 0..spans {
            let j = (i + 1) % n;
            let samples = curves::flatten(
                [
                    self.points[i],
                    self.points[i] + self.tangents[i],
                    self.points[j] - self.tangents[j],
                    self.points[j],
                ],
                curves::FLATNESS_M,
            )?;
            out.extend_from_slice(&samples[1..]);
            if out.len() > 4096 {
                return Err("Internal line exceeds the sampling budget".into());
            }
        }
        Ok(out)
    }
}
pub fn area(points: &[DVec2]) -> f64 {
    (0..points.len())
        .map(|i| points[i].perp_dot(points[(i + 1) % points.len()]))
        .sum::<f64>()
        * 0.5
}
pub fn inside(p: DVec2, points: &[DVec2]) -> bool {
    let mut yes = false;
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            yes = !yes;
        }
    }
    yes
}
/// Minimum clearance (0.1 mm) between an internal line and any outline, hole, or other
/// internal line. Below this gap, constrained Delaunay refinement (`min_angle = 25°`,
/// `max_vertices = 20_000`) can exhaust its vertex budget on narrow parallel or acute gaps,
/// or emit triangles below the `1e-14 m²` degenerate-triangle floor in `PolygonPattern::build`.
pub const MIN_LINE_CLEARANCE_M: f64 = 0.0001;

fn point_segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let len2 = d.length_squared();
    if len2 <= 1e-30 {
        return p.distance(a);
    }
    let t = ((p - a).dot(d) / len2).clamp(0., 1.);
    p.distance(a + d * t)
}

fn segment_segment_distance(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> f64 {
    if intersects(a, b, c, d) {
        return 0.;
    }
    point_segment_distance(a, c, d)
        .min(point_segment_distance(b, c, d))
        .min(point_segment_distance(c, a, b))
        .min(point_segment_distance(d, a, b))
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
    let cross = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    cross(a, b, c) * cross(a, b, d) <= eps * eps && cross(c, d, a) * cross(c, d, b) <= eps * eps
}
fn segments(points: &[DVec2], closed: bool) -> Vec<[DVec2; 2]> {
    let mut out: Vec<_> = points.windows(2).map(|p| [p[0], p[1]]).collect();
    if closed {
        out.push([*points.last().unwrap(), points[0]]);
    }
    out
}
pub(crate) fn simple(points: &[DVec2], closed: bool) -> Result<(), String> {
    if points.iter().any(|p| !p.is_finite()) {
        return Err("Coordinate must be finite".into());
    }
    let seg = segments(points, closed);
    for (i, [a, b]) in seg.iter().copied().enumerate() {
        if a.distance(b) < 1e-6 {
            return Err("Segment is zero-length or shorter than 1 µm".into());
        }
        if closed || i + 1 < seg.len() {
            let d = seg[(i + 1) % seg.len()][1];
            if (b - a).perp_dot(d - b).abs() < 1e-12 && (b - a).dot(d - b) < 0. {
                return Err("A line cannot double back over its own segment".into());
            }
        }
        for (j, [c, d]) in seg.iter().copied().enumerate().skip(i + 1) {
            if j == i + 1 || (closed && i == 0 && j == seg.len() - 1) {
                continue;
            }
            if intersects(a, b, c, d) {
                return Err("Outline or line intersects itself".into());
            }
        }
    }
    Ok(())
}
fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
pub fn validate(poly: &PolygonPattern, outer: &[DVec2]) -> Result<(), String> {
    if poly.holes.len() > 32 || poly.lines.len() > 64 {
        return Err("At most 32 holes and 64 internal lines are supported per panel".into());
    }
    let mut names: BTreeSet<_> = poly.edges.iter().map(String::as_str).collect();
    let mut contours = vec![outer];
    let mut budget = outer.len();
    for hole in &poly.holes {
        budget += hole.points.len();
        if budget > 8192 {
            return Err("Outline and internal-line sampling budget exceeded".into());
        }
        if !(3..=4096).contains(&hole.points.len())
            || hole.edges.len() != hole.points.len()
            || area(&hole.points) >= -1e-8
        {
            return Err("Invalid hole: a clockwise outline and named edges are required".into());
        }
        for name in &hole.edges {
            if !name_ok(name) || !names.insert(name) {
                return Err("Duplicate or invalid boundary name".into());
            }
        }
        simple(&hole.points, true)?;
        if !inside(hole.points[0], outer) {
            return Err("Hole lies outside the panel".into());
        }
        for previous in &contours {
            if segments(&hole.points, true).iter().any(|[a, b]| {
                segments(previous, true)
                    .iter()
                    .any(|[c, d]| intersects(*a, *b, *c, *d))
            }) {
                return Err("Holes must not touch or cross another outline".into());
            }
        }
        for previous in contours.iter().skip(1) {
            if inside(hole.points[0], previous) || inside(previous[0], &hole.points) {
                return Err("Holes must not nest or overlap".into());
            }
        }
        contours.push(&hole.points);
    }
    let mut paths: Vec<Vec<DVec2>> = vec![];
    for line in &poly.lines {
        if !name_ok(&line.id) || !names.insert(&line.id) {
            return Err("Duplicate or invalid internal-line name".into());
        }
        if line.group.as_deref().is_some_and(|g| !name_ok(g)) {
            return Err("Invalid internal-line group name".into());
        }
        let points = line.samples()?;
        budget += points.len();
        if budget > 8192 {
            return Err("Outline and internal-line sampling budget exceeded".into());
        }
        if line.closed {
            // The loop repeats its first point; check it as a closed outline.
            simple(&points[..points.len() - 1], true)?;
        } else {
            simple(&points, false)?;
        }
        if points
            .iter()
            .any(|p| !inside(*p, outer) || poly.holes.iter().any(|h| inside(*p, &h.points)))
        {
            return Err("The internal line must stay inside the fabric".into());
        }
        for [a, b] in segments(&points, false) {
            let mut min_gap = f64::INFINITY;
            for c in &contours {
                for [p, q] in segments(c, true) {
                    if a.min(b).x > p.max(q).x + MIN_LINE_CLEARANCE_M
                        || p.min(q).x > a.max(b).x + MIN_LINE_CLEARANCE_M
                        || a.min(b).y > p.max(q).y + MIN_LINE_CLEARANCE_M
                        || p.min(q).y > a.max(b).y + MIN_LINE_CLEARANCE_M
                    {
                        continue;
                    }
                    if intersects(a, b, p, q) {
                        return Err(
                            "An internal line must not touch or cross an outline or another line"
                                .into(),
                        );
                    }
                    min_gap = min_gap.min(segment_segment_distance(a, b, p, q));
                }
            }
            for p in &paths {
                for [c, d] in segments(p, false) {
                    if a.min(b).x > c.max(d).x + MIN_LINE_CLEARANCE_M
                        || c.min(d).x > a.max(b).x + MIN_LINE_CLEARANCE_M
                        || a.min(b).y > c.max(d).y + MIN_LINE_CLEARANCE_M
                        || c.min(d).y > a.max(b).y + MIN_LINE_CLEARANCE_M
                    {
                        continue;
                    }
                    if intersects(a, b, c, d) {
                        return Err(
                            "An internal line must not touch or cross an outline or another line"
                                .into(),
                        );
                    }
                    min_gap = min_gap.min(segment_segment_distance(a, b, c, d));
                }
            }
            if min_gap < MIN_LINE_CLEARANCE_M {
                return Err(format!(
                    "An internal line is too close ({:.4} mm) to an outline or another line (minimum {:.1} mm)",
                    min_gap * 1000.,
                    MIN_LINE_CLEARANCE_M * 1000.
                ));
            }
        }
        paths.push(points);
    }
    if budget > 8192 {
        return Err("Outline and internal-line sampling budget exceeded".into());
    }
    Ok(())
}
impl PolygonPattern {
    pub fn outer_points(&self) -> Result<Vec<DVec2>, String> {
        let mut out = vec![];
        for i in 0..self.points.len() {
            let p = self.edge_points(i)?;
            out.extend_from_slice(&p[..p.len() - 1]);
        }
        Ok(out)
    }
    /// All selectable sewing paths, including hole rims and internal lines.
    pub fn paths(&self) -> Result<Vec<(String, Vec<DVec2>)>, String> {
        let mut out = vec![];
        for (i, name) in self.edges.iter().enumerate() {
            out.push((name.clone(), self.edge_points(i)?));
        }
        for hole in &self.holes {
            for (i, name) in hole.edges.iter().enumerate() {
                out.push((
                    name.clone(),
                    vec![hole.points[i], hole.points[(i + 1) % hole.points.len()]],
                ));
            }
        }
        for line in &self.lines {
            out.push((line.id.clone(), line.samples()?));
        }
        Ok(out)
    }
    pub fn translate_material(&mut self, delta: DVec2) {
        for p in self
            .points
            .iter_mut()
            .chain(self.curves.values_mut().flatten())
        {
            *p += delta;
        }
        for hole in &mut self.holes {
            for p in &mut hole.points {
                *p += delta;
            }
        }
        for line in &mut self.lines {
            for p in &mut line.points {
                *p += delta;
            }
        }
    }
}
