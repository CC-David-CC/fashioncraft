//! Patterns at 1:1 as a PDF: a cover page with how to print, then the print sheet's layout on
//! one page, tiled over framed pages, down a plotter roll or on a projector's black, at 72/25.4
//! points per millimetre, with a test square on every page and an optional printer correction.
use fashioncraft::{
    fitting::FittingProject,
    garment::{
        export,
        presets::GarmentKind,
        print_pdf::{
            PAGE_MARGIN_MM, Paper, PrintLanguage, PrintOptions, print_pattern_pdf,
            printer_check_pdf,
        },
    },
};
use std::path::PathBuf;

const PT: f64 = 72. / 25.4;

fn project() -> FittingProject {
    FittingProject::basic(GarmentKind::Tshirt, 1, PathBuf::from("unused.obj"))
}

/// The print SVG's sheet size, mm.
fn sheet(template: &fashioncraft::garment::GarmentTemplate) -> (f64, f64) {
    let svg = export::print_pattern_svg(template).unwrap();
    let number = |key: &str| -> f64 {
        let at = svg.find(key).unwrap() + key.len();
        svg[at..at + svg[at..].find("mm").unwrap()].parse().unwrap()
    };
    (number("width=\""), number("height=\""))
}

/// Every object of the file, checked against the cross-reference table.
fn objects(pdf: &[u8]) -> Vec<String> {
    // One character per byte, so offsets stay byte offsets.
    let text: String = pdf
        .iter()
        .map(|b| if *b < 0x80 { *b as char } else { '?' })
        .collect();
    assert!(text.starts_with("%PDF-1.4\n"));
    assert!(text.ends_with("%%EOF\n"));
    let start: usize = text[text.rfind("startxref\n").unwrap() + 10..]
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(text[start..].starts_with("xref\n0 "));
    let table: Vec<&str> = text[start..].lines().collect();
    let count: usize = table[1].split(' ').nth(1).unwrap().parse().unwrap();
    let mut out = vec![];
    for k in 1..count {
        let line = table[2 + k];
        assert_eq!(line.len(), 19, "{line:?}");
        let offset: usize = line[..10].parse().unwrap();
        let header = format!("{k} 0 obj\n");
        assert!(text[offset..].starts_with(&header), "object {k}");
        let end = text[offset..].find("\nendobj\n").unwrap();
        out.push(text[offset + header.len()..offset + end].to_string());
    }
    out
}

/// The pages' media boxes and content streams.
fn pages(objects: &[String]) -> Vec<((f64, f64), String)> {
    let mut out = vec![];
    for (k, o) in objects.iter().enumerate() {
        if let Some(at) = o.find("/MediaBox [0 0 ") {
            let sizes: Vec<f64> = o[at + 15..o[at..].find(']').unwrap() + at]
                .split(' ')
                .map(|v| v.parse().unwrap())
                .collect();
            let stream = &objects[k + 1];
            let body =
                &stream[stream.find("stream\n").unwrap() + 7..stream.rfind("\nendstream").unwrap()];
            let length: usize = stream
                [stream.find("/Length ").unwrap() + 8..stream.find(" >>").unwrap()]
                .parse()
                .unwrap();
            assert_eq!(body.len(), length);
            out.push(((sizes[0], sizes[1]), body.to_string()));
        }
    }
    out
}

fn pdf(
    template: &fashioncraft::garment::GarmentTemplate,
    options: PrintOptions,
) -> (Vec<u8>, fashioncraft::garment::print_pdf::PdfSummary) {
    print_pattern_pdf(template, &options).unwrap()
}

fn no_cover(paper: Paper) -> PrintOptions {
    PrintOptions {
        cover: false,
        ..PrintOptions::on(paper)
    }
}

/// The blue test squares of a page's content: (number of squares, sides in mm).
fn squares(body: &str) -> Vec<(f64, f64)> {
    body.lines()
        .filter(|l| l.starts_with("0.000 0.400 0.800 RG") && l.ends_with(" h S"))
        .map(|l| {
            let v: Vec<f64> = l.split(' ').filter_map(|w| w.parse().ok()).collect();
            // r g b width and dash phase, then the x y pairs.
            let coords: Vec<f64> = v[5..].to_vec();
            let xs: Vec<f64> = coords.iter().step_by(2).copied().collect();
            let ys: Vec<f64> = coords.iter().skip(1).step_by(2).copied().collect();
            let span = |v: &[f64]| {
                v.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                    - v.iter().copied().fold(f64::INFINITY, f64::min)
            };
            (span(&xs), span(&ys))
        })
        .collect()
}

