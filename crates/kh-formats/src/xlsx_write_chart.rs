//! Native charts: one drawing part per sheet that has charts, one chart part per chart.
//!
//! A chart reads its labels and values from cells of its sheet, so editing the cells moves the
//! chart, and carries a cached copy so a viewer that does not recalculate still draws it. Only
//! the five brand shades are used, so every chart looks like it belongs to Kola Hub.

use crate::xlsx_write::{
    Calculated, SavedValue, WriteBook, WriteCell, WriteValue, XlsxWriteError, strip_forbidden,
};
use crate::xlsx_write_pkg::{cell_ref, column_letters, esc};
use crate::xlsx_write_table::serial_to_iso;

const CHART_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const DRAW_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const SPREAD_DRAW_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// The brand shades, in the order series take them.
const PALETTE: [&str; 5] = ["35B544", "2A8A34", "424242", "FBDF64", "E1F4E4"];
const LABEL_COLOUR: &str = "424242";
const LABEL_SIZE: u32 = 900;
/// Most series one chart carries: one per brand shade.
pub const MAX_SERIES: usize = PALETTE.len();
/// Most points one chart draws, so a chart stays readable and its part small.
const MAX_POINTS: usize = 2_000;
const CHART_ROWS_HIGH: usize = 18;
const CHART_ROW_STEP: usize = 20;
const CHART_COLUMNS_WIDE: usize = 8;

/// The kind of chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartKind {
    /// Upright bars.
    Bar,
    /// Lines with points.
    Line,
    /// A pie of one series.
    Pie,
    /// A ring of one series.
    Donut,
    /// Filled areas.
    Area,
    /// Bars piled on one another.
    StackedBar,
    /// Points placed by a number on each axis. The label column must hold numbers.
    Scatter,
}

/// A chart over a block of rows of one sheet. Rows and columns count from zero. When `header_row`
/// is `Some(r)`, row `r` names the series; when `None`, series are named `Series 1`, `Series 2`...
#[derive(Debug, Clone)]
pub struct WriteChart {
    /// Index of the sheet the data is on and the chart is drawn beside.
    pub sheet: usize,
    /// The kind.
    pub kind: ChartKind,
    /// A title above the chart.
    pub title: Option<String>,
    /// A title under the horizontal axis.
    pub x_title: Option<String>,
    /// A title beside the vertical axis.
    pub y_title: Option<String>,
    /// The column holding the labels.
    pub label_col: usize,
    /// The columns holding the values, at most [`MAX_SERIES`].
    pub series_cols: Vec<usize>,
    /// Optional header row naming each series. `Some(0)` is the top row.
    pub header_row: Option<usize>,
    /// First data row.
    pub first_row: usize,
    /// Last data row, included.
    pub last_row: usize,
}

/// A number from a cell, if it holds one.
fn number_at(
    cell: Option<&WriteCell>,
    calc: &Calculated,
    at: (usize, usize, usize),
) -> Option<f64> {
    match &cell?.value {
        WriteValue::Number(n) | WriteValue::Date(n) => Some(*n),
        WriteValue::Formula { saved, .. } => match saved {
            Some(SavedValue::Number(n)) => Some(*n),
            Some(_) => None,
            None => match calc.get(at.0, at.1, at.2) {
                Some(SavedValue::Number(n)) => Some(*n),
                _ => None,
            },
        },
        _ => None,
    }
}

fn label_at(cell: Option<&WriteCell>, calc: &Calculated, at: (usize, usize, usize)) -> String {
    let Some(cell) = cell else {
        return String::new();
    };
    let saved = |v: &SavedValue| match v {
        SavedValue::Number(n) => n.to_string(),
        SavedValue::Text(t) => strip_forbidden(t),
        SavedValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        SavedValue::Error(e) => e.clone(),
    };
    match &cell.value {
        WriteValue::Text(t) => strip_forbidden(t),
        WriteValue::Number(n) => n.to_string(),
        WriteValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        WriteValue::Date(n) => serial_to_iso(*n).unwrap_or_else(|| n.to_string()),
        WriteValue::Formula { saved: Some(v), .. } => saved(v),
        WriteValue::Formula { saved: None, .. } => {
            calc.get(at.0, at.1, at.2).map(saved).unwrap_or_default()
        }
        WriteValue::Empty => String::new(),
    }
}

/// The data a chart draws, read from the cells.
struct Data {
    labels: Vec<String>,
    series: Vec<(String, usize, Vec<Option<f64>>)>,
}

