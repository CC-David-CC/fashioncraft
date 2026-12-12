//! The 1:1 print of the pattern as a PDF: the layout of the print SVG (sewing outlines,
//! cutting contours, notches, internal lines, labels and the 100 mm calibration ruler) on
//! one sheet, tiled over cut sheets of a paper size, down a plotter roll, or on a dark page
//! for a projector.
//!
//! What makes a home print come out right:
//! - a cover page first: how to print, a test square with a ruler, what each line means, and
//!   a map of how the pages fit together;
//! - a 50 mm test square (with a 1 inch one inside) on every page, in the corner of the page
//!   where it covers the least of the pattern;
//! - on tiled pages, a grey frame to trim along and a triangle at the middle of every side
//!   that meets another page, named after that page, so two butted pages make a diamond;
//! - an optional correction for a printer that is a little off: the measured size of the
//!   100 mm square of [`printer_check_pdf`] scales everything so it prints true;
//! - `/PrintScaling /None` in the viewer preferences, so a PDF reader does not shrink the
//!   pages to its printable area by default.
//!
//! Vector paths in millimetres; text in Helvetica, which every PDF reader has.
use super::{
    GarmentTemplate,
    export::{GAP_MM, LABEL_MM, MARGIN_MM, PrintLayout, print_layout},
};
use glam::DVec2;
use std::fmt::Write as _;

/// What the pattern is printed on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Paper {
    #[default]
    A4,
    Letter,
    A3,
    /// A0 cut sheet, from a print shop.
    A0,
    /// 36 × 48 inch cut sheet (Arch E), from a print shop.
    Arch36x48,
    /// Plotter rolls of these widths: strips as long as the pattern.
    Roll24,
    Roll36,
    Roll42,
    /// One page as large as the whole pattern sheet, for a plotter.
    Sheet,
    /// One page as large as the pattern, light lines on black, to project onto the cutting
    /// table.
    Projector,
}

impl Paper {
    pub const ALL: [Self; 10] = [
        Self::A4,
        Self::Letter,
        Self::A3,
        Self::A0,
        Self::Arch36x48,
        Self::Roll24,
        Self::Roll36,
        Self::Roll42,
        Self::Sheet,
        Self::Projector,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::Letter => "Letter",
            Self::A3 => "A3",
            Self::A0 => "A0 (print shop)",
            Self::Arch36x48 => "36 × 48 in (print shop)",
            Self::Roll24 => "Plotter roll, 24 in",
            Self::Roll36 => "Plotter roll, 36 in",
            Self::Roll42 => "Plotter roll, 42 in",
            Self::Sheet => "One sheet",
            Self::Projector => "Projector",
        }
    }
    /// A stable name, to remember a printer correction per paper.
    pub fn key(self) -> &'static str {
        match self {
            Self::A4 => "a4",
            Self::Letter => "letter",
            Self::A3 => "a3",
            Self::A0 => "a0",
            Self::Arch36x48 => "36x48",
            Self::Roll24 => "roll24",
            Self::Roll36 => "roll36",
            Self::Roll42 => "roll42",
            Self::Sheet => "sheet",
            Self::Projector => "projector",
        }
    }
    /// Portrait width and height of a cut sheet, mm; none for rolls, one sheet and the
    /// projector.
    pub fn size_mm(self) -> Option<DVec2> {
        match self {
            Self::A4 => Some(DVec2::new(210., 297.)),
            Self::Letter => Some(DVec2::new(215.9, 279.4)),
            Self::A3 => Some(DVec2::new(297., 420.)),
            Self::A0 => Some(DVec2::new(841., 1189.)),
            Self::Arch36x48 => Some(DVec2::new(914.4, 1219.2)),
            _ => None,
        }
    }
    /// Width of a plotter roll, mm.
    pub fn roll_width_mm(self) -> Option<f64> {
        match self {
            Self::Roll24 => Some(609.6),
            Self::Roll36 => Some(914.4),
            Self::Roll42 => Some(1066.8),
            _ => None,
        }
    }
    /// Pages framed to trim along, named, and matched to their neighbours.
    pub fn framed(self) -> bool {
        self.size_mm().is_some() || self.roll_width_mm().is_some()
    }
    /// Printed at a print shop or on a plotter rather than at home.
    fn large(self) -> bool {
        matches!(self, Self::A0 | Self::Arch36x48 | Self::Sheet) || self.roll_width_mm().is_some()
    }
}

/// The language of the words on the print.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintLanguage {
    #[default]
    English,
    Spanish,
}

/// How to print the pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintOptions {
    pub paper: Paper,
    /// A first page with how to print, the test square, the line legend and the page map
    /// (not for the projector).
    pub cover: bool,
    /// What the 100 mm square of the printer check page measured on paper, mm, across and
    /// down. The print is scaled by 100 / measured so it comes out at its true size.
    pub measured_check_mm: [f64; 2],
    pub language: PrintLanguage,
    /// Size to print (size id or name in `template.grading`, or a label on an ungraded
    /// template). When `None`, prints each group's active size (or its base size when no
    /// active size is set).
    pub size: Option<String>,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            cover: true,
            measured_check_mm: [CHECK_SQUARE_MM; 2],
            language: PrintLanguage::English,
            size: None,
        }
    }
}

impl PrintOptions {
    /// The defaults on `paper`.
    pub fn on(paper: Paper) -> Self {
        Self {
            paper,
            ..Default::default()
        }
    }
    /// The scale that corrects the printer, across and down.
    pub fn correction(&self) -> Result<DVec2, String> {
        let [x, y] = self.measured_check_mm;
        let fine = |v: f64| v.is_finite() && (CHECK_MIN_MM..=CHECK_MAX_MM).contains(&v);
        if !fine(x) || !fine(y) {
            return Err(format!(
                "The printer check square must measure between {CHECK_MIN_MM:.0} and \
                 {CHECK_MAX_MM:.0} mm; a print further off is not at 100 %"
            ));
        }
        Ok(DVec2::new(CHECK_SQUARE_MM / x, CHECK_SQUARE_MM / y))
    }
}