#[test]
fn a4_starts_with_a_cover_then_tiles_the_sheet_at_actual_size() {
    let project = project();
    let template = &project.template;
    let (width, height) = sheet(template);
    let (bytes, summary) = pdf(template, PrintOptions::on(Paper::A4));
    let tile = (210. - 2. * PAGE_MARGIN_MM, 297. - 2. * PAGE_MARGIN_MM);
    assert_eq!(summary.columns, (width / tile.0).ceil() as usize);
    assert_eq!(summary.rows, (height / tile.1).ceil() as usize);
    assert!(summary.cover);
    assert!(summary.pattern_pages >= 2 && summary.pattern_pages <= summary.rows * summary.columns);
    assert_eq!(summary.pages, summary.pattern_pages + 1);
    let objects = objects(&bytes);
    // PDF readers are asked not to shrink the pages to their printable area.
    assert!(objects[0].contains("/ViewerPreferences << /PrintScaling /None >>"));
    assert!(objects[1].contains(&format!("/Count {}", summary.pages)));
    assert!(objects[2].contains("/BaseFont /Helvetica "));
    assert!(objects[3].contains("/BaseFont /Helvetica-Bold"));
    let pages = pages(&objects);
    assert_eq!(pages.len(), summary.pages);
    for ((w, h), _) in &pages {
        // A4 in points.
        assert!((w - 210. * PT).abs() < 1e-3 && (h - 297. * PT).abs() < 1e-3);
    }
    // The cover: how to print, the test square, no frame.
    let cover = &pages[0].1;
    assert!(cover.contains("(Print at 100 % \\(actual size\\)."));
    assert!(cover.contains("How the pages fit together"));
    assert!(!cover.contains(" re S"));
    assert!(squares(cover).len() == 2);
    let mut names = std::collections::BTreeSet::new();
    let mut matched = 0;
    for (k, (_, body)) in pages.iter().enumerate().skip(1) {
        // A frame to trim along, and the page's name and number among all the pages.
        assert!(body.contains(" re S"));
        // "·" is outside the 7-bit text the helpers keep: it reads "?".
        let label = &body[body.find(&format!("({} ? ", template.name)).unwrap()..];
        assert!(
            label.contains(&format!("page {} of {}", k + 1, summary.pages)),
            "{label}"
        );
        let name = &label[template.name.len() + 4..];
        names.insert(name[..name.find(' ').unwrap()].to_string());
        // Millimetres drawn at 72/25.4 points each, y flipped.
        assert!(body.contains(&format!("{PT:.6} 0 0 {:.6}", -PT)));
        // A 50 mm test square with a 1 inch one inside, on every page.
        let mut sides = squares(body);
        sides.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(sides.len(), 2, "page {k}");
        assert!((sides[0].0 - 25.4).abs() < 1e-3 && (sides[0].1 - 25.4).abs() < 1e-3);
        assert!((sides[1].0 - 50.).abs() < 1e-3 && (sides[1].1 - 50.).abs() < 1e-3);
        // Triangles on the sides that meet another page.
        matched += usize::from(body.contains("0.350 0.350 0.350 rg"));
    }
    assert_eq!(names.len(), summary.pattern_pages);
    assert!(names.contains("A1"));
    assert!(matched >= 2);
    // The 100 mm calibration ruler, from 20 to 120 mm, is on a page.
    assert!(pages.iter().any(|(_, b)| {
        b.lines().any(|l| {
            l.starts_with("0.000 0.000 0.000 RG 0.3 w [] 0 d 20.000 ") && l.contains(" m 120.000 ")
        })
    }));
}

