use super::*;

fn minimal_png_base64() -> &'static str {
    // 1x1 solid red PNG.
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="
}

fn minimal_svg(body: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2100 2970" width="2100" height="2970">
        <defs/>
        <rect x="0" y="0" width="2100" height="2970" fill="#ffffff"/>
        {body}
        </svg>"##
    )
}

fn pdf_text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| if b.is_ascii() { char::from(*b) } else { '?' })
        .collect()
}

fn count_substr(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

fn has_image_xobject(raw: &str) -> bool {
    raw.contains("/Subtype/Image") || raw.contains("/Subtype /Image")
}

#[test]
fn vector_shapes_gradients_groups_rotation_opacity_and_text_render() {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2100 2970" width="2100" height="2970">
        <defs>
          <linearGradient id="g1" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0" stop-color="#1b7f4e" stop-opacity="1"/>
            <stop offset="1" stop-color="#f2c94c" stop-opacity="0.8"/>
          </linearGradient>
          <radialGradient id="g2" cx="0.5" cy="0.5" r="0.5">
            <stop offset="0" stop-color="#ffffff" stop-opacity="1"/>
            <stop offset="1" stop-color="#1b7f4e" stop-opacity="0.5"/>
          </radialGradient>
          <clipPath id="c1"><rect x="100" y="100" width="1800" height="400"/></clipPath>
        </defs>
        <rect x="0" y="0" width="2100" height="2970" fill="#ffffff"/>
        <rect x="100" y="600" width="600" height="300" fill="url(#g1)" stroke="#111111" stroke-width="10"/>
        <g transform="rotate(15 1200 750)" opacity="0.7">
          <ellipse cx="1200" cy="750" rx="200" ry="120" fill="url(#g2)"/>
          <path d="M 1000 1000 C 1100 900 1300 900 1400 1000 L 1400 1200 Z" fill="#1b7f4e" fill-opacity="0.5"/>
        </g>
        <g clip-path="url(#c1)">
          <text x="100" y="250" fill="#111111" font-family="Poppins, sans-serif" font-size="120" font-weight="600">
            <tspan x="100" y="250">Market Day</tspan>
            <tspan x="100" y="400">Saturday morning</tspan>
          </text>
        </g>
        <text x="100" y="1500" fill="#222222" font-family="Poppins" font-size="80" font-weight="400">
          <tspan x="100" y="1500">Fresh fruit and vegetables</tspan>
        </text>
        <image x="100" y="1700" width="400" height="400" href="data:image/png;base64,{png}"/>
        </svg>"##,
        png = minimal_png_base64()
    );

    let mut writer = PdfWriter::new();
    writer.add_page(&svg, 2100, 2970).expect("page");
    let bytes = writer.finish().expect("finish");
    assert!(bytes.starts_with(b"%PDF-"));

    let raw = pdf_text(&bytes);
    // Embedded subset fonts (Poppins Regular + SemiBold) and ToUnicode for extractable text.
    assert!(raw.contains("/FontDescriptor"), "has font descriptor");
    assert!(raw.contains("/FontFile2"), "has embedded TrueType subset");
    assert!(
        raw.contains("/ToUnicode"),
        "has ToUnicode map for text extraction"
    );
    assert!(raw.contains("Poppins"), "uses embedded Poppins font");
    // Gradient shading and image XObject.
    assert!(raw.contains("/Shading"), "has gradient shading");
    assert!(has_image_xobject(&raw), "has embedded image");
    if let Ok(path) = std::env::var("KH_TEST_SAMPLE_PDF") {
        std::fs::write(path, &bytes).expect("write sample");
    }
}

