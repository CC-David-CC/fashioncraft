# Interchange: actual support and next adapters

Available-support table updated 2026-11-21. Later sections describe requirements, not implemented readers/writers. Inputs and outputs are separate capabilities. All adapters must sit outside the physical solver and convert through the canonical garment/asset model.

## Available now

| Format | Input | Output | Contract / loss |
|---|---|---|---|
| ClothCraft fitting-project JSON v1 | Workspace File → Open and CLI `cloth-fit --project` | Workspace Save / Save As and CLI | Editable template, optional state and interactive settings; adjacent portable OBJ assets |
| ClothCraft template JSON v1/v2 | Workspace template browser and `cloth-template` CLI | `template.json` | Named panels/boundaries, local metre coordinates, shared fabrics, grain, sewing and board metadata |
| DXF-AAMA / DXF-ASTM (D6673) | File → Import → DXF-AAMA / ASTM patterns (the generic DXF importer hands apparel files over); CLI `cloth-template dxf-inspect` | File → Export → DXF-AAMA / ASTM patterns, either dialect, metric or english; CLI `cloth-template dxf-export` | One block per piece. Cut line (1), sew line (14), turn/curve points (2/3), notches (4; 80–83 read), grain line (7), internal lines (8), cutouts (11). `Piece Name`, `Quantity: R,L`, `Size`, `Material`; units declared by `Units: METRIC/ENGLISH`. The round trip keeps pieces, boundary lengths (under 0.1 mm), seam allowances, notches and grain axis. Grading: a `.RUL` rule table beside the DXF, written and read ([grading](grading.md)). Not carried: graded nests, mirror (fold) lines, drill holes; T, castle, check and U notches import as slits. Unsupported entities are listed before import. Opened in LibreCAD 2.2.1.6 and CADCraft 0.20.1 (general DXF CADs: blocks, layers and geometry correct); not yet checked in a pattern CAD. See [DXF-AAMA/ASTM](dxf-aama-astm.md) |
| DXF (generic ASCII) | Workspace File → Import DXF patterns | None | Planar LINE, ARC, CIRCLE, LWPOLYLINE and legacy 2D POLYLINE/VERTEX on XY with the default extrusion; closed outlines only, HEADER units or an explicit millimetres-per-unit scale, source layers reported, excluded entities listed. No cut/sew/notch semantics, automatic holes or sewing inference. Apparel (AAMA/ASTM) files go to the importer above. See [pattern import](pattern-import.md) |
| OBJ | Workspace File → Import avatar and CLI avatar surface geometry | Static garment and grain guides | Geometry only; no MTL, skinning, animation, normals/material round trip or reconstruction of sewing patterns. Export UVs are local metres, not a packed texture atlas. Triangulate complex avatar polygons before import |
| glTF / GLB | Workspace File → Import avatar; static geometry only | `gltf_export::{glb, gltf, write}` and `*_with_options` (`GltfOptions`) | Metres, right-handed, Y-up. Static garment meshes with PBR materials, embedded textures, `TEXCOORD_0` (fabric UVs) and `TEXCOORD_1` (unit-square UV layout), optional morph-target takes, optional welded seams (`weld`), optional quad retopology triangulated to `mode: 4` (`retopology`), and optional rigged skeletal export (`skin`: 104-bone Anny or 19-bone fallback hierarchy, `inverseBindMatrices`, `JOINTS_0`/`WEIGHTS_0`, and `JOINTS_1`/`WEIGHTS_1` when 5–8 influences exist). Avatar import remains static-only (no skinning/animation). See [avatar import](avatar-import.md) |
| FBX (binary 7.4) | Workspace File → Import avatar (`fbx_import`, static/bind-pose geometry) | `fbx_export::{fbx, write}` and `*_with_options` (`FbxOptions`) | Centimetres (`UnitScaleFactor = 1.0`), Y-up. Per-piece or welded (`weld`) garment meshes with `UVMap` and `UVLayout`, Phong materials + companion texture maps, optional native 4-vertex quad faces (`quads` or `retopology`), optional blend-shape takes, and optional skeletal skinning (`skin`: `LimbNode` hierarchy, `BindPose`, `Skin` + `Cluster` deformers with `Transform` and `TransformLink` in centimetres). Importer reads geometry in bind pose only |
| SVG | Workspace File → Import SVG patterns (bounded subset) | Pattern preview and physical sewing outlines with stored draft markings | Input requires explicit physical units and accepts only closed outlines; no automatic holes, seam inference or raster tracing. Output: `patterns.svg` is an annotated preview; `patterns-print.svg` uses millimetres at actual size, with a 100 mm ruler. Stored seam allowances and notches are drawn when present. No nesting, grading, print tiling or cutting certification. See [SVG import](svg-import.md) |
| Diagnostic JSON | No general interchange reader | Metrics/fiber frames | Research outputs; fibers are surface directions, not simulated yarns |