impl WriteChart {
    pub(crate) fn validate(&self, book: &WriteBook) -> Result<(), XlsxWriteError> {
        let bad = |why: &str| Err(XlsxWriteError::BadChart(why.to_owned()));
        let Some(sheet) = book.sheets.get(self.sheet) else {
            return bad("it names a sheet that is not there");
        };
        if self.series_cols.is_empty() || self.series_cols.len() > MAX_SERIES {
            return bad("it needs between one and five columns of values");
        }
        if matches!(self.kind, ChartKind::Pie | ChartKind::Donut) && self.series_cols.len() != 1 {
            return bad("a pie or ring shows one column of values");
        }
        if let Some(header) = self.header_row
            && header >= sheet.rows.len()
        {
            return bad("its header row is outside the sheet");
        }
        if self.last_row < self.first_row || self.last_row >= sheet.rows.len() {
            return bad("its rows are outside the sheet");
        }
        if self.last_row - self.first_row >= MAX_POINTS {
            return bad("it has too many points to read");
        }
        let mut columns = self.series_cols.clone();
        columns.push(self.label_col);
        if columns.iter().any(|&c| c >= crate::xlsx_write::MAX_COLUMNS) {
            return bad("its columns are outside the sheet");
        }
        Ok(())
    }

    fn data(&self, book: &WriteBook, calc: &Calculated) -> Result<Data, XlsxWriteError> {
        let sheet = &book.sheets[self.sheet];
        let cell = |r: usize, c: usize| sheet.rows.get(r).and_then(|row| row.get(c));
        let rows = self.first_row..=self.last_row;
        let labels: Vec<String> = rows
            .clone()
            .map(|r| {
                label_at(
                    cell(r, self.label_col),
                    calc,
                    (self.sheet, r, self.label_col),
                )
            })
            .collect();
        let mut series = Vec::new();
        for (i, &col) in self.series_cols.iter().enumerate() {
            let name = match self
                .header_row
                .map(|h| label_at(cell(h, col), calc, (self.sheet, h, col)))
            {
                Some(n) if !n.is_empty() => n,
                _ => format!("Series {}", i + 1),
            };
            let values: Vec<Option<f64>> = rows
                .clone()
                .map(|r| number_at(cell(r, col), calc, (self.sheet, r, col)))
                .collect();
            if values.iter().all(Option::is_none) {
                return Err(XlsxWriteError::BadChart(format!(
                    "column {name} holds no numbers"
                )));
            }
            series.push((name, col, values));
        }
        let data = Data { labels, series };
        if self.kind == ChartKind::Scatter && data.x_numbers().is_none() {
            return Err(XlsxWriteError::BadChart(
                "a scatter chart needs numbers for its labels".into(),
            ));
        }
        Ok(data)
    }
}

