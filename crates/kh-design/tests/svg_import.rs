//! Opening an SVG file as shapes: normal files, what is left out, and every hostile case.
//! All the SVG text here is invented.

use kh_design::{
    Command, Design, DesignError, Editor, Gradient, Item, ItemBody, MAX_SVG_FILE_BYTES, Paint,
    Segment, SvgImport, import_svg,
};

const A4: (i32, i32) = (2100, 2970);

fn open(svg: &str) -> Result<SvgImport, DesignError> {
    import_svg(svg.as_bytes(), A4)
}

fn children(import: &SvgImport) -> &[Item] {
    match &import.item.body {
        ItemBody::Group { children } => children,
        other => panic!("expected a group, got {other:?}"),
    }
}

fn refused(svg: &str) -> DesignError {
    open(svg).expect_err("should be refused")
}

const LOGO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50" width="100" height="50">
  <defs>
    <linearGradient id="g" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/>
    </linearGradient>
    <radialGradient id="r" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#000000" stop-opacity="0.5"/>
    </radialGradient>
  </defs>
  <rect x="0" y="0" width="40" height="50" fill="url(#g)"/>
  <circle cx="70" cy="25" r="20" fill="url(#r)" stroke="#123456" stroke-width="2" opacity="0.5"/>
  <path d="M 10 10 Q 20 0 30 10 C 30 20 20 30 10 30 Z" fill="#00ff00" fill-rule="evenodd"/>
  <polyline points="0,0 100,50" fill="none" stroke="#000" stroke-width="1" stroke-linecap="round" stroke-linejoin="bevel"/>
</svg>"##;

#[test]
fn a_normal_logo_becomes_one_group_of_paths_that_fits_the_page() {
    let import = open(LOGO).expect("opens");
    let kids = children(&import);
    assert_eq!(kids.len(), 4);
    assert!(kids.iter().all(|k| matches!(k.body, ItemBody::Path { .. })));
    assert!(!import.skipped.any());

    let mut editor = Editor::new(Design::new("Logo")).expect("editor");
    editor
        .apply(Command::AddItem {
            item: import.item,
            page: None,
            parent: None,
        })
        .expect("added");
    // One group, one undo step, inside the page and at most 80% of it, centred.
    let page = &editor.design().pages[0];
    assert_eq!(page.items.len(), 1);
    let group = &page.items[0];
    assert!(
        group.w <= 2100 * 8 / 10 + 2 && group.w >= 1600,
        "width {}",
        group.w
    );
    assert!((group.x + group.w / 2 - 1050).abs() <= 2, "centred across");
    assert!((group.y + group.h / 2 - 1485).abs() <= 2, "centred down");
    assert!(editor.undo());
    assert!(editor.design().pages[0].items.is_empty());
    assert!(editor.redo());
    editor.design().check().expect("still a valid design");
}

#[test]
fn curves_gradients_strokes_and_opacity_map_to_existing_types() {
    let import = open(LOGO).expect("opens");
    let kids = children(&import);
    let ItemBody::Path {
        fill: Some(Paint::Gradient(Gradient::Linear { angle, stops })),
        ..
    } = &kids[0].body
    else {
        panic!("first shape has a linear blend: {:?}", kids[0].body);
    };
    assert_eq!(*angle, 0, "left to right");
    assert_eq!(
        (stops[0].offset, stops.last().expect("stop").offset),
        (0, 1000)
    );
    let ItemBody::Path {
        fill: Some(Paint::Gradient(Gradient::Radial { cx, cy, radius, .. })),
        stroke,
        stroke_width,
        ..
    } = &kids[1].body
    else {
        panic!("second shape has a round blend");
    };
    assert_eq!((*cx, *cy, *radius), (500, 500, 500));
    assert!(stroke.is_some() && *stroke_width > 0);
    let ItemBody::Path {
        subpaths,
        fill_rule,
        ..
    } = &kids[2].body
    else {
        panic!()
    };
    assert_eq!(*fill_rule, kh_design::FillRule::Evenodd);
    assert!(subpaths[0].closed);
    assert!(
        subpaths[0]
            .segments
            .iter()
            .any(|s| matches!(s, Segment::Cubic(_)))
    );
    let ItemBody::Path {
        cap, join, fill, ..
    } = &kids[3].body
    else {
        panic!()
    };
    assert_eq!(
        (*cap, *join),
        (kh_design::Cap::Round, kh_design::Join::Bevel)
    );
    assert!(fill.is_none());
}

