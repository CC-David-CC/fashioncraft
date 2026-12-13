//! Carry a draped shape over to a remeshed panel. Both meshes of the panel are laid out in the
//! same flat arrangement, so a new vertex is located on the old arrangement (nearest triangle,
//! barycentric coordinates in its plane) and takes the same combination of the old draped
//! positions. Outside the old outline the nearest triangle's affine map is extended, so a
//! piece that grew keeps following the local drape instead of tearing back to the flat layout.
use glam::DVec3;

/// Closest distance from `q` to triangle `t` and the (unclamped) barycentric coordinates of
/// `q`'s projection onto the triangle's plane.
fn locate(q: DVec3, t: [DVec3; 3]) -> (f64, [f64; 3]) {
    let [a, b, c] = t;
    let (e1, e2) = (b - a, c - a);
    let d = q - a;
    let (g11, g12, g22) = (e1.dot(e1), e1.dot(e2), e2.dot(e2));
    let det = g11 * g22 - g12 * g12;
    if det <= 1e-30 {
        return (f64::INFINITY, [1., 0., 0.]);
    }
    let (r1, r2) = (d.dot(e1), d.dot(e2));
    let s = (r1 * g22 - r2 * g12) / det;
    let u = (g11 * r2 - g12 * r1) / det;
    let weights = [1. - s - u, s, u];
    let distance = if s >= 0. && u >= 0. && s + u <= 1. {
        (d - e1 * s - e2 * u).length()
    } else {
        let segment = |p: DVec3, r: DVec3| {
            let along = r - p;
            let k = ((q - p).dot(along) / along.length_squared().max(1e-30)).clamp(0., 1.);
            q.distance(p + along * k)
        };
        segment(a, b).min(segment(b, c)).min(segment(c, a))
    };
    (distance, weights)
}

/// Draped positions for the vertices `new_rest` of a remeshed panel, from the old mesh's
/// arrangement `old_rest`, local triangles `old_triangles` and draped positions `old_x`.
pub fn transfer_positions(
    old_rest: &[DVec3],
    old_triangles: &[[usize; 3]],
    old_x: &[DVec3],
    new_rest: &[DVec3],
) -> Vec<DVec3> {
    if old_triangles.is_empty() {
        return new_rest.to_vec();
    }
    let spheres: Vec<(DVec3, f64)> = old_triangles
        .iter()
        .map(|t| {
            let centre = (old_rest[t[0]] + old_rest[t[1]] + old_rest[t[2]]) / 3.;
            let radius = t
                .iter()
                .map(|&i| old_rest[i].distance(centre))
                .fold(0., f64::max);
            (centre, radius)
        })
        .collect();
    new_rest
        .iter()
        .map(|&q| {
            let mut best = (f64::INFINITY, 0usize, [1., 0., 0.]);
            for (k, t) in old_triangles.iter().enumerate() {
                let (centre, radius) = spheres[k];
                if q.distance(centre) - radius > best.0 {
                    continue;
                }
                let (distance, weights) = locate(q, t.map(|i| old_rest[i]));
                if distance < best.0 {
                    best = (distance, k, weights);
                }
            }
            let (_, k, w) = best;
            let t = old_triangles[k];
            old_x[t[0]] * w[0] + old_x[t[1]] * w[1] + old_x[t[2]] * w[2]
        })
        .collect()
}

/// Closest point to `q` on triangle `[a, b, c]`.
pub(crate) fn closest_on_triangle(q: DVec3, [a, b, c]: [DVec3; 3]) -> DVec3 {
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
    let segment = |p: DVec3, r: DVec3| {
        let along = r - p;
        let k = ((q - p).dot(along) / along.length_squared().max(1e-30)).clamp(0., 1.);
        p + along * k
    };
    [segment(a, b), segment(b, c), segment(c, a)]
        .into_iter()
        .min_by(|x, y| x.distance_squared(q).total_cmp(&y.distance_squared(q)))
        .unwrap()
}

/// Maximum seam-correspondence residual (in metres) allowed for the rigid rest-UV placement in
/// `superimpose_panel`. Measured values:
/// - #42 curved-bodice 3-side U-pocket (10 × 12 cm on R = 0.20 m): 4.12 mm (`0.004117 m`)
/// - #42 curved-bodice single straight outer-edge facing (on R = 0.20 m): 0.00 mm (`0.000000 m`)
/// - Tubular sleeve cuff (30 cm ring seam on R = 0.049 m): 157.26 mm (`0.157261 m`)
///
/// `0.025 m` (25 mm) sits at the geometric mean (`sqrt(4.12 × 157.26) ≈ 25.4 mm`), roughly 6×
/// above the curved-pocket residual (leaving headroom for larger patches on torso curvature) and
/// 6× below the cuff ring-seam residual. Above this threshold a flat rigid placement cannot follow
/// the 3D seam (e.g. ring seams on cuffs, waistbands, or collars, or long curved seams), so
/// `superimpose_panel` preserves the piece's current 3D shape and brings it rigidly onto its
/// partner's seam via 3D-to-3D Kabsch alignment before projecting onto the target surface.
const MAX_RIGID_SEAM_RESIDUAL_M: f64 = 0.025;

/// Consistent outward sign (`Some(+1.0)` or `Some(-1.0)`) voted by a single piece's triangles
/// relative to the vertical axis through `axis`, or `None` when the vote is inconclusive.
fn piece_outward_sign(target_x: &[DVec3], triangles: &[[usize; 3]], axis: DVec3) -> Option<f64> {
    let mut vote = 0.0;
    let mut weight = 0.0;
    for t in triangles {
        let [a, b, c] = t.map(|i| target_x[i]);
        let cross = (b - a).cross(c - a);
        let centre = (a + b + c) / 3.0;
        let mut away = centre - axis;
        away.y = 0.0;
        vote += cross.dot(away);
        weight += cross.length() * away.length();
    }
    if weight > 0.0 && vote.abs() > 1e-6 * weight {
        Some(if vote >= 0.0 { 1.0 } else { -1.0 })
    } else {
        None
    }
}