#[test]
fn adjusted_picture_crop_turn_flip_and_tone_filter_render() {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2100 2970" width="2100" height="2970">
        <defs>
          <clipPath id="pic-c"><rect x="200" y="200" width="600" height="400"/></clipPath>
          <filter id="pic-c-tone" x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB">
            <feColorMatrix type="matrix" values="0.299 0.587 0.114 0 0 0.299 0.587 0.114 0 0 0.299 0.587 0.114 0 0 0 0 0 1 0"/>
            <feComponentTransfer>
              <feFuncR type="linear" slope="1.2" intercept="0.05"/>
              <feFuncG type="linear" slope="1.2" intercept="0.05"/>
              <feFuncB type="linear" slope="1.2" intercept="0.05"/>
            </feComponentTransfer>
          </filter>
        </defs>
        <rect x="0" y="0" width="2100" height="2970" fill="#ffffff"/>
        <g clip-path="url(#pic-c)">
          <svg x="200" y="200" width="600" height="400" viewBox="0.1 0.1 0.8 0.8" preserveAspectRatio="xMidYMid slice" overflow="hidden">
            <image x="0" y="0" width="1" height="1" href="data:image/png;base64,{png}" transform="matrix(0 1 1 0 0 0)" filter="url(#pic-c-tone)"/>
          </svg>
        </g>
        </svg>"##,
        png = minimal_png_base64()
    );
    let mut writer = PdfWriter::new();
    writer
        .add_page(&svg, 2100, 2970)
        .expect("adjusted picture page");
    let bytes = writer.finish().expect("finish");
    let raw = pdf_text(&bytes);
    assert!(has_image_xobject(&raw), "rendered filtered picture");
}

#[test]
fn two_different_page_sizes_have_exact_media_boxes_and_share_fonts() {
    let page1 = minimal_svg(
        r#"<text x="100" y="200" font-family="Poppins" font-size="80" font-weight="400">Page one A4</text>"#,
    );
    let page2 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2100 1480" width="2100" height="1480">
        <rect x="0" y="0" width="2100" height="1480" fill="#ffffff"/>
        <text x="100" y="200" font-family="Poppins" font-size="80" font-weight="400">Page two A5 landscape</text>
        </svg>"##;

    let mut writer = PdfWriter::new();
    writer.add_page(&page1, 2100, 2970).expect("a4 portrait");
    writer.add_page(page2, 2100, 1480).expect("a5 landscape");
    assert_eq!(writer.pages(), 2);
    let bytes = writer.finish().expect("finish");
    let raw = pdf_text(&bytes);
    // Exact MediaBoxes: 2100*72/254 = 595.2756, 2970*72/254 = 841.8898, 1480*72/254 = 419.5276.
    assert!(raw.contains("595.27"), "A4 width in points");
    assert!(
        raw.contains("841.88") || raw.contains("841.89"),
        "A4 height in points"
    );
    assert!(
        raw.contains("419.52") || raw.contains("419.53"),
        "A5 height in points"
    );
    // Only one FontFile2 (Poppins Regular shared across both pages, not duplicated).
    assert_eq!(
        count_substr(&raw, "/FontFile2"),
        1,
        "font must not be repeated per page"
    );
}

#[test]
fn missing_glyphs_are_reported_never_dropped_silently() {
    let svg = minimal_svg(
        r#"<text x="100" y="200" font-family="Poppins" font-size="80">Hello 🎉 world 漢</text>"#,
    );
    let mut writer = PdfWriter::new();
    let err = writer.add_page(&svg, 2100, 2970).expect_err("refused");
    match err {
        DesignError::UnsupportedText(chars) => {
            assert!(chars.contains('🎉'), "mentions emoji: {chars}");
            assert!(chars.contains('漢'), "mentions CJK char: {chars}");
        }
        other => panic!("expected UnsupportedText, got {other:?}"),
    }
}

#[test]
fn page_count_and_size_limits_are_enforced() {
    assert!(PdfWriter::new().finish().is_err(), "zero pages");
    let mut writer = PdfWriter::new();
    let svg = minimal_svg("");
    assert!(writer.add_page(&svg, 0, 100).is_err());
    assert!(writer.add_page(&svg, 100, MAX_EXTENT + 1).is_err());
}

