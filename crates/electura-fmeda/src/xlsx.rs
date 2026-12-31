//! A small writer of spreadsheets (Office Open XML), with formulas and their values.

use std::collections::BTreeSet;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    Title,
    Head,
    /// Up to three decimals.
    Number,
    Exponent,
    /// Text over several lines.
    Wrap,
    Bold,
    Good,
    Bad,
    Open,
}

#[derive(Clone, Debug)]
pub enum Value {
    Text(String),
    Number(f64),
    /// A formula without `=`, and what comes out of it.
    Formula(String, f64),
}

/// One worksheet. Rows and columns count from 1.
pub struct Sheet {
    name: String,
    rows: Vec<Vec<Option<(Value, Look)>>>,
    widths: Vec<f64>,
    /// Rows above this one stay in view.
    pub freeze: usize,
}

pub fn column(n: usize) -> String {
    let (mut n, mut out) = (n, String::new());
    while n > 0 {
        out.insert(0, (b'A' + ((n - 1) % 26) as u8) as char);
        n = (n - 1) / 26;
    }
    out
}

pub fn cell(col: usize, row: usize) -> String {
    format!("{}{row}", column(col))
}

impl Sheet {
    pub fn new(name: &str, widths: &[f64]) -> Sheet {
        Sheet { name: name.to_string(), rows: vec![], widths: widths.to_vec(), freeze: 0 }
    }

    /// The number of the row that comes next.
    pub fn next(&self) -> usize {
        self.rows.len() + 1
    }

    pub fn row(&mut self, cells: Vec<Option<(Value, Look)>>) -> usize {
        self.rows.push(cells);
        self.rows.len()
    }

    pub fn texts(&mut self, cells: &[&str], look: Look) -> usize {
        self.row(cells.iter().map(|c| text(c, look)).collect())
    }

    /// The name of the sheet in a formula.
    pub fn quoted(&self) -> String {
        format!("'{}'", self.name.replace('\'', "''"))
    }
}

pub fn text(s: &str, look: Look) -> Option<(Value, Look)> {
    (!s.is_empty()).then(|| (Value::Text(s.to_string()), look))
}

pub fn number(x: f64, look: Look) -> Option<(Value, Look)> {
    x.is_finite().then_some((Value::Number(x), look))
}

pub fn formula(f: String, value: f64, look: Look) -> Option<(Value, Look)> {
    Some((Value::Formula(f, value), look))
}

/// Names that a spreadsheet accepts: at most 31 letters, none of `[]:*?/\`, each one once.
pub fn sheet_names<'a>(wanted: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut used = BTreeSet::new();
    let short = |s: &str, n: usize| s.chars().take(n).collect::<String>().trim().to_string();
    wanted
        .into_iter()
        .map(|w| {
            let clean: String = w.chars().map(|c| if "[]:*?/\\".contains(c) || c.is_control() { ' ' } else { c }).collect();
            let clean = clean.trim_matches(|c: char| c == '\'' || c.is_whitespace());
            let base = if clean.is_empty() { "Sheet" } else { clean };
            let mut name = short(base, 31);
            let mut n = 2;
            while !used.insert(name.to_lowercase()) {
                name = format!("{} {n}", short(base, 27));
                n += 1;
            }
            name
        })
        .collect()
}

/// Escaped text; characters that XML does not allow are left out.
fn xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\n' | '\t' => out.push(c),
            c if c.is_control() || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