#[test]
fn words_pictures_and_effects_are_left_out_and_counted() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="100">
      <defs><clipPath id="c"><rect width="10" height="10"/></clipPath>
      <filter id="f"><feGaussianBlur stdDeviation="2"/></filter></defs>
      <text x="5" y="20">Hello</text>
      <text x="5" y="40">World</text>
      <image x="0" y="0" width="10" height="10" xlink:href="data:image/png;base64,iVBORw0KGgo="/>
      <rect width="50" height="50" clip-path="url(#c)" fill="#111111"/>
      <rect x="50" width="50" height="50" filter="url(#f)" fill="#222222"/>
      <path d="M0 0 L 90 90" stroke="#333333" stroke-dasharray="4 2"/>
    </svg>"##;
    let import = open(svg).expect("opens");
    assert_eq!(children(&import).len(), 3);
    assert_eq!(import.skipped.words, 2);
    assert_eq!(import.skipped.pictures, 1);
    assert_eq!(import.skipped.effects, 2);
    assert_eq!(import.skipped.other, 1, "the dashed line");
}

#[test]
fn a_file_with_nothing_drawable_is_refused() {
    let err = refused(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text>Hi</text></svg>"#,
    );
    assert!(matches!(err, DesignError::BadSvg(_)), "{err:?}");
    let err = refused(r#"<html><body/></html>"#);
    assert!(matches!(err, DesignError::BadSvg(_)), "{err:?}");
    assert!(matches!(refused("not xml at all"), DesignError::BadSvg(_)));
    assert!(matches!(refused(""), DesignError::BadSvg(_)));
}

#[test]
fn entities_and_document_types_are_refused() {
    let laughs = r#"<?xml version="1.0"?>
<!DOCTYPE svg [
 <!ENTITY a "lol">
 <!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;">
 <!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;">
 <!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;">
]>
<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="5" height="5"/><title>&d;</title></svg>"#;
    assert!(matches!(refused(laughs), DesignError::BadSvg(_)));
    let external = r#"<!DOCTYPE svg SYSTEM "file:///etc/hostname"><svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1"/></svg>"#;
    assert!(matches!(refused(external), DesignError::BadSvg(_)));
}

fn fan_out(levels: usize, width: usize) -> String {
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="100"><defs><rect id="l0" width="1" height="1"/>"##,
    );
    for level in 1..=levels {
        svg.push_str(&format!(r##"<g id="l{level}">"##));
        for _ in 0..width {
            svg.push_str(&format!(r##"<use xlink:href="#l{}"/>"##, level - 1));
        }
        svg.push_str("</g>");
    }
    svg.push_str(&format!(r##"</defs><use xlink:href="#l{levels}"/></svg>"##));
    svg
}

#[test]
fn use_fan_out_is_refused_before_it_is_expanded() {
    // About 1 KB of text that would become 10^7 shapes.
    let svg = fan_out(7, 10);
    assert!(svg.len() < 2_000);
    let err = refused(&svg);
    assert!(matches!(err, DesignError::OverLimit { .. }), "{err:?}");
    // A small, honest use of `use` still works.
    let ok = fan_out(2, 3);
    assert_eq!(children(&open(&ok).expect("opens")).len(), 9);
}

#[test]
fn patterns_and_style_sheets_cannot_hide_a_fan_out() {
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="100"><defs><pattern id="p" width="10" height="10" patternUnits="userSpaceOnUse">"##,
    );
    for _ in 0..2_000 {
        svg.push_str(r#"<rect width="1" height="1"/>"#);
    }
    svg.push_str("</pattern></defs>");
    for _ in 0..40 {
        svg.push_str(r##"<rect width="10" height="10" fill="url(#p)"/>"##);
    }
    svg.push_str("</svg>");
    assert!(matches!(refused(&svg), DesignError::OverLimit { .. }));

    let mut css = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><style>.a{clip-path:url(#c)}</style><defs><clipPath id="c">"##,
    );
    for _ in 0..2_000 {
        css.push_str(r#"<rect width="1" height="1"/>"#);
    }
    css.push_str("</clipPath></defs>");
    for _ in 0..40 {
        css.push_str(r#"<rect class="a" width="10" height="10"/>"#);
    }
    css.push_str("</svg>");
    assert!(matches!(refused(&css), DesignError::OverLimit { .. }));
}

#[test]
fn things_that_point_at_themselves_are_refused_without_hanging() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10">
      <g id="a"><use xlink:href="#b"/></g><g id="b"><use xlink:href="#a"/></g><use xlink:href="#a"/>
      <pattern id="p" width="5" height="5"><rect width="5" height="5" fill="url(#p)"/></pattern>
      <rect width="5" height="5" fill="url(#p)"/></svg>"##;
    assert!(matches!(refused(svg), DesignError::BadSvg(_)));
}

#[test]
fn a_huge_page_and_a_huge_shape_do_not_get_through_unchecked() {
    let huge_page = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1e12" height="1e12"><rect width="5" height="5"/></svg>"#;
    assert!(matches!(refused(huge_page), DesignError::BadSvg(_)));
    let tiny_page = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1e-9" height="1e-9"><rect width="5" height="5"/></svg>"#;
    assert!(open(tiny_page).is_err());
    // A page that is fine with one shape far outside it: the shape is pulled in, the design stays valid.
    let far = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect x="-1e30" y="-1e30" width="2e30" height="2e30"/><rect width="10" height="10"/></svg>"#;
    let import = open(far).expect("opens");
    let mut editor = Editor::new(Design::new("Far")).expect("editor");
    editor
        .apply(Command::AddItem {
            item: import.item,
            page: None,
            parent: None,
        })
        .expect("added");
    editor.design().check().expect("valid");
}

#[test]
fn a_linked_picture_is_never_read() {
    // A path that exists on every machine this runs on. If it were opened it would become a picture node, so the
    // count of pictures would not change either way: what matters is that nothing is drawn from it and no error.
    for href in [
        "/etc/hosts",
        "../../../etc/hosts",
        "file:///etc/hosts",
        "image.png",
        "http://example.invalid/a.png",
    ] {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="20" height="20">
            <image width="10" height="10" xlink:href="{href}"/><rect width="5" height="5"/></svg>"#
        );
        let import = open(&svg).expect("opens");
        assert_eq!(children(&import).len(), 1, "{href}");
        assert_eq!(import.skipped.pictures, 1, "{href}");
    }
}

#[test]
fn an_embedded_picture_is_counted_but_never_decoded() {
    // About 1.5 MiB of picture text that is not a picture at all. A decoder would fail or take a while.
    let junk = "QUJD".repeat(400_000);
    assert!(junk.len() + 400 < MAX_SVG_FILE_BYTES);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="20" height="20">
        <image width="10" height="10" xlink:href="data:image/png;base64,{junk}"/><rect width="5" height="5"/></svg>"#
    );
    let started = std::time::Instant::now();
    let import = open(&svg).expect("opens");
    assert_eq!(import.skipped.pictures, 1);
    assert_eq!(children(&import).len(), 1);
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn deep_nesting_is_refused_and_does_not_overflow_the_stack() {
    for depth in [100usize, 1_000, 50_000] {
        let mut svg =
            String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">"#);
        svg.push_str(&"<g>".repeat(depth));
        svg.push_str(r#"<rect width="5" height="5"/>"#);
        svg.push_str(&"</g>".repeat(depth));
        svg.push_str("</svg>");
        if svg.len() > MAX_SVG_FILE_BYTES {
            continue;
        }
        let err = refused(&svg);
        assert!(
            matches!(err, DesignError::BadSvg(_) | DesignError::OverLimit { .. }),
            "{depth}: {err:?}"
        );
    }
    let mut ok = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">"#);
    ok.push_str(&"<g transform=\"translate(0.1)\">".repeat(20));
    ok.push_str(r#"<rect width="5" height="5"/>"#);
    ok.push_str(&"</g>".repeat(20));
    ok.push_str("</svg>");
    assert_eq!(
        children(&open(&ok).expect("a sensible depth opens")).len(),
        1
    );
}

#[test]
fn compressed_files_and_big_files_are_refused() {
    let gzip = [0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0, 0xff, 0x03, 0x00];
    assert!(matches!(
        import_svg(&gzip, A4).expect_err("refused"),
        DesignError::BadSvg(_)
    ));
    let big = vec![b' '; MAX_SVG_FILE_BYTES + 1];
    assert!(matches!(
        import_svg(&big, A4).expect_err("refused"),
        DesignError::OverLimit { .. }
    ));
    assert!(matches!(
        import_svg(&[0xff, 0xfe, 0x00, 0x80], A4).expect_err("not text"),
        DesignError::BadSvg(_)
    ));
}

#[test]
fn numbers_that_are_not_finite_never_reach_the_design() {
    let cases = [
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="NaN" height="inf"><rect width="5" height="5"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><path d="M 1e999 0 L 5 5 L 0 5 Z"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><path d="M 0 0 L nan 5 L 0 5 Z"/><rect width="5" height="5"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><g transform="scale(1e38)"><rect width="1e38" height="1e38"/></g><rect width="5" height="5"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1e999" height="10"><rect width="5" height="5"/></svg>"#,
    ];
    for svg in cases {
        match open(svg) {
            Err(_) => {}
            Ok(import) => {
                let mut editor = Editor::new(Design::new("Odd")).expect("editor");
                editor
                    .apply(Command::AddItem {
                        item: import.item,
                        page: None,
                        parent: None,
                    })
                    .expect("added");
                editor.design().check().expect("valid whatever came in");
            }
        }
    }
}

#[test]
fn too_many_shapes_and_too_many_points_are_refused() {
    let mut many =
        String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">"#);
    for i in 0..450 {
        many.push_str(&format!(r#"<rect x="{}" width="1" height="1"/>"#, i % 90));
    }
    many.push_str("</svg>");
    assert!(matches!(refused(&many), DesignError::OverLimit { .. }));

    let mut points = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><path d="M0 0"#,
    );
    for i in 0..6_000 {
        points.push_str(&format!(" L {} {}", i % 100, (i * 7) % 100));
    }
    points.push_str("\"/></svg>");
    let err = refused(&points);
    assert!(matches!(err, DesignError::OverLimit { .. }), "{err:?}");
}

#[test]
fn scripts_and_event_handlers_are_ignored() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)" width="10" height="10">
      <script>alert(1)</script><foreignObject width="5" height="5"><div xmlns="http://www.w3.org/1999/xhtml">x</div></foreignObject>
      <rect width="5" height="5" onclick="alert(2)"/></svg>"#;
    assert_eq!(children(&open(svg).expect("opens")).len(), 1);
}

#[test]
fn bytes_that_are_not_an_svg_never_panic() {
    // A cheap mutation fuzz: flip, cut and repeat parts of a good file. Any answer is fine except a crash.
    let base = LOGO.as_bytes();
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..400 {
        let mut bytes = base.to_vec();
        for _ in 0..(next() % 8) {
            if bytes.is_empty() {
                break;
            }
            let at = (next() as usize) % bytes.len();
            match next() % 4 {
                0 => bytes[at] = next() as u8,
                1 => bytes.truncate(at.max(1)),
                2 => {
                    let end = (at + (next() as usize) % 40).min(bytes.len());
                    let piece = bytes[at..end].to_vec();
                    bytes.splice(at..at, piece);
                }
                _ => {
                    bytes.remove(at);
                }
            }
        }
        let _ = import_svg(&bytes, A4);
        let _ = import_svg(&bytes, (1, 1));
    }
}

#[test]
fn files_that_would_swell_in_memory_are_refused_first() {
    let wrap = |inner: &str| {
        format!("<svg xmlns='http://www.w3.org/2000/svg' width='100' height='100'>{inner}</svg>")
    };
    let long_path = "L1 1".repeat(60_000);
    let cases = [
        wrap("<marker id='m'><rect width='1' height='1'/></marker><path d='M0 0L1 1'/>"),
        wrap(&format!(
            "<defs><path id='p' d='M0 0{long_path}'/></defs>{}",
            "<use href='#p'/>".repeat(19_000)
        )),
        wrap(&format!(
            "<g stroke-dasharray='{}'><rect width='1' height='1'/></g>",
            "1 ".repeat(2_000)
        )),
        wrap(&format!(
            "<style>{}</style><rect width='1' height='1'/>",
            ".a{fill:red}".repeat(5_000)
        )),
    ];
    for svg in cases {
        assert!(import_svg(svg.as_bytes(), A4).is_err());
    }
}

#[test]
fn gradient_chains_and_catch_all_styles_are_counted() {
    let wrap = |inner: String| {
        format!("<svg xmlns='http://www.w3.org/2000/svg' width='100' height='100'>{inner}</svg>")
    };
    let gradients = wrap(format!(
        "<linearGradient id='b'>{}</linearGradient>{}",
        "<stop offset='0'/>".repeat(500),
        "<linearGradient href='#b'/>".repeat(500)
    ));
    let styled = wrap(format!(
        "<clipPath id='c'>{}</clipPath><style>*{{clip-path:url(#c)}}</style>{}",
        "<rect width='1' height='1'/>".repeat(20),
        "<path d='M0 0L1 1'/>".repeat(5_000)
    ));
    for svg in [gradients, styled] {
        let why = import_svg(svg.as_bytes(), A4)
            .expect_err("refused")
            .to_string();
        assert!(why.contains("copies"), "{why}");
    }
}
