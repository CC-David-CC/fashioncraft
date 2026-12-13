# Garment spec: the model describes, FashionCraft builds

`garment_spec` (`src/garment_spec.rs`) turns a short description of a garment into a sewn,
placed and simulated pattern in one tool call. A model reads the description off a photo or a
request; the compiler drafts every piece from the avatar's own measurements with pattern-making
transformations, so the model never places a point by coordinates. Afterwards the model makes two
or three corrections at most, from the check and a screenshot.

It replaces the old way of making a garment from a photo: draft the nearest base, then sculpt it
point by point. On a red gown from a reference photo that took 129 steps, 4.58 M input tokens and
18 minutes of model time, and still lacked the cowl, the ruching and the fit.

## The spec

Every field is optional; a spec says only what it knows.

| Field | Values | Default |
|---|---|---|
| `kind` | `dress`, `top`, `skirt`, `bodysuit` (also read: `leotard`, `swimsuit`, `one_piece`), `jacket` (`bomber`, `hoodie`, `coat`, `blazer`, `trench`, `peacoat`), `trousers` (`pants`, `cargo`, `shorts`), `jumpsuit` (`overalls`), `cape` (`cloak`), `underwear` (`boxer_briefs`, `boxers`, `trunks`, `briefs`, `panties`, `bikini_bottom`, `bralette`, `bra`, `bikini_top`, `bikini`, `underwear_set`), `polo` (`polo_shirt`, `shirt`, `button_up`) | `dress` |
| `silhouette` | `fitted` (close, straight skirt), `a_line`, `fit_and_flare` (full skirt), `shift` (loose) | `a_line` |
| `length` | tops: `crop`, `waist`, `hip`; dresses and skirts: `mini`, `knee`, `midi`, `ankle`, `floor` | `hip` for tops, `knee` otherwise |
| `length_cm` | instead of `length`: the skirt from the waist down, or a top from the shoulder | |
| `neckline` | `round`, `scoop`, `v`, `square`, `sweetheart`, `cowl`, `boat`, `straight` | `round` |
| `neckline_depth_cm` | how far it drops below its ends; a cowl: how far its folds fall | by neckline and straps |
| `straps` | `sleeveless`, `wide_straps`, `spaghetti`, `halter`, `strapless`, `short_sleeves`, `long_sleeves` | `sleeveless` |
| `bodice` | `plain`, `darts`, `ruched`, `crossed`, `gathered` | `darts` (`plain` for a shift) |
| `ruching` | a ruched or crossed front's length over the back's, gathered into the side seams, 1 to 2.5 | 1.5 ruched; crossed fronts are not gathered unless it is given |
| `skirt` | `plain`, `gathered`, `high_low`, `tiers`, `ruffle_hem` | `plain` |
| `tiers` | 2 to 4 | 3 |
| `high_low_cm` | how much shorter the front is at the centre | 35 % of the skirt below the hip |
| `slit` | `{position, height_cm}`: `left`, `right` (side seams), `front`, `back`, `front_left`, `front_right` (over a leg); the wearer's side. `side` is read as `position`; any other field gets an error that lists the positions | |
| `closure` | `none`, `back_zip`, `side_zip`, `front_buttons` (drawn closed) | `none` |
| `fabric` | a preset (`cotton`, `jersey`, `wool`, `denim`, `leather`, `silk`, `linen`, `nylon`, `stretch`); satin, charmeuse, chiffon, crepe, georgette and organza are cut from silk, a knit from jersey, Lycra, spandex and elastane from stretch | light woven cotton; stretch knit for a bodysuit and underwear |
| `color_rgb` | `[r, g, b]` | off-white |
| `leg_cut` | a bodysuit's or briefs' leg openings at the side: `low`, `classic`, `high` | `classic` |
| `style_cuts` | style lines and colour blocks, up to 8, applied in order (see below); dresses, tops, skirts and bodysuits only | none |
| `sleeve_style` | jackets and jumpsuits: `set_in`, `raglan` | `set_in` |
| `collar` | jackets, jumpsuits, capes: `none`, `band_rib`, `hood`, `stand`; jackets and jumpsuits with set-in sleeves and polos: `polo_rib`, `shirt_collar`; jackets with set-in sleeves and a `single_breasted` or `double_breasted` front: `lapel` (see Tailored coats, experimental in v0.2.7) | `none`; `polo_rib` for a polo |
| `lapel` | with `collar: lapel`: `notched`, `peaked` | `notched` |
| `belt` | jackets: `true` belts the coat at the waist | none |
| `cuffs` | jackets, jumpsuits and polos: `none`, `rib` | `none` |
| `hem_band` | jackets: `none`, `rib`, `waistband`; trousers: `waistband` | `none` |
| `front_opening` | jackets, jumpsuits, capes: `closed`, `zip`, `open`; jackets with `collar: lapel`: `single_breasted`, `double_breasted`; polos: `placket`, `single_breasted`, `closed` | `closed`; `open` for a cape; `placket` for a polo |
| `placket` | polos: `{depth_cm, width_cm, buttons}` | 13 cm (scaled), 3 cm, 2 buttons; buttoned to the hem: 3.5 cm, a button about every 9 cm |
| `tipping_stripes` | polos: 1 to 3 `{color_rgb, width_mm, offset_mm}`, 8 to 15 mm wide, 0 to 30 mm in from the collar's and cuffs' outer edge; at the edge or 8 mm or more in from it, and 8 mm or more apart | none |
| `pockets` | `none`, `patch`, `cargo` (see below); jackets: `welt` | `none` |
| `underwear` | which underwear `kind: underwear` is: `boxer_briefs`, `briefs`, `bralette`, `bikini` (see below) | `briefs` |
| `pouch` | boxer briefs and briefs: `flat`, `contoured`, `full` | `contoured` for boxer briefs, `flat` for briefs |

The tool also takes `mode` (`add` or `replace`), as `draft_garment` does.

A style named as the kind fills in that style's usual fields where the spec says nothing, before
the spec is read (`garment_spec::resolve_style`), and the spec is written back under the
canonical kind with those fields:

| Written | Read as |
|---|---|
| `bomber` | `jacket`, `length: crop`, `front_opening: zip`, `collar: band_rib`, `cuffs: rib`, `hem_band: rib`, `straps: long_sleeves` |
| `hoodie` | `jacket`, `collar: hood`, `cuffs: rib`, `hem_band: rib`, `fabric: jersey`, `front_opening: closed`, `straps: long_sleeves` |
| `coat` | `jacket`, `length: knee`, `front_opening: zip`, `straps: long_sleeves` |
| `blazer` | `jacket`, `length: hip`, `front_opening: single_breasted`, `collar: lapel`, `lapel: notched`, `pockets: welt`, `fabric: wool`, `straps: long_sleeves` |
| `trench` | `jacket`, `length: knee`, `front_opening: double_breasted`, `collar: lapel`, `lapel: notched`, `belt: true`, `pockets: welt`, `fabric: cotton`, `straps: long_sleeves` |
| `peacoat` | `jacket`, `length: hip`, `front_opening: double_breasted`, `collar: lapel`, `lapel: notched`, `fabric: wool`, `straps: long_sleeves` |
| `blazer`, `trench`, `peacoat` asking for a zipped, closed or open front, another collar, raglan sleeves or a hem band | `jacket`, their length and fabric, `front_opening: zip` and `collar: none` unless given, `straps: long_sleeves`; no lapels, welt pockets or belt |
| `jacket` | `front_opening: zip`, `straps: long_sleeves` |
| `shorts` | `trousers`, `length: mini` |
| `cargo` | `trousers`, `pockets: cargo` |
| `pants` | `trousers` |
| `overalls` | `jumpsuit` (bib overalls unless `straps` asks for sleeves or wide straps) |
| `cloak` | `cape` |
| `underwear` | `underwear: briefs` unless given, `fabric: stretch`, `pouch` (`contoured` for boxer briefs, `flat` otherwise) |
| `boxer_briefs`, `boxers`, `trunks` | `underwear`, `underwear: boxer_briefs`, `fabric: stretch`, `pouch: contoured` |
| `briefs`, `panties`, `bikini_bottom` | `underwear`, `underwear: briefs`, `fabric: stretch`, `pouch: flat` |
| `bralette`, `bra`, `bikini_top` | `underwear`, `underwear: bralette`, `fabric: stretch` |
| `bikini`, `underwear_set` | `underwear`, `underwear: bikini`, `fabric: stretch`, `pouch: flat` |
| `polo`, `polo_shirt` | `polo`, `collar: polo_rib`, `front_opening: placket`, `fabric: jersey`, `straps: short_sleeves`, `cuffs: rib` |
| `shirt`, `button_up` | `polo`, `collar: shirt_collar`, `front_opening: single_breasted`, `fabric: cotton`, `straps: long_sleeves` |

