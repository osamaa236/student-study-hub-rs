//! Exam countdown and day-by-day revision-plan generation.
//!
//! Given the unfinished topics of a subject and the exam date, the
//! planner spreads the topics evenly over the study days that remain
//! (today up to, but not including, the exam day — the exam day itself
//! is for a light final review, not new material). When the exam is
//! today or tomorrow, everything lands on a single "final push" day.

use crate::date::Date;
use crate::models::{Exam, Subject};

/// One day of a revision plan.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanDay {
    pub date: Date,
    /// Topic titles assigned to this day (may be empty on rest days
    /// when there are more days than topics).
    pub topics: Vec<String>,
    /// `true` for the last study day before the exam, which the plan
    /// reserves for a full mock / final review when possible.
    pub is_final_review: bool,
}

/// A complete revision plan for one exam.
#[derive(Debug, Clone, PartialEq)]
pub struct RevisionPlan {
    pub subject: String,
    pub exam_date: Date,
    /// Days from `start` until the exam (negative if it already passed).
    pub days_left: i64,
    pub days: Vec<PlanDay>,
    /// Total unfinished topics placed into the plan.
    pub topic_count: usize,
}

/// Urgency label for an exam countdown, Arabic first.
pub fn urgency_label(days_left: i64) -> (&'static str, &'static str) {
    match days_left {
        d if d < 0 => ("انتهى الامتحان", "exam already passed"),
        0 => ("اليوم! بالتوفيق", "today! good luck"),
        1 => ("غداً — مراجعة أخيرة", "tomorrow — final review"),
        2..=6 => ("قريب جداً — ركّز", "very soon — focus"),
        7..=13 => ("أسبوع أو أسبوعان — خطة يومية", "1–2 weeks — daily plan"),
        14..=30 => ("وقت كافٍ بخطة ثابتة", "enough time with a steady plan"),
        _ => ("وقت مريح — ابدأ مبكراً وارتاح لاحقاً", "comfortable — start early"),
    }
}

/// Splits `items` into `buckets` consecutive groups as evenly as
/// possible: group sizes differ by at most one, earlier groups get
/// the extras. Order is preserved (topics are studied in list order).
pub fn distribute_evenly<T: Clone>(items: &[T], buckets: usize) -> Vec<Vec<T>> {
    if buckets == 0 {
        return Vec::new();
    }
    let mut groups: Vec<Vec<T>> = Vec::with_capacity(buckets);
    let base = items.len() / buckets;
    let extra = items.len() % buckets;
    let mut index = 0usize;
    for bucket in 0..buckets {
        let size = base + if bucket < extra { 1 } else { 0 };
        groups.push(items[index..index + size].to_vec());
        index += size;
    }
    groups
}

/// Builds a revision plan.
///
/// * `topics` — unfinished topic titles, in the order to study them.
/// * `start` — first study day (usually today).
/// * `exam_date` — the exam day; study days run `start .. exam_date`.
///
/// Rules:
/// * If the exam already passed, the plan has no days.
/// * If the exam is today, all topics go on today as a final review.
/// * If there are at least 3 study days and at least one topic, the
///   last study day is kept free of new topics and marked as a final
///   review day; topics spread over the remaining days.
/// * Otherwise topics spread over every study day.
pub fn build_plan(
    subject: &str,
    topics: &[String],
    start: Date,
    exam_date: Date,
) -> RevisionPlan {
    let days_left = start.days_until(exam_date);
    if days_left < 0 {
        return RevisionPlan {
            subject: subject.to_string(),
            exam_date,
            days_left,
            days: Vec::new(),
            topic_count: topics.len(),
        };
    }
    if days_left == 0 {
        return RevisionPlan {
            subject: subject.to_string(),
            exam_date,
            days_left,
            days: vec![PlanDay {
                date: start,
                topics: topics.to_vec(),
                is_final_review: true,
            }],
            topic_count: topics.len(),
        };
    }

    let study_days = days_left as usize; // start .. exam_date, exclusive
    let reserve_final_review = study_days >= 3 && !topics.is_empty();
    let topic_days = if reserve_final_review {
        study_days - 1
    } else {
        study_days
    };
    let groups = distribute_evenly(topics, topic_days);

    let mut days: Vec<PlanDay> = Vec::with_capacity(study_days);
    for offset in 0..study_days {
        let is_final_review = reserve_final_review && offset == study_days - 1;
        let day_topics = if is_final_review {
            Vec::new()
        } else {
            groups.get(offset).cloned().unwrap_or_default()
        };
        days.push(PlanDay {
            date: start.add_days(offset as i64),
            topics: day_topics,
            is_final_review,
        });
    }

    RevisionPlan {
        subject: subject.to_string(),
        exam_date,
        days_left,
        days,
        topic_count: topics.len(),
    }
}

/// Convenience wrapper: plan for a stored [`Exam`] using the unfinished
/// topics of its [`Subject`] (empty topic list when the subject is
/// unknown — the plan then simply shows the countdown days).
pub fn plan_for_exam(exam: &Exam, subject: Option<&Subject>, start: Date) -> RevisionPlan {
    let topics = subject
        .map(|s| s.unfinished_topics())
        .unwrap_or_default();
    build_plan(&exam.subject, &topics, start, Date::from_days(exam.day))
}

