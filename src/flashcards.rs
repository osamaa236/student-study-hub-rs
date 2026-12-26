//! Spaced repetition with the SM-2 algorithm (as used by SuperMemo/Anki),
//! plus CSV import/export for flashcards.
//!
//! SM-2 in short: after each review the student grades recall quality
//! `q` from 0 (complete blackout) to 5 (perfect recall).
//!
//! * `q < 3`  → the card is relearned: repetitions reset, interval 1 day.
//! * `q >= 3` → intervals grow: 1 day, then 6 days, then
//!   `previous interval × ease factor`.
//! * The ease factor is adjusted by
//!   `EF' = EF + (0.1 − (5−q) × (0.08 + (5−q) × 0.02))`
//!   and never drops below 1.3.

use crate::date::Date;
use crate::models::Flashcard;

/// Lowest ease factor allowed by SM-2.
pub const MIN_EASE_FACTOR: f64 = 1.3;
/// Ease factor assigned to a brand-new card.
pub const INITIAL_EASE_FACTOR: f64 = 2.5;

/// Outcome of reviewing one card, for display to the student.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewOutcome {
    pub quality: u8,
    pub previous_interval_days: u32,
    pub new_interval_days: u32,
    pub new_ease_factor: f64,
    pub repetitions: u32,
    pub due_date: Date,
    /// `true` when the card was forgotten (`q < 3`) and reset.
    pub relearned: bool,
}

/// Arabic description of each SM-2 quality grade.
pub fn quality_label_arabic(quality: u8) -> &'static str {
    match quality {
        0 => "نسيان تام",
        1 => "إجابة خاطئة، لكن الصواب بدا مألوفاً",
        2 => "إجابة خاطئة، لكن الصواب كان سهل التذكّر",
        3 => "إجابة صحيحة بصعوبة كبيرة",
        4 => "إجابة صحيحة بعد تردّد بسيط",
        5 => "إجابة صحيحة وفورية",
        _ => "درجة غير صالحة",
    }
}

/// English description of each SM-2 quality grade.
pub fn quality_label_english(quality: u8) -> &'static str {
    match quality {
        0 => "complete blackout",
        1 => "wrong, but the answer looked familiar",
        2 => "wrong, but the answer was easy to recall",
        3 => "correct with serious difficulty",
        4 => "correct after some hesitation",
        5 => "perfect, instant recall",
        _ => "invalid grade",
    }
}

/// Computes the next ease factor for a given quality grade.
pub fn updated_ease_factor(ease_factor: f64, quality: u8) -> f64 {
    let q = quality.min(5) as f64;
    let gap = 5.0 - q;
    let updated = ease_factor + (0.1 - gap * (0.08 + gap * 0.02));
    updated.max(MIN_EASE_FACTOR)
}

/// Applies one SM-2 review to `card` in place.
///
/// `quality` must be in `0..=5`; anything else is an error and the
/// card is left untouched.
pub fn review_card(
    card: &mut Flashcard,
    quality: u8,
    today: Date,
) -> Result<ReviewOutcome, String> {
    if quality > 5 {
        return Err(format!(
            "درجة التقييم يجب أن تكون بين 0 و 5 / quality must be 0..=5, got {quality}"
        ));
    }
    let previous_interval = card.interval_days;
    card.ease_factor = updated_ease_factor(card.ease_factor, quality);

    let relearned = quality < 3;
    if relearned {
        card.repetitions = 0;
        card.interval_days = 1;
    } else {
        card.interval_days = match card.repetitions {
            0 => 1,
            1 => 6,
            _ => {
                let grown = (card.interval_days as f64 * card.ease_factor).round();
                // Guard against a zero/degenerate interval.
                if grown < 1.0 {
                    1
                } else {
                    grown as u32
                }
            }
        };
        card.repetitions += 1;
    }

    card.due_day = today.days + card.interval_days as i64;
    card.last_reviewed_day = Some(today.days);

    Ok(ReviewOutcome {
        quality,
        previous_interval_days: previous_interval,
        new_interval_days: card.interval_days,
        new_ease_factor: card.ease_factor,
        repetitions: card.repetitions,
        due_date: Date::from_days(card.due_day),
        relearned,
    })
}

/// Summary counts for a deck of cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckSummary {
    pub total: usize,
    pub due_today: usize,
    pub overdue: usize,
    pub new_cards: usize,
    pub mature: usize, // interval >= 21 days, the usual Anki threshold
}

