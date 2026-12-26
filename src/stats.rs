//! Study-session statistics: totals, per-subject breakdowns,
//! last-7-days activity and study streaks (سلاسل المذاكرة اليومية).

use std::collections::{BTreeMap, BTreeSet};

use crate::date::Date;
use crate::models::StudySession;

/// Aggregated statistics over a set of study sessions.
#[derive(Debug, Clone, PartialEq)]
pub struct StudyStats {
    pub total_minutes: u64,
    pub session_count: usize,
    /// Distinct days with at least one session.
    pub active_days: usize,
    /// Mean minutes per active day.
    pub average_per_active_day: f64,
    /// Mean minutes per calendar day across the whole recorded span
    /// (first session day ..= today). 0 when there are no sessions.
    pub average_per_calendar_day: f64,
    /// Longest single session, in minutes.
    pub longest_session_minutes: u32,
    /// Minutes per subject, sorted by minutes descending.
    pub per_subject: Vec<(String, u64)>,
    /// Minutes for each of the last 7 days ending today,
    /// oldest first: `(date, minutes)`.
    pub last_seven_days: Vec<(Date, u64)>,
    /// Consecutive-day streak ending today (or yesterday, so the
    /// streak is not "broken" before today's session happens).
    pub current_streak: u32,
    /// Longest consecutive-day streak ever recorded.
    pub longest_streak: u32,
    /// Minutes studied today.
    pub today_minutes: u64,
    /// Minutes studied in the last 7 days (including today).
    pub last_seven_days_minutes: u64,
}

/// Set of days (epoch-day numbers) that have at least one session.
pub fn active_day_set(sessions: &[StudySession]) -> BTreeSet<i64> {
    sessions.iter().map(|s| s.day).collect()
}

/// Current streak: consecutive active days ending today, or ending
/// yesterday when today has no session yet.
pub fn current_streak(days: &BTreeSet<i64>, today: Date) -> u32 {
    let mut cursor = if days.contains(&today.days) {
        today.days
    } else if days.contains(&(today.days - 1)) {
        today.days - 1
    } else {
        return 0;
    };
    let mut streak = 0u32;
    while days.contains(&cursor) {
        streak += 1;
        cursor -= 1;
    }
    streak
}

/// Longest run of consecutive active days anywhere in the history.
pub fn longest_streak(days: &BTreeSet<i64>) -> u32 {
    let mut best = 0u32;
    let mut run = 0u32;
    let mut previous: Option<i64> = None;
    for &day in days {
        run = match previous {
            Some(prev) if day == prev + 1 => run + 1,
            _ => 1,
        };
        best = best.max(run);
        previous = Some(day);
    }
    best
}

/// Minutes per subject, most-studied first (ties broken by name).
pub fn minutes_per_subject(sessions: &[StudySession]) -> Vec<(String, u64)> {
    let mut totals: BTreeMap<String, u64> = BTreeMap::new();
    for session in sessions {
        *totals.entry(session.subject.clone()).or_insert(0) += session.minutes as u64;
    }
    let mut pairs: Vec<(String, u64)> = totals.into_iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    pairs
}

/// Minutes studied on each of the `n` days ending at `today`
/// (inclusive), oldest first.
pub fn minutes_last_n_days(
    sessions: &[StudySession],
    today: Date,
    n: i64,
) -> Vec<(Date, u64)> {
    let mut by_day: BTreeMap<i64, u64> = BTreeMap::new();
    for session in sessions {
        *by_day.entry(session.day).or_insert(0) += session.minutes as u64;
    }
    (0..n)
        .map(|offset| {
            let day = today.days - (n - 1 - offset);
            (Date::from_days(day), by_day.get(&day).copied().unwrap_or(0))
        })
        .collect()
}

/// Computes the full [`StudyStats`] bundle as of `today`.
pub fn compute_stats(sessions: &[StudySession], today: Date) -> StudyStats {
    let total_minutes: u64 = sessions.iter().map(|s| s.minutes as u64).sum();
    let days = active_day_set(sessions);
    let active_days = days.len();

    let average_per_active_day = if active_days == 0 {
        0.0
    } else {
        total_minutes as f64 / active_days as f64
    };

    let average_per_calendar_day = match days.iter().next() {
        Some(&first_day) if today.days >= first_day => {
            total_minutes as f64 / (today.days - first_day + 1) as f64
        }
        _ => 0.0,
    };

    let last_seven_days = minutes_last_n_days(sessions, today, 7);
    let last_seven_days_minutes: u64 = last_seven_days.iter().map(|(_, m)| *m).sum();
    let today_minutes = last_seven_days.last().map(|(_, m)| *m).unwrap_or(0);

    StudyStats {
        total_minutes,
        session_count: sessions.len(),
        active_days,
        average_per_active_day,
        average_per_calendar_day,
        longest_session_minutes: sessions.iter().map(|s| s.minutes).max().unwrap_or(0),
        per_subject: minutes_per_subject(sessions),
        last_seven_days,
        current_streak: current_streak(&days, today),
        longest_streak: longest_streak(&days),
        today_minutes,
        last_seven_days_minutes,
    }
}