/// Blank border of a framed page, mm: most printers cannot print to the edge.
pub const PAGE_MARGIN_MM: f64 = 10.;
/// Side of the test square on every page, mm.
pub const TEST_SQUARE_MM: f64 = 50.;
/// Side of the square on the printer check page, mm.
pub const CHECK_SQUARE_MM: f64 = 100.;
/// The printer corrections taken: a print further off is not at 100 %.
pub const CHECK_MIN_MM: f64 = 90.;
pub const CHECK_MAX_MM: f64 = 110.;
const INCH_MM: f64 = 25.4;
const PT: f64 = 72. / 25.4;
/// Inset of the test square from a page's frame or edge, mm.
const SQUARE_INSET_MM: f64 = 4.;
/// The cover page and the printer check page, when the paper has no cut size.
const DESK_PAPER_MM: DVec2 = DVec2::new(210., 297.);

/// `en` in `language`.
fn tr(language: PrintLanguage, en: &'static str) -> &'static str {
    if language == PrintLanguage::English {
        return en;
    }
    match en {
        "Pattern at actual size (1:1)" => "Patrón a tamaño real (1:1)",
        "Print at 100 % (actual size). Never choose “Fit to page” or “Shrink”: they make the pattern smaller." => {
            "Imprime al 100 % (tamaño real). Nunca elijas «Ajustar a la página» ni «Reducir»: achican el patrón."
        }
        "Print this page first, on its own, at 100 % (“Actual size”). Turn borderless printing off: it enlarges the page." => {
            "Imprime primero esta página sola, al 100 % («Tamaño real»). Desactiva la impresión sin bordes: agranda la página."
        }
        "Ask the print shop or the plotter for 100 % (actual size), with no fitting. Check the test square on the print before cutting." => {
            "Pide a la copistería o al plóter el 100 % (tamaño real), sin ajustar. Comprueba el cuadro de prueba en la copia antes de cortar."
        }
        "Measure the test square below with a ruler: it must be 50 mm (the small one, 1 inch). If it is not, check the scale and print again. If it is still a little off at 100 %, your printer is: in FashionCraft, open File › Snapshot › 2D patterns at 1:1 › Check the printer, measure its page, then save the pattern again." => {
            "Mide con una regla el cuadro de prueba de abajo: debe medir 50 mm (el pequeño, 1 pulgada). Si no, revisa la escala e imprime otra vez. Si al 100 % sigue un poco desviado, lo está tu impresora: en FashionCraft abre Archivo › Captura › Patrones 2D a escala 1:1 › Comprobar la impresora, mide su página y vuelve a guardar el patrón."
        }
        "Print the pattern pages at 100 %. Every page has its own test square: check a few." => {
            "Imprime las páginas del patrón al 100 %. Cada página tiene su cuadro de prueba: comprueba algunos."
        }
        "Trim each page along its grey frame where it meets another page. Lay the pages out as in the map below and butt the frames together so the triangles with the same names make diamonds. Tape them." => {
            "Recorta cada página por su marco gris donde toca a otra. Colócalas como en el mapa de abajo y junta los marcos de modo que los triángulos con el mismo nombre formen rombos. Pégalas con cinta."
        }
        "Cut along the dashed red line: it includes the seam allowance. The solid black line is where you sew." => {
            "Corta por la línea roja discontinua: incluye el margen de costura. La línea negra continua es por donde se cose."
        }
        "100 mm calibration ruler — print at actual size (100%)" => {
            "Regla de 100 mm — imprime a tamaño real (100 %)"
        }
        "Test square" => "Cuadro de prueba",
        "Lines" => "Líneas",
        "Sewing line" => "Línea de costura",
        "Cutting line (with seam allowance)" => "Línea de corte (con margen)",
        "Notch" => "Piquete",
        "Internal line" => "Línea interna",
        "Grain line" => "Línea de hilo",
        "How the pages fit together" => "Cómo se juntan las páginas",
        "page" => "página",
        "of" => "de",
        "pattern page" => "página de patrón",
        "pattern pages" => "páginas de patrón",
        "row" => "fila",
        "rows" => "filas",
        "column" => "columna",
        "columns" => "columnas",
        "in" => "en",
        "print at 100 %: the test square measures 50 mm" => {
            "imprime al 100 %: el cuadro de prueba mide 50 mm"
        }
        "Corrected for your printer: across" => "Corregido para tu impresora: a lo ancho",
        "down" => "a lo alto",
        "Projector: zoom until the test square measures 50 mm on the table" => {
            "Proyector: ajusta el zoom hasta que el cuadro de prueba mida 50 mm sobre la mesa"
        }
        "Printer check" => "Comprobar la impresora",
        "Print this page at 100 % (“Actual size”) on the paper you will print the pattern on, with borderless printing off." => {
            "Imprime esta página al 100 % («Tamaño real») en el papel donde imprimirás el patrón, sin impresión sin bordes."
        }
        "Measure the square across and down, in millimetres, as exactly as you can." => {
            "Mide el cuadro a lo ancho y a lo alto, en milímetros, con la mayor precisión posible."
        }
        "Type both numbers in FashionCraft (File › Snapshot › 2D patterns at 1:1 › Check the printer). The pattern is then scaled so it prints at its true size on this printer and paper." => {
            "Escribe las dos medidas en FashionCraft (Archivo › Captura › Patrones 2D a escala 1:1 › Comprobar la impresora). El patrón se escala para que salga a su tamaño real en esta impresora y este papel."
        }
        "Across" => "A lo ancho",
        "Down" => "A lo alto",
        "Made with FashionCraft" => "Hecho con FashionCraft",
        "Cut" => "Cortar",
        "Size" => "Talla",
        "mirrored" => "en espejo",
        "on the fold" => "al doblez",
        _ => en,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    Sewing,
    Cutting,
    Notch,
    Internal,
    Drill,
    Grain,
    Ruler,
}

enum Mark {
    Line {
        points: Vec<DVec2>,
        closed: bool,
        style: Style,
    },
    Text {
        at: DVec2,
        size: f64,
        text: String,
    },
}

/// What the cutting list says of a piece, after its name: how many as drawn and mirrored,
/// the fold boundary and the category. Empty for a piece cut once as drawn with no more data,
/// so such prints are as before.
fn cutting_label(panel: &crate::garment::template::Panel, language: PrintLanguage) -> String {
    let c = &panel.cutting;
    let fold_edge = panel.fold_line().and(c.fold_edge.as_deref());
    if c.right == 1 && c.left == 0 && fold_edge.is_none() && c.category.is_empty() {
        return String::new();
    }
    let mut text = format!(" · {} {}", tr(language, "Cut"), c.right);
    if c.left > 0 {
        text.push_str(&format!(" + {} {}", c.left, tr(language, "mirrored")));
    }
    if let Some(edge) = fold_edge {
        text.push_str(&format!(" · {} ({edge})", tr(language, "on the fold")));
    }
    if !c.category.is_empty() {
        text.push_str(&format!(" · {}", c.category));
    }
    text
}

/// The piece's size tag after its dimensions, empty when ungraded and no size was requested.
fn size_label(size: Option<&str>, language: PrintLanguage) -> String {
    match size {
        Some(s) if !s.is_empty() => format!(" · {} {s}", tr(language, "Size")),
        _ => String::new(),
    }
}

/// Everything on the sheet, in sheet millimetres (y downward), as the print SVG draws it.
fn marks(
    template: &GarmentTemplate,
    layout: &PrintLayout,
    panel_sizes: &[Option<String>],
    language: PrintLanguage,
) -> Result<Vec<Mark>, String> {
    let mut out = vec![];
    let mut y = MARGIN_MM;
    for ((panel, (min, size)), panel_size) in template
        .panels
        .iter()
        .zip(&layout.pieces)
        .zip(panel_sizes.iter().chain(std::iter::repeat(&None)))
    {
        out.push(Mark::Text {
            at: DVec2::new(MARGIN_MM, y + 5.),
            size: 5.,
            text: format!(
                "{} — {} ({:.1} × {:.1} mm){}{}",
                panel.id,
                panel.name,
                size.x,
                size.y,
                size_label(panel_size.as_deref(), language),
                cutting_label(panel, language)
            ),
        });
        y += LABEL_MM;
        let offset = DVec2::new(MARGIN_MM - min.x, y - min.y);
        let at = |p: DVec2| p * 1000. + offset;
        let line = |points: Vec<DVec2>, closed, style| Mark::Line {
            points,
            closed,
            style,
        };
        let outline_m = if let Some(polygon) = &panel.polygon {
            let mut outer = vec![];
            for i in 0..polygon.edges.len() {
                for (j, p) in polygon.edge_points(i)?.iter().enumerate() {
                    if i > 0 && j == 0 {
                        continue;
                    }
                    outer.push(at(*p));
                }
            }
            out.push(line(outer, true, Style::Sewing));
            let dart_holes: Vec<bool> = polygon
                .holes
                .iter()
                .map(|hole| super::markings::is_dart_hole(template, &panel.id, hole))
                .collect();
            for (hole, &is_dart) in polygon.holes.iter().zip(&dart_holes) {
                let style = if is_dart {
                    Style::Internal
                } else {
                    Style::Sewing
                };
                out.push(line(
                    hole.points.iter().map(|p| at(*p)).collect(),
                    true,
                    style,
                ));
            }
            if let Some(contour) = polygon.cutting_contour()? {
                let hole_rings = contour
                    .holes
                    .iter()
                    .zip(&dart_holes)
                    .filter(|(_, is_dart)| !**is_dart)
                    .map(|(ring, _)| ring);
                for ring in std::iter::once(&contour.outer).chain(hole_rings) {
                    out.push(line(
                        ring.iter().map(|p| at(*p)).collect(),
                        true,
                        Style::Cutting,
                    ));
                }
            }
            for (edge, notches) in &polygon.notches {
                for notch in notches {
                    let marker = polygon.notch_marker(edge, notch)?;
                    out.push(line(
                        marker.iter().map(|p| at(*p)).collect(),
                        false,
                        Style::Notch,
                    ));
                }
            }
            for l in &polygon.lines {
                out.push(line(
                    l.samples()?.iter().map(|p| at(*p)).collect(),
                    false,
                    Style::Internal,
                ));
            }
            for drill in super::markings::panel_dart_drill_points(template, panel) {
                let center = at(drill);
                let circle: Vec<DVec2> = (0..16)
                    .map(|k| {
                        let a = (k as f64 / 16.) * std::f64::consts::TAU;
                        center + DVec2::new(a.cos(), a.sin()) * 1.5
                    })
                    .collect();
                out.push(line(circle, true, Style::Drill));
                out.push(line(
                    vec![center - DVec2::new(2., 0.), center + DVec2::new(2., 0.)],
                    false,
                    Style::Drill,
                ));
                out.push(line(
                    vec![center - DVec2::new(0., 2.), center + DVec2::new(0., 2.)],
                    false,
                    Style::Drill,
                ));
            }
            polygon.outer_points()?
        } else {
            let (w, h) = (size.x, size.y);
            let corners = [(0., 0.), (w, 0.), (w, h), (0., h)];
            out.push(line(
                corners
                    .iter()
                    .map(|(x, y)| DVec2::new(*x, *y) + offset)
                    .collect(),
                true,
                Style::Sewing,
            ));
            vec![
                DVec2::ZERO,
                DVec2::new(panel.pattern.width, 0.),
                DVec2::new(panel.pattern.width, panel.pattern.height),
                DVec2::new(0., panel.pattern.height),
            ]
        };
        if outline_m.len() >= 3 && panel.grain_degrees.is_finite() {
            let [ga, gb] = super::markings::grain_line(&outline_m, panel.grain_degrees);
            let (a, b) = (at(ga), at(gb));
            let len = a.distance(b);
            if a.is_finite() && b.is_finite() && len > 1e-6 {
                let dir = (b - a) / len;
                let barb = (len * 0.12).clamp(2.5, 5.0).min(len * 0.4);
                let rot = |v: DVec2, deg: f64| {
                    let (s, c) = deg.to_radians().sin_cos();
                    DVec2::new(c * v.x - s * v.y, s * v.x + c * v.y)
                };
                let head = |tip: DVec2, back: DVec2| {
                    vec![
                        tip + rot(back, 25.) * barb,
                        tip,
                        tip + rot(back, -25.) * barb,
                    ]
                };
                out.push(line(vec![a, b], false, Style::Grain));
                out.push(line(head(b, -dir), false, Style::Grain));
                out.push(line(head(a, dir), false, Style::Grain));
            }
        }
        y += size.y + GAP_MM;
    }
    let ruler = y + 8.;
    let segment = |a: DVec2, b: DVec2| Mark::Line {
        points: vec![a, b],
        closed: false,
        style: Style::Ruler,
    };
    out.push(segment(
        DVec2::new(MARGIN_MM, ruler),
        DVec2::new(MARGIN_MM + 100., ruler),
    ));
    for x in [MARGIN_MM, MARGIN_MM + 100.] {
        out.push(segment(
            DVec2::new(x, ruler - 5.),
            DVec2::new(x, ruler + 5.),
        ));
    }
    out.push(Mark::Text {
        at: DVec2::new(MARGIN_MM, ruler + 17.),
        size: 4.,
        text: tr(
            language,
            "100 mm calibration ruler — print at actual size (100%)",
        )
        .into(),
    });
    Ok(out)
}

/// `marks` stretched by `scale` (positions only; text keeps its size).
fn scaled(marks: Vec<Mark>, scale: DVec2) -> Vec<Mark> {
    if scale == DVec2::ONE {
        return marks;
    }
    marks
        .into_iter()
        .map(|m| match m {
            Mark::Line {
                points,
                closed,
                style,
            } => Mark::Line {
                points: points.into_iter().map(|p| p * scale).collect(),
                closed,
                style,
            },
            Mark::Text { at, size, text } => Mark::Text {
                at: at * scale,
                size,
                text,
            },
        })
        .collect()
}

/// A mark's bounding box, sheet millimetres.
fn extent(m: &Mark) -> (DVec2, DVec2) {
    match m {
        Mark::Line { points, .. } => points.iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        ),
        Mark::Text { at, size, text } => (
            *at - DVec2::new(0., *size),
            *at + DVec2::new(text.chars().count() as f64 * size * 0.6, 0.),
        ),
    }
}

/// How much of the pattern lies in the box `lo`–`hi` (sheet millimetres): the segments and
/// labels that cross it.
fn crowding(marks: &[Mark], lo: DVec2, hi: DVec2) -> usize {
    let overlaps = |a: DVec2, b: DVec2| a.x <= hi.x && b.x >= lo.x && a.y <= hi.y && b.y >= lo.y;
    let mut n = 0;
    for m in marks {
        match m {
            Mark::Line { points, closed, .. } => {
                let count = points.len();
                let segments = if *closed {
                    count
                } else {
                    count.saturating_sub(1)
                };
                for i in 0..segments {
                    let (p, q) = (points[i], points[(i + 1) % count]);
                    if overlaps(p.min(q), p.max(q)) {
                        n += 1;
                    }
                }
            }
            Mark::Text { .. } => {
                let (a, b) = extent(m);
                if overlaps(a, b) {
                    n += 1;
                }
            }
        }
    }
    n
}

/// A PDF string literal of `text` in WinAnsi encoding (characters it lacks become '?').
fn pdf_string(text: &str) -> Vec<u8> {
    let mut out = b"(".to_vec();
    for c in text.chars() {
        let byte = match c {
            '—' => 0x97,
            '–' => 0x96,
            '•' => 0x95,
            '…' => 0x85,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '›' => 0x9b,
            c if (c as u32) < 0x80 || (0xa0..=0xff).contains(&(c as u32)) => c as u32 as u8,
            _ => b'?',
        };
        if matches!(byte, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(byte);
    }
    out.push(b')');
    out
}

/// A tile row's name: A, B, … Z, AA, AB, …
fn row_name(mut row: usize) -> String {
    let mut name = vec![];
    loop {
        name.push(b'A' + (row % 26) as u8);
        if row < 26 {
            break;
        }
        row = row / 26 - 1;
    }
    name.reverse();
    String::from_utf8(name).unwrap()
}

/// A page's name: its row letter and column number, A1 at the top left.
fn tile_name(row: usize, column: usize) -> String {
    format!("{}{}", row_name(row), column + 1)
}

/// Colour, width (mm) and dash of a line.
#[derive(Clone, Copy)]
struct Ink {
    rgb: [f64; 3],
    width: f64,
    dash: &'static str,
}

impl Ink {
    const fn solid(rgb: [f64; 3], width: f64) -> Self {
        Self {
            rgb,
            width,
            dash: "[] 0",
        }
    }
}

/// How each line of the pattern is drawn: dark on paper, light on the projector's black.
fn ink(style: Style, projector: bool) -> Ink {
    match (style, projector) {
        (Style::Sewing | Style::Ruler, false) => Ink::solid([0., 0., 0.], 0.3),
        (Style::Cutting, false) => Ink {
            rgb: [0.776, 0.157, 0.157],
            width: 0.35,
            dash: "[3 2] 0",
        },
        (Style::Notch, false) => Ink::solid([0.776, 0.157, 0.157], 0.3),
        (Style::Internal, false) => Ink {
            rgb: [0.333, 0.333, 0.333],
            width: 0.3,
            dash: "[2 2] 0",
        },
        (Style::Drill, false) => Ink::solid([0.333, 0.333, 0.333], 0.3),
        (Style::Grain, false) => Ink::solid([0.12, 0.36, 0.48], 0.3),
        (Style::Sewing | Style::Ruler, true) => Ink::solid([1., 1., 1.], 0.5),
        (Style::Cutting, true) => Ink {
            rgb: [1., 0.8, 0.3],
            width: 0.6,
            dash: "[4 2] 0",
        },
        (Style::Notch, true) => Ink::solid([1., 0.8, 0.3], 0.5),
        (Style::Internal, true) => Ink {
            rgb: [0.75, 0.75, 0.75],
            width: 0.5,
            dash: "[2 2] 0",
        },
        (Style::Drill, true) => Ink::solid([0.75, 0.75, 0.75], 0.5),
        (Style::Grain, true) => Ink::solid([0.45, 0.88, 0.95], 0.5),
    }
}

const SQUARE_INK: Ink = Ink::solid([0.0, 0.4, 0.8], 0.35);
const PROJECTED_SQUARE_INK: Ink = Ink::solid([0.45, 0.75, 1.0], 0.6);
const FRAME_GREY: f64 = 0.55;

/// A page's content stream, drawn in page millimetres with y downward.
struct Canvas {
    out: Vec<u8>,
}

impl Canvas {
    /// A page `size_mm` tall: millimetres, y downward, from the top left.
    fn new(size_mm: DVec2) -> Self {
        let mut c = Self { out: vec![] };
        c.op(&format!(
            "q {PT:.6} 0 0 {:.6} 0 {:.4} cm",
            -PT,
            size_mm.y * PT
        ));
        c
    }
    fn finish(mut self) -> Vec<u8> {
        self.op("Q");
        self.out
    }
    fn op(&mut self, s: &str) {
        self.out.extend_from_slice(s.as_bytes());
        self.out.push(b'\n');
    }
    fn points(s: &mut String, points: &[DVec2]) {
        for (i, p) in points.iter().enumerate() {
            write!(
                s,
                " {:.3} {:.3} {}",
                p.x,
                p.y,
                if i == 0 { "m" } else { "l" }
            )
            .unwrap();
        }
    }
    fn path(&mut self, points: &[DVec2], closed: bool, ink: Ink) {
        if points.len() < 2 {
            return;
        }
        let [r, g, b] = ink.rgb;
        let mut s = format!("{r:.3} {g:.3} {b:.3} RG {} w {} d", ink.width, ink.dash);
        Self::points(&mut s, points);
        s.push_str(if closed { " h S" } else { " S" });
        self.op(&s);
    }
    fn fill(&mut self, points: &[DVec2], rgb: [f64; 3]) {
        let [r, g, b] = rgb;
        let mut s = format!("{r:.3} {g:.3} {b:.3} rg");
        Self::points(&mut s, points);
        s.push_str(" h f");
        self.op(&s);
    }
    /// `text` with its baseline's start at `at`, `size` millimetres tall.
    fn text(&mut self, at: DVec2, size: f64, bold: bool, rgb: [f64; 3], text: &str) {
        let [r, g, b] = rgb;
        self.out.extend_from_slice(
            format!(
                "BT {r:.3} {g:.3} {b:.3} rg /{} {size} Tf 1 0 0 -1 {:.3} {:.3} Tm ",
                if bold { "F2" } else { "F1" },
                at.x,
                at.y
            )
            .as_bytes(),
        );
        self.out.extend(pdf_string(text));
        self.out.extend_from_slice(b" Tj ET\n");
    }
    /// `text` in `size` millimetre letters, wrapped to `width` millimetres from `at`; the y
    /// of the line after it.
    fn paragraph(&mut self, at: DVec2, width: f64, size: f64, bold: bool, text: &str) -> f64 {
        // Helvetica's letters average about half their size in width.
        let per_line = ((width / (size * 0.5)) as usize).max(10);
        let rgb = if bold { [0.7, 0.1, 0.1] } else { [0., 0., 0.] };
        let mut y = at.y;
        let mut line = String::new();
        for word in text.split(' ') {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > per_line {
                self.text(DVec2::new(at.x, y), size, bold, rgb, &line);
                y += size * 1.35;
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            self.text(DVec2::new(at.x, y), size, bold, rgb, &line);
            y += size * 1.35;
        }
        y
    }
    /// The 50 mm test square with a 1 inch one in its corner, from its top left `at`, at
    /// the print's `scale`.
    fn test_square(&mut self, at: DVec2, scale: DVec2, ink: Ink) {
        let square = |side: f64| {
            let s = DVec2::splat(side) * scale;
            [
                at,
                at + DVec2::new(s.x, 0.),
                at + s,
                at + DVec2::new(0., s.y),
            ]
        };
        self.path(&square(TEST_SQUARE_MM), true, ink);
        self.path(&square(INCH_MM), true, ink);
        for (offset, text) in [
            (DVec2::new(INCH_MM + 2., 5.), "50 mm"),
            (DVec2::new(INCH_MM + 2., 9.5), "5 cm"),
            (DVec2::new(2., 5.), "1 in"),
        ] {
            self.text(at + offset * scale, 3., false, ink.rgb, text);
        }
    }
    /// A ruler `length` millimetres long from `at`, stretched by `scale`, ticked each
    /// millimetre, longer each 5 and 10, numbered in centimetres.
    fn ruler(&mut self, at: DVec2, length: f64, scale: f64, ink: Ink) {
        self.path(&[at, at + DVec2::new(length * scale, 0.)], false, ink);
        let thin = Ink { width: 0.15, ..ink };
        for mm in 0..=(length as usize) {
            let x = at.x + mm as f64 * scale;
            let tick = if mm % 10 == 0 {
                4.
            } else if mm % 5 == 0 {
                2.5
            } else {
                1.5
            };
            self.path(
                &[DVec2::new(x, at.y), DVec2::new(x, at.y + tick)],
                false,
                thin,
            );
            if mm % 10 == 0 {
                self.text(
                    DVec2::new(x - 0.8, at.y + 7.),
                    2.5,
                    false,
                    ink.rgb,
                    &(mm / 10).to_string(),
                );
            }
        }
        self.text(
            DVec2::new(at.x + length * scale + 2., at.y + 4.),
            2.5,
            false,
            ink.rgb,
            "cm",
        );
    }
}

/// What a PDF holds.
#[derive(Debug, PartialEq)]
pub struct PdfSummary {
    /// Every page, the cover included.
    pub pages: usize,
    /// Pages of the pattern.
    pub pattern_pages: usize,
    pub rows: usize,
    pub columns: usize,
    pub cover: bool,
}

/// The page size, its framed margin and the part of the sheet each page shows.
struct Geometry {
    page: DVec2,
    margin: f64,
    tile: DVec2,
}

fn geometry(paper: Paper, sheet: DVec2) -> Geometry {
    if let Some(size) = paper.size_mm() {
        Geometry {
            page: size,
            margin: PAGE_MARGIN_MM,
            tile: size - DVec2::splat(2. * PAGE_MARGIN_MM),
        }
    } else if let Some(width) = paper.roll_width_mm() {
        // Strips across the roll, each as long as the pattern.
        Geometry {
            page: DVec2::new(width, sheet.y + 2. * PAGE_MARGIN_MM),
            margin: PAGE_MARGIN_MM,
            tile: DVec2::new(width - 2. * PAGE_MARGIN_MM, sheet.y),
        }
    } else {
        Geometry {
            page: sheet,
            margin: 0.,
            tile: sheet,
        }
    }
}

/// The template's pieces at 1:1 as a PDF: its bytes and what it holds.
pub fn print_pattern_pdf(
    template: &GarmentTemplate,
    options: &PrintOptions,
) -> Result<(Vec<u8>, PdfSummary), String> {
    let (printed, panel_sizes) =
        super::export::resolve_for_print(template, options.size.as_deref())?;
    printed.compile()?;
    let scale = options.correction()?;
    let paper = options.paper;
    let language = options.language;
    let projector = paper == Paper::Projector;
    let layout = print_layout(&printed)?;
    let marks = scaled(marks(&printed, &layout, &panel_sizes, language)?, scale);
    let sheet = DVec2::new(layout.width_mm, layout.height_mm) * scale;
    let Geometry { page, margin, tile } = geometry(paper, sheet);
    let columns = (sheet.x / tile.x - 1e-9).ceil().max(1.) as usize;
    let rows = (sheet.y / tile.y - 1e-9).ceil().max(1.) as usize;
    // Leave out tiles with nothing on them.
    let extents: Vec<(DVec2, DVec2)> = marks.iter().map(extent).collect();
    let mut tiles = vec![];
    for r in 0..rows {
        for c in 0..columns {
            let lo = DVec2::new(c as f64, r as f64) * tile;
            let hi = lo + tile;
            if extents
                .iter()
                .any(|(a, b)| a.x <= hi.x && b.x >= lo.x && a.y <= hi.y && b.y >= lo.y)
            {
                tiles.push((r, c, lo));
            }
        }
    }
    let present = |r: usize, c: usize| tiles.iter().any(|t| t.0 == r && t.1 == c);
    let cover = options.cover && !projector;
    let total = tiles.len() + usize::from(cover);
    let mut pages: Vec<(DVec2, Vec<u8>)> = vec![];
    if cover {
        let mut unique_sizes: Vec<&str> = vec![];
        for s in panel_sizes.iter().flatten() {
            if !s.is_empty() && !unique_sizes.contains(&s.as_str()) {
                unique_sizes.push(s.as_str());
            }
        }
        let size_summary = (!unique_sizes.is_empty()).then(|| unique_sizes.join(", "));
        let size = paper.size_mm().unwrap_or(DESK_PAPER_MM);
        let content = cover_page(
            &printed,
            options,
            size_summary.as_deref(),
            scale,
            size,
            (rows, columns),
            &present,
            tiles.len(),
        );
        pages.push((size, content));
    }
    let framed = paper.framed();
    // The test square with room for its labels, and where it may go on a tile.
    let reach = DVec2::splat(TEST_SQUARE_MM) * scale + DVec2::splat(2.);
    let near = DVec2::splat(SQUARE_INSET_MM);
    let far = near + (tile - reach - 2. * near).max(DVec2::ZERO);
    let corners = [
        DVec2::new(near.x, far.y),
        far,
        near,
        DVec2::new(far.x, near.y),
    ];
    for (k, (r, c, lo)) in tiles.iter().enumerate() {
        let mut canvas = Canvas::new(page);
        if projector {
            canvas.fill(
                &[
                    DVec2::ZERO,
                    DVec2::new(page.x, 0.),
                    page,
                    DVec2::new(0., page.y),
                ],
                [0., 0., 0.],
            );
            canvas.text(
                DVec2::new(SQUARE_INSET_MM, 6.),
                4.,
                false,
                [1., 1., 1.],
                tr(
                    language,
                    "Projector: zoom until the test square measures 50 mm on the table",
                ),
            );
        }
        if framed {
            // The frame to trim along, and the page's name.
            canvas.op(&format!(
                "{FRAME_GREY} {FRAME_GREY} {FRAME_GREY} RG 0.25 w [] 0 d {margin:.3} {margin:.3} {:.3} {:.3} re S",
                tile.x, tile.y
            ));
            let label = format!(
                "{} · {} · {} {} {} {} · {}",
                template.name,
                tile_name(*r, *c),
                tr(language, "page"),
                k + 1 + usize::from(cover),
                tr(language, "of"),
                total,
                tr(language, "print at 100 %: the test square measures 50 mm"),
            );
            canvas.text(
                DVec2::new(margin, margin * 0.6),
                2.8,
                false,
                [0., 0., 0.],
                &label,
            );
        }
        // The pattern: sheet millimetres to page millimetres, clipped to this tile.
        canvas.op(&format!(
            "q {margin:.3} {margin:.3} {:.3} {:.3} re W n 1 0 0 1 {:.4} {:.4} cm",
            tile.x,
            tile.y,
            margin - lo.x,
            margin - lo.y
        ));
        let text_rgb = if projector {
            [1., 1., 1.]
        } else {
            [0., 0., 0.]
        };
        for mark in &marks {
            match mark {
                Mark::Line {
                    points,
                    closed,
                    style,
                } => canvas.path(points, *closed, ink(*style, projector)),
                Mark::Text { at, size, text } => canvas.text(*at, *size, false, text_rgb, text),
            }
        }
        canvas.op("Q");
        if framed {
            matching_marks(&mut canvas, (*r, *c), margin, tile, &present);
        }
        // The test square, in the corner of the tile where it covers the least pattern.
        let at = corners
            .iter()
            .copied()
            .min_by_key(|at| crowding(&marks, *lo + *at, *lo + *at + reach))
            .unwrap_or(near);
        let square_ink = if projector {
            PROJECTED_SQUARE_INK
        } else {
            SQUARE_INK
        };
        canvas.test_square(DVec2::splat(margin) + at, scale, square_ink);
        pages.push((page, canvas.finish()));
    }
    let title = format!("{} at 1:1", template.name);
    Ok((
        write_pdf(&pages, &title),
        PdfSummary {
            pages: pages.len(),
            pattern_pages: tiles.len(),
            rows,
            columns,
            cover,
        },
    ))
}

/// On each side of tile `(row, column)` that meets another printed page, a triangle from
/// the middle of the frame inwards, named after that page: butted, two make a diamond.
fn matching_marks(
    canvas: &mut Canvas,
    (r, c): (usize, usize),
    margin: f64,
    tile: DVec2,
    present: &dyn Fn(usize, usize) -> bool,
) {
    const HALF: f64 = 4.;
    const DEPTH: f64 = 5.;
    let grey = [0.35, 0.35, 0.35];
    let (left, top) = (margin, margin);
    let (right, bottom) = (margin + tile.x, margin + tile.y);
    let (mx, my) = (margin + tile.x / 2., margin + tile.y / 2.);
    let sides = [
        (
            Some((r, c + 1)),
            [
                DVec2::new(right, my - HALF),
                DVec2::new(right, my + HALF),
                DVec2::new(right - DEPTH, my),
            ],
            DVec2::new(right - DEPTH - 8., my + 1.2),
        ),
        (
            c.checked_sub(1).map(|cc| (r, cc)),
            [
                DVec2::new(left, my - HALF),
                DVec2::new(left, my + HALF),
                DVec2::new(left + DEPTH, my),
            ],
            DVec2::new(left + DEPTH + 1., my + 1.2),
        ),
        (
            Some((r + 1, c)),
            [
                DVec2::new(mx - HALF, bottom),
                DVec2::new(mx + HALF, bottom),
                DVec2::new(mx, bottom - DEPTH),
            ],
            DVec2::new(mx + HALF + 1., bottom - 1.),
        ),
        (
            r.checked_sub(1).map(|rr| (rr, c)),
            [
                DVec2::new(mx - HALF, top),
                DVec2::new(mx + HALF, top),
                DVec2::new(mx, top + DEPTH),
            ],
            DVec2::new(mx + HALF + 1., top + 4.),
        ),
    ];
    for (neighbour, triangle, label) in sides {
        if let Some((nr, nc)) = neighbour
            && present(nr, nc)
        {
            canvas.fill(&triangle, grey);
            canvas.text(label, 3.2, true, grey, &tile_name(nr, nc));
        }
    }
}

/// The first page: how to print, the test square and ruler, the lines, the page map.
#[allow(clippy::too_many_arguments)]
fn cover_page(
    template: &GarmentTemplate,
    options: &PrintOptions,
    size_summary: Option<&str>,
    scale: DVec2,
    size: DVec2,
    (rows, columns): (usize, usize),
    present: &dyn Fn(usize, usize) -> bool,
    pattern_pages: usize,
) -> Vec<u8> {
    let language = options.language;
    let paper = options.paper;
    let t = |en: &'static str| tr(language, en);
    let black = [0., 0., 0.];
    let grey = [0.4, 0.4, 0.4];
    let left = 18.;
    let width = size.x - 2. * left;
    let mut c = Canvas::new(size);
    c.text(DVec2::new(left, 24.), 7., true, black, &template.name);
    let pages = if pattern_pages == 1 {
        format!("1 {}", t("pattern page"))
    } else {
        format!("{pattern_pages} {}", t("pattern pages"))
    };
    let mut subtitle = format!(
        "{}{} · {} · {pages}",
        t("Pattern at actual size (1:1)"),
        size_label(size_summary, language),
        paper_name(language, paper)
    );
    if paper.framed() && rows * columns > 1 {
        write!(
            subtitle,
            " {} {rows} {} × {columns} {}",
            t("in"),
            if rows == 1 { t("row") } else { t("rows") },
            if columns == 1 {
                t("column")
            } else {
                t("columns")
            }
        )
        .unwrap();
    }
    c.text(DVec2::new(left, 32.), 3.6, false, grey, &subtitle);
    let mut y = c.paragraph(
        DVec2::new(left, 44.),
        width,
        4.2,
        true,
        t("Print at 100 % (actual size). Never choose “Fit to page” or “Shrink”: they make the pattern smaller."),
    );
    y += 3.;
    let mut steps: Vec<&'static str> = vec![if paper.large() {
        "Ask the print shop or the plotter for 100 % (actual size), with no fitting. Check the test square on the print before cutting."
    } else {
        "Print this page first, on its own, at 100 % (“Actual size”). Turn borderless printing off: it enlarges the page."
    }];
    steps.push("Measure the test square below with a ruler: it must be 50 mm (the small one, 1 inch). If it is not, check the scale and print again. If it is still a little off at 100 %, your printer is: in FashionCraft, open File › Snapshot › 2D patterns at 1:1 › Check the printer, measure its page, then save the pattern again.");
    if paper.framed() && pattern_pages > 1 {
        steps.push(
            "Print the pattern pages at 100 %. Every page has its own test square: check a few.",
        );
        steps.push("Trim each page along its grey frame where it meets another page. Lay the pages out as in the map below and butt the frames together so the triangles with the same names make diamonds. Tape them.");
    }
    steps.push("Cut along the dashed red line: it includes the seam allowance. The solid black line is where you sew.");
    for (i, &step) in steps.iter().enumerate() {
        c.text(
            DVec2::new(left, y),
            3.5,
            true,
            black,
            &format!("{}.", i + 1),
        );
        y = c.paragraph(DVec2::new(left + 6., y), width - 6., 3.5, false, t(step)) + 1.5;
    }
    if scale != DVec2::ONE {
        y += 1.;
        c.text(
            DVec2::new(left, y),
            3.2,
            false,
            grey,
            &format!(
                "{} {:.1} %, {} {:.1} %",
                t("Corrected for your printer: across"),
                scale.x * 100.,
                t("down"),
                scale.y * 100.
            ),
        );
        y += 5.;
    }
    // The test square and ruler on the left, the line legend on the right.
    y += 4.;
    c.text(DVec2::new(left, y), 3.8, true, black, t("Test square"));
    let square_top = y + 3.;
    c.test_square(DVec2::new(left, square_top), scale, SQUARE_INK);
    let ruler_y = square_top + TEST_SQUARE_MM * scale.y + 6.;
    c.ruler(
        DVec2::new(left, ruler_y),
        100.,
        scale.x,
        Ink::solid(black, 0.3),
    );
    let legend_x = left + 112.;
    if legend_x + 60. < size.x {
        c.text(DVec2::new(legend_x, y), 3.8, true, black, t("Lines"));
        let mut ly = square_top + 4.;
        for (style, label) in [
            (Style::Sewing, "Sewing line"),
            (Style::Cutting, "Cutting line (with seam allowance)"),
            (Style::Notch, "Notch"),
            (Style::Internal, "Internal line"),
            (Style::Grain, "Grain line"),
        ] {
            let style_ink = ink(style, false);
            c.path(
                &[DVec2::new(legend_x, ly), DVec2::new(legend_x + 14., ly)],
                false,
                style_ink,
            );
            if style == Style::Grain {
                let left_tip = DVec2::new(legend_x, ly);
                let right_tip = DVec2::new(legend_x + 14., ly);
                c.path(
                    &[
                        left_tip + DVec2::new(2.2, -1.0),
                        left_tip,
                        left_tip + DVec2::new(2.2, 1.0),
                    ],
                    false,
                    style_ink,
                );
                c.path(
                    &[
                        right_tip + DVec2::new(-2.2, -1.0),
                        right_tip,
                        right_tip + DVec2::new(-2.2, 1.0),
                    ],
                    false,
                    style_ink,
                );
            }
            c.text(
                DVec2::new(legend_x + 17., ly + 1.1),
                3.2,
                false,
                black,
                t(label),
            );
            ly += 7.;
        }
    }
    y = ruler_y + 14.;
    // The page map.
    if paper.framed() && rows * columns > 1 {
        c.text(
            DVec2::new(left, y),
            3.8,
            true,
            black,
            t("How the pages fit together"),
        );
        y += 4.;
        let room = DVec2::new(width, (size.y - y - 16.).max(20.));
        let cell = (room.x / columns as f64).min(room.y / rows as f64).min(26.);
        for r in 0..rows {
            for col in 0..columns {
                let at = DVec2::new(left + col as f64 * cell, y + r as f64 * cell);
                let corners = [
                    at,
                    at + DVec2::new(cell, 0.),
                    at + DVec2::splat(cell),
                    at + DVec2::new(0., cell),
                ];
                if present(r, col) {
                    c.path(&corners, true, Ink::solid(black, 0.3));
                    c.text(
                        at + DVec2::new(cell * 0.5 - 3., cell * 0.5 + 1.5),
                        (cell * 0.22).clamp(2.2, 5.),
                        true,
                        black,
                        &tile_name(r, col),
                    );
                } else {
                    c.path(
                        &corners,
                        true,
                        Ink {
                            rgb: [0.75, 0.75, 0.75],
                            width: 0.2,
                            dash: "[1 1] 0",
                        },
                    );
                }
            }
        }
    }
    c.text(
        DVec2::new(left, size.y - 10.),
        2.6,
        false,
        grey,
        t("Made with FashionCraft"),
    );
    c.finish()
}

/// `paper`'s name in `language`.
fn paper_name(language: PrintLanguage, paper: Paper) -> &'static str {
    if language == PrintLanguage::English {
        return paper.label();
    }
    match paper {
        Paper::Letter => "Carta",
        Paper::A0 => "A0 (copistería)",
        Paper::Arch36x48 => "36 × 48 in (copistería)",
        Paper::Roll24 => "Rollo de plóter, 24 in",
        Paper::Roll36 => "Rollo de plóter, 36 in",
        Paper::Roll42 => "Rollo de plóter, 42 in",
        Paper::Sheet => "Una hoja",
        Paper::Projector => "Proyector",
        other => other.label(),
    }
}