/// Suggested study minutes per plan day, assuming `minutes_per_topic`
/// for each assigned topic and a fixed block for the final review.
pub fn suggested_minutes(day: &PlanDay, minutes_per_topic: u32) -> u32 {
    if day.is_final_review && day.topics.is_empty() {
        90 // mock exam + checking answers
    } else {
        day.topics.len() as u32 * minutes_per_topic
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn topics(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("موضوع {i}")).collect()
    }

    #[test]
    fn distribute_evenly_balances_groups() {
        let items: Vec<i32> = (1..=10).collect();
        let groups = distribute_evenly(&items, 3);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0], vec![1, 2, 3, 4]);
        assert_eq!(groups[1], vec![5, 6, 7]);
        assert_eq!(groups[2], vec![8, 9, 10]);
        // More buckets than items: trailing groups are empty.
        let groups = distribute_evenly(&items[..2], 4);
        assert_eq!(groups, vec![vec![1], vec![2], vec![], vec![]]);
        assert!(distribute_evenly(&items, 0).is_empty());
        let empty: Vec<i32> = Vec::new();
        assert_eq!(distribute_evenly(&empty, 2), vec![Vec::<i32>::new(), vec![]]);
    }

    #[test]
    fn plan_spreads_topics_and_reserves_final_review() {
        let start = Date::parse("2026-12-26").unwrap();
        let exam = Date::parse("2027-01-02").unwrap(); // 7 days left
        let plan = build_plan("SQL", &topics(12), start, exam);
        assert_eq!(plan.days_left, 7);
        assert_eq!(plan.days.len(), 7);
        assert_eq!(plan.topic_count, 12);
        // 12 topics over 6 topic-days = 2 per day, last day review-only.
        for day in &plan.days[..6] {
            assert_eq!(day.topics.len(), 2);
            assert!(!day.is_final_review);
        }
        let last = &plan.days[6];
        assert!(last.is_final_review);
        assert!(last.topics.is_empty());
        assert_eq!(last.date.to_string(), "2027-01-01");
        // Every topic appears exactly once, in order.
        let flattened: Vec<String> =
            plan.days.iter().flat_map(|d| d.topics.clone()).collect();
        assert_eq!(flattened, topics(12));
    }

    #[test]
    fn plan_exam_tomorrow_uses_the_single_day() {
        let start = Date::parse("2026-12-26").unwrap();
        let plan = build_plan("SQL", &topics(3), start, start.add_days(1));
        assert_eq!(plan.days.len(), 1);
        assert_eq!(plan.days[0].topics.len(), 3);
        assert!(!plan.days[0].is_final_review);
    }

    #[test]
    fn plan_exam_today_is_final_push() {
        let start = Date::parse("2026-12-26").unwrap();
        let plan = build_plan("SQL", &topics(2), start, start);
        assert_eq!(plan.days_left, 0);
        assert_eq!(plan.days.len(), 1);
        assert!(plan.days[0].is_final_review);
        assert_eq!(plan.days[0].topics.len(), 2);
    }

    #[test]
    fn plan_past_exam_has_no_days() {
        let start = Date::parse("2026-12-26").unwrap();
        let plan = build_plan("SQL", &topics(2), start, start.add_days(-3));
        assert_eq!(plan.days_left, -3);
        assert!(plan.days.is_empty());
    }

    #[test]
    fn plan_with_no_topics_still_shows_countdown() {
        let start = Date::parse("2026-12-26").unwrap();
        let plan = build_plan("SQL", &[], start, start.add_days(4));
        assert_eq!(plan.days.len(), 4);
        assert!(plan.days.iter().all(|d| d.topics.is_empty()));
        // No topics → no reserved review day needed.
        assert!(plan.days.iter().all(|d| !d.is_final_review));
    }

    #[test]
    fn plan_for_exam_uses_unfinished_topics_only() {
        let start = Date::parse("2026-12-26").unwrap();
        let mut subject = Subject::new(1, "SQL");
        subject.topics.push(crate::models::Topic {
            id: 2,
            title: "SELECT".to_string(),
            done: true,
        });
        subject.topics.push(crate::models::Topic {
            id: 3,
            title: "JOIN".to_string(),
            done: false,
        });
        let exam = Exam {
            id: 4,
            subject: "SQL".to_string(),
            title: "نهائي".to_string(),
            day: start.add_days(5).days,
        };
        let plan = plan_for_exam(&exam, Some(&subject), start);
        assert_eq!(plan.topic_count, 1);
        let flattened: Vec<String> =
            plan.days.iter().flat_map(|d| d.topics.clone()).collect();
        assert_eq!(flattened, vec!["JOIN".to_string()]);
        // Unknown subject → empty plan topics, countdown intact.
        let plan = plan_for_exam(&exam, None, start);
        assert_eq!(plan.topic_count, 0);
        assert_eq!(plan.days_left, 5);
    }

    #[test]
    fn urgency_labels_cover_ranges() {
        assert_eq!(urgency_label(-1).1, "exam already passed");
        assert!(urgency_label(0).1.contains("today"));
        assert!(urgency_label(1).1.contains("tomorrow"));
        assert!(urgency_label(5).1.contains("very soon"));
        assert!(urgency_label(10).1.contains("1–2 weeks"));
        assert!(urgency_label(60).1.contains("comfortable"));
    }

    #[test]
    fn suggested_minutes_rules() {
        let start = Date::parse("2026-12-26").unwrap();
        let normal = PlanDay {
            date: start,
            topics: topics(3),
            is_final_review: false,
        };
        assert_eq!(suggested_minutes(&normal, 45), 135);
        let review = PlanDay {
            date: start,
            topics: Vec::new(),
            is_final_review: true,
        };
        assert_eq!(suggested_minutes(&review, 45), 90);
    }
}
