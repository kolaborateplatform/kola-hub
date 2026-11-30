//! Starting page templates for new documents. Plain words and invented placeholder text only.

use serde::{Deserialize, Serialize};

use crate::model::{Block, Document, ListItem, Span};

/// Starting layout for a new document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TemplateKind {
    /// An empty page.
    #[default]
    Blank,
    /// A short report with summary, findings, a sample numbers table and next steps.
    Report,
    /// Meeting minutes with attendance, topics, decisions and an actions table.
    Minutes,
    /// A plain letter with sender, date, subject, body and sign-off.
    Letter,
}

fn heading(level: u8, text: &str) -> Block {
    Block::Heading {
        level,
        spans: vec![Span::plain(text)],
    }
}

fn para(text: &str) -> Block {
    Block::Paragraph {
        spans: vec![Span::plain(text)],
    }
}

fn list(ordered: bool, items: &[&str]) -> Block {
    Block::List {
        ordered,
        start: 1,
        items: items
            .iter()
            .map(|text| ListItem {
                spans: vec![Span::plain(*text)],
                children: Vec::new(),
            })
            .collect(),
    }
}

fn table(header: &[&str], rows: &[&[&str]]) -> Block {
    let to_row = |cells: &[&str]| {
        cells
            .iter()
            .map(|text| vec![Span::plain(*text)])
            .collect::<Vec<_>>()
    };
    Block::Table {
        header: to_row(header),
        rows: rows.iter().map(|r| to_row(r)).collect(),
    }
}

/// Builds a normalised starting document for the chosen template.
pub fn template_document(kind: TemplateKind) -> Document {
    let blocks = match kind {
        TemplateKind::Blank => Vec::new(),
        TemplateKind::Report => vec![
            heading(1, "Report title"),
            para("Prepared by: [Your name] | Date: [Date]"),
            heading(2, "Summary"),
            para("Write two or three sentences that give the main result of this report."),
            heading(2, "What we found"),
            list(
                false,
                &[
                    "First key finding",
                    "Second key finding",
                    "Third key finding",
                ],
            ),
            heading(2, "Numbers"),
            table(
                &["Item", "Last month", "This month"],
                &[
                    &["Example item A", "100", "120"],
                    &["Example item B", "85", "90"],
                ],
            ),
            heading(2, "Next steps"),
            list(
                true,
                &[
                    "First action and who will do it",
                    "Second action and when it is due",
                ],
            ),
        ],
        TemplateKind::Minutes => vec![
            heading(1, "Meeting minutes"),
            para("Date: [Date] | Place: [Place]"),
            heading(2, "People present"),
            list(
                false,
                &["Chair: [Name]", "Notes: [Name]", "Others: [Names]"],
            ),
            heading(2, "Topics discussed"),
            para("Write a short note on each topic covered in the meeting."),
            heading(2, "Decisions"),
            list(
                false,
                &[
                    "First decision agreed by the group",
                    "Second decision agreed by the group",
                ],
            ),
            heading(2, "Actions"),
            table(
                &["Action", "Owner", "Due date"],
                &[
                    &["Confirm next meeting date", "Chair", "Next Friday"],
                    &["Share updated figures", "Notes", "End of month"],
                ],
            ),
        ],
        TemplateKind::Letter => vec![
            para("[Your name or group]"),
            para("[Your town or address]"),
            para("[Date]"),
            para("Dear [Name],"),
            heading(2, "Subject: [Short subject line]"),
            para("Write the main reason for your letter in the first paragraph."),
            para("Add any details, dates or figures the reader needs to know."),
            para("Please let us know if you need any more information."),
            para("Yours sincerely,"),
            para("[Your name]"),
        ],
    };
    Document { blocks }.normalized()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_markdown, to_markdown};

    #[test]
    fn every_template_round_trips_through_markdown() {
        for kind in [
            TemplateKind::Blank,
            TemplateKind::Report,
            TemplateKind::Minutes,
            TemplateKind::Letter,
        ] {
            let doc = template_document(kind);
            let md = to_markdown(&doc);
            let back = parse_markdown(&md).expect("parse template");
            assert_eq!(back, doc, "round trip for {kind:?}");
            assert!(!md.contains('\u{2014}'), "no em dash in {kind:?}");
        }
        assert!(template_document(TemplateKind::Blank).blocks.is_empty());
        assert!(!template_document(TemplateKind::Report).blocks.is_empty());
        assert!(!template_document(TemplateKind::Minutes).blocks.is_empty());
        assert!(!template_document(TemplateKind::Letter).blocks.is_empty());
    }
}
