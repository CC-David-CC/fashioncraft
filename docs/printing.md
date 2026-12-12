# Printing patterns at 1:1

File › Snapshot › 2D patterns at 1:1 saves the pieces at their actual size as a PDF (or as one
SVG sheet). The PDF is made so a print comes out right the first time, at home or at a print
shop.

## Papers

| Paper | Pages |
|---|---|
| A4, Letter, A3 | The pattern tiled over framed pages to trim and tape together |
| A0, 36 × 48 in | Framed pages a print shop prints, usually one or a few |
| Plotter roll, 24, 36 or 42 in | Strips as wide as the roll and as long as the pattern |
| One sheet | One page as large as the pattern, for a plotter |
| Projector | One page as large as the pattern, light lines on black, to project on the cutting table |

## What is on the pages

- **A page of instructions first** (optional): print at 100 %, measure the test square, how the
  pages fit, what each line is, and a map of the pages with their names (A1 at the top left,
  rows A, B, … down, columns 1, 2, … across). Pages with nothing on them are left out of the
  file and shown dotted on the map.
- **A 50 mm test square on every page**, with a 1 inch square inside, in the corner where it
  covers the least of the pattern. If it does not measure 50 mm, the page was not printed at
  100 %.
- **A grey frame and a name** on every tiled page, and **a triangle at the middle of every side
  that meets another page**, named after that page. Trim along the frames, butt the pages so the
  triangles with the same names make diamonds, and tape them.
- The lines: the sewing line solid black, the cutting line (with the seam allowance) dashed red,
  notches red, internal lines (including self-sewn internal darts such as diamond darts, which
  are never printed as cutouts) dashed grey, dart apex drill holes (backed off 15 mm into the
  dart intake, clamped to 40 % of dart depth on short darts) as 3 mm grey circles with
  crosshairs, and the 100 mm calibration ruler.
- Piece labels omit `"on the fold"` once a half piece is unfolded (`Command::Unfold` clears
  `cutting.fold_edge`), and ignore any stale fold boundary that no longer matches a straight
  outline edge.
- **Graded sizes:** when the garment is graded, the 1:1 PDF and SVG print each piece in its size
  group's active size (or its base size when no active size is set, or the explicit
  `PrintOptions::size` override), and every piece label (plus the cover page subtitle) names its
  size (e.g. `Size L` / `Talla L`, or `Size M (base)` / `Talla M (base)` for the base size).
  Ungraded garments keep their plain labels without a size tag.
- The PDF asks readers not to scale it (`/PrintScaling /None` in its viewer preferences), so a
  reader does not shrink the pages to its printable area by default. Choosing "Fit to page"
  still would: the instructions say not to.

## Checking the printer

Most printers print true at 100 %. One that is a little off can be corrected: in the print
window, **Check the printer › Save the check page**, print it at 100 % on the paper the pattern
will be printed on, measure its 100 mm square across and down, and type both. The pattern, its
test squares and its rulers are then scaled by 100 / measured on that paper, and the page of
instructions says so. The correction is kept per paper in the preferences; a measurement off by
more than 10 % is refused, because such a print is not at 100 %.

The words on the print follow the interface language (English or Spanish).

## Limits

- Prints one size per group per file (the active size, or the requested `PrintOptions::size`),
  not a multi-size nested print sheet.
- The PDF uses built-in Latin Helvetica fonts, so the Simplified Chinese interface prints in
  English and non-WinAnsi characters are replaced with `?`.
- The single-sheet SVG (`export::print_pattern_svg`) has no page tiling, printer correction or
  Spanish localization.

Code: `src/garment/print_pdf.rs`; tests: `tests/print_pdf.rs`.