#[test]
fn hostile_svgs_are_refused_without_panicking_or_reading_files() {
    let mut writer = PdfWriter::new();

    // DTD / billion laughs.
    let dtd = r#"<!DOCTYPE svg [ <!ENTITY a "lol"> ]><svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="5" height="5"/></svg>"#;
    assert!(writer.add_page(dtd, 2100, 2970).is_err());

    // Deep nesting.
    let deep = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{}<rect width="5" height="5"/>{}</svg>"#,
        "<g>".repeat(120),
        "</g>".repeat(120)
    );
    assert!(writer.add_page(&deep, 2100, 2970).is_err());

    // Use fan-out bomb.
    let mut fan = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="100"><defs><rect id="l0" width="1" height="1"/>"##,
    );
    for level in 1..=6 {
        fan.push_str(&format!(r##"<g id="l{level}">"##));
        for _ in 0..10 {
            fan.push_str(&format!(r##"<use xlink:href="#l{}"/>"##, level - 1));
        }
        fan.push_str("</g>");
    }
    fan.push_str(r##"</defs><use xlink:href="#l6"/></svg>"##);
    assert!(writer.add_page(&fan, 2100, 2970).is_err());

    // Invalid XML, empty string, non-SVG root, zero size.
    for bad in [
        "",
        "not xml",
        "<html><body/></html>",
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0"/>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1e12" height="1e12"/>"#,
    ] {
        assert!(writer.add_page(bad, 2100, 2970).is_err(), "{bad}");
    }

    // Unsupported embedded data URL MIME (nested SVG bomb).
    let svg_in_img = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <image width="50" height="50" href="data:image/svg+xml;base64,PHN2Zy8+"/>
        </svg>"#;
    assert!(writer.add_page(svg_in_img, 2100, 2970).is_err());

    // PNG decompression bomb header (65535 x 65535).
    let mut bomb_png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bomb_png.extend_from_slice(&13u32.to_be_bytes());
    bomb_png.extend_from_slice(b"IHDR");
    bomb_png.extend_from_slice(&65_535u32.to_be_bytes());
    bomb_png.extend_from_slice(&65_535u32.to_be_bytes());
    bomb_png.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
    assert!(check_png(&bomb_png).is_err());

    // File path or network href is never read (resolve_string returns None).
    let external_href = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <image width="50" height="50" href="/etc/hosts"/>
        <image width="50" height="50" href="http://example.invalid/pic.png"/>
        <rect width="10" height="10" fill="#1b7f4e"/>
        </svg>"##;
    writer
        .add_page(external_href, 2100, 2970)
        .expect("ignores external href");
    let bytes = writer.finish().expect("finish");
    assert!(!has_image_xobject(&pdf_text(&bytes)));
}

#[test]
fn bulk_500_pages_shares_fonts_and_enforces_page_limit() {
    let mut writer = PdfWriter::new();
    for i in 1..=MAX_PDF_PAGES {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2970 2100" width="2970" height="2100">
            <rect x="0" y="0" width="2970" height="2100" fill="#ffffff"/>
            <rect x="120" y="120" width="2730" height="1860" fill="none" stroke="#1b7f4e" stroke-width="18"/>
            <text x="1485" y="650" fill="#1b7f4e" font-family="Poppins" font-size="120" font-weight="600" text-anchor="middle">Certificate of Completion</text>
            <text x="1485" y="1100" fill="#111111" font-family="Poppins" font-size="96" font-weight="400" text-anchor="middle">Participant {i:03}</text>
            </svg>"##
        );
        writer.add_page(&svg, 2970, 2100).expect("bulk page");
    }
    assert_eq!(writer.pages(), MAX_PDF_PAGES);
    assert!(
        writer.add_page(&minimal_svg(""), 2970, 2100).is_err(),
        "page 501 refused"
    );
    let bytes = writer.finish().expect("finish 500 pages");
    let raw = pdf_text(&bytes);
    assert_eq!(
        count_substr(&raw, "/FontFile2"),
        2,
        "Poppins Regular and SemiBold embedded once across all 500 pages"
    );
    eprintln!("BULK_500_BYTES={}", bytes.len());
}

#[test]
fn refuses_too_many_pixels_and_too_many_effects_on_a_page() {
    let mut pictures = PagePictures::default();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend(6000u32.to_be_bytes());
    png.extend(6000u32.to_be_bytes());
    let png = std::sync::Arc::new(png);
    assert!(pictures.take("image/png", png.clone()).is_ok());
    assert!(pictures.take("image/png", png.clone()).is_ok());
    assert!(pictures.take("image/png", png).is_err());

    let filtered =
        r#"<g filter="url(#f)"><rect width="5" height="5"/></g>"#.repeat(MAX_PDF_PAGE_FILTERS + 1);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><filter id="f"><feGaussianBlur stdDeviation="1"/></filter>{filtered}</svg>"#
    );
    assert!(PdfWriter::new().add_page(&svg, 2100, 2970).is_err());
}