/// Per-triangle outward sign (`Some(+1.0)`, `Some(-1.0)`, or `None` for per-point fallback),
/// voted independently over each connected piece in `target_triangles`.
fn surface_outward_signs(
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    axis: DVec3,
) -> Vec<Option<f64>> {
    if target_triangles.is_empty() {
        return Vec::new();
    }
    let mut parent: Vec<usize> = (0..target_x.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for t in target_triangles {
        let r0 = find(&mut parent, t[0]);
        for &v in &t[1..] {
            let rv = find(&mut parent, v);
            if rv != r0 {
                parent[rv] = r0;
            }
        }
    }
    let mut votes: std::collections::HashMap<usize, (f64, f64)> = std::collections::HashMap::new();
    for t in target_triangles {
        let root = find(&mut parent, t[0]);
        let [a, b, c] = t.map(|i| target_x[i]);
        let cross = (b - a).cross(c - a);
        let centre = (a + b + c) / 3.0;
        let mut away = centre - axis;
        away.y = 0.0;
        let entry = votes.entry(root).or_insert((0.0, 0.0));
        entry.0 += cross.dot(away);
        entry.1 += cross.length() * away.length();
    }
    target_triangles
        .iter()
        .map(|t| {
            let root = find(&mut parent, t[0]);
            let (vote, weight) = votes[&root];
            if weight > 0.0 && vote.abs() > 1e-6 * weight {
                Some(if vote >= 0.0 { 1.0 } else { -1.0 })
            } else {
                None
            }
        })
        .collect()
}

/// Orient a raw face normal or cross vector outward: use the piece's voted sign when conclusive,
/// or fall back to the per-point rule (away from the vertical axis through `axis`) otherwise.
/// When `away` has no component along `v` (for example on an exactly horizontal target or one
/// whose plane contains `axis`), keep ClothCraft's `(u, -v, 0)` front-face convention (`-v`).
fn orient_outward(v: DVec3, point: DVec3, sign: Option<f64>, axis: DVec3) -> DVec3 {
    match sign {
        Some(s) => v * s,
        None => {
            let mut away = point - axis;
            away.y = 0.0;
            let dot = v.dot(away);
            let scale = v.length() * away.length();
            if scale > 0.0 && dot.abs() > 1e-12 * scale {
                if dot < 0.0 { -v } else { v }
            } else {
                -v
            }
        }
    }
}

/// Boundary edges (shared by only one triangle in `target_triangles`) and their incident vertices.
struct SurfaceTopology {
    boundary_edges: std::collections::HashSet<(usize, usize)>,
    boundary_verts: std::collections::HashSet<usize>,
}

fn surface_topology(target_triangles: &[[usize; 3]]) -> SurfaceTopology {
    let mut edge_counts: std::collections::HashMap<(usize, usize), usize> =
        std::collections::HashMap::with_capacity(target_triangles.len() * 2);
    for t in target_triangles {
        for k in 0..3 {
            let (u, v) = (t[k], t[(k + 1) % 3]);
            let key = if u < v { (u, v) } else { (v, u) };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }
    let mut boundary_edges = std::collections::HashSet::new();
    let mut boundary_verts = std::collections::HashSet::new();
    for (edge, count) in edge_counts {
        if count == 1 {
            boundary_edges.insert(edge);
            boundary_verts.insert(edge.0);
            boundary_verts.insert(edge.1);
        }
    }
    SurfaceTopology {
        boundary_edges,
        boundary_verts,
    }
}

/// Closest point to `q` on triangle `t = [ia, ib, ic]` with vertex positions `[a, b, c]`,
/// together with whether the closest feature lies on a boundary edge of `topo`.
fn closest_on_triangle_feature(
    q: DVec3,
    [a, b, c]: [DVec3; 3],
    [ia, ib, ic]: [usize; 3],
    topo: &SurfaceTopology,
) -> (DVec3, bool) {
    let (e1, e2) = (b - a, c - a);
    let d = q - a;
    let (g11, g12, g22) = (e1.dot(e1), e1.dot(e2), e2.dot(e2));
    let det = g11 * g22 - g12 * g12;
    if det > 1e-30 {
        let (r1, r2) = (d.dot(e1), d.dot(e2));
        let s = (r1 * g22 - r2 * g12) / det;
        let u = (g11 * r2 - g12 * r1) / det;
        if s >= 0. && u >= 0. && s + u <= 1. {
            return (a + e1 * s + e2 * u, false);
        }
    }
    let seg = |p: DVec3, r: DVec3, ip: usize, ir: usize| {
        let along = r - p;
        let k = ((q - p).dot(along) / along.length_squared().max(1e-30)).clamp(0., 1.);
        let pt = p + along * k;
        let on_boundary = if k <= 1e-12 {
            topo.boundary_verts.contains(&ip)
        } else if k >= 1.0 - 1e-12 {
            topo.boundary_verts.contains(&ir)
        } else {
            let key = if ip < ir { (ip, ir) } else { (ir, ip) };
            topo.boundary_edges.contains(&key)
        };
        (pt, on_boundary)
    };
    [seg(a, b, ia, ib), seg(b, c, ib, ic), seg(c, a, ic, ia)]
        .into_iter()
        .min_by(|(x, _), (y, _)| x.distance_squared(q).total_cmp(&y.distance_squared(q)))
        .unwrap()
}

/// Closest point on `target_triangles` to `q`, together with its squared distance, outward unit
/// normal, and whether the closest feature lies on a target boundary edge.
fn closest_on_surface_feature(
    q: DVec3,
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    outward_signs: &[Option<f64>],
    axis: DVec3,
    topo: &SurfaceTopology,
) -> (f64, DVec3, DVec3, bool) {
    let mut best = (f64::INFINITY, q, DVec3::Z, false);
    for (idx, &t) in target_triangles.iter().enumerate() {
        let corners = t.map(|i| target_x[i]);
        let (p, on_boundary) = closest_on_triangle_feature(q, corners, t, topo);
        let d = p.distance_squared(q);
        if d < best.0 {
            let raw_n = (corners[1] - corners[0])
                .cross(corners[2] - corners[0])
                .normalize_or_zero();
            let p_plane = q - raw_n * (q - p).dot(raw_n);
            let normal = orient_outward(raw_n, p_plane, outward_signs[idx], axis);
            best = (d, p, normal, on_boundary);
        }
    }
    best
}

/// Closest point on `target_triangles` to `q`, together with its squared distance and outward unit
/// normal oriented by the winning triangle's piece sign (falling back to away-from-`axis`).
fn closest_on_surface(
    q: DVec3,
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    outward_signs: &[Option<f64>],
    axis: DVec3,
) -> (f64, DVec3, DVec3) {
    let mut best = (f64::INFINITY, q, DVec3::Z);
    for (idx, t) in target_triangles.iter().enumerate() {
        let corners = t.map(|i| target_x[i]);
        let p = closest_on_triangle(q, corners);
        let d = p.distance_squared(q);
        if d < best.0 {
            let raw_n = (corners[1] - corners[0])
                .cross(corners[2] - corners[0])
                .normalize_or_zero();
            let p_plane = q - raw_n * (q - p).dot(raw_n);
            let normal = orient_outward(raw_n, p_plane, outward_signs[idx], axis);
            best = (d, p, normal);
        }
    }
    best
}

/// Tangential distance from `q` to its closest triangle on `target_triangles` (zero whenever `q`
/// projects orthogonally onto the interior of a target face).
fn tangential_offset(
    q: DVec3,
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    outward_signs: &[Option<f64>],
    axis: DVec3,
) -> f64 {
    let (_, closest, normal) =
        closest_on_surface(q, target_x, target_triangles, outward_signs, axis);
    let diff = q - closest;
    (diff - normal * diff.dot(normal)).length()
}

/// Best-fit unit normal of a point cloud around `centre`, or `None` when degenerate/collinear.
fn cloud_normal(points: &[DVec3], centre: DVec3) -> Option<DVec3> {
    if points.len() < 3 {
        return None;
    }
    // Principal direction 1: farthest point from centre.
    let mut e1 = DVec3::ZERO;
    let mut best1 = 0.0;
    for &p in points {
        let d = p - centre;
        let l2 = d.length_squared();
        if l2 > best1 {
            best1 = l2;
            e1 = d;
        }
    }
    if best1 <= 1e-18 {
        return None;
    }
    e1 /= best1.sqrt();
    // Principal direction 2: farthest perpendicular component from e1.
    let mut e2 = DVec3::ZERO;
    let mut best2 = 0.0;
    for &p in points {
        let d = p - centre;
        let perp = d - e1 * d.dot(e1);
        let l2 = perp.length_squared();
        if l2 > best2 {
            best2 = l2;
            e2 = perp;
        }
    }
    if best2 <= 1e-18 {
        return None;
    }
    e2 /= best2.sqrt();
    Some(e1.cross(e2).normalize_or_zero())
}

/// Support `points` (already brought near `target_triangles`) onto `target_triangles` at signed
/// normal offset `±offset`, using iterative plane projection so curved facet creases settle to a
/// fixed point at the exact margin.
fn project_onto_surface(
    points: &[DVec3],
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    outward_signs: &[Option<f64>],
    axis: DVec3,
    over: bool,
    offset: f64,
) -> Vec<DVec3> {
    let sign = if over { 1.0 } else { -1.0 };
    let topo = surface_topology(target_triangles);
    points
        .iter()
        .map(|&q| {
            // Two surface-plane passes snap curved-crease projections onto the landed face while
            // keeping points past a boundary edge spaced out instead of piling up on the edge.
            let (_, closest1, n1, on_boundary1) = closest_on_surface_feature(
                q,
                target_x,
                target_triangles,
                outward_signs,
                axis,
                &topo,
            );
            let p1 = q - n1 * (q - closest1).dot(n1);
            let (_, closest2, n2, on_boundary2) = closest_on_surface_feature(
                p1,
                target_x,
                target_triangles,
                outward_signs,
                axis,
                &topo,
            );
            let p2 = p1 - n2 * (p1 - closest2).dot(n2);
            // Only when the closest feature is a true boundary edge (used by one triangle) both
            // before and after Pass 1 and both projections stay past the edge, keep the single
            // plane projection (as in `e8b0769`) instead of chaining passes across tilted
            // boundary facets. Interior creases and narrow slits always get full refinement.
            if on_boundary1
                && on_boundary2
                && p1.distance(closest1) > offset.max(1e-3)
                && p2.distance(closest2) > offset.max(1e-3)
            {
                return p1 + n1 * (sign * offset);
            }
            let mut r = p2 + n2 * (sign * offset);
            // Fixed-point refinement for concave-side facet creases (e.g. Under on a convex curve):
            // if the offset point crossed onto a closer neighbour facet, re-offset from that facet
            // so the margin is respected against the whole surface and repeating is idempotent.
            for _ in 0..3 {
                let (_, c_r, n_r) =
                    closest_on_surface(r, target_x, target_triangles, outward_signs, axis);
                let p_r = r - n_r * (r - c_r).dot(n_r);
                let next = p_r + n_r * (sign * offset);
                if next.distance(r) <= 1e-13 {
                    return next;
                }
                r = next;
            }
            r
        })
        .collect()
}

/// Lay a piece on another piece's draped surface: if `moved` starts off to the side of the
/// `target` surface (positions `target_x`, triangles `target_triangles` indexing them), first
/// bring it rigidly onto the nearest zone of `target`, aligned with `target`'s local surface
/// normal, and then lay each vertex onto `target`'s surface at `offset` along the outward normal
/// (away from the vertical axis through `axis`) when `over`, inwards otherwise. For facings,
/// linings, cuffs and collars that are sewn to the target and should start on it, not through it.
pub fn superimpose_positions(
    moved: &[DVec3],
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    axis: DVec3,
    over: bool,
    offset: f64,
) -> Vec<DVec3> {
    if target_triangles.is_empty() || moved.is_empty() {
        return moved.to_vec();
    }
    let outward_signs = surface_outward_signs(target_x, target_triangles, axis);
    superimpose_positions_with_signs(
        moved,
        target_x,
        target_triangles,
        &outward_signs,
        axis,
        over,
        offset,
    )
}

fn superimpose_positions_with_signs(
    moved: &[DVec3],
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    outward_signs: &[Option<f64>],
    axis: DVec3,
    over: bool,
    offset: f64,
) -> Vec<DVec3> {
    if target_triangles.is_empty() || moved.is_empty() {
        return moved.to_vec();
    }
    let centre = moved.iter().copied().sum::<DVec3>() / moved.len() as f64;
    let off_count = moved
        .iter()
        .filter(|&&q| tangential_offset(q, target_x, target_triangles, outward_signs, axis) > 1e-3)
        .count();
    let (_, p_near, n_near) =
        closest_on_surface(centre, target_x, target_triangles, outward_signs, axis);
    let centre_tang = {
        let d = centre - p_near;
        (d - n_near * d.dot(n_near)).length()
    };

    let brought: Vec<DVec3> = if off_count > 0
        && (centre_tang > 1e-3 || (off_count * 2 > moved.len() && centre.distance(p_near) > 0.05))
    {
        // Area-weighted centroid of the target surface.
        let (mut c_target, mut area_sum) = (DVec3::ZERO, 0.0);
        for t in target_triangles {
            let [a, b, c] = t.map(|i| target_x[i]);
            let area = 0.5 * (b - a).cross(c - a).length();
            c_target += ((a + b + c) / 3.0) * area;
            area_sum += area;
        }
        if area_sum > 0.0 {
            c_target /= area_sum;
        } else {
            c_target = p_near;
        }
        let to_interior = c_target - p_near;
        let mut tang_in = (to_interior - n_near * to_interior.dot(n_near)).normalize_or_zero();
        if tang_in == DVec3::ZERO {
            let approach = p_near - centre;
            tang_in = (approach - n_near * approach.dot(n_near)).normalize_or_zero();
        }
        let align = |target_n: DVec3| -> glam::DQuat {
            let Some(mut n_m) = cloud_normal(moved, centre) else {
                return glam::DQuat::IDENTITY;
            };
            if n_m.dot(target_n) < 0.0 {
                n_m = -n_m;
            }
            glam::DQuat::from_rotation_arc(n_m, target_n)
        };
        let rot_near = align(n_near);
        let half_extent = moved
            .iter()
            .map(|&q| (rot_near * (q - centre)).dot(tang_in).abs())
            .fold(0.0_f64, f64::max);
        let max_inward = to_interior.dot(tang_in).max(0.0);
        let inward_step = half_extent.min(max_inward);
        let anchor_raw = p_near + tang_in * inward_step;
        let (_, mut anchor, n_anchor) =
            closest_on_surface(anchor_raw, target_x, target_triangles, outward_signs, axis);
        let rot = align(n_anchor);
        let mut placed: Vec<DVec3> = moved.iter().map(|&q| anchor + rot * (q - centre)).collect();
        // If any rotated corner of `moved` still overhangs a target boundary edge, nudge the
        // landing anchor inward along the worst overhang vector so the piece sits cleanly inside
        // the target footprint (monotonically reducing overhang without oscillating when `moved`
        // is larger than `target`).
        for _ in 0..4 {
            let mut worst_shift = DVec3::ZERO;
            let mut worst_len = 0.0;
            for &q in &placed {
                let (_, closest, n) =
                    closest_on_surface(q, target_x, target_triangles, outward_signs, axis);
                let diff = closest - q;
                let tang = diff - n * diff.dot(n);
                let len = tang.length();
                if len > worst_len {
                    worst_len = len;
                    worst_shift = tang;
                }
            }
            if worst_len <= 1e-6 {
                break;
            }
            let (_, next_anchor, next_n) = closest_on_surface(
                anchor + worst_shift,
                target_x,
                target_triangles,
                outward_signs,
                axis,
            );
            let next_rot = align(next_n);
            let next_placed: Vec<DVec3> = moved
                .iter()
                .map(|&q| next_anchor + next_rot * (q - centre))
                .collect();
            let next_worst = next_placed
                .iter()
                .map(|&q| tangential_offset(q, target_x, target_triangles, outward_signs, axis))
                .fold(0.0_f64, f64::max);
            if next_worst + 1e-9 < worst_len {
                anchor = next_anchor;
                placed = next_placed;
            } else {
                break;
            }
        }
        placed
    } else {
        moved.to_vec()
    };

    project_onto_surface(
        &brought,
        target_x,
        target_triangles,
        outward_signs,
        axis,
        over,
        offset,
    )
}

/// Lay piece `panel` over (`over = true`) or under (`over = false`) its `partners` in `garment`
/// at their current 3D positions `x`, `offset` metres clear of the target surface. For facings,
/// linings, cuffs and collars that are sewn to the target and should start on it, not through it.
///
/// When active seams join `panel` to `partners`, a rigid placement from rest material coordinates
/// `garment.mesh.uv` along those seam correspondences is used whenever every seam correspondence
/// lands within `MAX_RIGID_SEAM_RESIDUAL_M` of its partner point (so placement is independent of
/// where `panel` started and repeating is bit-identical). When the flat rigid fit exceeds that
/// threshold (for example ring seams on cuffs, waistbands, or collars, or long curved seams), the
/// piece's current 3D shape is preserved and brought rigidly onto its partner's seam via 3D-to-3D
/// Kabsch alignment before projecting onto the target surface. Without active seams, or when seam
/// alignment cannot determine a frame, it falls back to `superimpose_positions`. Returns `None`
/// if `panel` or `partners` have no geometry.
#[allow(clippy::too_many_arguments)]
pub fn superimpose_panel(
    template: &super::GarmentTemplate,
    garment: &super::CompiledGarment,
    x: &[DVec3],
    panel: &str,
    partners: &std::collections::BTreeSet<&str>,
    axis: DVec3,
    over: bool,
    offset: f64,
) -> Option<Vec<DVec3>> {
    let moved = garment.panels.iter().find(|p| p.id == panel)?;
    let mut target_triangles: Vec<[usize; 3]> = Vec::new();
    let mut outward_signs: Vec<Option<f64>> = Vec::new();
    for p in garment
        .panels
        .iter()
        .filter(|p| partners.contains(p.id.as_str()))
    {
        let start = target_triangles.len();
        target_triangles.extend(
            garment.mesh.triangles[p.triangles.clone()]
                .iter()
                .map(|t| t.vertices),
        );
        let sign = piece_outward_sign(x, &target_triangles[start..], axis);
        outward_signs.resize(target_triangles.len(), sign);
    }
    if target_triangles.is_empty() {
        return None;
    }
    let partner_ranges: Vec<&super::template::PanelRange> = garment
        .panels
        .iter()
        .filter(|p| partners.contains(p.id.as_str()))
        .collect();
    let is_partner_vertex = |v: usize| partner_ranges.iter().any(|r| r.vertices.contains(&v));

    // Collect seam correspondences: rest UV and current 3D position on `moved`, current 3D
    // position on `partners`, and the partner vertex ids on that seam segment for local
    // normal/interior lookup.
    let at = |side: &[(usize, f64); 2]| side.iter().map(|(v, w)| x[*v] * *w).sum::<DVec3>();
    let uv_at = |side: &[(usize, f64); 2]| {
        side.iter()
            .map(|(v, w)| garment.mesh.uv[*v] * *w)
            .sum::<glam::DVec2>()
    };
    let mut pairs_uv: Vec<(glam::DVec2, DVec3, [usize; 2])> = Vec::new();
    let mut pairs_3d: Vec<(DVec3, DVec3, [usize; 2])> = Vec::new();
    for spec in &template.seams {
        let touches_moved = spec.references().any(|r| r.panel == panel);
        let touches_partner = spec
            .references()
            .any(|r| partners.contains(r.panel.as_str()));
        if !touches_moved || !touches_partner {
            continue;
        }
        let Some(seam) = garment.seams.iter().find(|s| s.id == spec.id) else {
            continue;
        };
        let guides = if !seam.pairs.is_empty() {
            &seam.pairs
        } else {
            &seam.guides
        };
        for g in guides {
            let (s_m, s_p) = if moved.vertices.contains(&g[0][0].0) && is_partner_vertex(g[1][0].0)
            {
                (&g[0], &g[1])
            } else if moved.vertices.contains(&g[1][0].0) && is_partner_vertex(g[0][0].0) {
                (&g[1], &g[0])
            } else {
                continue;
            };
            let p_partner = at(s_p);
            let p_verts = [s_p[0].0, s_p[1].0];
            pairs_uv.push((uv_at(s_m), p_partner, p_verts));
            pairs_3d.push((at(s_m), p_partner, p_verts));
        }
    }

    let moved_uv = &garment.mesh.uv[moved.vertices.clone()];
    let moved_x = &x[moved.vertices.clone()];
    if let Some((brought_uv, max_residual)) = align_uv_to_seam(
        moved_uv,
        &pairs_uv,
        x,
        &target_triangles,
        &outward_signs,
        axis,
    ) {
        let brought = if max_residual <= MAX_RIGID_SEAM_RESIDUAL_M {
            brought_uv
        } else {
            // Flat rest-UV rigid placement exceeded the residual threshold: preserve the piece's
            // current 3D shape and bring it rigidly onto the partner's seam via 3D-to-3D Kabsch.
            let moved_front = garment.mesh.triangles[moved.triangles.clone()]
                .iter()
                .map(|t| {
                    let [a, b, c] = t.vertices.map(|i| x[i]);
                    -(b - a).cross(c - a)
                })
                .sum::<DVec3>()
                .normalize_or_zero();
            match align_3d_to_seam(
                moved_x,
                moved_front,
                &pairs_3d,
                x,
                &target_triangles,
                &outward_signs,
                axis,
            ) {
                Some(brought_3d) => brought_3d,
                None => {
                    return Some(superimpose_positions_with_signs(
                        moved_x,
                        x,
                        &target_triangles,
                        &outward_signs,
                        axis,
                        over,
                        offset,
                    ));
                }
            }
        };
        return Some(project_onto_surface(
            &brought,
            x,
            &target_triangles,
            &outward_signs,
            axis,
            over,
            offset,
        ));
    }

    Some(superimpose_positions_with_signs(
        moved_x,
        x,
        &target_triangles,
        &outward_signs,
        axis,
        over,
        offset,
    ))
}

/// Eigendecomposition of a 3x3 real symmetric matrix via cyclic Jacobi rotations, returning
/// eigenvalues sorted descending and right-handed orthonormal eigenvectors.
fn symmetric_3x3_eigen(mut a: [[f64; 3]; 3]) -> ([f64; 3], [DVec3; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..30 {
        let mut converged = true;
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            let apq = a[p][q];
            let scale = (a[p][p].abs() + a[q][q].abs()).max(1e-30);
            if apq.abs() <= 1e-15 * scale {
                continue;
            }
            converged = false;
            let tau = (a[q][q] - a[p][p]) / (2.0 * apq);
            let t = if tau >= 0.0 {
                1.0 / (tau + (1.0 + tau * tau).sqrt())
            } else {
                -1.0 / (-tau + (1.0 + tau * tau).sqrt())
            };
            let c = 1.0 / (1.0 + t * t).sqrt();
            let s = t * c;
            let app = a[p][p];
            let aqq = a[q][q];
            a[p][p] = app - t * apq;
            a[q][q] = aqq + t * apq;
            a[p][q] = 0.0;
            a[q][p] = 0.0;
            let r = 3 - p - q;
            let arp = a[r][p];
            let arq = a[r][q];
            a[r][p] = c * arp - s * arq;
            a[p][r] = a[r][p];
            a[r][q] = s * arp + c * arq;
            a[q][r] = a[r][q];
            for row in &mut v {
                let vp = row[p];
                let vq = row[q];
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
        if converged {
            break;
        }
    }
    let mut order = [0usize, 1, 2];
    order.sort_by(|&i, &j| a[j][j].total_cmp(&a[i][i]));
    let col = |j: usize| DVec3::new(v[0][j], v[1][j], v[2][j]);
    let evals = [
        a[order[0]][order[0]],
        a[order[1]][order[1]],
        a[order[2]][order[2]],
    ];
    let v0 = col(order[0]).normalize_or_zero();
    let v1_raw = col(order[1]);
    let v1 = (v1_raw - v0 * v1_raw.dot(v0)).normalize_or_zero();
    let v2 = v0.cross(v1);
    (evals, [v0, v1, v2])
}

/// Local outward normal `n_seam` and across-seam tangent `across` along a rank-1 partner seam,
/// together with whether partner triangles sit predominantly on one side of the seam (an outer
/// boundary, `interior_sided = true`, where `across` points into the target interior).
#[allow(clippy::too_many_arguments)]
fn rank1_target_seam_frame(
    c_p: DVec3,
    along: DVec3,
    seam_points: impl Iterator<Item = DVec3>,
    seam_verts: &std::collections::BTreeSet<usize>,
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    outward_signs: &[Option<f64>],
    axis: DVec3,
) -> Option<(DVec3, DVec3, bool)> {
    let mut n_seam = DVec3::ZERO;
    let mut adj_tris: Vec<(DVec3, f64)> = Vec::new();
    for (tri_idx, t) in target_triangles.iter().enumerate() {
        if t.iter().any(|v| seam_verts.contains(v)) {
            let [a, b, c] = t.map(|i| target_x[i]);
            let tri_c = (a + b + c) / 3.0;
            let raw_cross = (b - a).cross(c - a);
            let cross = orient_outward(raw_cross, tri_c, outward_signs[tri_idx], axis);
            let area = 0.5 * cross.length();
            n_seam += cross;
            adj_tris.push((tri_c, area));
        }
    }
    if n_seam.length_squared() <= 1e-24 {
        for p in seam_points {
            let (_, _, n_loc) =
                closest_on_surface(p, target_x, target_triangles, outward_signs, axis);
            n_seam += n_loc;
        }
    }
    n_seam = (n_seam - along * n_seam.dot(along)).normalize_or_zero();
    if n_seam == DVec3::ZERO {
        return None;
    }
    let mut across = n_seam.cross(along).normalize_or_zero();
    if across == DVec3::ZERO {
        return None;
    }
    let (mut sum_signed, mut sum_abs) = (0.0, 0.0);
    for (tri_c, area) in &adj_tris {
        let proj = (*tri_c - c_p).dot(across);
        sum_signed += proj * area;
        sum_abs += proj.abs() * area;
    }
    let interior_sided = sum_abs > 0.0 && sum_signed.abs() > 0.35 * sum_abs;
    if interior_sided && sum_signed < 0.0 {
        across = -across;
    }
    Some((n_seam, across, interior_sided))
}

/// Rigidly bring a piece's current 3D positions `moved_x` onto its partner's seam via 3D-to-3D
/// Kabsch alignment over correspondences `(a_k, b_k, partner_verts_k)`. Preserves the piece's
/// current 3D shape (including tubular/curved arrangements) while landing its seam on the
/// partner. For rank-1 (collinear) source seams, completes the rotation around the seam axis
/// into the target surface interior (or keeping `moved_front` outward on internal lines).
fn align_3d_to_seam(
    moved_x: &[DVec3],
    moved_front: DVec3,
    pairs: &[(DVec3, DVec3, [usize; 2])],
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    outward_signs: &[Option<f64>],
    axis: DVec3,
) -> Option<Vec<DVec3>> {
    if pairs.len() < 2 || moved_x.is_empty() {
        return None;
    }
    let n = pairs.len() as f64;
    let c_a = pairs.iter().map(|(a, _, _)| *a).sum::<DVec3>() / n;
    let c_b = pairs.iter().map(|(_, b, _)| *b).sum::<DVec3>() / n;

    // 3x3 cross-covariance H = sum (b_k - c_b) (a_k - c_a)^T.
    let mut h = [[0.0_f64; 3]; 3];
    for (a, b, _) in pairs {
        let da = (*a - c_a).to_array();
        let db = (*b - c_b).to_array();
        for r in 0..3 {
            for c in 0..3 {
                h[r][c] += db[r] * da[c];
            }
        }
    }
    let h_mul = |v: DVec3| {
        let va = v.to_array();
        DVec3::new(
            h[0][0] * va[0] + h[0][1] * va[1] + h[0][2] * va[2],
            h[1][0] * va[0] + h[1][1] * va[1] + h[1][2] * va[2],
            h[2][0] * va[0] + h[2][1] * va[1] + h[2][2] * va[2],
        )
    };
    let mut g = [[0.0_f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            g[i][j] = h[0][i] * h[0][j] + h[1][i] * h[1][j] + h[2][i] * h[2][j];
        }
    }
    let (evals, [v0, v1, v2]) = symmetric_3x3_eigen(g);
    if evals[0] <= 1e-18 || v0 == DVec3::ZERO {
        return None;
    }

    // Rank >= 2 (tubular ring seams, curved/multi-edge seams): proper Kabsch rotation in SO(3).
    if evals[1] > 1e-8 * evals[0] {
        let u0 = h_mul(v0).normalize_or_zero();
        let u1_raw = h_mul(v1);
        let u1 = (u1_raw - u0 * u1_raw.dot(u0)).normalize_or_zero();
        if u0 != DVec3::ZERO && u1 != DVec3::ZERO {
            let u2 = u0.cross(u1);
            return Some(
                moved_x
                    .iter()
                    .map(|&q| {
                        let d = q - c_a;
                        c_b + u0 * d.dot(v0) + u1 * d.dot(v1) + u2 * d.dot(v2)
                    })
                    .collect(),
            );
        }
    }

    // Rank 1 (collinear source seam in 3D, e.g. a flat facing or yoke starting away from a curved
    // target): align the seam direction onto `along` and fold the piece into the target interior.
    let d_a = v0;
    let along = h_mul(d_a).normalize_or_zero();
    if along == DVec3::ZERO {
        return None;
    }
    let c_moved = moved_x.iter().copied().sum::<DVec3>() / moved_x.len() as f64;
    let mut side_a = ((c_moved - c_a) - d_a * (c_moved - c_a).dot(d_a)).normalize_or_zero();
    if side_a == DVec3::ZERO {
        side_a = d_a.any_orthonormal_vector();
    }
    let n_a = d_a.cross(side_a);

    let seam_verts: std::collections::BTreeSet<usize> = pairs
        .iter()
        .flat_map(|(_, _, vs)| vs.iter().copied())
        .collect();
    let (n_seam, mut across, interior_sided) = rank1_target_seam_frame(
        c_b,
        along,
        pairs.iter().map(|&(_, p, _)| p),
        &seam_verts,
        target_x,
        target_triangles,
        outward_signs,
        axis,
    )?;
    if !interior_sided && moved_front != DVec3::ZERO {
        let n_b = along.cross(across);
        let mapped_front = along * moved_front.dot(d_a)
            + across * moved_front.dot(side_a)
            + n_b * moved_front.dot(n_a);
        if mapped_front.dot(n_seam) < 0.0 {
            across = -across;
        }
    }
    let n_b = along.cross(across);
    Some(
        moved_x
            .iter()
            .map(|&q| {
                let d = q - c_a;
                c_b + along * d.dot(d_a) + across * d.dot(side_a) + n_b * d.dot(n_a)
            })
            .collect(),
    )
}

/// Rigidly embed a piece's rest 2D coordinates `moved_uv` into 3D space along seam correspondences
/// `(u_k, p_k, partner_verts_k)` on `target_triangles`, returning the placed vertices and the
/// maximum seam-correspondence residual `max_k ||place(u_k) - p_k||` in metres. Uses the exact
/// 2D-to-3D polar factor when the seam points span 2D, and a local tangent frame oriented into
/// `target`'s interior when the seam is a single straight line.
fn align_uv_to_seam(
    moved_uv: &[glam::DVec2],
    pairs: &[(glam::DVec2, DVec3, [usize; 2])],
    target_x: &[DVec3],
    target_triangles: &[[usize; 3]],
    outward_signs: &[Option<f64>],
    axis: DVec3,
) -> Option<(Vec<DVec3>, f64)> {
    if pairs.len() < 2 || moved_uv.is_empty() {
        return None;
    }
    let n = pairs.len() as f64;
    let c_u = pairs.iter().map(|(u, _, _)| *u).sum::<glam::DVec2>() / n;
    let c_p = pairs.iter().map(|(_, p, _)| *p).sum::<DVec3>() / n;

    // 3x2 cross-covariance M = sum (p_k - c_p) (u_k - c_u)^T = [m1, m2].
    let (mut m1, mut m2) = (DVec3::ZERO, DVec3::ZERO);
    for (u, p, _) in pairs {
        let du = *u - c_u;
        let dp = *p - c_p;
        m1 += dp * du.x;
        m2 += dp * du.y;
    }
    let g11 = m1.dot(m1);
    let g12 = m1.dot(m2);
    let g22 = m2.dot(m2);
    let trace = g11 + g22;
    let diff = g11 - g22;
    let disc = diff.hypot(2.0 * g12);
    let lambda1 = 0.5 * (trace + disc);
    let lambda2 = (0.5 * (trace - disc)).max(0.0);
    if lambda1 <= 1e-18 {
        return None;
    }
    let angle = 0.5 * (2.0 * g12).atan2(diff);
    let v1 = glam::DVec2::new(angle.cos(), angle.sin());
    let v2 = glam::DVec2::new(-v1.y, v1.x);

    // Rank 2 (multi-edge or curved seam): exact 2D-to-3D Procrustes polar factor [e1, e2].
    if lambda2 > 1e-8 * lambda1 {
        let w1 = (m1 * v1.x + m2 * v1.y).normalize_or_zero();
        let w2_raw = m1 * v2.x + m2 * v2.y;
        let w2 = (w2_raw - w1 * w2_raw.dot(w1)).normalize_or_zero();
        if w1 != DVec3::ZERO && w2 != DVec3::ZERO {
            let e1 = w1 * v1.x + w2 * v2.x;
            let e2 = w1 * v1.y + w2 * v2.y;
            let place = |u: glam::DVec2| {
                let d = u - c_u;
                c_p + e1 * d.x + e2 * d.y
            };
            let max_residual = pairs
                .iter()
                .map(|(u, p, _)| place(*u).distance(*p))
                .fold(0.0_f64, f64::max);
            return Some((moved_uv.iter().map(|&u| place(u)).collect(), max_residual));
        }
    }

    // Rank 1 (single straight seam edge): align along the seam and extend into the target surface.
    let u_dir = v1;
    let along = (m1 * v1.x + m2 * v1.y).normalize_or_zero();
    if along == DVec3::ZERO {
        return None;
    }
    let seam_verts: std::collections::BTreeSet<usize> = pairs
        .iter()
        .flat_map(|(_, _, vs)| vs.iter().copied())
        .collect();
    let (n_seam, mut across, interior_sided) = rank1_target_seam_frame(
        c_p,
        along,
        pairs.iter().map(|&(_, p, _)| p),
        &seam_verts,
        target_x,
        target_triangles,
        outward_signs,
        axis,
    )?;

    let c_moved_uv = moved_uv.iter().copied().sum::<glam::DVec2>() / moved_uv.len() as f64;
    let mut side_2d = u_dir.perp();
    if side_2d.dot(c_moved_uv - c_u) < 0.0 {
        side_2d = -side_2d;
    }

    if !interior_sided {
        let u_axis_3d = along * u_dir.x + across * side_2d.x;
        let v_axis_3d = along * u_dir.y + across * side_2d.y;
        if v_axis_3d.cross(u_axis_3d).dot(n_seam) < 0.0 {
            across = -across;
        }
    }

    let place = |u: glam::DVec2| {
        let d = u - c_u;
        c_p + along * d.dot(u_dir) + across * d.dot(side_2d)
    };
    let max_residual = pairs
        .iter()
        .map(|(u, p, _)| place(*u).distance(*p))
        .fold(0.0_f64, f64::max);
    Some((moved_uv.iter().map(|&u| place(u)).collect(), max_residual))
}

/// Fold arrangement: the part of `panel` on one side of the straight line through its
/// material points `line` (left of it, looking from the first point to the second; right of it
/// when `other_side`) turned about that line as it lies in `x`, so the piece starts folded
/// there at `angle_degrees`, a line fold's angle: 180 is flat, less folds toward the side the
/// piece's normal faces, more away from it. Returns the moved vertices and their positions.
pub fn fold_about_line(
    garment: &super::CompiledGarment,
    x: &[DVec3],
    panel: &str,
    line: [glam::DVec2; 2],
    angle_degrees: f64,
    other_side: bool,
) -> Result<Vec<(usize, DVec3)>, String> {
    if !(0.0..=360.0).contains(&angle_degrees) {
        return Err("A fold angle is between 0° and 360°".into());
    }
    let range = garment
        .panels
        .iter()
        .find(|r| r.id == panel)
        .ok_or_else(|| format!("There is no piece {panel}"))?;
    let at = |uv: glam::DVec2| -> Result<DVec3, String> {
        let weights = garment
            .material_point(panel, uv)
            .ok_or("The fold line must lie on the piece")?;
        // The lookup falls back to the nearest face; a point off the piece is refused.
        let found: glam::DVec2 = weights.iter().map(|&(v, w)| garment.mesh.uv[v] * w).sum();
        if found.distance(uv) > 1e-3 {
            return Err("The fold line must lie on the piece".into());
        }
        Ok(weights.iter().map(|&(v, w)| x[v] * w).sum())
    };
    let (a, b) = (at(line[0])?, at(line[1])?);
    let along = line[1] - line[0];
    if along.length() < 1e-6 || a.distance(b) < 1e-6 {
        return Err("The fold line is too short".into());
    }
    let sign = if other_side { -1. } else { 1. };
    let moving: Vec<usize> = range
        .vertices
        .clone()
        .filter(|&v| sign * along.perp_dot(garment.mesh.uv[v] - line[0]) > 1e-9)
        .collect();
    if moving.is_empty() {
        return Err("Nothing of the piece lies on that side of the line".into());
    }
    // The piece's front, as its faces wind, near where it is now.
    let normal = garment.mesh.triangles[range.triangles.clone()]
        .iter()
        .map(|t| {
            let [p, q, r] = t.vertices.map(|v| x[v]);
            (q - p).cross(r - p)
        })
        .sum::<DVec3>()
        .normalize_or_zero();
    let axis = (b - a).normalize();
    let turn = (180. - angle_degrees).to_radians();
    let place = |turn: f64| -> Vec<(usize, DVec3)> {
        let q = glam::DQuat::from_axis_angle(axis, turn);
        moving.iter().map(|&v| (v, a + q * (x[v] - a))).collect()
    };
    let moved = place(turn);
    let shift: DVec3 = moved.iter().map(|&(v, p)| p - x[v]).sum();
    // Below 180° the moving part turns toward the front: pick the turn's sense accordingly.
    Ok(if shift.dot(normal) * turn.signum() < 0. {
        place(-turn)
    } else {
        moved
    })
}

/// Reset 2D arrangement: every piece of `garment` laid flat in 3D as it lies on the board of
/// `template`, on an upright plane a hand's breadth in front of `body` (the avatar's
/// vertices), centred on it, the board's downward y turned upward. Returns each vertex with
/// its position.
pub fn lay_out_as_board(
    template: &super::GarmentTemplate,
    garment: &super::CompiledGarment,
    body: &[DVec3],
) -> Vec<(usize, DVec3)> {
    use crate::authoring::arrange2d::board_point;
    let mut board: Vec<(usize, glam::DVec2)> = vec![];
    for range in &garment.panels {
        let Some(index) = template.panels.iter().position(|p| p.id == range.id) else {
            continue;
        };
        for v in range.vertices.clone() {
            board.push((v, board_point(template, index, garment.mesh.uv[v])));
        }
    }
    let (lo, hi) = board.iter().fold(
        (
            glam::DVec2::splat(f64::INFINITY),
            glam::DVec2::splat(f64::NEG_INFINITY),
        ),
        |(lo, hi), (_, b)| (lo.min(*b), hi.max(*b)),
    );
    let centre = (lo + hi) * 0.5;
    let (body_lo, body_hi) = if body.is_empty() {
        (DVec3::ZERO, DVec3::new(0., 1.7, 0.))
    } else {
        body.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        )
    };
    let body_centre = (body_lo + body_hi) * 0.5;
    let front = body_hi.z + 0.25;
    board
        .into_iter()
        .map(|(v, b)| {
            (
                v,
                DVec3::new(
                    body_centre.x + (b.x - centre.x),
                    body_centre.y - (b.y - centre.y),
                    front,
                ),
            )
        })
        .collect()
}

/// Superimpose (side): a piece laid flat beside the piece it is sewn to, the two seam edges
/// meeting. Its flat pattern (`uv`, its vertices' material coordinates) is placed in the
/// partner's plane (`normal`) with its seam running from material point `ua` to `ub` along the
/// partner's seam from `a` to `b`, on the side away from the partner (`partner_centre`), `gap`
/// clear of it. Returns the vertices' positions, in order.
pub fn lay_beside(
    uv: &[glam::DVec2],
    [ua, ub]: [glam::DVec2; 2],
    [a, b]: [DVec3; 2],
    normal: DVec3,
    partner_centre: DVec3,
    gap: f64,
) -> Result<Vec<DVec3>, String> {
    let along = (b - a).normalize_or_zero();
    let normal = (normal - along * normal.dot(along)).normalize_or_zero();
    let seam = (ub - ua).normalize_or_zero();
    if along == DVec3::ZERO || normal == DVec3::ZERO || seam == glam::DVec2::ZERO {
        return Err("The seam is too short to lay a piece beside it".into());
    }
    // Across the seam in the partner's plane, toward the side away from the partner.
    let mut across = normal.cross(along);
    if across.dot(partner_centre - a) > 0. {
        across = -across;
    }
    // Across the seam in the pattern, toward the moved piece's own material.
    let centre = uv.iter().copied().sum::<glam::DVec2>() / uv.len().max(1) as f64;
    let mut side = seam.perp();
    if side.dot(centre - ua) < 0. {
        side = -side;
    }
    Ok(uv
        .iter()
        .map(|p| {
            let d = *p - ua;
            a + along * d.dot(seam) + across * (d.dot(side) + gap)
        })
        .collect())
}

/// Superimpose (side) for piece `panel` of `template` as compiled in `garment`, its cloth at
/// `x`: laid beside the piece its first seam with another piece joins it to, the seam edges
/// meeting `gap` apart along the partner's local surface tangent (flat in the local tangent plane
/// when the partner seam is straight, and following the seam curve when the partner seam bends).
/// Returns the piece's vertices and their positions.
pub fn superimpose_side(
    template: &super::GarmentTemplate,
    garment: &super::CompiledGarment,
    x: &[DVec3],
    panel: &str,
    gap: f64,
) -> Result<Vec<(usize, DVec3)>, String> {
    let range = |id: &str| garment.panels.iter().find(|r| r.id == id);
    let moved = range(panel).ok_or("The piece is not in the garment")?;
    let spec = template
        .seams
        .iter()
        .find(|s| {
            s.references().any(|r| r.panel == panel) && s.references().any(|r| r.panel != panel)
        })
        .ok_or("Superimpose side works on a piece sewn to another piece")?;
    let partner_id = spec
        .references()
        .find(|r| r.panel != panel)
        .map(|r| r.panel.clone())
        .ok_or("Superimpose side works on a piece sewn to another piece")?;
    let partner = range(&partner_id).ok_or("The other piece is not in the garment")?;
    let seam = garment
        .seams
        .iter()
        .find(|s| s.id == spec.id)
        .ok_or("That seam is not sewn")?;
    let raw_guides = if !seam.pairs.is_empty() {
        &seam.pairs
    } else {
        &seam.guides
    };
    let first = raw_guides.first().ok_or("That seam is not sewn")?;
    let at = |side: &[(usize, f64); 2]| side.iter().map(|(v, w)| x[*v] * *w).sum::<DVec3>();
    let uv_at = |side: &[(usize, f64); 2]| {
        side.iter()
            .map(|(v, w)| garment.mesh.uv[*v] * *w)
            .sum::<glam::DVec2>()
    };
    let (k_moved, k_partner) = if moved.vertices.contains(&first[0][0].0) {
        (0, 1)
    } else {
        (1, 0)
    };

    struct SideSample {
        uv: glam::DVec2,
        pos: DVec3,
        partner_verts: [(usize, f64); 2],
    }

    // Ordered seam samples filtered for non-degenerate steps.
    let mut samples: Vec<SideSample> = Vec::with_capacity(raw_guides.len());
    for g in raw_guides {
        let uv = uv_at(&g[k_moved]);
        let pos = at(&g[k_partner]);
        let partner_verts = g[k_partner];
        if let Some(prev) = samples.last()
            && (uv.distance(prev.uv) < 1e-9 || pos.distance(prev.pos) < 1e-9)
        {
            continue;
        }
        samples.push(SideSample {
            uv,
            pos,
            partner_verts,
        });
    }
    if samples.len() < 2 {
        return Err("The seam is too short to lay a piece beside it".into());
    }

    // Precompute partner triangles for local normal and away-from-partner frame along the seam.
    let partner_tris: Vec<([usize; 3], DVec3, f64, DVec3)> = garment.mesh.triangles
        [partner.triangles.clone()]
    .iter()
    .map(|t| {
        let [a, b, c] = t.vertices.map(|i| x[i]);
        let cross = (b - a).cross(c - a);
        let area = 0.5 * cross.length();
        (t.vertices, cross, area, (a + b + c) / 3.0)
    })
    .collect();
    let global_normal: DVec3 = partner_tris.iter().map(|(_, n, _, _)| *n).sum();
    let global_centre =
        x[partner.vertices.clone()].iter().sum::<DVec3>() / partner.vertices.len().max(1) as f64;

    let m = samples.len();
    let mut locals_n = Vec::with_capacity(m);
    let mut locals_along = Vec::with_capacity(m);
    let mut locals_across = Vec::with_capacity(m);
    for k in 0..m {
        let p_k = samples[k].pos;
        let pverts = samples[k].partner_verts;
        let along_raw = if k == 0 {
            samples[1].pos - samples[0].pos
        } else if k + 1 == m {
            samples[m - 1].pos - samples[m - 2].pos
        } else {
            samples[k + 1].pos - samples[k - 1].pos
        };
        let along = along_raw.normalize_or_zero();

        let (mut n_sum, mut c_sum, mut a_sum) = (DVec3::ZERO, DVec3::ZERO, 0.0);
        for &(verts, cross, area, tri_c) in &partner_tris {
            let mut weight = 0.0;
            for &(pv, pw) in &pverts {
                if pw > 1e-6 && verts.contains(&pv) {
                    weight += pw;
                }
            }
            if weight > 0.0 {
                n_sum += cross * weight;
                c_sum += tri_c * (area * weight);
                a_sum += area * weight;
            }
        }
        if n_sum.length_squared() <= 1e-24 {
            n_sum = global_normal;
        }
        let adj_c = if a_sum > 0.0 {
            c_sum / a_sum
        } else {
            global_centre
        };
        let n_k = (n_sum - along * n_sum.dot(along)).normalize_or_zero();
        let mut across_k = n_k.cross(along).normalize_or_zero();
        if across_k.dot(adj_c - p_k) > 0.0 {
            across_k = -across_k;
        }
        locals_n.push(n_k);
        locals_along.push(along);
        locals_across.push(across_k);
    }

    let p0 = samples[0].pos;
    let p_last = samples[m - 1].pos;
    let chord = p_last - p0;
    let chord_len = chord.length();
    let chord_dir = if chord_len > 1e-9 {
        chord / chord_len
    } else {
        DVec3::ZERO
    };
    let is_straight_3d = chord_len > 1e-6
        && samples.iter().all(|s| {
            let rel = s.pos - p0;
            let perp = rel - chord_dir * rel.dot(chord_dir);
            perp.length() <= 1e-4
        })
        && locals_across
            .iter()
            .all(|a| a.dot(locals_across[0]) > 0.9998);

    let moved_uv = &garment.mesh.uv[moved.vertices.clone()];
    let placed = if is_straight_3d {
        let n_seam = locals_n.iter().copied().sum::<DVec3>().normalize_or_zero();
        let across_avg = locals_across
            .iter()
            .copied()
            .sum::<DVec3>()
            .normalize_or_zero();
        let normal = if n_seam != DVec3::ZERO {
            n_seam
        } else {
            global_normal
        };
        let ref_centre = if across_avg != DVec3::ZERO {
            p0 - across_avg
        } else {
            global_centre
        };
        lay_beside(
            moved_uv,
            [samples[0].uv, samples[m - 1].uv],
            [p0, p_last],
            normal,
            ref_centre,
            gap,
        )?
    } else {
        // Curved 3D seam: map each vertex of `moved` by its rest coordinates (s, d) relative to
        // the seam polyline and lay it along the partner's curved seam frame (p(s), along(s),
        // across(s)) clear of the partner by `gap`.
        let mut su = vec![0.0; m];
        let mut sp = vec![0.0; m];
        for k in 1..m {
            su[k] = su[k - 1] + samples[k - 1].uv.distance(samples[k].uv);
            sp[k] = sp[k - 1] + samples[k - 1].pos.distance(samples[k].pos);
        }
        let total_u = *su.last().unwrap();
        let total_p = *sp.last().unwrap();
        if total_u <= 1e-9 || total_p <= 1e-9 {
            return Err("The seam is too short to lay a piece beside it".into());
        }
        let u0 = samples[0].uv;
        let u_last = samples[m - 1].uv;
        let u_chord = u_last - u0;
        let u_chord_len = u_chord.length();
        let u_dir = if u_chord_len > 1e-9 {
            u_chord / u_chord_len
        } else {
            glam::DVec2::X
        };
        let straight_2d = u_chord_len > 1e-6
            && samples.iter().all(|s| {
                let rel = s.uv - u0;
                (rel - u_dir * rel.dot(u_dir)).length() <= 1e-5
            });
        let uv_centre =
            moved_uv.iter().copied().sum::<glam::DVec2>() / moved_uv.len().max(1) as f64;
        let mut side_2d = u_dir.perp();
        if side_2d.dot(uv_centre - u0) < 0.0 {
            side_2d = -side_2d;
        }
        // Sample the 3D seam polyline at normalized arclength `frac` in 0..=1.
        let frame_at = |frac: f64| -> (DVec3, DVec3, DVec3) {
            let target_s = frac.clamp(0.0, 1.0) * total_p;
            let idx = sp
                .partition_point(|&v| v <= target_s)
                .saturating_sub(1)
                .min(m - 2);
            let span = (sp[idx + 1] - sp[idx]).max(1e-12);
            let w = ((target_s - sp[idx]) / span).clamp(0.0, 1.0);
            let pos = samples[idx].pos.lerp(samples[idx + 1].pos, w);
            let along = locals_along[idx]
                .lerp(locals_along[idx + 1], w)
                .normalize_or_zero();
            let across_raw = locals_across[idx].lerp(locals_across[idx + 1], w);
            let across = (across_raw - along * across_raw.dot(along)).normalize_or_zero();
            (pos, along, across)
        };
        moved_uv
            .iter()
            .map(|&u| {
                let (s, d) = if straight_2d {
                    let rel = u - u0;
                    (rel.dot(u_dir), rel.dot(side_2d))
                } else {
                    // Closest point on the 2D seam polyline, extending linearly past endpoints.
                    let mut best_d2 = f64::INFINITY;
                    let mut best_s = 0.0;
                    let mut best_signed_d = 0.0;
                    for j in 0..m - 1 {
                        let a = samples[j].uv;
                        let b = samples[j + 1].uv;
                        let seg = b - a;
                        let seg_len = seg.length();
                        if seg_len <= 1e-12 {
                            continue;
                        }
                        let dir = seg / seg_len;
                        let raw_proj = (u - a).dot(dir);
                        let clamped = raw_proj.clamp(0.0, seg_len);
                        let foot = a + dir * clamped;
                        let d2 = u.distance_squared(foot);
                        if d2 < best_d2 {
                            best_d2 = d2;
                            let mut seg_side = dir.perp();
                            if seg_side.dot(uv_centre - a) < 0.0 {
                                seg_side = -seg_side;
                            }
                            best_s = if (j == 0 && raw_proj < 0.0)
                                || (j + 2 == m && raw_proj > seg_len)
                            {
                                su[j] + raw_proj
                            } else {
                                su[j] + clamped
                            };
                            best_signed_d = (u - a).dot(seg_side);
                        }
                    }
                    (best_s, best_signed_d)
                };
                let s_clamped = s.clamp(0.0, total_u);
                let (pos, along, across) = frame_at(s_clamped / total_u);
                pos + along * (s - s_clamped) + across * (d + gap)
            })
            .collect()
    };

    Ok(moved.vertices.clone().zip(placed).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inconclusive_piece_vote_falls_back_to_per_point_away_from_axis() {
        // One connected mesh of two vertical triangles sharing an edge whose opposite windings
        // cancel the piece-wide vote (vote == 0). The fallback must still orient each face away
        // from the vertical axis through `axis` point by point.
        let x = [
            DVec3::new(0.0, 0.0, 0.2),
            DVec3::new(0.2, 0.0, 0.2),
            DVec3::new(0.0, 0.2, 0.2),
            DVec3::new(-0.2, 0.0, 0.2),
        ];
        // Triangle 0 cross points +z; triangle 1 shares edge (0, 2) with reversed winding (-z).
        let tris = [[0, 1, 2], [0, 3, 2]];
        let axis = DVec3::new(0.0, 0.1, 0.0);
        assert_eq!(piece_outward_sign(&x, &tris, axis), None);
        assert_eq!(surface_outward_signs(&x, &tris, axis), vec![None, None]);

        let moved = [DVec3::new(0.05, 0.05, 0.22), DVec3::new(-0.05, 0.05, 0.22)];
        let over = superimpose_positions(&moved, &x, &tris, axis, true, 0.006);
        let under = superimpose_positions(&moved, &x, &tris, axis, false, 0.006);
        for p in &over {
            assert!(
                (p.z - 0.206).abs() < 1e-12,
                "over expected z=0.206, got {p}"
            );
        }
        for p in &under {
            assert!(
                (p.z - 0.194).abs() < 1e-12,
                "under expected z=0.194, got {p}"
            );
        }
    }

    #[test]
    fn superimpose_panel_falls_back_to_superimpose_positions_when_seam_align_is_none() {
        // When a seam has >= 2 guides whose partner points have collapsed onto one point,
        // `align_uv_to_seam` returns `None`. `superimpose_panel` must fall back to
        // `superimpose_positions` so a distant piece is still brought onto the target surface.
        let mut template = super::super::GarmentTemplate::two_panel_demo();
        template.panels[0].pattern.width = 0.40;
        template.panels[0].pattern.height = 0.40;
        template.panels[0].placement.translation = DVec3::new(0.0, 1.0, 0.20);
        template.panels[1].pattern.width = 0.12;
        template.panels[1].pattern.height = 0.12;
        template.panels[1].placement.translation = DVec3::new(0.80, 1.0, 0.20);
        template.seams.truncate(1);
        template.seams[0].allow_ease = true;
        let garment = template.compile().unwrap();
        let mut x = garment.initial_state.x.clone();
        // Collapse the seam partner vertices on panel 0 to one corner while keeping the rest of
        // panel 0's triangles intact, so `align_uv_to_seam` sees lambda1 == 0 and returns None.
        let p0_verts = &garment.panels[0].vertices;
        let collapse_at = x[p0_verts.start];
        for seam in &garment.seams {
            let guides = if !seam.pairs.is_empty() {
                &seam.pairs
            } else {
                &seam.guides
            };
            for g in guides {
                for side in g {
                    for &(v, w) in side {
                        if w > 0.0 && p0_verts.contains(&v) {
                            x[v] = collapse_at;
                        }
                    }
                }
            }
        }
        let p0_id = template.panels[0].id.clone();
        let p1_id = template.panels[1].id.clone();
        let partners: std::collections::BTreeSet<&str> = [p0_id.as_str()].into_iter().collect();
        let laid = superimpose_panel(
            &template,
            &garment,
            &x,
            &p1_id,
            &partners,
            DVec3::new(0.0, 1.0, 0.0),
            true,
            0.006,
        )
        .unwrap();
        let target_tris: Vec<[usize; 3]> = garment.mesh.triangles
            [garment.panels[0].triangles.clone()]
        .iter()
        .map(|t| t.vertices)
        .collect();
        let max_dist = laid
            .iter()
            .map(|&q| {
                target_tris
                    .iter()
                    .map(|t| closest_on_triangle(q, t.map(|i| x[i])).distance(q))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0_f64, f64::max);
        assert!(
            (max_dist - 0.006).abs() < 1e-3,
            "expected piece to be brought onto target at 6 mm margin, got max distance {max_dist:.4} m"
        );
    }
}