#[test]
fn one_sheet_holds_every_piece_outline_and_letter_and_a3_tile_too() {
    let project = project();
    let template = &project.template;
    let (width, height) = sheet(template);
    let (bytes, summary) = pdf(template, no_cover(Paper::Sheet));
    assert_eq!((summary.pages, summary.rows, summary.columns), (1, 1, 1));
    let sheet_pages = pages(&objects(&bytes));
    let ((w, h), body) = &sheet_pages[0];
    assert!((w - width * PT).abs() < 1e-3 && (h - height * PT).abs() < 1e-3);
    // No frame on one sheet; each piece's closed sewing outline and its label.
    assert!(!body.contains(" re S"));
    let outlines = body
        .lines()
        .filter(|l| l.starts_with("0.000 0.000 0.000 RG 0.3 w [] 0 d") && l.ends_with(" h S"))
        .count();
    assert_eq!(outlines, template.panels.len());
    for panel in &template.panels {
        assert!(body.contains(&format!("({} ? ", panel.id)));
    }
    assert_eq!(squares(body).len(), 2);
    for (paper, size) in [(Paper::Letter, (215.9, 279.4)), (Paper::A3, (297., 420.))] {
        let (bytes, summary) = pdf(template, PrintOptions::on(paper));
        let pages = pages(&objects(&bytes));
        assert_eq!(pages.len(), summary.pages);
        for ((w, h), _) in &pages {
            assert!((w - size.0 * PT).abs() < 1e-3 && (h - size.1 * PT).abs() < 1e-3);
        }
    }
    // Fewer, larger pages on A3.
    assert!(
        pdf(template, PrintOptions::on(Paper::A3)).1.pattern_pages
            < pdf(template, PrintOptions::on(Paper::A4)).1.pattern_pages
    );
}

#[test]
fn print_shop_sheets_rolls_and_the_projector() {
    let project = project();
    let template = &project.template;
    let (width, height) = sheet(template);
    // A0: framed pages a print shop prints, the cover too, far fewer than on A3.
    let (bytes, summary) = pdf(template, PrintOptions::on(Paper::A0));
    assert_eq!(summary.pages, summary.pattern_pages + 1);
    assert!(summary.pattern_pages < pdf(template, PrintOptions::on(Paper::A3)).1.pattern_pages);
    for ((w, h), _) in pages(&objects(&bytes)) {
        assert!((w - 841. * PT).abs() < 1e-3 && (h - 1189. * PT).abs() < 1e-3);
    }
    // A 24 inch roll: strips as wide as the roll and as long as the pattern; the cover on A4.
    let (bytes, summary) = pdf(template, PrintOptions::on(Paper::Roll24));
    let roll = pages(&objects(&bytes));
    assert_eq!(roll.len(), summary.pages);
    let ((cw, ch), cover) = &roll[0];
    assert!((cw - 210. * PT).abs() < 1e-3 && (ch - 297. * PT).abs() < 1e-3);
    assert!(cover.contains("(Ask the print shop"));
    for ((w, h), _) in &roll[1..] {
        assert!((w - 609.6 * PT).abs() < 1e-3);
        assert!((h - (height + 2. * PAGE_MARGIN_MM) * PT).abs() < 1e-3);
    }
    assert_eq!(
        summary.columns,
        (width / (609.6 - 2. * PAGE_MARGIN_MM)).ceil() as usize
    );
    // The projector: one black page as large as the pattern with light lines, no cover.
    let (bytes, summary) = pdf(template, PrintOptions::on(Paper::Projector));
    assert_eq!((summary.pages, summary.cover), (1, false));
    let projected = pages(&objects(&bytes));
    let ((w, h), body) = &projected[0];
    assert!((w - width * PT).abs() < 1e-3 && (h - height * PT).abs() < 1e-3);
    assert!(body.contains("0.000 0.000 0.000 rg 0.000 0.000 m"));
    assert!(body.contains("1.000 1.000 1.000 RG 0.5 w [] 0 d"));
    assert!(body.contains("Projector: zoom until the test square measures 50 mm"));
}