The workspace's **Export** action writes these supported outputs together to its launch directory. It replaces fixed filenames. Native project Save/Open dialogs, portable OBJ assets and local recovery are available; export still uses the session folder. See [document contracts](documents-and-sewing.md).

## Physical SVG export

Workspace **Export** and `cloth-template bake` now also write
`patterns-print.svg`. Its root dimensions use `mm`; the matching viewBox makes
one drawing unit one millimetre. Panels are stacked independently of their 2D
board arrangement and 3D drape. Polygon boundaries (including sampled curves),
holes and internal lines come from material rest coordinates. Panel IDs and
names are escaped as XML text. The existing `patterns.svg` remains an annotated
preview and must not be used for print scale.

Choose actual size / 100% in the viewer, disable fit-to-page, and measure the
100 mm calibration ruler. The sheet includes stored draft seam allowances and
notches when present; unchanged holes remain part of a partial cutting contour,
and notch-marker extents are included in the page bounds. It is an untiled
single-sheet export, **not a ready-to-cut pattern**: it has no cutting
certification, printer compensation, nesting, grading, page tiling or PDF
layout. Curves are sampled polylines; downstream viewers can still apply their
own scaling. See [markings](markings.md) for the schema and geometry limits. For tiled
pages, test squares, a page of instructions and a printer correction, print the PDF instead
(see [printing](printing.md)).

All artifacts are prepared after one full template validation, before existing
files are replaced. A template or geometry error leaves those files unchanged.
An I/O failure during writing can still leave a partial set; this is not an
atomic directory transaction. The exporter does not add a second triangulation
for the physical SVG.

Based on Mikyle Couto's [PR #3](https://github.com/erythrofr/ClothCraft/pull/3),
revision `c0ea77d16972abfdc7986a16e3dc3a529a6f0daf`. Firefly's
[independent browser review](https://github.com/erythrofr/ClothCraft/issues/14#issuecomment-6399877415)
measured the reference output in Edge: its 100 mm ruler measured
99.9995–99.9999 mm across three fixtures. That verifies browser unit handling,
not physical printer calibration. Integration adds early validation and reuses
the existing template-save validation. Sheet bounds include outward curve bulges
so they are not clipped; the solver and rest geometry are unchanged.

Integration validation on 2026-10-25 repeated the browser measurement with
Edge 156.0.4314.42 in headless mode with GPU disabled, using actual CLI exports
of `two-panel`, `curved-panels`, `tshirt` and `dress`. Rulers measured
99.99953–99.99986 mm; root dimensions matched their viewBoxes within 0.01 mm,
and every sewing contour was inside its sheet. Six CPU tests cover units,
curves/holes/internal lines, an outward curve bulge, invalid geometry, export
equivalence and preservation of previous files on validation failure.

## Rigged glTF 2.0 and binary FBX 7.4 export

`Rig::transfer_weights_to_garment` transfers skin weights from an avatar surface (the 104-bone Anny rig on MakeHuman bodies or the 19-bone automatic fallback on imported meshes) onto a draped garment mesh:

- **Projection and interpolation:** each garment vertex is projected onto the nearest avatar triangle via `avatar::MeshCollider` and receives barycentrically interpolated weights from `Rig::weights`. If no matching avatar surface is supplied, it falls back to nearest-bone segment weights.
- **Distance-adaptive smoothing:** damped Jacobi Laplacian smoothing runs over the garment face adjacency graph (`2` passes within `1 cm` of the skin up to `16` passes at `>= 10 cm`) so fitted cuffs, collars, and waistbands keep crisp anatomical transitions while looser hems and skirts blend smoothly across joints.
- **Clamping and normalization:** each vertex retains at most `INFLUENCES` (8) bones with weights `>= 1e-6`, strictly renormalized so `Σ w = 1.0`.
- **Bind transforms (`Rig::bind_transforms`):** bones use deterministic world-aligned joint frames at `bone.head` (`local_rotation = IDENTITY`, `local_translation = head - parent.head`), matching `Rig::transforms` without roll ambiguity.

### Export options in the window

**File › Export › glTF / GLB…** and **FBX…** open option windows (kept between exports) instead
of the file dialog: **Retopology** with a quad size in mm (2–500, default 20), **Weld seams**
(off with retopology), **Quads** (FBX only, off with retopology), **Rigged to the avatar
skeleton** (off without an avatar in the scene), and **Include the avatar and scene objects**,
which starts from the 3D view's avatar display. An export without the window (an agent's
`export_garment`) uses the same options, or the defaults when the window was never opened.