/// Computes [`DeckSummary`] for `cards` as of `today`.
pub fn deck_summary(cards: &[Flashcard], today: Date) -> DeckSummary {
    DeckSummary {
        total: cards.len(),
        due_today: cards.iter().filter(|c| c.is_due(today)).count(),
        overdue: cards.iter().filter(|c| c.due_day < today.days).count(),
        new_cards: cards.iter().filter(|c| c.last_reviewed_day.is_none()).count(),
        mature: cards.iter().filter(|c| c.interval_days >= 21).count(),
    }
}

// ---------------------------------------------------------------------
// CSV import / export
// ---------------------------------------------------------------------

/// Escapes one CSV field, quoting it when it contains a comma, quote
/// or newline (RFC 4180 style).
pub fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r')
    {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// Serialises cards to CSV with the header `subject,front,back`.
pub fn cards_to_csv(cards: &[Flashcard]) -> String {
    let mut out = String::from("subject,front,back\n");
    for card in cards {
        out.push_str(&csv_escape(&card.subject));
        out.push(',');
        out.push_str(&csv_escape(&card.front));
        out.push(',');
        out.push_str(&csv_escape(&card.back));
        out.push('\n');
    }
    out
}

/// One parsed CSV row destined to become a flashcard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvCard {
    pub subject: String,
    pub front: String,
    pub back: String,
}