#[test]
fn a_printer_correction_scales_the_pattern_and_the_test_squares() {
    let project = project();
    let template = &project.template;
    let (width, height) = sheet(template);
    let measured = [102., 98.];
    let options = PrintOptions {
        measured_check_mm: measured,
        ..no_cover(Paper::Sheet)
    };
    let (bytes, _) = pdf(template, options);
    let page = pages(&objects(&bytes)).remove(0);
    let ((w, h), body) = &page;
    let scale = (100. / measured[0], 100. / measured[1]);
    assert!((w - width * scale.0 * PT).abs() < 1e-3);
    assert!((h - height * scale.1 * PT).abs() < 1e-3);
    let mut sides = squares(body);
    sides.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!((sides[1].0 - 50. * scale.0).abs() < 1e-3 && (sides[1].1 - 50. * scale.1).abs() < 1e-3);
    // The cover says so.
    let options = PrintOptions {
        measured_check_mm: measured,
        ..PrintOptions::on(Paper::A4)
    };
    let (bytes, _) = pdf(template, options);
    let cover = pages(&objects(&bytes)).remove(0).1;
    assert!(cover.contains("(Corrected for your printer: across 98.0 %, down 102.0 %)"));
    // A print further off than 10 % is not at 100 %: refused.
    for bad in [[80., 100.], [100., 120.], [f64::NAN, 100.]] {
        let options = PrintOptions {
            measured_check_mm: bad,
            ..PrintOptions::default()
        };
        assert!(print_pattern_pdf(template, &options).is_err(), "{bad:?}");
    }
}

#[test]
fn the_print_speaks_spanish_and_the_printer_check_page_has_its_square() {
    let project = project();
    let options = PrintOptions {
        language: PrintLanguage::Spanish,
        ..PrintOptions::on(Paper::A4)
    };
    let (bytes, _) = pdf(&project.template, options);
    let all = pages(&objects(&bytes));
    assert!(all[0].1.contains("(Imprime al 100 % \\(tama?o real\\)."));
    assert!(all[1].1.contains(" ? p?gina 2 de "));
    let check = printer_check_pdf(Paper::Letter, PrintLanguage::English);
    let objects = objects(&check);
    assert!(objects[0].contains("/PrintScaling /None"));
    let only = pages(&objects);
    assert_eq!(only.len(), 1);
    let ((w, h), body) = &only[0];
    assert!((w - 215.9 * PT).abs() < 1e-3 && (h - 279.4 * PT).abs() < 1e-3);
    // The 100 mm square, closed, in black.
    assert!(body.lines().any(|l| {
        let v: Vec<f64> = l.split(' ').filter_map(|w| w.parse().ok()).collect();
        l.starts_with("0.000 0.000 0.000 RG 0.35 w") && l.ends_with(" h S") && {
            let xs: Vec<f64> = v[5..].iter().step_by(2).copied().collect();
            let span = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - xs.iter().copied().fold(f64::INFINITY, f64::min);
            (span - 100.).abs() < 1e-6
        }
    }));
    assert!(body.contains("(Across: ______ mm)"));
}

#[test]
fn labels_are_escaped_and_kept_in_the_pdf_alphabet() {
    let mut project = project();
    project.template.name = "Shirt (v2) \\ 東京 — test".into();
    let (bytes, _) = pdf(&project.template, no_cover(Paper::Sheet));
    let objects = objects(&bytes);
    // The title in the document information: parentheses and backslash escaped, the
    // characters Helvetica's encoding lacks replaced, the em dash in WinAnsi.
    let info = &objects[4];
    assert!(info.contains("/Producer (FashionCraft)"));
    let expected: Vec<u8> = b"(Shirt \\(v2\\) \\\\ ?? \x97 test at 1:1)".to_vec();
    let raw = bytes
        .windows(expected.len())
        .any(|w| w == expected.as_slice());
    assert!(raw, "{info}");
}

/// The cutting list rides on each piece's label: how many as drawn and mirrored, the fold
/// boundary and the category. A piece cut once as drawn keeps the label it always had.
#[test]
fn each_piece_label_carries_its_cutting_data() {
    let mut project = project();
    let plain = project.template.panels[1].name.clone();
    let first = &mut project.template.panels[0];
    first.cutting.left = 1;
    first.cutting.category = "Lining".into();
    first.cutting.fold_edge = Some("hem".into());
    for (language, expected) in [
        (
            PrintLanguage::English,
            " ? Cut 1 + 1 mirrored ? on the fold \\(hem\\) ? Lining)",
        ),
        (
            PrintLanguage::Spanish,
            " ? Cortar 1 + 1 en espejo ? al doblez \\(hem\\) ? Lining)",
        ),
    ] {
        let options = PrintOptions {
            language,
            ..no_cover(Paper::A4)
        };
        let (bytes, _) = pdf(&project.template, options);
        let all = pages(&objects(&bytes));
        let text: String = all.iter().map(|(_, body)| body.as_str()).collect();
        assert!(text.contains(expected), "{language:?}: no {expected}");
        // The other piece's label ends at its size, as before.
        let label = text
            .lines()
            .find(|l| l.contains(&format!(" {plain} \\(")))
            .expect("second label");
        assert!(label.contains(" mm\\))"), "{label}");
        assert!(!label.contains("Cut"), "{label}");
    }
}