A rigged export keeps the bind-pose contract below: it loads the bare avatar, builds its rig from
the project's pose, and poses both rig (`in_pose`) and body (`posed`) as the exported garment's
first frame (the animation's pose at 0 s with a take, else the stored pose). The body goes in
`GltfOptions::skin_surface` / `FbxOptions::skin_surface`, so the garment's weights come from the
body alone even when the avatar is left out of the file or scene objects are merged into the
exported avatar surface. `None` falls back to `scene.avatar`.

### Format units, topology options, and limits

- **glTF 2.0 / GLB (`GltfOptions`):**
  - Units are **metres**, Y-up. `inverseBindMatrices` (`MAT4`, `FLOAT`) and joint `translation`/`rotation` are emitted in metres.
  - `JOINTS_0` (`UNSIGNED_SHORT` `VEC4`, `componentType = 5123`) and `WEIGHTS_0` (`FLOAT` `VEC4`) are emitted on garment primitives (and on the avatar primitive when `avatar.vertices.len() == rig.weights.len()`). Whenever any vertex carries 5–8 influences, `JOINTS_1` and `WEIGHTS_1` are also emitted; across every vertex, all active `f32` weights are renormalized to sum to `1.0`.
  - `weld: true` merges seam positions via `crate::weld::weld` and shares smooth normals and transferred skin weights across every welded seam while preserving per-piece `TEXCOORD_0` and `TEXCOORD_1`.
  - `retopology: Some(size_m)` remeshes pieces into grain-aligned quads (`0.002..=0.5` m) via `crate::retopology::retopologize`, sampling positions, `TEXCOORD_0`, and `TEXCOORD_1`, and splits each quad cleanly into two front-wound triangles for glTF `mode: 4`. When `retopology` is set, `weld` does not apply.
- **Binary FBX 7.4 (`FbxOptions`):**
  - Units are **centimetres** (`UnitScaleFactor = 1.0`), Y-up. Vertex coordinates, bone `Lcl Translation`, `BindPose` matrices, and cluster `Transform` / `TransformLink` matrices are scaled to centimetres (`100 cm/m`).
  - `quads: true` pairs coplanar triangles via `obj_export::quads` and `retopology: Some(size_m)` remeshes into grain-aligned quads; both emit native 4-vertex polygons (and 3-vertex border triangles) in `PolygonVertexIndex` with each polygon closed by `-(idx + 1)`.
  - `weld: true` exports the garment as one connected mesh whose `Vertices` holds the reduced welded group positions while `LayerElementUV` (`UVMap` and `UVLayout`, `ByPolygonVertex` / `IndexToDirect`) preserves per-piece texture coordinates. When `retopology` is set, `weld` and `quads` do not apply.
  - `skin: Some(rig)` emits `Model` (`"LimbNode"`) and `NodeAttribute` (`"LimbNode"`) nodes for the skeleton hierarchy, a `Pose` (`"BindPose"`), and per skinned geometry a `Deformer` (`"Skin"`) with `Deformer` (`"Cluster"`) sub-deformers containing `Indexes`, `Weights`, `Transform` (`bone_global_cm^-1`), and `TransformLink` (`bone_global_cm`).
- **Limits:**
  - **Pose consistency (bind-pose contract):** `Rig::bind_transforms` places exported skeleton joints at `rig.bones[i].head` (and nearest-bone fallback measures distance to `bone.head..bone.tail`), so `GltfOptions::skin` and `FbxOptions::skin` require `rig` to match the pose of the exported garment and avatar surface—either export in rest pose, or transform the rig with `rig.in_pose(&pose)` when exporting a posed fitting.
  - **Seam continuity under deformation:** in per-piece (`weld: false`) exports, opposite sides of a seam are smoothed independently per panel and can receive slightly different smoothed weights; `weld: true` is recommended for skinned exports so seam vertices share identical positions and weights.
  - Skinning transfers weights statically from the current drape; it does not simulate cloth dynamics inside downstream viewers or export corrective pose-space blend shapes.
  - Skeletal keyframe tracks are not yet exported alongside takes (recorded takes continue to export as morph targets in glTF and `BlendShape` deformers in FBX).
  - External DCC visual round-tripping and Khronos validator execution are outside CPU unit tests; structural invariants are verified directly against the emitted binary GLB and FBX 7.4 byte streams in `tests/rigged_export.rs`.

## Required inputs and outputs

| Priority | Format | Input milestone | Output milestone | Main blocker / acceptance |
|---|---|---|---|---|
| Critical | DXF-AAMA / DXF-ASTM | **Done** (2026-11-21): pieces, explicit units, cut and sew lines, grain, piece texts, notches; dialect identified | **Done**: piece/boundary identity and the cutting/sewing distinction survive the round trip | Done: hand-written fixtures for each dialect, unsupported-entity reports, length comparisons. Opened in LibreCAD. Grading rules (`.RUL`) done 2026-11-23. Still open: graded nests, mirror lines, drill holes, and a check in a pattern CAD. See [DXF-AAMA/ASTM](dxf-aama-astm.md) |
| Critical | OBJ + MTL | Avatar/prop groups, material bindings, referenced textures | Per-panel groups, normals, material assignments and texture paths | Current geometry subset is partial. Validate scales, axes and missing resources |
| Critical | glTF / GLB | Static avatars/props, then rigged/animated assets | Static garment mesh/PBR first; animation only after its model exists | Validate with Khronos tooling and independent viewers. Explicit extension policy; no editable-pattern recovery claim |
| Critical | Alembic `.abc` | Animated avatar cache | Time-sampled garment positions/normals | Stable topology, time units and vertex order; test playback in a DCC |
| Critical | OpenUSD `.usd/.usda/.usdc` | Meshes, transforms, material bindings and time samples | Garment hierarchy, materials and cache samples | Stage units/up-axis, layer/asset resolution; Chaos-specific metadata is a separate tested capability |
| High | FBX | Avatar hierarchy, skinning, bind pose and animation | Mesh/material output, then rig/animation where supported | Choose supported SDK/library and distribution terms; test bind transforms and frame sampling |
| High | SVG / PDF | Vector paths with physical scale; images may serve as tracing references only | Physical SVG and tiled PDF, ruler, labels, grain and allowances | Distinguish vector geometry from a scanned image. Require user-confirmed scale when absent; do not pretend a raster is a pattern |
| High | Grading rule files | **Done** (2026-11-23): the AAMA/ASTM `.RUL` table beside an apparel DXF, read and written | Grade points named by their boundary; base size kept; rules reversible (export, import, same outlines) | S/M/L/XL fixtures, a hand-written table, round trip measured. See [grading](grading.md); not a universal `.rul` parser |
| Medium | USDZ | Optional later asset viewing | Validated package for AR/product presentation | Depends on USD and appearance support; verify archive and texture restrictions against target viewers |
| Secondary | MDD / PC2 | Legacy avatar deformation caches | Fixed-topology garment caches | Exact frame/time conversion, topology and vertex-order rejection |
| Secondary | SBSAR | Procedural appearance through a supported runtime/baking route | Baked textures/material settings, not an SBSAR authoring tool | Runtime/distribution evaluation; appearance parameters do not define measured cloth mechanics |

Proprietary third-party native garment project files are **not supported**. Interoperability through documented exchange formats is the first route. Native-format support would require a separate specification and fidelity evaluation, not renaming a JSON file.

## First adapter contract

1. Declare direction, version/dialect and supported entities; never use one boolean called “format supported”.
2. Parse into a validated intermediate representation with source IDs and unit/axis metadata. Do not put parsing in VBD or Newton.
3. Show unsupported elements, missing resources, lossy conversions and unit ambiguity before applying the import transaction.
4. Preserve material-space rest coordinates and stable panel/boundary identities. Rebuild derived meshes/caches; never persist transient mesh indices as sewing references.
5. Validate at least a straight rectangle, curved panel, reversed seam, unequal-length/notched seam and multi-piece fixture. For mesh/cache formats add handedness, transforms, UVs, time and topology tests.
6. Test in a second independent application. Record numerical tolerances and explicit losses. Test importing, exporting and round-tripping separately.

## Interchange capability notes

Public garment-software documentation (specific sources kept privately by the owner; see [manual-study.md](manual-study.md)) informed the format separation below:

- **Apparel DXF import/export:** distinguishes Standard/AAMA/ASTM dialects, units, cutting/sewing lines, notches and grading/rule-file options. These define separate fidelity cases for our adapters.
- **Vector PDF/SVG patterns:** vector-pattern exchange with explicit physical scale and interpretation choices.
- **glTF/GLB:** separates avatar/trim input, output selection, scale, axes, UVs and animation. Static geometry/materials come first.
- **3D and cache exchange formats:** distinguishes capabilities across OBJ, FBX, Alembic, USD, USDZ, point caches and material sets; capability summaries are not binary format specifications.

Implementation must consult the applicable normative format specifications and library documentation before coding. These notes do not justify claiming cross-product project compatibility.
