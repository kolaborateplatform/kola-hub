//! Agreement, disagreements and decisions between the person (A) and a loaded file (B).

use rusqlite::{OptionalExtension, params};

use crate::error::{AnnotateError, Result};
use crate::set::Annotator;
use crate::types::{Agreement, Choice, Decision, Disagreement, DisagreementPage, ReviewId, SetId};
use crate::{decode_labels, encode_labels};

const MAX_PAGE: u32 = 500;
const MAX_DECIDER_CHARS: usize = 80;
const JOINS: &str = "FROM annotate_state a
    JOIN annotate_review_labels b ON b.idx=a.idx AND b.review_id=?1";
const FILTER: &str =
    "WHERE a.set_id=(SELECT set_id FROM annotate_reviews WHERE id=?1) AND a.labels!='[]'";

fn set_of(a: &Annotator, review: ReviewId) -> Result<(SetId, bool)> {
    a.conn
        .query_row(
            "SELECT r.set_id, s.multi FROM annotate_reviews r JOIN annotate_sets s ON s.id=r.set_id
             WHERE r.id=?1",
            [review],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or(AnnotateError::NotFound("labels file"))
}

fn count(a: &Annotator, sql: &str, review: ReviewId) -> Result<u32> {
    Ok(a.conn.query_row(sql, [review], |r| r.get(0))?)
}

impl Annotator {
    /// Agreement percent, Cohen's kappa (single-label sets only) and counts.
    pub fn agreement(&self, review: ReviewId) -> Result<Agreement> {
        let (set, multi) = set_of(self, review)?;
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT a.labels, b.labels {JOINS} {FILTER}"))?;
        let mut rows = stmt.query([review])?;
        let (mut compared, mut agreed) = (0u32, 0u32);
        let mut grid = [[0u32; 10]; 10];
        while let Some(row) = rows.next()? {
            let a = row.get::<_, String>(0)?;
            let b = row.get::<_, String>(1)?;
            compared += 1;
            if a == b {
                agreed += 1;
            }
            if !multi {
                let ka = decode_labels(&a).first().copied().unwrap_or(0) as usize;
                let kb = decode_labels(&b).first().copied().unwrap_or(0) as usize;
                grid[ka.min(9)][kb.min(9)] += 1;
            }
        }
        let labelled_a: u32 = self.conn.query_row(
            "SELECT COUNT(*) FROM annotate_state WHERE set_id=?1 AND labels!='[]'",
            [set],
            |r| r.get(0),
        )?;
        let labelled_b = count(
            self,
            "SELECT COUNT(*) FROM annotate_review_labels WHERE review_id=?1",
            review,
        )?;
        let decided = count(
            self,
            "SELECT COUNT(*) FROM annotate_decisions WHERE review_id=?1",
            review,
        )?;
        let percent = (compared > 0).then(|| f64::from(agreed) * 100.0 / f64::from(compared));
        Ok(Agreement {
            compared,
            agreed,
            percent,
            kappa: if multi { None } else { kappa(&grid, compared) },
            only_a: labelled_a - compared,
            only_b: labelled_b - compared,
            disagreements: compared - agreed,
            decided,
        })
    }

    /// Records where the two differ, in record order. `limit` is at most 500.
    pub fn disagreements(
        &self,
        review: ReviewId,
        offset: u32,
        limit: u32,
    ) -> Result<DisagreementPage> {
        set_of(self, review)?;
        let total = count(
            self,
            &format!("SELECT COUNT(*) {JOINS} {FILTER} AND a.labels!=b.labels"),
            review,
        )?;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT a.idx, rec.text, a.labels, b.labels, d.choice, d.labels, d.decided_by {JOINS}
             JOIN annotate_records rec ON rec.set_id=a.set_id AND rec.idx=a.idx
             LEFT JOIN annotate_decisions d ON d.review_id=?1 AND d.idx=a.idx
             {FILTER} AND a.labels!=b.labels
             ORDER BY a.idx LIMIT ?2 OFFSET ?3"
        ))?;
        let items = stmt
            .query_map(
                params![review, i64::from(limit.min(MAX_PAGE)), i64::from(offset)],
                |r| {
                    let choice = r
                        .get::<_, Option<String>>(4)?
                        .and_then(|c| Choice::from_code(&c));
                    let decision = match (choice, r.get::<_, Option<String>>(5)?) {
                        (Some(choice), Some(labels)) => Some(Decision {
                            choice,
                            labels: decode_labels(&labels),
                            decided_by: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                        }),
                        _ => None,
                    };
                    Ok(Disagreement {
                        index: r.get(0)?,
                        text: r.get(1)?,
                        labels_a: decode_labels(&r.get::<_, String>(2)?),
                        labels_b: decode_labels(&r.get::<_, String>(3)?),
                        decision,
                    })
                },
            )?
            .collect::<std::result::Result<_, _>>()?;
        Ok(DisagreementPage { total, items })
    }

    /// Records who settled a disagreement and with which labels. `other_labels` is used only for
    /// [`Choice::Other`]. Replaces an earlier decision for the same record.
    pub fn decide(
        &mut self,
        review: ReviewId,
        index: u32,
        choice: Choice,
        other_labels: &[u8],
        decided_by: &str,
    ) -> Result<Decision> {
        let who = decided_by.trim();
        if who.is_empty()
            || who.chars().count() > MAX_DECIDER_CHARS
            || who.chars().any(char::is_control)
        {
            return Err(AnnotateError::Invalid(
                "Type the name of the person who decided.".into(),
            ));
        }
        let (set, multi) = set_of(self, review)?;
        let pair = self
            .conn
            .query_row(
                &format!(
                    "SELECT a.labels, b.labels {JOINS} {FILTER} AND a.idx=?2 AND a.labels!=b.labels"
                ),
                params![review, index],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?
            .ok_or_else(|| {
                AnnotateError::Invalid("The two labellers do not disagree on that record.".into())
            })?;
        let labels = match choice {
            Choice::LabellerA => decode_labels(&pair.0),
            Choice::LabellerB => decode_labels(&pair.1),
            Choice::Other => self.checked_other(set, multi, other_labels)?,
        };
        self.conn.execute(
            "INSERT OR REPLACE INTO annotate_decisions(review_id, idx, choice, labels, decided_by)
             VALUES(?1,?2,?3,?4,?5)",
            params![review, index, choice.code(), encode_labels(&labels), who],
        )?;
        Ok(Decision {
            choice,
            labels,
            decided_by: who.to_owned(),
        })
    }

    /// Removes a decision, so the record counts as undecided again.
    pub fn clear_decision(&mut self, review: ReviewId, index: u32) -> Result<()> {
        set_of(self, review)?;
        self.conn.execute(
            "DELETE FROM annotate_decisions WHERE review_id=?1 AND idx=?2",
            params![review, index],
        )?;
        Ok(())
    }

    fn checked_other(&self, set: SetId, multi: bool, labels: &[u8]) -> Result<Vec<u8>> {
        let mut l = labels.to_vec();
        l.sort_unstable();
        l.dedup();
        let keys = self.set_info(set)?.spec.labels;
        let bad = l.is_empty()
            || l.len() != labels.len()
            || (!multi && l.len() > 1)
            || l.iter().any(|k| keys.iter().all(|d| d.key != *k));
        if bad {
            return Err(AnnotateError::Invalid(
                "Pick valid labels for this set.".into(),
            ));
        }
        Ok(l)
    }
}

/// Cohen's kappa from a table of (A label, B label) counts. None when chance agreement is total.
fn kappa(grid: &[[u32; 10]; 10], n: u32) -> Option<f64> {
    if n == 0 {
        return None;
    }
    let n = f64::from(n);
    let observed: f64 = (0..10).map(|i| f64::from(grid[i][i])).sum::<f64>() / n;
    let chance: f64 = (0..10)
        .map(|k| {
            let row: f64 = grid[k].iter().map(|c| f64::from(*c)).sum();
            let col: f64 = (0..10).map(|i| f64::from(grid[i][k])).sum();
            (row / n) * (col / n)
        })
        .sum();
    ((1.0 - chance).abs() > 1e-12).then(|| (observed - chance) / (1.0 - chance))
}