/// A 400 × 600 mm drafted panel graded S, M (base), L, XL with +10 mm width per size.
fn graded_rectangle() -> fashioncraft::garment::GarmentTemplate {
    use fashioncraft::{
        authoring::{self, Command},
        garment::{
            grading::{Grading, Target},
            meshing::MeshingSettings,
            presets::{GarmentKind, basic},
            shapes::Primitive,
        },
    };
    use glam::DVec2;
    let mut t = authoring::apply(
        &basic(GarmentKind::Tshirt, 0),
        Command::Primitive {
            kind: Primitive::Rectangle,
            size: DVec2::new(0.4, 0.6),
            origin: DVec2::ZERO,
            sweep_degrees: 360.,
            replace: true,
            meshing: MeshingSettings::default(),
            fabric: "woven-reference".into(),
        },
    )
    .unwrap()
    .template;
    let panel = t.panels[0].id.clone();
    let poly = t.panels[0].polygon.as_ref().unwrap();
    let right_edges: Vec<String> = poly
        .points
        .iter()
        .zip(&poly.edges)
        .filter(|(p, _)| (p.x - 0.4).abs() < 1e-9)
        .map(|(_, e)| e.clone())
        .collect();
    assert_eq!(right_edges.len(), 2);
    let mut g = Grading::new("Sizes", &["S", "M", "L", "XL"], 1).unwrap();
    for edge in right_edges {
        g.set_step(
            &Target::Point {
                panel: panel.clone(),
                edge,
            },
            DVec2::new(0.01, 0.),
        )
        .unwrap();
    }
    t.grading = Some(g);
    t
}

/// Width of the single closed black sewing outline in a one-sheet PDF content stream, mm.
fn sewing_outline_width_mm(body: &str) -> f64 {
    let line = body
        .lines()
        .find(|l| l.starts_with("0.000 0.000 0.000 RG 0.3 w [] 0 d") && l.ends_with(" h S"))
        .expect("closed sewing outline");
    let nums: Vec<f64> = line.split(' ').filter_map(|w| w.parse().ok()).collect();
    let xs: Vec<f64> = nums[5..].iter().step_by(2).copied().collect();
    xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - xs.iter().copied().fold(f64::INFINITY, f64::min)
}