const LOOKS: [Look; 10] = [Look::Plain, Look::Title, Look::Head, Look::Number, Look::Exponent, Look::Wrap, Look::Bold, Look::Good, Look::Bad, Look::Open];

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="0.###"/></numFmts><fonts count="3"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="16"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="6"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFE4E9F0"/></patternFill></fill><fill><patternFill patternType="solid"><fgColor rgb="FFD5EEDC"/></patternFill></fill><fill><patternFill patternType="solid"><fgColor rgb="FFF8D7D5"/></patternFill></fill><fill><patternFill patternType="solid"><fgColor rgb="FFFBEBC8"/></patternFill></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf/></cellStyleXfs><cellXfs count="10"><xf applyAlignment="1"><alignment vertical="top"/></xf><xf fontId="1" applyFont="1"/><xf fontId="2" fillId="2" applyFont="1" applyFill="1" applyAlignment="1"><alignment vertical="center" wrapText="1"/></xf><xf numFmtId="164" applyNumberFormat="1" applyAlignment="1"><alignment vertical="top"/></xf><xf numFmtId="11" applyNumberFormat="1" applyAlignment="1"><alignment vertical="top"/></xf><xf applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf><xf fontId="2" applyFont="1"/><xf fontId="2" fillId="3" applyFont="1" applyFill="1"/><xf fontId="2" fillId="4" applyFont="1" applyFill="1"/><xf fontId="2" fillId="5" applyFont="1" applyFill="1"/></cellXfs></styleSheet>"#;

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn sheet_xml(s: &Sheet) -> String {
    let mut o = format!("{HEAD}<worksheet xmlns=\"{MAIN}\"><sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr><sheetViews><sheetView workbookViewId=\"0\">");
    if s.freeze > 0 {
        let _ = write!(o, "<pane ySplit=\"{0}\" topLeftCell=\"A{1}\" activePane=\"bottomLeft\" state=\"frozen\"/>", s.freeze, s.freeze + 1);
    }
    o += "</sheetView></sheetViews><cols>";
    for (i, w) in s.widths.iter().enumerate() {
        let _ = write!(o, "<col min=\"{0}\" max=\"{0}\" width=\"{w}\" customWidth=\"1\"/>", i + 1);
    }
    o += "</cols><sheetData>";
    for (r, row) in s.rows.iter().enumerate() {
        let _ = write!(o, "<row r=\"{}\">", r + 1);
        for (c, (value, look)) in row.iter().enumerate().filter_map(|(c, v)| v.as_ref().map(|v| (c, v))) {
            let at = cell(c + 1, r + 1);
            let style = LOOKS.iter().position(|l| l == look).unwrap_or(0);
            let _ = match value {
                Value::Text(t) => write!(o, "<c r=\"{at}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", xml(t)),
                Value::Number(x) => write!(o, "<c r=\"{at}\" s=\"{style}\"><v>{x}</v></c>"),
                Value::Formula(f, x) => write!(o, "<c r=\"{at}\" s=\"{style}\"><f>{}</f><v>{x}</v></c>", xml(f)),
            };
        }
        o += "</row>";
    }
    o += "</sheetData><pageMargins left=\"0.5\" right=\"0.5\" top=\"0.6\" bottom=\"0.6\" header=\"0.3\" footer=\"0.3\"/><pageSetup paperSize=\"9\" fitToHeight=\"0\" orientation=\"landscape\"/></worksheet>";
    o
}

pub fn write(sheets: &[Sheet], date: Option<&str>) -> Vec<u8> {
    let mut types = format!(
        "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>"
    );
    let mut book = format!("{HEAD}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{REL}\"><sheets>");
    let mut links = format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    let mut pages = vec![];
    for (i, s) in sheets.iter().enumerate() {
        let n = i + 1;
        let _ = write!(types, "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>");
        let _ = write!(book, "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>", xml(&s.name));
        let _ = write!(links, "<Relationship Id=\"rId{n}\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>");
        pages.push((format!("xl/worksheets/sheet{n}.xml"), sheet_xml(s).into_bytes()));
    }
    types += "</Types>";
    // The program that opens it works everything out again.
    book += "</sheets><calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>";
    let _ = write!(links, "<Relationship Id=\"rId{}\" Type=\"{REL}/styles\" Target=\"styles.xml\"/></Relationships>", sheets.len() + 1);
    let root = format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>");
    let mut files = vec![
        ("[Content_Types].xml".to_string(), types.into_bytes()),
        ("_rels/.rels".to_string(), root.into_bytes()),
        ("xl/workbook.xml".to_string(), book.into_bytes()),
        ("xl/_rels/workbook.xml.rels".to_string(), links.into_bytes()),
        ("xl/styles.xml".to_string(), STYLES.as_bytes().to_vec()),
    ];
    files.extend(pages);
    electura_fab::zip::write(&files, date)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_and_names() {
        assert_eq!([1, 26, 27, 52, 703].map(column), ["A", "Z", "AA", "AZ", "AAA"]);
        let long = "A goal with a name that is much too long for a sheet";
        let names = sheet_names(["Summary", "a/b", long, long, "", "summary"]);
        assert_eq!(names[..2], ["Summary", "a b"]);
        assert_eq!(names[5], "summary 2");
        assert!(names.iter().all(|n| !n.is_empty() && n.chars().count() <= 31));
        assert_eq!(names.iter().map(|n| n.to_lowercase()).collect::<BTreeSet<_>>().len(), names.len());
    }
}