/// Splits CSV text into rows of fields, honouring quoted fields that
/// may contain commas, doubled quotes and embedded newlines.
pub fn parse_csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if field.is_empty() => in_quotes = true,
                ',' => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    // Swallow the \n of a CRLF pair if present.
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                _ => field.push(ch),
            }
        }
    }
    // Trailing field/row without a final newline.
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Parses flashcard CSV. Accepts an optional `subject,front,back`
/// header row and rows of either 3 columns (subject,front,back) or
/// 2 columns (front,back — subject taken from `default_subject`).
///
/// Returns the parsed cards plus a list of human-readable problems for
/// rows that were skipped.
pub fn parse_cards_csv(text: &str, default_subject: &str) -> (Vec<CsvCard>, Vec<String>) {
    let mut cards = Vec::new();
    let mut problems = Vec::new();
    for (index, row) in parse_csv_rows(text).into_iter().enumerate() {
        let line = index + 1;
        // Skip fully blank rows.
        if row.iter().all(|f| f.trim().is_empty()) {
            continue;
        }
        // Skip the header row wherever it appears first.
        let lowered: Vec<String> = row.iter().map(|f| f.trim().to_lowercase()).collect();
        if lowered == ["subject", "front", "back"] || lowered == ["front", "back"] {
            continue;
        }
        let parsed = match row.len() {
            3 => CsvCard {
                subject: row[0].trim().to_string(),
                front: row[1].trim().to_string(),
                back: row[2].trim().to_string(),
            },
            2 => CsvCard {
                subject: default_subject.to_string(),
                front: row[0].trim().to_string(),
                back: row[1].trim().to_string(),
            },
            n => {
                problems.push(format!(
                    "سطر {line}: عدد أعمدة غير صحيح ({n}) / line {line}: expected 2 or 3 columns, got {n}"
                ));
                continue;
            }
        };
        if parsed.front.is_empty() || parsed.back.is_empty() {
            problems.push(format!(
                "سطر {line}: وجه أو ظهر البطاقة فارغ / line {line}: empty front or back"
            ));
            continue;
        }
        let subject = if parsed.subject.is_empty() {
            default_subject.to_string()
        } else {
            parsed.subject
        };
        cards.push(CsvCard { subject, ..parsed });
    }
    (cards, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh_card(today: Date) -> Flashcard {
        Flashcard::new(1, "SQL", "ما هي SELECT؟", "أمر استعلام", today)
    }

    #[test]
    fn sm2_interval_progression_for_good_recall() {
        let today = Date::parse("2026-12-26").unwrap();
        let mut card = fresh_card(today);
        assert_eq!(card.ease_factor, INITIAL_EASE_FACTOR);

        let first = review_card(&mut card, 4, today).unwrap();
        assert_eq!(first.new_interval_days, 1);
        assert_eq!(card.repetitions, 1);
        assert_eq!(card.due_day, today.days + 1);

        let second = review_card(&mut card, 4, today.add_days(1)).unwrap();
        assert_eq!(second.new_interval_days, 6);
        assert_eq!(card.repetitions, 2);

        // Third: 6 * EF. EF stays 2.5 for q=4 (0.1 - 1*(0.08+0.02) = 0).
        let third = review_card(&mut card, 4, today.add_days(7)).unwrap();
        assert_eq!(third.new_interval_days, 15);
        assert!((card.ease_factor - 2.5).abs() < 1e-9);
    }

    #[test]
    fn sm2_perfect_recall_raises_ease_factor() {
        // q=5: EF += 0.1 each time.
        assert!((updated_ease_factor(2.5, 5) - 2.6).abs() < 1e-9);
        // q=3: EF += 0.1 - 2*(0.08+0.04) = 0.1 - 0.24 = -0.14.
        assert!((updated_ease_factor(2.5, 3) - 2.36).abs() < 1e-9);
        // q=0: EF += 0.1 - 5*(0.08+0.10) = 0.1 - 0.9 = -0.8.
        assert!((updated_ease_factor(2.5, 0) - 1.7).abs() < 1e-9);
    }

    #[test]
    fn sm2_ease_factor_floor() {
        let mut ef = INITIAL_EASE_FACTOR;
        for _ in 0..20 {
            ef = updated_ease_factor(ef, 0);
        }
        assert_eq!(ef, MIN_EASE_FACTOR);
    }

    #[test]
    fn sm2_forgetting_resets_repetitions() {
        let today = Date::parse("2026-12-26").unwrap();
        let mut card = fresh_card(today);
        review_card(&mut card, 5, today).unwrap();
        review_card(&mut card, 5, today.add_days(1)).unwrap();
        assert_eq!(card.repetitions, 2);
        let outcome = review_card(&mut card, 2, today.add_days(7)).unwrap();
        assert!(outcome.relearned);
        assert_eq!(card.repetitions, 0);
        assert_eq!(card.interval_days, 1);
        assert_eq!(card.due_day, today.days + 8);
    }

    #[test]
    fn sm2_rejects_bad_quality() {
        let today = Date::parse("2026-12-26").unwrap();
        let mut card = fresh_card(today);
        assert!(review_card(&mut card, 6, today).is_err());
        assert_eq!(card.repetitions, 0); // untouched
    }

    #[test]
    fn deck_summary_counts() {
        let today = Date::parse("2026-12-26").unwrap();
        let mut a = fresh_card(today); // new, due today
        a.id = 1;
        let mut b = fresh_card(today);
        b.id = 2;
        b.due_day = today.days - 2; // overdue
        b.last_reviewed_day = Some(today.days - 3);
        b.interval_days = 1;
        let mut c = fresh_card(today);
        c.id = 3;
        c.due_day = today.days + 30; // future, mature
        c.last_reviewed_day = Some(today.days - 10);
        c.interval_days = 40;
        let summary = deck_summary(&[a, b, c], today);
        assert_eq!(summary.total, 3);
        assert_eq!(summary.due_today, 2);
        assert_eq!(summary.overdue, 1);
        assert_eq!(summary.new_cards, 1);
        assert_eq!(summary.mature, 1);
    }

    #[test]
    fn csv_round_trip_with_tricky_fields() {
        let today = Date::parse("2026-12-26").unwrap();
        let cards = vec![
            Flashcard::new(1, "SQL", "ما هي SELECT, ومتى؟", "استعلام \"بيانات\"", today),
            Flashcard::new(2, "شبكات", "سطر أول\nسطر ثانٍ", "إجابة", today),
        ];
        let csv = cards_to_csv(&cards);
        assert!(csv.starts_with("subject,front,back\n"));
        let (parsed, problems) = parse_cards_csv(&csv, "عام");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].front, "ما هي SELECT, ومتى؟");
        assert_eq!(parsed[0].back, "استعلام \"بيانات\"");
        assert_eq!(parsed[1].front, "سطر أول\nسطر ثانٍ");
        assert_eq!(parsed[1].subject, "شبكات");
    }

    #[test]
    fn csv_two_column_and_bad_rows() {
        let text = "front,back\nسؤال,جواب\nonly-one-column\n,فارغ\nSQL,وجه,ظهر\n";
        let (cards, problems) = parse_cards_csv(text, "عام");
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].subject, "عام");
        assert_eq!(cards[1].subject, "SQL");
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn csv_crlf_and_no_trailing_newline() {
        let text = "subject,front,back\r\nSQL,سؤال,جواب";
        let (cards, problems) = parse_cards_csv(text, "عام");
        assert!(problems.is_empty());
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].back, "جواب");
    }
}