#[test]
fn print_uses_active_size_geometry_and_labels_each_piece_with_its_size() {
    let mut t = graded_rectangle();
    let (group_id, l_id) = {
        let g = &t.grading.as_ref().unwrap().groups[0];
        let l = g.sizes.iter().find(|s| s.name == "L").unwrap().id.clone();
        (g.id.clone(), l)
    };

    // Without an active size, prints the base size (M: 400 mm) and labels it as base.
    let (base_bytes, _) = pdf(&t, no_cover(Paper::Sheet));
    let base_pages = pages(&objects(&base_bytes));
    let ((base_w_pt, _), base_body) = &base_pages[0];
    assert!(
        (sewing_outline_width_mm(base_body) - 400.0).abs() < 1e-3,
        "base outline width was {}",
        sewing_outline_width_mm(base_body)
    );
    assert!(
        (base_w_pt / PT - 440.0).abs() < 1e-3,
        "base sheet width was {}",
        base_w_pt / PT
    );
    assert!(
        base_body.contains("Size M \\(base\\)"),
        "expected base size label in PDF: {base_body}"
    );
    let base_svg = export::print_pattern_svg(&t).unwrap();
    assert!(
        base_svg.contains("width=\"440.000mm\"") && base_svg.contains("Size M (base)"),
        "expected base size in SVG: {base_svg}"
    );

    // With size L active (+10 mm width -> 410 mm), prints L's exact width and labels it L.
    t.grading
        .as_mut()
        .unwrap()
        .set_active(&group_id, &l_id)
        .unwrap();
    let (l_bytes, _) = pdf(&t, no_cover(Paper::Sheet));
    let l_pages = pages(&objects(&l_bytes));
    let ((l_w_pt, _), l_body) = &l_pages[0];
    assert!(
        (sewing_outline_width_mm(l_body) - 410.0).abs() < 1e-3,
        "L outline width was {}",
        sewing_outline_width_mm(l_body)
    );
    assert!(
        (l_w_pt / PT - 450.0).abs() < 1e-3,
        "L sheet width was {}",
        l_w_pt / PT
    );
    assert!(
        l_body.contains("Size L)") && l_body.contains("410.0"),
        "expected size L label in PDF: {l_body}"
    );
    let l_svg = export::print_pattern_svg(&t).unwrap();
    assert!(
        l_svg.contains("width=\"450.000mm\"") && l_svg.contains("Size L"),
        "expected size L in SVG: {l_svg}"
    );

    // Spanish labels use Talla.
    let (es_bytes, _) = pdf(
        &t,
        PrintOptions {
            language: PrintLanguage::Spanish,
            ..no_cover(Paper::Sheet)
        },
    );
    let es_body = &pages(&objects(&es_bytes))[0].1;
    assert!(
        es_body.contains("Talla L)"),
        "expected Spanish Talla L label: {es_body}"
    );
}

#[test]
fn print_options_size_overrides_active_and_multi_group_labels_each_piece() {
    let mut t = graded_rectangle();
    // Base M is active, but PrintOptions.size requests L (410 mm) or S (390 mm).
    let (l_bytes, _) = pdf(
        &t,
        PrintOptions {
            size: Some("L".into()),
            ..PrintOptions::on(Paper::Sheet)
        },
    );
    let l_pages = pages(&objects(&l_bytes));
    assert!(l_pages[0].1.contains("Size L"), "cover should carry size L");
    assert!((sewing_outline_width_mm(&l_pages[1].1) - 410.0).abs() < 1e-3);
    assert!(l_pages[1].1.contains("Size L)"));

    let (s_bytes, _) = pdf(
        &t,
        PrintOptions {
            size: Some("S".into()),
            ..no_cover(Paper::Sheet)
        },
    );
    let s_body = &pages(&objects(&s_bytes))[0].1;
    assert!(
        (sewing_outline_width_mm(s_body) - 390.0).abs() < 1e-3,
        "S outline width was {}",
        sewing_outline_width_mm(s_body)
    );
    assert!(s_body.contains("Size S)"));

    // Requesting a size that does not exist fails explicitly.
    assert!(
        print_pattern_pdf(
            &t,
            &PrintOptions {
                size: Some("XXXL".into()),
                ..no_cover(Paper::Sheet)
            }
        )
        .is_err()
    );

    // Two pieces in two different size groups: each piece prints in its own group's active size.
    let mut second = t.panels[0].clone();
    second.id = "panel_2".into();
    second.name = "Second".into();
    t.panels.push(second);
    let g = t.grading.as_mut().unwrap();
    let g1 = g.groups[0].id.clone();
    let l_id = g.groups[0]
        .sizes
        .iter()
        .find(|s| s.name == "L")
        .unwrap()
        .id
        .clone();
    g.set_active(&g1, &l_id).unwrap();
    let g2 = g.add_group("Petite", &["PS", "PM"], 1).unwrap();
    g.assign(&["panel_2".into()], &g2).unwrap();

    let (multi_bytes, _) = pdf(&t, no_cover(Paper::Sheet));
    let multi_body = &pages(&objects(&multi_bytes))[0].1;
    assert!(
        multi_body.contains("panel_1 ? panel_1 \\(410.0 ? 600.0 mm\\) ? Size L)"),
        "first piece should be Size L: {multi_body}"
    );
    assert!(
        multi_body.contains("panel_2 ? Second \\(400.0 ? 600.0 mm\\) ? Size PM \\(base\\))"),
        "second piece should be Size PM (base): {multi_body}"
    );
}