/// A page with a 100 mm square to measure, on `paper` (A4 for the papers without a cut
/// size), to correct a printer that is a little off ([`PrintOptions::measured_check_mm`]).
pub fn printer_check_pdf(paper: Paper, language: PrintLanguage) -> Vec<u8> {
    let size = paper.size_mm().unwrap_or(DESK_PAPER_MM);
    let t = |en: &'static str| tr(language, en);
    let black = [0., 0., 0.];
    let left = 18.;
    let width = size.x - 2. * left;
    let mut c = Canvas::new(size);
    c.text(DVec2::new(left, 24.), 7., true, black, t("Printer check"));
    let mut y = 36.;
    for (i, &step) in [
        "Print this page at 100 % (“Actual size”) on the paper you will print the pattern on, with borderless printing off.",
        "Measure the square across and down, in millimetres, as exactly as you can.",
        "Type both numbers in FashionCraft (File › Snapshot › 2D patterns at 1:1 › Check the printer). The pattern is then scaled so it prints at its true size on this printer and paper.",
    ]
    .iter()
    .enumerate()
    {
        c.text(
            DVec2::new(left, y),
            3.6,
            true,
            black,
            &format!("{}.", i + 1),
        );
        y = c.paragraph(DVec2::new(left + 6., y), width - 6., 3.6, false, t(step)) + 1.5;
    }
    let side = CHECK_SQUARE_MM;
    let at = DVec2::new((size.x - side) / 2., y + 16.);
    c.path(
        &[
            at,
            at + DVec2::new(side, 0.),
            at + DVec2::splat(side),
            at + DVec2::new(0., side),
        ],
        true,
        Ink::solid(black, 0.35),
    );
    let thin = Ink::solid(black, 0.15);
    for mm in (0..=100).step_by(10) {
        let d = f64::from(mm);
        let tick = if mm % 50 == 0 { 5. } else { 3. };
        c.path(
            &[at + DVec2::new(d, 0.), at + DVec2::new(d, -tick)],
            false,
            thin,
        );
        c.path(
            &[at + DVec2::new(0., d), at + DVec2::new(-tick, d)],
            false,
            thin,
        );
    }
    c.text(
        at + DVec2::new(side / 2. - 8., -7.),
        3.4,
        true,
        black,
        "100 mm",
    );
    for (k, label) in ["Across", "Down"].iter().enumerate() {
        c.text(
            at + DVec2::new(side / 2. - 22., side / 2. + 7. * k as f64),
            3.4,
            false,
            black,
            &format!("{}: ______ mm", t(label)),
        );
    }
    c.text(
        DVec2::new(left, size.y - 10.),
        2.6,
        false,
        [0.4, 0.4, 0.4],
        t("Made with FashionCraft"),
    );
    write_pdf(&[(size, c.finish())], t("Printer check"))
}

/// The file: catalog (with `/PrintScaling /None`), page tree, two fonts, information, then
/// each page (its size in millimetres) and its content.
fn write_pdf(pages: &[(DVec2, Vec<u8>)], title: &str) -> Vec<u8> {
    const FIRST_PAGE: usize = 6;
    let n = pages.len();
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R /ViewerPreferences << /PrintScaling /None >> >>".to_vec(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {n} >>",
            (0..n)
                .map(|k| format!("{} 0 R", FIRST_PAGE + 2 * k))
                .collect::<Vec<_>>()
                .join(" ")
        )
        .into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    ];
    let mut info = b"<< /Producer (FashionCraft) /Title ".to_vec();
    info.extend(pdf_string(title));
    info.extend_from_slice(b" >>");
    objects.push(info);
    for (k, (size, content)) in pages.iter().enumerate() {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
                size.x * PT,
                size.y * PT,
                FIRST_PAGE + 1 + 2 * k
            )
            .into_bytes(),
        );
        let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        stream.extend_from_slice(content);
        stream.extend_from_slice(b"\nendstream");
        objects.push(stream);
    }
    let mut pdf = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = vec![];
    for (k, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", k + 1).as_bytes());
        pdf.extend_from_slice(object);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}