impl Data {
    fn x_numbers(&self) -> Option<Vec<f64>> {
        self.labels
            .iter()
            .map(|l| l.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
            .collect()
    }
}

/// A sheet name as a formula reference writes it.
fn quoted(sheet: &str) -> String {
    format!("'{}'", sheet.replace('\'', "''"))
}

fn range(sheet: &str, col: usize, first: usize, last: usize) -> String {
    let c = column_letters(col);
    format!("{}!${c}${}:${c}${}", quoted(sheet), first + 1, last + 1)
}

fn title_xml(text: &str) -> String {
    format!(
        r#"<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title>"#,
        esc(text)
    )
}

fn labels_xml() -> String {
    format!(
        r#"<c:dLbls><c:spPr><a:noFill/></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{LABEL_SIZE}"><a:solidFill><a:srgbClr val="{LABEL_COLOUR}"/></a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr><c:showLegendKey val="0"/><c:showVal val="1"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls>"#
    )
}

fn numeric_ref(
    tag: &str,
    sheet: &str,
    col: usize,
    spec: &WriteChart,
    values: &[Option<f64>],
) -> String {
    let mut out = format!(
        r#"<c:{tag}><c:numRef><c:f>{}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>"#,
        esc(&range(sheet, col, spec.first_row, spec.last_row)),
        values.len()
    );
    for (n, v) in values.iter().enumerate() {
        if let Some(v) = v {
            out.push_str(&format!(r#"<c:pt idx="{n}"><c:v>{v}</c:v></c:pt>"#));
        }
    }
    out.push_str(&format!("</c:numCache></c:numRef></c:{tag}>"));
    out
}

fn series_xml(spec: &WriteChart, data: &Data, sheet: &str, i: usize) -> String {
    let (name, col, values) = &data.series[i];
    let scatter = spec.kind == ChartKind::Scatter;
    let cats = if scatter {
        let xs: Vec<Option<f64>> = data
            .x_numbers()
            .unwrap_or_default()
            .into_iter()
            .map(Some)
            .collect();
        numeric_ref("xVal", sheet, spec.label_col, spec, &xs)
    } else {
        let mut cats = format!(
            r#"<c:cat><c:strRef><c:f>{}</c:f><c:strCache><c:ptCount val="{}"/>"#,
            esc(&range(sheet, spec.label_col, spec.first_row, spec.last_row)),
            data.labels.len()
        );
        for (n, l) in data.labels.iter().enumerate() {
            cats.push_str(&format!(r#"<c:pt idx="{n}"><c:v>{}</c:v></c:pt>"#, esc(l)));
        }
        cats.push_str("</c:strCache></c:strRef></c:cat>");
        cats
    };
    let vals = numeric_ref(
        if scatter { "yVal" } else { "val" },
        sheet,
        *col,
        spec,
        values,
    );
    let title = match spec.header_row {
        Some(h) => format!(
            r#"<c:tx><c:strRef><c:f>{}</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx>"#,
            esc(&format!("{}!{}", quoted(sheet), absolute(*col, h))),
            esc(name)
        ),
        None => format!(r#"<c:tx><c:v>{}</c:v></c:tx>"#, esc(name)),
    };
    let colour = PALETTE[i % PALETTE.len()];
    let fill = format!(r#"<a:solidFill><a:srgbClr val="{colour}"/></a:solidFill>"#);
    // The outline keeps the palest shade visible on white.
    let edge = r#"<a:ln w="9525"><a:solidFill><a:srgbClr val="424242"/></a:solidFill></a:ln>"#;
    let paint = match spec.kind {
        ChartKind::Line => format!(
            r#"<c:spPr><a:ln w="28575" cap="rnd">{fill}<a:round/></a:ln></c:spPr><c:marker><c:symbol val="circle"/><c:size val="6"/><c:spPr>{fill}{edge}</c:spPr></c:marker>"#
        ),
        ChartKind::Bar | ChartKind::StackedBar => {
            format!(r#"<c:spPr>{fill}{edge}</c:spPr><c:invertIfNegative val="0"/>"#)
        }
        ChartKind::Area => format!(r#"<c:spPr>{fill}{edge}</c:spPr>"#),
        ChartKind::Scatter => format!(
            r#"<c:spPr><a:ln w="19050"><a:noFill/></a:ln></c:spPr><c:marker><c:symbol val="circle"/><c:size val="7"/><c:spPr>{fill}{edge}</c:spPr></c:marker>"#
        ),
        ChartKind::Pie | ChartKind::Donut => (0..data.labels.len())
            .map(|n| {
                let c = PALETTE[n % PALETTE.len()];
                format!(
                    r#"<c:dPt><c:idx val="{n}"/><c:bubble3D val="0"/><c:spPr><a:solidFill><a:srgbClr val="{c}"/></a:solidFill><a:ln w="12700"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:ln></c:spPr></c:dPt>"#
                )
            })
            .collect(),
    };
    let tail = if scatter {
        r#"<c:smooth val="0"/>"#
    } else {
        ""
    };
    format!(
        r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/>{title}{paint}{}{cats}{vals}{tail}</c:ser>"#,
        labels_xml()
    )
}

fn absolute(col: usize, row: usize) -> String {
    let at = cell_ref(col, row);
    let letters = column_letters(col);
    format!("${letters}${}", &at[letters.len()..])
}

fn axes(spec: &WriteChart) -> String {
    let x_title = spec.x_title.as_deref().map(title_xml).unwrap_or_default();
    let y_title = spec.y_title.as_deref().map(title_xml).unwrap_or_default();
    if spec.kind == ChartKind::Scatter {
        return format!(
            r#"<c:valAx><c:axId val="111"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/>{x_title}<c:numFmt formatCode="General" sourceLinked="0"/><c:tickLblPos val="nextTo"/><c:crossAx val="222"/><c:crosses val="autoZero"/><c:crossBetween val="midCat"/></c:valAx><c:valAx><c:axId val="222"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorGridlines/>{y_title}<c:numFmt formatCode="General" sourceLinked="0"/><c:tickLblPos val="nextTo"/><c:crossAx val="111"/><c:crosses val="autoZero"/><c:crossBetween val="midCat"/></c:valAx>"#
        );
    }
    format!(
        r#"<c:catAx><c:axId val="111"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/>{x_title}<c:numFmt formatCode="General" sourceLinked="0"/><c:tickLblPos val="nextTo"/><c:crossAx val="222"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/></c:catAx><c:valAx><c:axId val="222"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorGridlines/>{y_title}<c:numFmt formatCode="General" sourceLinked="1"/><c:tickLblPos val="nextTo"/><c:crossAx val="111"/><c:crosses val="autoZero"/></c:valAx>"#
    )
}

/// The chart part for `spec`.
pub(crate) fn chart_xml(
    spec: &WriteChart,
    book: &WriteBook,
    calc: &Calculated,
) -> Result<String, XlsxWriteError> {
    let data = spec.data(book, calc)?;
    let sheet = &book.sheets[spec.sheet].name;
    let series: String = (0..data.series.len())
        .map(|i| series_xml(spec, &data, sheet, i))
        .collect();
    let ids = r#"<c:axId val="111"/><c:axId val="222"/>"#;
    let plot = match spec.kind {
        ChartKind::Bar => format!(
            r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>{series}{ids}</c:barChart>{}"#,
            axes(spec)
        ),
        ChartKind::StackedBar => format!(
            r#"<c:barChart><c:barDir val="col"/><c:grouping val="stacked"/><c:varyColors val="0"/>{series}<c:overlap val="100"/>{ids}</c:barChart>{}"#,
            axes(spec)
        ),
        ChartKind::Line => format!(
            r#"<c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>{series}<c:marker val="1"/>{ids}</c:lineChart>{}"#,
            axes(spec)
        ),
        ChartKind::Area => format!(
            r#"<c:areaChart><c:grouping val="standard"/><c:varyColors val="0"/>{series}{ids}</c:areaChart>{}"#,
            axes(spec)
        ),
        ChartKind::Scatter => format!(
            r#"<c:scatterChart><c:scatterStyle val="lineMarker"/><c:varyColors val="0"/>{series}{ids}</c:scatterChart>{}"#,
            axes(spec)
        ),
        ChartKind::Pie => format!(r#"<c:pieChart><c:varyColors val="1"/>{series}</c:pieChart>"#),
        ChartKind::Donut => format!(
            r#"<c:doughnutChart><c:varyColors val="1"/>{series}<c:holeSize val="55"/></c:doughnutChart>"#
        ),
    };
    let title = match &spec.title {
        Some(t) => format!(r#"{}<c:autoTitleDeleted val="0"/>"#, title_xml(t)),
        None => r#"<c:autoTitleDeleted val="1"/>"#.to_string(),
    };
    let legend = if data.series.len() > 1 || matches!(spec.kind, ChartKind::Pie | ChartKind::Donut)
    {
        r#"<c:legend><c:legendPos val="b"/><c:overlay val="0"/></c:legend>"#
    } else {
        ""
    };
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="{CHART_NS}" xmlns:a="{DRAW_NS}" xmlns:r="{REL_NS}"><c:roundedCorners val="0"/><c:chart>{title}<c:plotArea><c:layout/>{plot}</c:plotArea>{legend}<c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart></c:chartSpace>"#
    ))
}

/// The drawing part for one sheet: charts sit to the right of the data, stacked down.
pub(crate) fn drawing_xml(columns: usize, count: usize) -> String {
    let mut s = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="{SPREAD_DRAW_NS}" xmlns:a="{DRAW_NS}">"#
    );
    let left = columns + 1;
    for i in 0..count {
        let top = i * CHART_ROW_STEP;
        s.push_str(&format!(
            r#"<xdr:twoCellAnchor><xdr:from><xdr:col>{left}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{top}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>{}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="{}" name="Chart {}"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="{CHART_NS}"><c:chart xmlns:c="{CHART_NS}" xmlns:r="{REL_NS}" r:id="rId{}"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>"#,
            left + CHART_COLUMNS_WIDE,
            top + CHART_ROWS_HIGH,
            i + 2,
            i + 1,
            i + 1
        ));
    }
    s.push_str("</xdr:wsDr>");
    s
}

/// `rId{n}` points at `../charts/chart{first + n - 1}.xml`.
pub(crate) fn drawing_rels(first_chart: usize, count: usize) -> String {
    let mut s = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}">"#
    );
    for n in 1..=count {
        s.push_str(&format!(
            r#"<Relationship Id="rId{n}" Type="{REL_NS}/chart" Target="../charts/chart{}.xml"/>"#,
            first_chart + n - 1
        ));
    }
    s.push_str("</Relationships>");
    s
}