/// Formats a minute count as e.g. `2س 05د (125 دقيقة)` style parts.
/// Returns `(hours, remaining_minutes)`.
pub fn split_hours_minutes(total_minutes: u64) -> (u64, u64) {
    (total_minutes / 60, total_minutes % 60)
}

/// Human-friendly bilingual duration, e.g. `ساعتان و 5 دقائق (125 دقيقة)`.
/// Kept simple and exact rather than grammatically perfect for every n.
pub fn format_duration_arabic(total_minutes: u64) -> String {
    let (hours, minutes) = split_hours_minutes(total_minutes);
    match (hours, minutes) {
        (0, m) => format!("{m} دقيقة"),
        (h, 0) => format!("{h} ساعة"),
        (h, m) => format!("{h} ساعة و {m} دقيقة"),
    }
}

/// English duration, e.g. `2h 05m`.
pub fn format_duration_english(total_minutes: u64) -> String {
    let (hours, minutes) = split_hours_minutes(total_minutes);
    if hours == 0 {
        format!("{minutes}m")
    } else {
        format!("{hours}h {minutes:02}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: u64, subject: &str, minutes: u32, day: Date) -> StudySession {
        StudySession {
            id,
            subject: subject.to_string(),
            minutes,
            day: day.days,
            note: String::new(),
        }
    }

    fn sample(today: Date) -> Vec<StudySession> {
        vec![
            session(1, "SQL", 60, today),
            session(2, "SQL", 30, today.add_days(-1)),
            session(3, "شبكات", 45, today.add_days(-2)),
            session(4, "شبكات", 15, today.add_days(-2)),
            // gap at -3
            session(5, "SQL", 90, today.add_days(-4)),
            session(6, "SQL", 90, today.add_days(-5)),
            session(7, "SQL", 90, today.add_days(-6)),
            session(8, "SQL", 90, today.add_days(-7)),
        ]
    }

    #[test]
    fn totals_and_averages() {
        let today = Date::parse("2026-12-26").unwrap();
        let stats = compute_stats(&sample(today), today);
        assert_eq!(stats.total_minutes, 510);
        assert_eq!(stats.session_count, 8);
        assert_eq!(stats.active_days, 7);
        assert!((stats.average_per_active_day - 510.0 / 7.0).abs() < 1e-9);
        // Span: today-7 ..= today = 8 calendar days.
        assert!((stats.average_per_calendar_day - 510.0 / 8.0).abs() < 1e-9);
        assert_eq!(stats.longest_session_minutes, 90);
        assert_eq!(stats.today_minutes, 60);
        // Last 7 days excludes the session 7 days ago.
        assert_eq!(stats.last_seven_days_minutes, 420);
        assert_eq!(stats.last_seven_days.len(), 7);
        assert_eq!(stats.last_seven_days[6], (today, 60));
        assert_eq!(stats.last_seven_days[3].1, 0); // the gap day
    }

    #[test]
    fn per_subject_ordering() {
        let today = Date::parse("2026-12-26").unwrap();
        let stats = compute_stats(&sample(today), today);
        assert_eq!(stats.per_subject[0], ("SQL".to_string(), 450));
        assert_eq!(stats.per_subject[1], ("شبكات".to_string(), 60));
    }

    #[test]
    fn streaks() {
        let today = Date::parse("2026-12-26").unwrap();
        let stats = compute_stats(&sample(today), today);
        // today, -1, -2 then a gap.
        assert_eq!(stats.current_streak, 3);
        // -4..-7 is a run of 4.
        assert_eq!(stats.longest_streak, 4);
    }

    #[test]
    fn streak_survives_until_end_of_today() {
        let today = Date::parse("2026-12-26").unwrap();
        let sessions = vec![
            session(1, "SQL", 30, today.add_days(-1)),
            session(2, "SQL", 30, today.add_days(-2)),
        ];
        // Nothing today yet, but yesterday keeps the streak alive.
        assert_eq!(compute_stats(&sessions, today).current_streak, 2);
        // Two days of silence break it.
        assert_eq!(
            compute_stats(&sessions, today.add_days(1)).current_streak,
            0
        );
    }

    #[test]
    fn empty_history() {
        let today = Date::parse("2026-12-26").unwrap();
        let stats = compute_stats(&[], today);
        assert_eq!(stats.total_minutes, 0);
        assert_eq!(stats.current_streak, 0);
        assert_eq!(stats.longest_streak, 0);
        assert_eq!(stats.average_per_active_day, 0.0);
        assert!(stats.per_subject.is_empty());
        assert_eq!(stats.last_seven_days.len(), 7);
    }

    #[test]
    fn duration_formatting() {
        assert_eq!(split_hours_minutes(125), (2, 5));
        assert_eq!(format_duration_english(45), "45m");
        assert_eq!(format_duration_english(125), "2h 05m");
        assert_eq!(format_duration_arabic(45), "45 دقيقة");
        assert_eq!(format_duration_arabic(120), "2 ساعة");
        assert_eq!(format_duration_arabic(125), "2 ساعة و 5 دقيقة");
    }
}