So `{"kind": "bomber", "front_opening": "open"}` is an open cropped bomber, and
`{"kind": "bomber", "straps": "sleeveless"}` a sleeveless one; a tailored style's `belt` (the
trench's) is filled in unless the spec says `false`. Values the schema reserves
for later (`sleeve_style: two_piece` or `kimono`, `cuffs: shirt_cuff`) are read and refused with
an error that says they are not built yet; the tool's schema does not list them. So are lapels
on a zipped, closed or open front, a `single_breasted` or `double_breasted` jacket without
`collar: lapel`, lapels on a jumpsuit or cape and welt pockets on anything but a jacket.
`front_opening: placket` is built on polos only, and `single_breasted` on polos and on jackets
with lapels; elsewhere they are refused with an error that says so, as are `lapel` and `belt: true` on
anything but a jacket (`belt: false` is accepted anywhere), lapels with raglan sleeves and a
`hem_band` under a tailored front. The v3 fields on a dress, top, skirt or bodysuit are an error (`collar`,
`cuffs` and `front_opening` are a polo's too), as are `placket` and `tipping_stripes` on anything
but a polo, the legacy `closure` on a v3 kind (it takes `front_opening`) and `style_cuts` on a v3
kind or a polo.

The garment's fabric is named by its preset: a spec cut from `stretch` makes a template whose
fabric id is `stretch`, every piece cut from it and its colour keyed by it, so `piece_detail` and
`scene_summary` report the fabric asked for (it was `woven-reference` whatever the preset, before).

### Style cuts

Each entry of `style_cuts` cuts the front or the back in two along a line from a point on one edge
to a point on another and sews the two parts back together along it:

| Field | Values | Default |
|---|---|---|
| `on` | `front`, `back`, `both` | `front` |
| `from_edge`, `to_edge` | two different edges: a family (`shoulder`, `neck`, `armhole`, `side`, `hip`, `waist`, `hem`, `leg`, `crotch`, or an earlier cut's line `style-N`) found on the pattern's right half, or a segment's full name (`side-left`) | required |
| `from_t`, `to_t` | 0 to 1 along that edge: from its upper end down; along `shoulder`, `neck`, `hem`, `waist` and `crotch` from the centre outward | 0 |
| `curve_cm` | how far the line bows at its middle: positive away from the piece's middle, negative toward it | straight |
| `symmetric` | mirrored on the other half too | `true` |
| `color_rgb` | the cut-off panel's colour | the garment's |
| `fabric` | the cut-off panel's preset | the garment's |

The piece cut is the bodice's front or back (a dress's skirt when both edges are there, a skirt's
pieces for a skirt). The smaller part is the cut-off panel, named after the piece and the cut
(`bodice-front-style-1-right`, its mirror `…-left`); the larger keeps the piece's name. Given a
colour or fabric other than the garment's, the panels of one cut are cut from a contrast fabric
of their own (`contrast-1`, `contrast-2`…, with the preset's properties and its own colour), so
they render and drape as that fabric; otherwise the cut is a style line in the same cloth.

A navy gymnastics leotard with white panels from each shoulder down to the side seam, the line
bowed 5 cm toward the middle so it meets the side seam at a wider angle:

```json
{"kind": "leotard", "neckline": "scoop", "leg_cut": "high", "color_rgb": [20, 32, 72],
 "style_cuts": [{"on": "both", "from_edge": "shoulder", "from_t": 0.5, "to_edge": "side",
                 "to_t": 0.7, "curve_cm": -5, "color_rgb": [245, 245, 245]}]}
```

An unknown edge, a `t` outside 0 to 1, a line that crosses the outline (a dart, or past a curved
edge), one that cuts off less than about 15 cm², one that runs within 8 mm of another edge
along all but a tenth at each end (the panel between would be a sliver), one that meets an edge
at under 15° (its panel would end in sliver triangles; a negative `curve_cm` turns its end away
from the edge), or a cut that cannot be mirrored is an error that
says so (and lists the piece's edges); nothing is half built. Cut-off panels are meshed twice as
fine as the rest, so a panel's narrow point is not one sliver triangle.

## What the compiler does

A dress is a bodice and a skirt joined at the waist; a top is the bodice carried down to its
length; a skirt is the skirt alone, its waist a little under the body's so it stays up.

- **Bodice block.** Bust and waist girths, the shoulder line (the shoulder joints and 9 cm), the
  underarm, the bust and waist heights and the torso's girth every 2 cm all come from the avatar
  (`Body::measure`). The underarm is the armhole's depth (a fifth of the bust with ease, deeper
  for a wide sleeve), held 6.5 cm above the waist at the least and 1 cm under the avatar's own
  armpit at the most (`Body::underarm_y`, the highest horizontal section in which an upper arm
  is a loop of its own). On a curvy short-waisted body the armhole's depth from the bust alone
  reached into the waist and the bodice was refused ("This avatar's waist is too close to its
  underarm"). Ease: 8 cm at the bust (3 cm strapless, 10 cm for a shift), 3 cm at the
  waist. The difference between bust and waist is taken in at the side seams, up to 2.5 cm a
  quarter, and the rest by a waist dart in each quarter, front at the bust point, back halfway to
  the side. The darts are cut into the
  waist line and sewn shut, so the bodice's waist is exactly as long as the skirt's.
  A shift has no waist darts: it hangs straight from the underarm, its waist as wide as its bust,
  and the skirt (or a top's hem) widens to the hip below; its bust dart is a third of a fitted
  bodice's, since its ease leaves room over the bust (cut out to the hip from the underarm and
  with a full dart, its side seams stood out in fins under the arms).
  Bust darts (`bust-dart-right`, `bust-dart-left`, in the side seams) are cut only on a woven
  front over a contoured bust: never on a knit (`jersey`, `stretch`), which stretches over it,
  nor where `Body::bust_projection` is 2.5 cm or less (`BUST_DART_PROJECTION`). The projection
  is how far the torso's horizontal sections reach forward at the bust (the furthest within
  10 cm of the bust girth's height) over the least far 6 to 16 cm under that (the ribcage).
  Measured: a made man 0.8 cm, a 180 cm man with muscle 0.85 and weight 0.7 (101 cm chest,
  86 cm waist) 1.0 cm, a heavy man 0.0 cm, the mannequin 2.1 cm, a made woman of average cup
  2.2 cm, the same with cup size 0.9 5.7 cm, the mannequin reshaped to 168 cm and 104/62/111 cm
  5.6 cm. The muscular man's athletic taper from chest to waist was read as a bust before (a
  quarter of bust minus waist) and cut two 14 cm darts into a jersey tee. A woman whose bust
  stands 2.5 cm or less over her ribcage now gets no bust dart either: that is the threshold
  asked for, not a measured fit criterion.
- **Necklines.** Each half is one cubic curve from the centre to the neck point (or a strap's
  root); `square` has a corner. A `cowl` is the front's neckline raised into an arc above its
  ends, so the edge between the straps is longer than the body under it and falls forward; the
  front is cut on the bias (45°) and starts 8 cm clear of the torso. This is the extra length at
  the centre front that slashing and spreading gives, drawn directly. Between narrow straps the
  arc rises 1.5 times the depth asked: one only as high as the depth stood up against the upper
  chest like a collar, because the straps pull its ends back round it; this one folds forward over
  the straps' roots and hangs about the depth asked. It falls as one fold, not yet the two or
  three nested folds of a real cowl (spreading the straps' roots apart instead left the neckline
  flat).
- **Straps.** `spaghetti` (2 cm) and `halter` (3 cm, at the neck) straps are cut on the bodice
  and sewn front to back at the shoulder line. Under them the side seam starts 2 cm over the bust
  and the straps leave the front 6 cm over it, plus the side dart's lift (a sleeveless armhole's
  depth put the side seam 4 cm under the bust of the 161 cm avatar: it stood out in fins under the
  arms and the bust's side showed). The straps are as much shorter, so the waist stays put. `sleeveless` keeps the block's shoulders, and
  `wide_straps` narrows them to 6.5 cm. Sleeves are set in as `draft_garment`'s shirt sets them:
  a cap eased into the armhole and wrapped round the arm to start. Long sleeves run to the
  wrist: every MakeHuman body rests in the straight-arm draping A-pose (the forearm continues the
  upper arm with 4° of elbow flexion; see [avatar_maker](#the-straight-arm-draping-a-pose)), so a
  tube along the shoulder → wrist line reaches the wrist. A long sleeve and its cuff are, at
  rest, as long as the arm along its joints (shoulder to elbow to wrist, the shorter arm's) less
  `WRIST_GAP` (2 cm): the 2D outline is the cloth's rest geometry and never depends on where the
  sleeve starts in 3D (both sleeves are cut alike). Until 30 November 2026 a sleeve that had to
  start lower on a bulky arm to clear it was cut that much shorter (`start` was subtracted from
  its length); once the cap's seams pulled it up onto the shoulder, a 180 cm muscular man's rib
  cuffs ended halfway up his forearms, stretched 48 %. Each sleeve now starts with its cap at
  the shoulder joint (up to 2 cm above it, or 4 mm below; and as much higher again as its cuff
  starts below its hem, so the two end where their rest length says), its tube widened (up to 1.7 times)
  and lifted off the arm's axis away from the torso (up to 3.5 cm) until every point inside its
  outline and its cuff's strip is 1.5 cm clear of the avatar's vertices
  (`presets::sleeve_on_arm_fitted`; the corners beside the cap are not cloth and are not
  checked). Its hem is round the wrist with ease: `Body::wrist_girth` (the
  forearm's section 2 cm above the wrist) + 8 cm, at least 23 cm on a 1.75 m body (what a hand
  passes through) and at most 0.85 of the width. The tube narrows toward the hem
  (`PanelWrap::taper_per_m`, a cone about the same axis) so the hem still starts wrapped 150°
  each way round the forearm, its underarm edges below it, and never nearer the arm's axis than
  the wrist's radius + 2.2 cm, nor than the arm's own vertices round the hem reach from its axis
  plus 1.5 cm (a muscular forearm is not the wrist's girth over 2π). The sleeve's width is
  `Body::upper_arm_girth` (the section halfway from shoulder to elbow) + 6 cm when that is more
  than the 28 cm (scaled) + 6 cm it was. Wrapped as wide at the wrist as at the cap, a narrow hem's edges
  started above the forearm and its seam would have closed over it. (On MakeHuman's bent source
  pose a straight tube ran into the forearm, and long sleeves stopped 4 cm above the elbow.)
- **Strapless.** The edge runs 7 cm above the bust and closes a centimetre under the body's girth
  there (a tenth under it for a knit); the side seam curves out over the bust. A strapless top
  cut short closes the same way at its hem.
- **Ruched and crossed.** A ruched front is made `ruching` times longer between the underarm and
  the waist and gathered into the side seams (eased seams), so the extra length falls in
  horizontal folds. Crossed fronts run from each shoulder across to the opposite waist, the
  wearer's left one over the other on an outer layer; the one beneath is tacked to it all along
  the waist, out to both side seams, and only the one over is sewn to the skirt. They are
  gathered at the sides only when `ruching` is given (gathered crossed fronts tangled on the
  mannequin). A `gathered` bodice is wider at the waist and gathered into the waist seam.
- **Skirt block.** Waist, hip (from the hip girth with ease) and hem. The hem widens with the
  silhouette (none for fitted and shift, 18 % of the length below the hip for A-line, 45 % for
  fit-and-flare), and never less than what passes round the legs as the avatar stands (the
  answer says when it was widened). `gathered` makes the skirt 1.6 times the waist, gathered into
  it; a gathered skirt on its own is 1.4 times and hangs from an interfaced waistband 4 cm deep.
  `high_low` curves the hem: the back keeps the length asked, the sides rise 45 % of
  `high_low_cm`, the front centre all of it. `tiers` splits the length into tiers, each 1.4 times
  as wide as the one above and gathered onto it; `ruffle_hem` hangs an 18 cm ruffle 1.8 times
  as full.
- **Bodysuit.** The bodice block carried past the hip to the crotch, a front and a back. Cut
  from `stretch` (the default) it is 6 % smaller than the body's bust, waist and hip girths
  (negative ease; the stretch preset passes 40 % at the reference pull, and the check's strain
  limit for it is 25 %, for jersey 16 %, from each preset's extension), from `jersey` to the
  body's girths, and neither has darts: the knit takes the body's shape. A woven one keeps the
  fitted bodice's ease and a bust dart in the side seam. All are cut with the bodice's extra
  length from the shoulders, and the armhole 1.5 cm deeper than a bodice's (scaled with
  height). The side seam runs from the underarm to the waist and
  on to the outer hip, where the leg opening starts: at the hip (`classic`), 55 % of the way up
  to the waist (`high`) or a third of the way down to the crotch (`low`). Each leg opening is
  one cubic curve down to a crotch 6.5 cm across (scaled with height): scooped in on the front,
  fuller over the seat on the back, both arriving steeply so the crotch is a narrow strip. The
  crotch lies 7.5 cm (scaled with height) below where the legs part (the floor plus the
  inseam the avatar editor measures), what the cloth needs to reach under the body to the seam
  in the middle. Front and back crotches are sewn to each other as stiffly as the shoulders: the
  crotch holds the garment down against them. The pieces start flat 3 cm in front of and behind
  the body between 10 cm under the crotch and the shoulders, so they start clear of the thighs
  and the groin (the toes, which keep a dress's front 38 cm out, are far below).
- **Style cuts.** Applied once every piece is drafted and sewn. The outline is split at the
  line's two ends (a curved edge by de Casteljau, so both parts keep its exact shape), each part
  takes the outline on its side and the line, and every seam that sewed an edge now cut in two
  sews both parts in its place, one after the other along the edge (an M:N seam): shoulder,
  armhole, side and sleeve seams stay as they were. The line is sewn panel to piece. The panel
  starts half a centimetre away across the line, as a slit's two sides do. A symmetric cut is
  mirrored geometrically: the line's ends are reflected about the centre line and found again on
  the mirrored edges.
- **Slits.** A seam left unsewn from the hem up. On the side seams the seam is split at the
  slit's height; at the front, the back or over a leg the skirt piece is cut there and sewn above
  the slit only.
- **Placement.** Fronts start flat 38 cm in front of the body's axis, backs 15 cm behind it (clear
  of the mannequin's toes and heels); a bodice with spaghetti or halter straps starts 3 cm clear of
  the torso instead, measured from the avatar, so the strap pair reaches over the shoulder as it
  closes (from further out, a 161 cm avatar's straps met beside her arms); outer layers 1.2 cm
  further out, a skirt a centimetre below
  its bodice and the two sides of a cut half a centimetre apart, so nothing starts touching; the
  seams pull them together when the simulation runs. The seams are twice as stiff as a new seam
  (the shoulders four times): the whole garment hangs from them at once, and at the default a few
  millimetres stayed open where seams meet.

Right and left in piece and segment names are the pattern's as seen from the front, as in every
drafted base: the wearer's left side seam is `side-right`. The spec's slit side is the wearer's.

## The straight-arm draping A-pose

Every MakeHuman body rests in the straight-arm draping A-pose: the bundled mannequin
(`assets/makehuman/mannequin.obj`, `measurements.json`) and every body `MacroTargets::make`
builds. MakeHuman's base mesh holds the upper arms 39.6° out from the sides (pitch −0.4°) but
bends the forearms 46.9° forward at the elbow, the wrist 18.5 cm in front of the shoulder and the
fingertips 31.7 cm. `avatar_maker::straighten_rest_forearms` builds Anny's 104-bone rig on the
morphed body and skins it with `rest_forearm_rotations`: each forearm (`lowerarm01`) swings about
its elbow hinge, in the plane it bends in, until 4° of flexion are left
(`REST_ELBOW_FLEXION_DEG`); the wrist keeps at most 5° of its 14° palmar bend
(`REST_WRIST_FLEXION_DEG`); and the forearm twists, shared by `lowerarm01` and `lowerarm02`, so
the index knuckle leads the little finger's (thumbs forward, palms toward the thighs; under 1° on
the base mesh). The upper arms do not move. Joint helpers move rigidly with the bone nearest
their joint (as `Sidecar::posed` moves landmarks), other helpers with the bone nearest them, so
the hair, eyes and other fitted parts follow; the floor is found after it, so the feet stay on
y = 0 and the height is unchanged. On the mannequin the result is abduction 39.6°, elbow
flexion 4.0° and the wrist 1.35 cm in front of the shoulder (`tests/straight_arm_pose.rs` checks
these on the mannequin and on made women, men, a child and a heavy body). A rig built again on
the straightened body has its bones where the straightening posed them (largest drift 0.0000 mm,
`avatar_maker::tests`), and straightening twice changes nothing. One endpoint needed care: Anny's
mid-forearm twist joint was the midpoint of an upper-arm vertex and a little-finger vertex,
which bracket mid-forearm only in the bent source pose; it is now always placed on the elbow →
wrist line at its stored fraction (0.497), 4.9 mm from the old midpoint on the source pose.
`assets/makehuman/base.obj`, `macro-targets.bin` and `anny-rig.bin` are untouched; the mannequin
is written by `cargo run --locked --no-default-features --example prepare_mannequin`
(deterministic; only the 3,882 forearm and hand vertices differ from the source-pose extraction,
and `measurements.json` gains `rest_pose`). The pose presets start from it: `Rest`, `Arms down`
(straight arms 12° out, 5.6 cm clear of torso and thighs), `T-pose` (89.6°, no forearm
compensation), `Relaxed` (14.7° out, elbows bent 27.6°) and `Step`; `Arms forward` is no longer
offered but still opens in older projects.

## Bench

`leotard-colorblock` (the navy leotard above) was added with GarmentSpec v2; the table below is
the 2026-11-28 GPU run, before it. Its CPU run is in "Bodysuit on the CPU" below.

`cargo run --release --bin spec-bench -- --gpu` builds every spec in
`evals/garment-specs/bench.json` on the mannequin, simulates it without a window until the cloth
is at rest (the check's thresholds) or 10 simulated seconds (`--seconds`), and checks it as
`check_garment` does. It writes `report.md`, `report.json`, each pattern as an SVG and each
drape as an OBJ to `output/spec-bench`.

On 2026-11-28 (1.75 m mannequin, GPU, at most 25 simulated seconds) all 23 were simulated, 22
came to rest, 21 passed the check, and all 310 seams closed. Wall time was 6–76 s a garment,
11.7 s median.

| Spec | Seams closed | Widest gap, mm | At rest, s | Strain spots | Wall, s | Check |
|---|---|---|---|---|---|---|
| dress-default | 16/16 | 3.1 | 6.75 | 0 | 17.0 | ok |
| sheath-square-midi | 16/16 | 2.4 | 4.0 | 0 | 10.6 | ok |
| slip-v-midi | 12/12 | 2.5 | 5.0 | 0 | 11.7 | ok |
| cowl-slip-knee | 12/12 | 2.5 | 22.25 | 0 | 48.4 | ok |
| strapless-sweetheart-flare | 12/12 | 3.5 | 4.0 | 2 | 8.0 | ok |
| halter-v-ankle | 16/16 | 2.4 | 3.25 | 0 | 7.3 | ok |
| boat-shift | 12/12 | 4.3 | 3.75 | 0 | 7.6 | ok |
| short-sleeve-a-line | 22/22 | 3.8 | 6.0 | 2 | 14.7 | ok |
| long-sleeve-flare-ankle | 22/22 | 3.3 | 5.25 | 1 | 13.7 | ok (sleeves to the elbow; to the wrist since B15, see below) |
| tiered-sundress | 24/24 | 3.2 | 5.75 | 0 | 12.8 | ok |
| ruffle-hem-scoop | 20/20 | 3.3 | 6.0 | 0 | 15.0 | ok |
| high-low-v | 16/16 | 2.6 | 5.75 | 0 | 13.9 | ok |
| dirndl-sweetheart | 14/14 | 2.9 | 8.75 | 0 | 28.9 | ok |
| wrap-dress | 16/16 | 3.9 | no | 2 | 76.0 | still moving at 25 s (4 cm/s) |
| side-slit-gown | 16/16 | 2.6 | 5.0 | 0 | 12.3 | ok |
| red-gown | 11/11 | 3.8 | 3.5 | 1 | 8.8 | ok |
| top-cami | 8/8 | 1.6 | 4.0 | 0 | 8.1 | ok |
| top-crop-ruched-bandeau | 2/2 | 0.5 | 4.75 | 2 | 9.3 | slides down: 18 % strain at the hem, the bust covered 4 cm |
| top-tee | 14/14 | 3.0 | 4.5 | 3 | 10.3 | ok |
| skirt-pencil-back-slit | 5/5 | 0.8 | 4.0 | 0 | 7.2 | ok |
| skirt-a-line-midi | 4/4 | 1.3 | 3.5 | 0 | 6.9 | ok |
| skirt-tiered-ankle | 12/12 | 3.9 | 6.25 | 1 | 14.6 | ok |
| skirt-gathered-mini | 8/8 | 4.0 | 3.25 | 0 | 5.8 | ok |

Strain spots count small spots too; the check fails only on spots over 1 % of a piece or past
twice the limit. The check also says when the bust shows (the cloth reaches less than 5 cm over
the bust points beside them) and when a bodice's side seam stands off the body in a fin (2 cm
further than the cloth on both sides of it); `report.json` gives both measures per spec. When
they came in, boat-shift and top-tee showed 3 cm fins under the arms: a shift's bodice spread out
to the hip from the underarm, and its full bust dart folded out at the side seam (see the bodice
block); both pass since. The first run of the bench, before any of these fixes, simulated 18 of
23 and passed 4.

### Wrist-length sleeves on the CPU (29 November 2026)

With the straight-arm draping A-pose and wrist-length sleeves (release `spec-bench`, CPU, 8 s
cap): `long-sleeve-flare-ankle` 22/22, 2.9 mm, at rest 5.0 s, ok; `hoodie-raglan` 22/22, 3.2 mm,
5.0 s, ok; `jumpsuit-zip` 25/25, 5.0 mm, 1.75 s, ok; `cape-stand` 10/10, 3.3 mm, 3.5 s, ok;
`boxer-briefs-pouch` 16/16, 2.9 mm, 2.25 s, ok; `bikini-set` 12/12, 1.7 mm, 1.5 s, ok.
`bomber-cropped-leather` closes 27/27 (4.1 mm, at rest 2.25 s) but its stand collar is strained
9.4 % at the attach, over leather's 8 % (borderline: with the same 25 cm woven cuffs it passed in
an earlier run). `leotard-colorblock` closes 11/11 with nothing inside but is still moving at the
cap (1.0 cm/s on average, up to 10 cm/s at the back); its pattern is unchanged and nothing of it
comes within 7.3 cm of the moved forearms and hands.

### Bodysuit on the CPU (2026-11-29)

`spec-bench` without `--gpu` (CPU VBD, `--profile test`, two Rayon threads, at most 8 simulated
seconds) on the 1.75 m mannequin:

| Spec | Seams closed | Widest gap, mm | At rest, s | Inside body | Check |
|---|---|---|---|---|---|
| leotard, scoop, high leg (no cuts) | 7/7 | 1.8 | 3.0 | 0 | fails: strain 33 % at the front crotch, 29 % at the back hip |
| leotard-colorblock (straight line) | 11/11 | 3.0 | 1.25 | 0 | fails: strain 40–83 % in the white panels near their point at the side seam, 27–31 % at the legs |

Every seam closes and nothing starts in or ends up inside the body, but the check fails on
strain for both. The check's limit (8 %) is a woven's: a stretch bodysuit is cut 6 % smaller
than the body and is meant to stretch onto it, so some of that strain is the design. The panels'
peaks sit at their narrow point, where the shoulder-to-side line meets the side seam at about
17°. The same panel with a line bowed 2 cm toward it was a few millimetres wide near its point,
strained past 1000 % and left its seams 8 mm open. Such lines are now refused, and panels are
meshed twice as fine. Earlier, with the stretch bodysuit cut without the bodice's extra length
from the shoulders and 3.5 cm under the crotch, the top hung 4 cm under the shoulder line and the
crotch strained 45–52 %. Not yet measured: the GPU bench, longer simulations, and how a
leotard's strain compares with a real Lycra garment's.

## GarmentSpec v3: jackets, trousers, jumpsuits, capes

The blueprint is [garment-archetypes-blueprint.md](garment-archetypes-blueprint.md); the code is
`src/garment_spec/outerwear.rs` (jacket, cape, and the bands, hood, cuffs, pockets and zipper they
share) and `src/garment_spec/lower.rs` (trousers, jumpsuit). Each compiles to named polygon
pieces in a `GarmentTemplate` v2, as the other kinds do; no document format changed.

- **Jacket shell.** Two front halves (`bodice-front-right`, `bodice-front-left`, the pattern's
  right being the wearer's left as everywhere here) and a full back (`bodice-back`), drafted at
  the shoulder line with 14 cm of ease at the bust (a jumpsuit's 10 cm, a cape's 20 cm), no
  waist shaping, the side seam straight from the underarm to the hem (to the hip's width, flared
  below it on a coat), and the bodice's extra length from the shoulders. Lengths: `crop` ends at
  the waist (its band on it), `waist`, `hip` (default), and `mini` to `floor` from the dress
  lengths; `length_cm` from the shoulder. `closed` and `zip` sew the centre front shut; `zip`
  also draws a zipper (`TrimKind::Zipper`, through `add_trim`'s engine) down each half's
  `front-center`; `open` leaves it unsewn. `straps: sleeveless` makes a vest (the armholes left
  free; cuffs are then left out with a note). The shell (a jacket's or a jumpsuit's) starts
  wrapped half round the torso (`outerwear::TorsoWrap`): front and back each bent on half an
  elliptical cylinder about the centre line, as draft_garment's skirts start, its half width
  the shoulder joints' and 2 cm, its depth the torso's reach (arms left out) and 3 cm, deepened
  until a quarter of the ellipse is 2 cm longer than the piece's half width (so a front's and the
  back's sides never start overlapping) and until every point of the piece is 2 cm clear of the
  avatar's vertices. Bands sewn to a wrapped piece share its wrap. Started flat in front of and
  behind the body, the shell's underarm corners lay over the slanting upper arms and front and
  back closed through them.
- **Set-in sleeves** are the dress's: a cap eased into each armhole, wrapped round the arm, long
  ones running to 2 cm above the wrist with their cuff and narrowing to it. A jacket's or jumpsuit's sleeve is 0.34 × the
  height scale + 6 cm across (40 cm on the 1.75 m mannequin): at 36 cm the tube wrapped over the
  slanting upper arm closed under it on one side only. With rib cuffs the sleeve is shortened by
  the cuff (on a short arm the cuff gives up depth, down to 2 cm) and the cuff starts in the
  sleeve's own wrap below its hem, so the sleeve's clearance check covers both.
- **Raglan sleeves.** The shell's neckline is split at 80 % (front) and 70 % (back) of its
  length from the centre and a straight `raglan-right`/`raglan-left` runs from there to the
  underarm, replacing the shoulder and armhole; no shoulder seam. The sleeve's top is the two
  neck portions cut away (`neck-front`, `neck-back`), and its diagonals reach underarm points
  placed so each is exactly as long as the shell's (`allow_ease: false`, equal to 1e-8). The
  sleeve is as wide as a set-in jacket sleeve at the underarm (and at least a third of the bust),
  its hem round the wrist with ease as a long set-in sleeve's but at least 0.70 of the width
  (at most 0.85; 0.9 short): started over the arm, the hem's front and back edges must hang
  below the forearm for the underarm seam to close under it. Cut 23 cm round (0.58 of the
  hoodie's 40 cm) they started level with the forearm on either side of it and the seam stayed
  7 cm open there; at 0.65 and 0.75 it closed within a tenth of a second. Below the underarm, a long sleeve and its cuff run down the straight arm to 2 cm above
  the wrist, measured from where the underarm corner sits on the arm (level with the shell's),
  the cuff giving up depth down to 2 cm first; short ones stop by the upper arm, as before. A
  long sleeve's ellipse narrows down the sleeve (`taper_per_m`) so that at the cuff's foot the
  hem's half still takes the quarter ellipse with 3 cm to hang below the forearm's sides. The sleeve
  starts wrapped over the upper arm (`raglan_placement`): its frame's y down the arm, half an
  ellipse about the centre of its width over the arm and the rest of the width hanging straight
  down in front of and behind it, its underarm corners level with the shell's; of the ellipses
  and lifts off the arm's axis that keep it (and its cuff) 3 cm clear of the avatar's vertices,
  the least lift, then the narrowest, then the shallowest. Started flat beside the arm hanging
  straight down, its hem began by the wrist and its underarm caught on the elbow; started flat
  over the arm, its underarm seam closed across the top of the arm.
- **Bands.** Straight strips: rib cuffs 0.90 of the sleeve's hem from a knit (`jersey`,
  `stretch`; at 0.85 a jersey hoodie's cuffs were stretched 17.8 %, past jersey's 16 % limit)
  and as long as the hem, not eased, from a woven (gathered to 0.85, a leather cuff was smaller
  than the arm near the elbow and could not close round it), 5.5 cm deep; a rib hem
  band 0.90 of the hem and 5.5 cm, a rib neck band 0.92 of the neckline and 2.8 cm, a stand
  collar 1.0 and 3.6 cm, a jacket's waistband 1.0 and 4 cm (all depths scaled with height).
  One band per front half and one for the back; each starts a centimetre from its edge in that
  piece's plane and is sewn to it with ease (a rib, or any band on a curved edge); the bands'
  ends are sewn to each other at the sides (or shoulders), and at the centre front unless the
  front is open. With raglan sleeves the back neck band also runs over both sleeves' tops. The
  ribs are cut from the garment's own fabric: a rib label does not give them a knit's
  calibrated elasticity.
- **Hood.** Two side panels, each its side's neckline long (centre front to centre back,
  sleeve tops included on a raglan) at the base, 30 cm high (scaled; the blueprint's 20 cm left
  no room for the head), its crown curved out behind; the crowns are sewn to each other
  (mirror images, `allow_ease: false`), each base to its neckline with ease, the face edges free.
  Each starts flat beside the head, turned a quarter about the vertical with its face edge
  forward, its base level with the neckline's top over the shoulders and centred front to back
  on the head, 3 cm clear of the avatar: the crown closes over the head. Started flat behind the
  head, a base's front end had to come round the neck while the fronts' neckline was dragged
  back to it.
- **Pockets.** `patch` (14 × 15 cm) and `cargo` (16 × 19 cm) on a jacket's fronts, low above the
  hem; on trousers `cargo` (14 × 19 cm) over each front thigh halfway between the crotch and the
  knee, 3 cm from the outseam where the leg is narrowest beside it (the pocket's bottom; left
  out with a note on trousers too short for it), and `patch` on the seat. Nearer the outseam a
  cargo pocket strained past cotton's 8 % where the leg curves round to the seam; 16 cm wide,
  its inner edge lay over the front of the thigh, where the leg presses on it, and its stitching
  shook (still moving after 14 simulated seconds). They are stitched on
  three sides through `add_detail`'s patch-pocket engine (an internal stitching line on the host)
  and laid flat 8 mm outside it; pieces it makes are named "Patch pocket", "Cargo pocket" and so
  on, with the engine's ids.
- **Trousers.** Four leg panels (`front-right`, `front-left`, `back-right`, `back-left`; the
  `-right` pair covers the wearer's left leg) from the waist down: a quarter of the waist with
  2.5 cm of ease, of the hip with 4.5 cm, the crotch 1.5 cm under where the legs part, front and
  back crotch extensions of a sixteenth and a tenth of the hip with ease (draft_garment's
  trousers' proportions), a cubic J from the hip down to each crotch fork, the back's centre 2.5 cm
  higher at the waist. The outseam is straight from the waist to the hip and on to the hem, the
  inseam straight from the fork; both are cut where the length falls (`mini` 9 cm below the
  crotch, `knee`, `midi`, `ankle` by default; `length_cm` from the waist). The back's outseam is
  the front's and its inseam the front's moved over by its longer crotch, so inseams and outseams
  are exactly equal front to back; the fronts (and the backs) are mirror images, so the centre and
  crotch seams are too (all `allow_ease: false`). `hem_band: waistband` adds an interfaced front
  and back waistband across both legs' waists (the legs start that much lower); cargo trousers
  are cut wider at the hem. Where the waist with its ease is wider than the hip (a heavy or
  apple-shaped body) the outseam runs straight down from the waist past the hip, as wide as the
  waist, with a note; such trousers were refused before ("The waist is wider than the hip").
  The panels start flat in front of and behind the legs, 3 cm clear of
  every vertex of the avatar in their height and width (the dress's planes without vertices),
  each crotch fork 1.5 cm off the centre line.
- **Jumpsuit.** With `short_sleeves`, `long_sleeves` or `wide_straps`: a jacket's shell to the
  waist (a zip or closed front; `open` is zipped instead, with a note) whose hem halves are sewn
  to the four legs' waists, each exactly as wide (`allow_ease: false`), the legs starting a
  centimetre under it. Sleeveless (the default, and `overalls`): bib overalls, the trousers with
  a bib on the fronts' waist from the waist to 4 cm over the bust, two 3.2 cm straps standing up
  from its corners, sewn there and, at their far ends, to a 3.2 cm stretch of each back's waist
  10 cm from the centre; a bib pocket with any `pockets`. A jumpsuit has no separate waistband.
- **Cape.** The shell without sleeves or armholes, its shoulder line raised 2.5 cm over the
  avatar's and running on 8 cm past the shoulder point, then straight down the side to a hem
  wide enough that the line stays 3 cm outside every vertex of the arms and hands all the way
  down (on MakeHuman's source pose the bent forearms reached forward to the hands: with the hem
  only as wide as the arms' widest, front and back closed round a forearm and snagged on it). Front and back are
  sewn along the shoulder and down the side to the hem; the front is left open (`closed` or
  `zip` sew it) below a clasp at the throat, its front edges' top 3 cm sewn (`front-clasp`):
  open to the neck, a cape whose sides close outside the arms slid back off the shoulders to the
  floor. The pieces start flat in front of and behind everything the avatar has from the hem to
  30 cm over the shoulder line. A `stand` or `band_rib` collar or a `hood` go on as on a
  jacket.

What is not built yet: tailored two-piece sleeves, kimono sleeves and the corset the blueprint
describes (lapels, single- and double-breasted fronts, welt pockets and a belt are, see Tailored
coats); cuffed shirt sleeves with plackets; trouser darts, a fly, belt loops
and a separate jumpsuit waistband; style cuts on the v3 kinds. Rib bands are the garment's fabric,
not a calibrated rib knit. The hood's height and the raglan's width are proportions of the
body's height, not head or arm measurements, which `Body` does not have. The starting wraps
(shell, raglan sleeves, hood) are measured against the avatar's vertices when they are given;
without them the shell's comes from the body's measured reach and the raglan's and the hood's
from proportions of its height.

### v3 on the CPU (29 November 2026)

`tests/garment_spec_v3.rs` builds every v3 bench spec on the 1.75 m mannequin and on the
mannequin reshaped to 161 cm, checks that it compiles, that its sewing audit is valid with no
length mismatch on a seam not allowed to ease, that it starts clear of the avatar
(`check_vbd_initialization`), and that four CPU VBD steps keep it finite while the widest seam
gap shrinks; it drapes the bomber and the raglan hoodie on the CPU for 0.3 simulated seconds and
asserts that every seam is under 1 cm and no cloth is inside the body. The drape on the CPU
(`spec-bench` without `--gpu`, release build, two Rayon threads, at most 8 simulated seconds,
1.75 m mannequin), first as the v3 kinds were merged, then with the starts and drafting values
described above (branch `t3/outerwear-drape-polish`):

| Spec | Seams closed | Widest gap, mm | At rest, s | Inside body | Wall, s | Check |
|---|---|---|---|---|---|---|
| bomber-cropped-leather, before | 15/27 | 91.9 | 5.75 | 0 | 134.7 | fails: the sleeves' underarm and the side seams stay 8–9 cm open |
| bomber-cropped-leather, after | 27/27 | 3.3 | 1.5 | 0 | 35.1 | ok |
| hoodie-raglan, before | 10/22 | 94.0 | no (8 s) | 0 | 351.6 | fails: side and raglan seams stay about 9 cm open |
| hoodie-raglan, after | 22/22 | 3.4 | 3.25 | 0 | 122.8 | ok |
| trousers-cargo, before | 12/12 | 3.1 | 4.5 | 0 | 252.8 | fails only on one small spot: 8.8 % strain over 1.0 % of a cargo pocket (limit 8 % for cotton) |
| trousers-cargo, after | 12/12 | 3.5 | 4.75 | 0 | 261.9 | ok |
| jumpsuit-zip, before | 17/25 | 92.8 | 3.25 | 0 | 233.1 | fails: the sleeves' underarm and the side seams stay 8–9 cm open |
| jumpsuit-zip, after | 24/25 | 7.8 | 1.75 | 0 | 123.2 | fails: the right shoulder seam's neck end is 7.8 mm open (closed is under 6 mm), 42.8 % strain at the back's corner there |
| cape-stand, before | 7/9 | 76.7 | 3.0 | 0 | 149.8 | fails: the side seams (shoulder line run down to the hem) stay 7.7 cm open |
| cape-stand, after | 10/10 | 3.0 | 3.75 | 0 | 169.1 | fails on one spot: 16.6 % strain at the back's right neck corner (0.0 % of the piece over 8 %; a spot at twice the limit counts) |
| leotard-colorblock (line bowed −5 cm) | 11/11 | 3.1 | 7.0 | 0 | 306.0 | ok, as before |

Before, the jackets', the jumpsuit's and the cape's side and underarm seams came to rest about an
arm's thickness apart. Probed seam by seam, every open seam of the bomber and the jumpsuit met at
the underarm corner, which started at the chest's width a few centimetres under the armpit,
inside the outline of the mannequin's slanting upper arm; front and back closed through the arm
and snagged on it (a v1 top with long denim sleeves did the same on one side, so it was the
geometry, not the fabric). The cape's side seams closed round the (then bent) forearms. Each fix above
was tried on the bench before it was kept; the outcome of a sleeve's underarm is decided in the
first tenth of a simulated second, so short runs told them apart. With 36 cm sleeves the
jumpsuit closed one underarm and not the other, the solver's order choosing which; with 40 cm
both close.

What is left: the jumpsuit's right shoulder seam and the cape's back, both at the back piece's
right neck corner, where the shoulder seam's end meets the neckline. The corner is one small
triangle of the back's mesh on one side and a sliver on the other (the outline is mirror
symmetric; the meshes are not), and the side that fails carries the garment's weight there: the
jumpsuit's whole denim body hangs from its shoulders with no neck band to hold the neckline (the
bomber, with the same shell and a band, closes both). The jumpsuit's gap was still closing
(20 mm at 0.1 s, 10.6 mm at 1 s) when it came to rest; lowering the shell's start by 3 or 5 cm
opened it further (12 and 10 mm). Both are reported as they stand.
The leotard row is the bench spec run alone on the same settings with the drafting values now in
the code (the full bench run that started it was stopped at its 30-minute limit before writing
it); `tests/garment_spec_v3.rs` drapes it again on the CPU and asserts the check passes.

Before this branch the leotard with a straight line (`to_t` 0.7, no `curve_cm`) failed at 40–83 %
in its white panels near their point on the side seam: the line met the side seam at about 19°.
Bowing it 5 cm toward the middle widened that angle; a 1.5 cm deeper armhole and 7.5 cm under the
crotch (6 cm before) took the remaining armpit strain in the small panels from 40–48 % to 28–32 %
and the crotch out of the most strained spots (32.6 % before, now under 25 %).

## Polos and shirts (Pattern Compiler P1, 30 November 2026)

`kind: polo` (`src/garment_spec/polo.rs`) is a top's block (the bodice front and back to the
hip, plain, hanging straight from the underarm unless `silhouette: fitted`; set-in sleeves)
finished by three operators of its own. `polo` and `polo_shirt` fill in a ribbed collar, a
placket, short sleeves with ribbed arm bands and jersey; `shirt` and `button_up` a shirt collar,
a front buttoned to the hem, long sleeves and cotton (and the summary says "shirt"). Necklines
other than round or V are drawn round, with a note; a round one drops 4.5 cm (scaled) at the
centre front unless `neckline_depth_cm` says otherwise, as a collar band needs (on the dress's
7.5 cm the straight rib collar was pulled down into the U and its seam stayed a centimetre
open). The neckline is widened (its neck points
moved out 2 mm at a time) until it is at least `Body::neck_girth` (the neck's section 3 cm over
the shoulder line) + 10 cm round: on the 180 cm muscular man the drafted neckline was no longer
than his neck, and the collar sewn to it held the neck of the shirt stretched 60 % round it.

- **Placket** (`front_opening: placket`). A slit is cut down the centre front of `bodice-front`
  from the neckline: the neckline's two halves are cut at ± half the placket's width (de
  Casteljau on their curves) and the outline closes through `slit-left`, `slit-base` and
  `slit-right`. `placket-over` (layer 1, started 1.2 cm in front of the front) is sewn to
  `slit-right` (the wearer's left, as a man's polo laps) and `placket-under` (layer 0, 6 mm
  behind) to `slit-left`; both are as wide as the slit, so they overlap all along it. The under
  placket's foot is sewn to `slit-base` and the over one's two foot corners are tacked to it
  (`placket-box-1`, `-2`: a box tack). Buttons (`placket-button-N`, 11 mm) are trims on the under
  placket's centre line and buttonholes (`placket-buttonhole-N`, vertical, 14 mm) on the over
  one's at the same points, each pair fastened by a tack named as the fasten command names them
  (`fasten:<button>:<hole>`), so the overlap is held closed in the simulation and unfastening
  works as on any garment. Defaults: 13 cm deep (scaled with height), 3 cm wide, 2 buttons.
- **Buttoned front** (`single_breasted`). The same slit run down to the hem: the front comes
  apart into `bodice-front-right` and `bodice-front-left` (every seam that sewed the front sews the
  half that has the segment), each with its placket sewn along `front-edge-right` or
  `front-edge-left`; 3.5 cm wide, a button about every 9 cm (3 to 10).
- **Polo collar** (`collar: polo_rib`). One piece as long as the neckline chain, from the centre
  of the under placket's top round the back to the centre of the over placket's (seam
  `collar-attach`, eased by a fraction of a millimetre at most where the neckline's curves are
  measured more finely in the template), its free edge 10 % longer than that, its ends slanting
  out (`POLO_FLARE`: cut straight, the folded fall was stretched 12.5 % across half the collar
  round the neck's base), 2.2 cm of stand under 5.0 cm of fall (scaled), with an
  internal line `roll-line` between them carrying a `LineFold` of 330° and strength 5: the fall
  turns down over the outside of the stand. It starts as an upright elliptical ring round the
  neck (`PanelWrap` with `half_width_m`, its middle at the centre back, its ends stopping apart
  at the front), the least lifted above the highest point of its neckline chain, then the
  narrowest, then the least moved forward or back that keeps every point 1.2 cm clear of the
  avatar's vertices. The fold is left
  to the simulation (the start is unfolded): a template has no field for a pre-folded start, and
  `transfer::fold_about_line` works on a live state, not on a compiled spec.
- **Shirt collar** (`collar: shirt_collar`). `collar-stand` (3.0 cm) sewn to the same chain and
  `collar-fall` (4.5 cm) sewn to its top along `collar-roll`, which carries a `SeamFold` of 330°
  and strength 12; both start in the same ring, the fall 5 mm above the stand. Jackets and
  jumpsuits with set-in sleeves take either collar too (without plackets); raglan sleeves are
  refused for them, since the chain does not run over a raglan's top.
- **Tipping** (`tipping_stripes`). Each stripe is a strip of its own cut from the garment's fabric
  in its colour (`tipping-1`… fabrics), and the rib between the outer edge and a stripe, or
  between two stripes, a strip of the garment's colour; strips are sewn to each other and to the
  rest of the band in order, meshed to their width (up to 12 mm), and start 3 mm apart in the
  band's own placement, their ends following the band's (a polo collar's slant). On the collar
  they run along the fall's free edge (the roll line stays at least 5 mm inside the rest of the
  collar); on ribbed cuffs along their free edge, each strip closed into a ring like the cuff. A
  band too shallow for them (a short sleeve's 3 cm arm band) has none, with a note; a shirt
  collar takes none either. Every strip, stripe or rib between, is at least 8 mm wide
  (`polo::MIN_STRIP_MM`): with 4 mm stripes 4 mm apart the strips shook at up to 1.8 m/s after
  2 simulated seconds on the CPU and dragged the sleeves up to the shoulders, while 8 mm ones
  settled (cuffs and their strips under 8.2 % strain). Real tipping is often 3 to 6 mm: that is
  a limit of the solver at this mesh size, not of the pattern.
- **Sleeves and cuffs.** As the other kinds' (see Straps), with ribbed cuffs (5.5 cm on a long
  sleeve, a 3 cm arm band on a short one, scaled) sewn under the hem by `outerwear::cuff_on`. A
  knit rib is 0.90 of the hem, but never shorter than the arm it must pass divided by 0.97, and
  never longer than the hem: under a short sleeve the upper arm (`Body::upper_arm_girth`); on a
  long sleeve the forearm at its fullest (`Body::forearm_girth`, the largest of eight sections
  between elbow and wrist), and the long sleeve's hem is widened to that too. A sleeve hung from
  the armhole of an arm abducted 40° rides up the forearm as it settles (5 to 7 cm for a plain
  jersey top on the muscular man, the existing sleeve block): a cuff sized for the wrist ended
  9 cm up his forearm, stretched 31 %.

- **Seams.** The shoulders and every seam of the collar and the plackets are sewn eight times
  as stiff as a new seam (`HELD_STIFFER`; other compiled seams are twice, shoulders four times):
  the folded collar pulls on them, and at the shoulders' stiffness the collar's seam stayed
  10.5 mm open and the shoulders 6.3 mm after 6 s on the muscular man. Seam stiffness is a
  penalty, not a guarantee that a seam closes.

What a polo does not have yet: a separate collar band facing, interfacing (`CutInfo` is left at
its defaults), a placket folded double, women's right-over-left lapping, side vents, a shirt's
cuffs with their own plackets, and a placket on jackets. The roll is folded by the simulation,
not at the start.

## Tailored coats: lapels, breasted fronts, welts and a belt (3 December 2026)

> **Experimental in v0.2.7.** Tailored lapel coats (`blazer`, `trench`, `peacoat`, and jackets with `collar: lapel` and `single_breasted` / `double_breasted`) ship as an experimental preview in `v0.2.7`: all 6 man/woman tailored cases assemble collision-free without OGC errors, reset deterministically, and meet the opt-in 25 s GPU strain/comfort settle checks, while interactive step budgets (`<= 5 s`) can leave the back collar (`collar-upper`) standing upright instead of forming a smooth turned crescent fall and pre-buttoned `TorsoWrap` fronts bowed forward over the chest. Multi-stage collar/front settling is scheduled for `v0.2.8`.

`collar: lapel` with `front_opening: single_breasted` or `double_breasted` on a jacket (and the
`blazer`, `trench` and `peacoat` styles) builds a tailored front on the jacket's shell
(`src/garment_spec/outerwear.rs`, `tailor_fronts`); no document format changed. The proportions
are textbook tailoring (a roll line from the break point through a point the collar's stand
beyond the neck point, an 8–10 cm lapel, a 2 cm single-breasted and a 7 cm double-breasted
extension); nothing was taken from any program's code or data.

- **Fronts.** The shell is drafted open, then each front is cut over: from the hem it runs on past
  the centre line by the extension (`3.5 cm ×` the height scale on single-breasted notched fronts
  so the overlap stays lapped during initial assembly, `2.0 cm ×` on narrower single-breasted
  peaked fronts so the steeper roll line keeps the peak tip clear of the armhole and collar leaf,
  and `7.0 cm ×` double-breasted) to a straight `front-edge-*` up to the break point, the top
  button's height (just over the waist single-breasted, midway between bust and waist
  double-breasted, at least 15 cm × the height scale under the neck point and 22 cm × the
  height scale over the hem). Above it the front ends along the roll line (`roll-*`, from the
  break point toward a point 2.5 cm beyond the neck point on the shoulder line) to where the
  gorge meets it, 3 cm under that point, and along the gorge (`gorge-*`) to the neck point.
  Tailored side seams (`side-right`, `side-left`) use shoulder stiffness (`4×`).
- **Lapels** (`lapel-right`, `lapel-left`). Each is a piece of its own, drafted in the roll
  line's coordinates as the lapel is cut (`lapel-edge-*`, slightly convex, to its point,
  `lapel-top-*` to the outer notch corner, an unsewn `lapel-notch-*` ledge ~1.1–1.4 cm inward to
  `q_collar = gorge.lerp(q, 0.54)` for a crisp V-notch, `lapel-gorge-*` back to the roll line, and
  `lapel-roll-*`), then turned over the roll line onto the chest, where it starts: reflected across
  the roll line, so it lies as the lapel lies on a coat. It is sewn to its front along the roll
  line with no ease (`lapel-*-roll`, equal to 1e-8), and the seam carries a fold (`SeamFold`,
  330°, sewn at `HELD_STIFFER` = 8×). Over flat or pectoral chests, fold strength scales from
  reference cotton stiffness by `sqrt(0.00003 / bend_warp)` clamped to `[3.0, 8.0]` (`3.27` for
  wool, `8.0` for cotton); over contoured busts (`bust_projection > BUST_DART_PROJECTION`), notched
  and double-breasted fronts scale that base by `1.55×` clamped to `[4.0, 8.0]` (`5.06` for wool,
  `8.0` for cotton), while single-breasted peaked wool keeps full strength `8.0`. A notched lapel's
  point lies 4.5 cm (scaled) under the gorge along the roll line (`8.0 cm` wide) and its notch 4 cm
  in from it; a single-breasted peaked lapel keeps `7.4 cm` lateral width and `4.0 cm` gorge width
  while its point rises 0.5 cm past the gorge (`+0.01 m` extra width when double-breasted),
  starting more than 3 cm higher on the chest than the notched one. The first build cut the lapels
  on the fronts and folded them from flat by an internal line: the under front's lapel then started
  under the over front and could not turn out through it, and the over front's turned out to
  anywhere from 12° to 85° from the chest in 0.45 s.
- **Layers.** From the body out, each on the under front's wrap made larger all round (so each
  starts that far outside the one under it everywhere) and on a simulation layer above it: the
  under front (`bodice-front-left`, layer 0), its lapel (6 mm out, layer 1), the over front
  (`bodice-front-right`, the wearer's left, lapped as a man's coat, `LAYER_GAP` = 12 mm out,
  over twice the 3 mm contact radius, layer 2) and its lapel (24 mm out, layer 3). The under
  front's lapel cannot start outside the over front: its roll seam runs under the over front from
  its break point (on the wearer's left, under the overlap) up to where the two roll lines cross,
  so it starts between the two fronts, at least 4 mm from each as measured (6 mm nominally; the
  mesh's chords take the rest), as its foot lies under the over front on a coat.
- **Buttons.** 22 mm buttons are sewn below the break point every 10 cm (scaled), 2 rows
  single-breasted, 3 double-breasted, those that fit 8 cm over the hem: one column on the centre
  line (buttons on the under front, horizontal buttonholes in the over one), or two columns
  2.5 cm in from the over front's edge (on the wearer's right the under front's buttons through
  the over front's buttonholes, on the wearer's left the over front's buttons through
  buttonholes in the under front's extension). Double-breasted coats take 17 cm of torso ease
  (vs 14 cm single-breasted) to accommodate the 14 cm front overlap and belt; single-breasted
  notched coats widen `b.hip` to `(body.hip + 1.30 * ease) / 4` when `body.hip > body.bust` and
  mark front/back sleeve seams snug to avoid waist roll. Tailored coats default `render_thickness_mm`
  to `(thickness * 3000).clamp(1.8, 2.8) mm` with a `[232, 235, 240]` slate fallback appearance
  so lapelled fronts and folded collars read cleanly head-on. Each button/hole
  pair places a constrained 10 mm horizontal internal line (`button-bar-*`) on both fronts so
  triangulation puts exact mesh vertices at `centre ± (5 mm, 0)`, and fastens them with
  vertex-exact `fasten:<button>:<hole>:{a,b}*` tacks at those two endpoints (`3` pairs / `6` tacks
  / `3000 N/m` per button on notched and double-breasted coats; `2` pairs / `4` tacks / `2000 N/m`
  on narrower single-breasted peaked fronts, all unfastened together). Every compiled tack
  resolves to `terms.len() == 2 <= 4`, keeping CPU and GPU VBD (`gpu_vbd::four_terms`) bit-for-bit
  lossless with zero edge-projection drift and clean OGC pair exclusion across layers 0 and 2.
- **One-piece crescent tailored collar** (`collar-upper`). A single curved crescent panel (simulation
  `layer = 3`, meshed at `12 mm` target edge) is sewn with no ease (`collar-upper-attach`, equal to
  `1e-8` in the sewing audit) along the full gorge-and-neckline chain (`lapel-gorge-left` →
  `gorge-left` → 6 straightened `bodice-back` neckline segments → `gorge-right` →
  `lapel-gorge-right`), stepping back `notch_cut` along the free outer edge so each wing opens a
  visible V-notch above `lapel-notch-*`: single-breasted notched coats use `half_neck_angle = 30°`
  with a cosine-tapered stand (`2.6 -> 1.7 cm`), `4.5 -> 4.9 cm` fall, `notch_cut = 2.9 cm`, and
  `taper_per_m = 1.5`; single-breasted peaked coats use `26°`, `2.8 -> 2.4 cm` tapered stand,
  `4.5 cm` fall, `notch_cut = 3.2 cm`, and `taper_per_m = 1.4`; and double-breasted coats isolate
  their own `lapel_collar_double` helper (`26°`, uniform `2.8 cm` stand, `4.5 cm` fall,
  `notch_cut = 3.0 cm`, `taper_per_m = 1.4`). The stand-to-fall turn is driven by an internal 7-point
  curved `"roll-line"` (`LineFold` at 330°, inset `1.0 cm` from `end-a`/`end-b` to avoid sliver
  triangles across the crease, strength `(18.0 * 0.00018 / bend_warp).clamp(16.0, 90.0)`: `18.0`
  for wool and `90.0` for cotton) so opposing adjacent triangles share exact crease vertices and
  receive automatic OGC exclusion across the bend. `collar-upper` starts on an upright
  outward-flaring elliptical ring (radial clearance `COLLAR_CLEAR = 15 mm` from avatar and drafted
  torso/lapel/sleeve shells). On broad-necked avatars (e.g. adult male builds)
  the jacket block's neckline is widened from the avatar's neck half-width plus 1.5 cm (scaled),
  keeping the shoulder seam at least 5.5 cm wide so the collar and shoulders do not pinch the neck.
- **Welt pockets** (`pockets: welt`): `welt-right` and `welt-left`, 14 × 2.2 cm (scaled), cut in
  their front's frame 2 cm over the hip (at least 7 cm over the hem), 3 cm in from the side seam
  and 4 cm clear of the buttons and the over front's edge (a welt 6 mm from that edge held it,
  and the buttons by it, off the under front). Each starts 8 mm outside its front on its wrap made
  that much larger and a simulation layer above it, is stitched along its ends and bottom to an
  internal line on the front (`welt-*-stitch`, exactly as long), and is meshed near its own
  height (18 mm, one row of triangles with no interior vertices) with its top edge left open like
  a patch pocket (meshed at 7 mm with three top tacks, fine interior vertices fought OGC
  self-contact against the coarser front and rolled hip-length blazer fronts upward toward the
  chest).
- **Belt** (`belt: true`): 4.8 cm (scaled) wide and as long as the closed shell is round at its
  middle line (the back's and the fronts' half widths there, twice: the coat has no waist
  shaping, 107.5 cm on the 1.75 m mannequin) plus 2π × the 1.2 cm layer gap for the over front
  it rides on (115.0 cm). Its middle line is at the waist or, on a buttoned front, midway between
  the two rows of buttons round the waist where it clears both buttons by 1 cm (scaled): on the
  double-breasted trench coat 1.2 cm over the waist. Lying on the middle row's buttons, its edge
  pried a button's layers apart (a rim tack ended 10.3–11.5 mm open in three of ten exploratory
  runs; laid between the rows, 7.3–8.4 mm in five of five). It is cut in three pieces: the
  back's (`belt`, interfaced like a waistband), its middle at the centre back, and a half for each
  front (`belt-right`, `belt-left`; the compiler interfaces only the piece named `belt`, so these
  are the coat's cloth), each as long as the shell is round under it with its share of the ease.
  The halves are closed edge to edge at the centre front (`belt-closing`; the overlap and buckle
  are not modelled) and sewn to the back's piece at the sides (`belt-side-right`,
  `belt-side-left`), all three seams as stiff as the lapels' roll seams, on the layer above
  everything else. The pieces start on an upright elliptical ring round the coat at that height,
  grown from round the over front and the back until every point of the shell's wrapped pieces
  and of the avatar's torso near its height is inside it and every point of the sleeves, the
  cuffs and the rest of the avatar (the arms) outside it, each 15 mm from it (sampled every
  centimetre, so at least 8 mm as the test measures the meshes; the sleeves are sampled whether
  or not the avatar's vertices are given): the back's piece from the ring's back, the halves from
  its front, 1 cm apart at the centre. The shell starts far wider than its waist (its fronts'
  centre 0.38 m and its back's −0.31 m in z, the avatar 0.2 m deep there; the ring is about
  1.86 m round), and the pieces cover the ring's front and back, so the start's gaps are at the
  sides, where the ring runs outside the shell's open side seams; the belt's side seams close
  outside the coat's. Cut in one piece, its middle at the centre back, the belt left its ends
  some 42 cm apart at the front, and its closing pulled them in through the shell's side
  openings within 20–30 ms, before the side seams had closed (in 20–25 ms), whatever the ring's
  width or depth or the closing's stiffness (two or eight times a new seam's): the belt's front
  ended under the coat's fronts and pinched in its side seams, its closing 70–255 mm open. A ring
  that closed round a sleeve would trap the arm: where an arm leaves no room, the belt is left out
  with a note. Five belt loops tack the belt's middle line to the coat: to the back at the centre
  and 0.8 of the back's half width out on each side (`belt-loop-back`, `belt-loop-right`,
  `belt-loop-left`), and to each front 0.7 of its half width out from the centre line, well
  outside the 7 cm double-breasted overlap (`belt-loop-front-right` on `bodice-front-right`,
  `belt-loop-front-left` on `bodice-front-left`), each where the belt has gone as far from the
  centre back (or the centre front) as the shell has, its ease shared out evenly. Each loop adds
  a 10 mm vertical internal line (`belt-loop-*-bar`) on both pieces so its tack also resolves to
  exact mesh vertices (`terms.len() == 2 <= 4`).
- **2D board layout.** `into_template` arranges panels whose `layout_2d` is `None` into compact
  wrapped rows (`MAX_ROW_WIDTH = 1.90 m`, `COL_GAP = 0.08 m`, `ROW_GAP = 0.10 m`), preserving any
  explicit `layout_2d` already set, so 13–15 piece coats no longer stretch into a single 4.5 m
  ribbon on the 2D drafting board.
- `hem_band` is refused under a tailored front; patch and cargo pockets are drawn as on any
  jacket. A `blazer`, `trench` or `peacoat` whose spec asks for a zipped, closed or open front,
  another collar, raglan sleeves or a hem band is not tailored: it is the zipped coat a blazer
  was before (zipped and without a collar unless the spec says otherwise), with neither welt
  pockets nor a belt added. `belt: false` is accepted on any kind.

`tests/garment_spec_tailoring.rs` compiles (a) a trench coat (double-breasted, notched, belt,
welts), (b) a hip-length blazer (single-breasted, peaked, welts) and (c) a peacoat
(double-breasted) on the 1.75 m mannequin, the 1.61 m petite mannequin, `Man · medium`, and
`Woman · medium`. Each passes the sewing audit (no length mismatch on a seam not allowed to ease;
the lapels', the one-piece crescent collar's, the welts' and the belt's seams exact), has every
compiled `tack:` seam lossless on GPU (`terms.len() <= 4`), wraps its 2D pattern board into compact
rows (`<= 2.15 m` wide), and starts with no OGC intersection (`check_vbd_initialization`). On
8 December 2026 (`cargo test --release --locked --features desktop --test garment_spec_tailoring`),
all `11/11` CPU tests pass and all `6/6` opt-in 25-second `GpuVbd` (`f32`) cases (`gpu_vbd_25s`)
settle without OGC halts and survive `simulation.reset`:

| Observed 8 Dec 2026 run | Collar drop | V-notch (R, L) | Max seam gap | Strain (`p99` / peak / `over30`) | `collar-upper` | Lapel angles (R / L) | Comfort (`neck` / `peak p95`) |
|---|---|---|---|---|---|---|---|
| CPU `trench` · mannequin (1.21 s) | — | — | `1.0 mm` (`collar-upper-attach`), `7.0 mm` (tacks) | — | `6.8 %` | `8°` / `17°` | — |
| CPU `blazer` · `Man · medium` (3.0 s) | `28.8 mm` | `21.4, 23.5 mm` | `3.06 mm` (`side-right`) | `8.9 %` / `30.6 %` (`0.00 %`) | `17.0 %` | `37.1°` / `4.3°` | `2.69 / 2.69 kPa` |
| CPU `blazer` · `Woman · medium` (3.0 s) | `27.3 mm` | `15.1, 17.7 mm` | `3.03 mm` (`sleeve-left-underarm`) | `4.4 %` / `10.2 %` (`0.00 %`) | `10.2 %` | `20.1°` / `5.9°` | `1.59 / 1.82 kPa` |
| CPU `trench` · `Man · medium` (2.2 s) | `36.3 mm` | `41.6, 19.5 mm` | `2.76 mm` (`sleeve-left-front`) | `3.7 %` / `9.9 %` (`0.00 %`) | `9.1 %` | `20.7°` / `19.3°` | `3.75 / 3.75 kPa` |
| CPU `trench` · `Woman · medium` (2.2 s) | `32.0 mm` | `13.3, 24.7 mm` | `3.09 mm` (`sleeve-right-front`) | `3.8 %` / `12.0 %` (`0.00 %`) | `12.0 %` | `28.5°` / `0.2°` | `2.03 / 10.05 kPa` |
| GPU 25 s `blazer-notched` · `Man · medium` | `30.1 mm` | `21.1, 20.0 mm` | `3.13 mm` (`side-right`) | `7.1 %` / `29.8 %` (`0.00 %`) | `13.0 %` | — | `2.51 / 2.51 kPa` |
| GPU 25 s `blazer-peaked` · `Man · medium` | `35.8 mm` | `17.2, 30.7 mm` | `2.65 mm` (`sleeve-right-front`) | `7.8 %` / `28.8 %` (`0.00 %`) | `7.3 %` | — | `1.38 / 2.20 kPa` |
| GPU 25 s `trench` · `Man · medium` | `33.3 mm` | `29.5, 29.8 mm` | `2.69 mm` (`sleeve-left-front`) | `6.5 %` / `16.5 %` (`0.00 %`) | `11.5 %` | — | `4.33 / 4.33 kPa` |
| GPU 25 s `blazer-notched` · `Woman · medium` | `27.8 mm` | `17.0, 15.1 mm` | `3.01 mm` (`sleeve-left-underarm`) | `3.8 %` / `11.3 %` (`0.00 %`) | `11.3 %` | — | `1.67 / 1.67 kPa` |
| GPU 25 s `blazer-peaked` · `Woman · medium` | `28.5 mm` | `18.2, 17.4 mm` | `3.13 mm` (`sleeve-right-front`) | `6.0 %` / `16.5 %` (`0.00 %`) | `11.9 %` | — | `2.07 / 6.86 kPa` |
| GPU 25 s `trench` · `Woman · medium` | `25.7 mm` | `21.5, 27.6 mm` | `3.69 mm` (`sleeve-right-front`) | `5.7 %` / `21.4 %` (`0.00 %`) | `21.4 %` | — | `6.27 / 11.74 kPa` |

What is not built yet: the lapels' and collar's undersides (facings, an under collar) and
interfacing, a lapel's buttonhole, flap and breast pockets, a belt's buckle and overlap, belted
cuffs, storm flaps, epaulettes, vents, two-piece sleeves and women's right-over-left lapping. The
folds' angle and strength and button-bar tack counts are tuned on the CPU and GPU solvers, not
calibrated against real cloth.

## Seeded starts: neck bands, and the trench's fragility (12 December 2026)

A drape's outcome must not hang on differences far below the solver's error. The platforms'
maths libraries round `sin`, `cos` and `asin` differently in the last binary digit, which is
enough to move every piece's 3D start (`PanelWrap::bend`) and a tailored collar's outline, so
the same spec draped on Linux and on an Apple M1 gave a trench V-notch of 9.5 and 41.6 mm. The
tests now also drape from seeded starts fixed beforehand (seeds 1–8, uniform noise of at most
1e-9 m and 1e-6 m per coordinate).

- **Neck bands over set-in sleeves** (`collar: band_rib` or `stand`): the back piece runs 3 cm past
  each shoulder onto the fronts' neckline (`neck-join-right` / `-left`), so the band's joins
  (`collar-front-right-plus`, `collar-back-minus`) lie on the fronts and no band corner sits at
  the neck point, and every piece of the band starts 12 mm (`LAYER_GAP`) out from its host's
  surface. Cut to end at the shoulder seams and started in their host's surface, a band corner
  could be caught between the front's and the back's shoulder edges as they closed from 36–40 cm
  apart. Over the seventeen starts (`neck_bands_under_all_seeded_perturbations`, `#[ignore]`),
  the leather bomber, the nylon bomber and a stand-collar jacket go from 5, 2 and 4 starts with a
  seam over 10 mm after 0.5 s to 1, 0 and 1. Raglan necklines are built and drape as before.
- **Tailored coats are unchanged and the trench is still fragile:** unperturbed on Linux x86,
  Man's right V-notch mouth is 9.5 mm (10 asked); over 34 starts every check of its guard holds
  on 24 (`trench_guard_under_seeded_perturbations`, `#[ignore]`, prints the table). Interfacing
  the lapels and upper collar with the existing 10x stiffening settled them on all 34 starts but
  held more seams open and broke the blazer's guard, so it was not kept (`docs/handoff.md`).

## Underwear and swimwear

`kind: underwear` (or one of its words, see the style table above) builds boxer briefs, briefs,
a bralette or a bikini (`src/garment_spec/underwear.rs`), each compiled to named polygon pieces in
a `GarmentTemplate` v2 as the other kinds are; no document format changed. They are cut from
`stretch` unless `fabric` says otherwise, 6 % under the body's girths (a jersey to them, a woven
4 % over them), with no darts. The constructions adapt the part structure and proportions of
four MIT FreeSewing designs (see `THIRD_PARTY_NOTICES.md`); no FreeSewing code or file is
included.

- **Boxer briefs** (`bruce`): `back` (the seat and the backs of both legs in one), `front-right`
  and `front-left` (side fronts with the fronts of the legs), `gusset`, `waistband-front` and
  `waistband-back`. The waist line is low, as bruce's: 35 % of the way from the hip up to the
  waist, its girth the torso's own there. The legs end 9 cm below the crotch, 0.56 of the hip
  round with ease. The gusset (6.5 cm across at the front, 7.5 cm at the back, 10 cm long) is
  sewn to the front's crotch edge, to the back's (`crotch`) and along its sides to the side
  fronts' inner edges (`gusset-right`, `gusset-left`), which run on down the inner thigh as the
  inseams: bruce's inset seam. `pouch: flat` sews the two side fronts down a straight
  `centre-front` seam. `pouch: contoured` (the default) or `full` sets a `pouch` piece between
  them (`pouch-right`, `pouch-left`): its sides bow out by 1.8 cm (3 cm for `full`), widest 70 %
  of the way down, and the side fronts' edges are their mirror image across the chord, bowing
  the other way, so both seams are exactly as long and the two convex edges stand out in a dome
  over the groin, as a cup is made from gores. The waistband is interfaced, as a trousers' is:
  waistband elastic is much stiffer than the knit (see below).
- **Briefs** (`uma`, `umbra`): `front`, `gusset`, `back`, from a waist line 45 % of the way up
  from the hip. The side seams are short; `leg_cut` sets how high the leg openings rise at the
  side as a bodysuit's do (`classic` at the hip, `high` halfway to the waist line, `low` a third
  of the way down to the crotch), and the openings curve down to the gusset, scooped along the
  crease of the leg in front and fuller over the seat behind. The gusset's sides are part of the
  leg openings. `pouch: contoured` or `full` (umbra's bulge) splits the front into a pouch and
  two side fronts as on boxer briefs.
- **Bralette** (`bee`): `cup-right` and `cup-left` on `band-front` (an underbust band 7.5 cm under
  the bust, 3.5 cm deep), `band-back`, and `strap-right` and `strap-left`. Each cup's base sags
  2 cm under the straight band edge it is sewn to, its chord as much narrower than the band's half
  as it takes for the curve to be as long (the band's half is then set to the curve's flattened
  length, so the seam is exact); the neckline rises steeply from the band and runs across to a
  2.2 cm strap cut on at the apex, 9 cm over the bust point. The strap is sewn at the shoulder
  (`shoulder-right`, `shoulder-left`, weight-bearing) to a back strap, which is sewn to the back
  band (`strap-right-back`). bee ties its triangles with cords; this one is sewn.
- **Bikini**: the bralette and the briefs in one template.

Every piece starts bent half round the body on an elliptical cylinder about the centre line, as
a jacket's shell does: the bottoms' front and back about the pelvis (the sides 2.5 cm beside
the widest of thighs and hips, the hands left out), the bralette's about the ribcage (the sides
beside the shoulder joints). Each half is deepened until a quarter of it is 2 cm longer than its
pieces reach from the centre line and every point of them is 2 cm clear of the avatar's
vertices; in front of the groin the vertices count 2.5 cm further forward (`GROIN_BULGE`), so the
bottoms also start clear of a male body's bulge, which neither avatar models. Neighbouring pieces
in one wrap start 4 mm apart; a pouch's side fronts start apart by twice its bow.

Underwear hangs from nothing but its waist, which made the bottoms' drafting a question of where
the waist comes to rest. On the CPU (release `spec-bench`), every seam closes within a tenth of a
simulated second while the garment falls; then the closed waist settles where friction holds it.

- Started at its waist line, boxer briefs (then mid-rise, a waistband cut from the knit) landed
  5–9 cm lower, on the hip's widest girth, the waist strained 35 %. Briefs fell 5–6 cm. Both
  bottoms now start 8 cm (on a 1.75 m body) above the line they are drafted for (`START_LIFT`);
  15 cm made boxer briefs fall faster and further.
- A longer way under the crotch (20 cm instead of 15) did not raise them: the whole garment
  fell, the gusset 8–13 cm under the crotch. The bottoms take 17.5 cm (2.5 cm of the front, 10
  of the gusset, 5 of the back).
- With the band cut from the knit, traced every 0.05 s, the closed waist slid steadily down at
  about 17 cm/s, over the hip's widest girth and on toward the crotch: the knit's hoop tension is
  too small for friction to hold even this light a garment. Cut 12 % under the body it slid all
  the same; at bruce's low rise, 6 % under the body (88 % of the hip's girth), it reached the
  crotch. Interfaced (ten times stiffer), the band stops where the body's girth is its length,
  within 3 cm of the line it was drafted for.
- The bralette's first neckline curved from the band straight in to the strap and covered the
  bust only 1 cm above its point 3 cm toward the middle (the check wants 5 cm); rising steeply
  first and with the apex 9 cm over the point instead of 7, it covers 6.5 cm.

### Underwear on the CPU (29 November 2026)

`spec-bench` without `--gpu` (CPU VBD, release build, two Rayon threads, at most 8 simulated
seconds, 1.75 m mannequin):

| Spec | Pieces | Seams closed | Widest gap, mm | At rest, s | Inside body | Wall, s | Check |
|---|---|---|---|---|---|---|---|
| boxer-briefs-pouch | 7 | 16/16 | 2.9 | 2.25 | 0 | 63.8 | ok |
| bikini-set | 9 | 12/12 | 1.7 | 2.75 | 0 | 48.7 | ok |

The boxer briefs' only strain spots are three single-triangle small spots where the gusset,
inseam and crotch seams meet (42.9 % beside the front left's gusset side, 36.6 % at the front
right's inseam, 35.1 % at the back's crotch), each under 1 % of its piece and under twice the
stretch knit's 25 % limit; their waistband rests at 0.96–1.02 m, within 3 cm of the line it was
drafted for (0.99 m). The bikini's only one is 25.6 % at the briefs' front by the left leg
opening; the cups cover the bust 6.5 cm over its points, and the briefs' waist rests at 0.96 m,
4.6 cm under its line and above the hip's widest girth.

`tests/garment_spec_underwear.rs` builds boxer briefs (flat, contoured, full), briefs (classic,
high with a pouch, low), the bralette, the bikini and both bench specs on the 1.75 m mannequin
and on the mannequin reshaped to 161 cm: each compiles, its sewing audit is valid with every seam
exactly as long on both sides and none eased, and it starts clear of the avatar, and of the
avatar given a 2.5 cm groin bulge. It checks the pieces and seams against bruce, uma and bee, that
a full pouch has more cloth than a contoured one and a contoured one more than a flat front, and
that a higher leg cut has a shorter side seam.

**A falsifiable pouch.** The same test file gives a copy of the mannequin a smooth 2.6 cm dome
over the front of the groin (a raised cosine 8 cm across and up, centred 6 cm over the crotch,
front-facing vertices only, `avatar_maker` untouched), builds boxer briefs with `pouch: flat` and
`pouch: contoured` for that body and drapes both on the CPU until they rest (at most 4 simulated
seconds). Both close every seam to 6 mm or less with no cloth inside the body; the largest
membrane strain (the larger fibre stretch) is measured over the dome where it stands at least
5 mm proud of the body. With `pouch: flat` it is 7.1 % (mean 2.8 %), at rest after 1.25 s, widest
seam gap 2.9 mm; with `pouch: contoured` 2.5 % (mean 0.4 %), at rest after 2.5 s, 2.8 mm; both
pass the check. The test asserts that the contoured pouch's peak is at least a point lower: were
the pouch only a style line, the two would strain alike. The dome's rim reaches the crotch, where
one triangle at the corner of the pouch, gusset and side-front seams strained 18 % while the dome
above it strained under 1 %; the measure leaves that seam corner out.

Not yet measured: the GPU bench, the petite avatar on the bench, leg bands (the legs are cut
straight and left unfinished), a real elastic's stiffness (the band is the interfaced
waistband's ten times the knit), and how the strain compares with a real Lycra garment's.

## End to end: the red gown

The red gown's photo (an AI-made reference: cowl neck, spaghetti straps, a ruched waist, a high
slit over the left leg, floor length, red satin) was attached to "Haz este vestido" in a
development window whose Assistant talked to a scripted stand-in for the Messages API. The script
is what a model does with this tool: one `garment_spec` call with the spec read off the photo
(floor length, cowl, spaghetti straps, ruched bodice, a 70 cm slit over the left leg, back zip,
satin, its red), one `simulate` because the check said the cloth was still moving, one
`screenshot`, and a closing message.

| | Before (real model, draft and sculpt) | garment_spec (scripted stand-in) |
|---|---|---|
| Requests | 129 | 4 |
| Input tokens | 4.58 M (10 % cached) | about 42 k, estimated (characters / 4, images w·h / 750) |
| Output tokens | about 72 k | a few hundred |
| Model time | 18 min | none (scripted); the window's own time was about 65 s |
| Cowl, ruching, slit, fit | missing | built: a cowl falling in one fold, gathers at the sides, the slit, a fitted bodice |

The stand-in's tokens are estimates from the requests FashionCraft sent, not a provider's bill.
The development build simulates several times slower than a release build, so after its two 30 s
waits the cloth was still settling (13 cm/s on average); headless in release the same gown comes
to rest after 15.8 simulated seconds. The window's check, which also measures pressure on the
body, still listed tight spots at the bust and the waist (4–8 kPa) and the skirt's waist stretched
12–15 % by the floor-length skirt: the corrections a model would make next.

### With a real model

The same photo and request ("Make this dress for her.", then "Keep going — do what you think is
best.") on Claude Code, in the photo-to-dress demo with the library's first avatar (161 cm):
43 tool calls against 129, 8.4 min of model time against 18, 1.05 M input tokens against 4.58 M
(33 % cached against 10 %), about $6.4 against $34.6. The model's first call was garment_spec
with a spec close to the photo (floor length, cowl, spaghetti straps, ruched bodice, a 70 cm
slit on the left, satin, red). That run found three faults, fixed since: the slit's field was
misnamed once (`side`); a cowl's depth also lowered the back past this body's waist; and the
spaghetti straps, sewn from too far out, closed beside the arms so the dress slid down (the model
switched to wide straps). Still wrong at its end: the cowl stands up the neck instead of falling
in folds, the waist seam sits under the bust, and in the window the cloth never quite settled.
A request in words alone (a midi A-line dress, V neck, short sleeves) was one garment_spec call
and 27 calls in all, $3.0; the model then raised the armholes 4 cm and eased the waist darts on
that shorter body.

A second run, after those faults and the waist were fixed (and with the editor's friction in the
window, which the demo's first project lacked), took 43 tool calls again but 7.0 min of model
time, 0.95 M input tokens (48 % cached) and about $4.6. Its first spec failed once more on the
slit's field (`side`, with `seam: front`), which is now read or explained. The waist seam sat at
the measured waist and the straps stayed on the shoulders after every build, and the cowl fell
in a fold instead of standing up; but the top edge of every strappy bodice sat low over the
avatar's bust and the side seams stood out under the arms, so after six rebuilds and a dozen
point moves the model left the cowl out. Both came from the strappy block (the side seam started
at a sleeveless armhole's depth, under the bust), fixed since, and the check now finds both.

## Sources and provenance

Clean room: no commercial garment software, nor its files, formats or manuals, was used. The open projects
below were read for ideas; no code or data was copied from any of them.

| Project | Licence | What was taken |
|---|---|---|
| [GarmentCode](https://github.com/maria-korosteleva/GarmentCode) (ETH Zürich) | MIT | Ideas only: describing a garment as a few design parameters over parametric components (neckline types, skirt types, slits by height, tiers). Its own parameter names and values were not copied. Its dataset (GarmentCodeData) states no licence: not used. |
| [ChatGarment](https://github.com/biansy000/ChatGarment) | Apache-2.0 (code); weights and data state none | Ideas only: a vision-language model fills a structured garment description that a program then builds and simulates. |
| [FreeSewing](https://github.com/freesewing/freesewing) | MIT | For the dresses: nothing; its blocks (Bella for darts, Diana for a draped neck) were read about but their drafting code was not read. For underwear (`underwear.rs`): the part structure and proportions of `bruce` (boxer briefs: pouch, insets, gusset), `uma` and `umbra` (briefs with a gusset; umbra's bulge) and `bee` (a bikini top's cups), read in their MIT source and re-expressed; no code, SVG or pattern file copied. |

The drafting itself (blocks with ease, darts from the bust–waist difference, slash and spread for
a cowl, ease-gathered seams for ruching) is textbook pattern making.

## SDF shell arrangement, implicit seam ramp, and comfort checks

Compiled garments and `add_detail` overlays use pure-CPU SDF shell placement (`src/garment/sdf_arrange.rs`)
followed by unified 9-zone contact-pressure checks in `check_garment` (`src/agent_check.rs`,
`src/body_comfort.rs`):

- **Collider-aware `Lay::Up` neck frustum:** lays stand and rib collars along an elliptical
  frustum clear of the avatar neck/trapezius and bodice neckline (`chain_top`) in both flat and
  draped states.
- **Bounded `Lay::Over` host projection:** projects added panels (`patch_pocket`, overlays) onto
  remeshed host triangles using `(u, v)` coordinates with bounded smooth affine extrapolation and
  smoothed outward host normals, removing out-of-range teleport fallbacks.
- **3D-only OGC separation (`separate_for_ogc`):** when a 2D edit or placement creates an initial
  collision, separates only the 3D starting positions of the edited piece and its directly sewn
  child bands/cuffs, never altering 2D material rest geometry.
- **Implicit seam stiffness ramp:** `open_seam_mask` skips pre-layered tailored lapel coats
  (`lapel-*-roll`, which settle at `1.00×` from `t = 0`), excludes vertex tacks (`tack:*`) and rolled
  fold seams (`*-roll`), and ramps only non-excluded open seams wider than 5 cm across three stages
  (`0.25 -> 0.60 -> 1.00`, restored to `1.00` before rest evaluation) without post-Newton position
  projections. `VbdSolver::set_garment` synchronizes internal stitch stiffnesses alongside
  `self.garment.seams` across ramp transitions.
- **9-zone `BodyComfort` in `check_garment`:** `evaluate_static` runs inside `check_garment` when
  an avatar and simulated state are present, returning per-zone metrics in `report["comfort"]` and
  flagging hotspots over `1.05×` their zone threshold (`SHOW_RATIO`) in `problems`.
