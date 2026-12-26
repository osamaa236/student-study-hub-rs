//! Core data model for the study hub.
//!
//! Everything the program remembers lives in a single [`Store`] value,
//! which `storage.rs` serialises to / parses from a JSON file by hand.

use crate::date::Date;

/// One topic inside a subject, e.g. "SELECT statement" inside "SQL".
#[derive(Debug, Clone, PartialEq)]
pub struct Topic {
    pub id: u64,
    pub title: String,
    pub done: bool,
}

/// A subject (مادة) with its list of topics.
#[derive(Debug, Clone, PartialEq)]
pub struct Subject {
    pub id: u64,
    pub name: String,
    pub topics: Vec<Topic>,
}

impl Subject {
    /// Creates an empty subject.
    pub fn new(id: u64, name: impl Into<String>) -> Subject {
        Subject {
            id,
            name: name.into(),
            topics: Vec::new(),
        }
    }

    /// Number of topics already marked done.
    pub fn done_count(&self) -> usize {
        self.topics.iter().filter(|t| t.done).count()
    }

    /// Completion percentage in `0.0..=100.0` (0 when there are no topics).
    pub fn progress_percent(&self) -> f64 {
        if self.topics.is_empty() {
            0.0
        } else {
            self.done_count() as f64 * 100.0 / self.topics.len() as f64
        }
    }

    /// Titles of topics not yet done, in insertion order.
    pub fn unfinished_topics(&self) -> Vec<String> {
        self.topics
            .iter()
            .filter(|t| !t.done)
            .map(|t| t.title.clone())
            .collect()
    }

    /// Finds a topic by numeric id or by (case-insensitive) exact title.
    pub fn find_topic_mut(&mut self, key: &str) -> Option<&mut Topic> {
        let lowered = key.to_lowercase();
        let position = self.topics.iter().position(|t| {
            t.id.to_string() == key || t.title.to_lowercase() == lowered
        })?;
        self.topics.get_mut(position)
    }
}

/// A spaced-repetition flashcard with its SM-2 scheduling state.
#[derive(Debug, Clone, PartialEq)]
pub struct Flashcard {
    pub id: u64,
    pub subject: String,
    pub front: String,
    pub back: String,
    /// Successful repetitions in a row (SM-2 `n`).
    pub repetitions: u32,
    /// SM-2 easiness factor, starts at 2.5 and never drops below 1.3.
    pub ease_factor: f64,
    /// Current interval in days until the next review.
    pub interval_days: u32,
    /// Day the card becomes due (days since epoch, see `date::Date`).
    pub due_day: i64,
    /// Day of the last review, if the card was ever reviewed.
    pub last_reviewed_day: Option<i64>,
}

impl Flashcard {
    /// Creates a brand-new card due immediately (today).
    pub fn new(
        id: u64,
        subject: impl Into<String>,
        front: impl Into<String>,
        back: impl Into<String>,
        today: Date,
    ) -> Flashcard {
        Flashcard {
            id,
            subject: subject.into(),
            front: front.into(),
            back: back.into(),
            repetitions: 0,
            ease_factor: crate::flashcards::INITIAL_EASE_FACTOR,
            interval_days: 0,
            due_day: today.days,
            last_reviewed_day: None,
        }
    }

    /// `true` when the card is due on or before `today`.
    pub fn is_due(&self, today: Date) -> bool {
        self.due_day <= today.days
    }

    /// How many days overdue the card is (0 when not overdue).
    pub fn overdue_days(&self, today: Date) -> i64 {
        (today.days - self.due_day).max(0)
    }
}

/// One logged study session.
#[derive(Debug, Clone, PartialEq)]
pub struct StudySession {
    pub id: u64,
    pub subject: String,
    pub minutes: u32,
    /// Day of the session (days since epoch).
    pub day: i64,
    pub note: String,
}

/// An upcoming exam.
#[derive(Debug, Clone, PartialEq)]
pub struct Exam {
    pub id: u64,
    pub subject: String,
    pub title: String,
    /// Exam day (days since epoch).
    pub day: i64,
}

impl Exam {
    /// Days remaining until the exam (negative when it already passed).
    pub fn days_left(&self, today: Date) -> i64 {
        self.day - today.days
    }
}

/// One graded course used for the cumulative GPA.
#[derive(Debug, Clone, PartialEq)]
pub struct GradeEntry {
    pub id: u64,
    pub course: String,
    pub credit_hours: f64,
    /// Grade points on the 4.0 scale.
    pub grade_points: f64,
    /// Letter grade as entered / derived, e.g. "A", "B+".
    pub letter: String,
}

/// The whole persisted state of the program.
#[derive(Debug, Clone, PartialEq)]
pub struct Store {
    /// Next id to hand out; ids are unique across every collection.
    pub next_id: u64,
    pub subjects: Vec<Subject>,
    pub cards: Vec<Flashcard>,
    pub sessions: Vec<StudySession>,
    pub exams: Vec<Exam>,
    pub grades: Vec<GradeEntry>,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            next_id: 1,
            subjects: Vec::new(),
            cards: Vec::new(),
            sessions: Vec::new(),
            exams: Vec::new(),
            grades: Vec::new(),
        }
    }
}

impl Store {
    /// Allocates a fresh unique id.
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Finds a subject by numeric id or case-insensitive exact name.
    pub fn find_subject(&self, key: &str) -> Option<&Subject> {
        if let Ok(id) = key.parse::<u64>() {
            if let Some(subject) = self.subjects.iter().find(|s| s.id == id) {
                return Some(subject);
            }
        }
        let lowered = key.to_lowercase();
        self.subjects
            .iter()
            .find(|s| s.name.to_lowercase() == lowered)
    }

    /// Mutable version of [`Store::find_subject`].
    pub fn find_subject_mut(&mut self, key: &str) -> Option<&mut Subject> {
        if let Ok(id) = key.parse::<u64>() {
            if self.subjects.iter().any(|s| s.id == id) {
                return self.subjects.iter_mut().find(|s| s.id == id);
            }
        }
        let lowered = key.to_lowercase();
        self.subjects
            .iter_mut()
            .find(|s| s.name.to_lowercase() == lowered)
    }

    /// Adds a subject, rejecting empty or duplicate names.
    /// Returns the new subject id.
    pub fn add_subject(&mut self, name: &str) -> Result<u64, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("اسم المادة فارغ / subject name is empty".to_string());
        }
        if self.find_subject(name).is_some() {
            return Err(format!("المادة موجودة أصلاً / subject already exists: {name}"));
        }
        let id = self.alloc_id();
        self.subjects.push(Subject::new(id, name));
        Ok(id)
    }

    /// Removes a subject by id or name. Returns the removed subject.
    pub fn remove_subject(&mut self, key: &str) -> Result<Subject, String> {
        let position = self
            .subjects
            .iter()
            .position(|s| {
                s.id.to_string() == key || s.name.to_lowercase() == key.to_lowercase()
            })
            .ok_or_else(|| format!("المادة غير موجودة / subject not found: {key}"))?;
        Ok(self.subjects.remove(position))
    }

    /// Overall completion across every subject, `0.0..=100.0`.
    pub fn overall_progress_percent(&self) -> f64 {
        let total: usize = self.subjects.iter().map(|s| s.topics.len()).sum();
        if total == 0 {
            return 0.0;
        }
        let done: usize = self.subjects.iter().map(|s| s.done_count()).sum();
        done as f64 * 100.0 / total as f64
    }

    /// Cards due on or before `today`, most overdue first.
    pub fn due_cards(&self, today: Date) -> Vec<&Flashcard> {
        let mut due: Vec<&Flashcard> =
            self.cards.iter().filter(|c| c.is_due(today)).collect();
        due.sort_by_key(|c| c.due_day);
        due
    }

    /// Exams sorted by date, soonest first.
    pub fn exams_sorted(&self) -> Vec<&Exam> {
        let mut exams: Vec<&Exam> = self.exams.iter().collect();
        exams.sort_by_key(|e| e.day);
        exams
    }
}

/// Renders a text progress bar like `██████░░░░` for `percent` (0..=100).
///
/// `width` is the number of cells. Values outside the range are clamped.
pub fn progress_bar(percent: f64, width: usize) -> String {
    let clamped = percent.clamp(0.0, 100.0);
    let filled = (clamped / 100.0 * width as f64).round() as usize;
    let filled = filled.min(width);
    let mut bar = String::with_capacity(width * 3);
    for _ in 0..filled {
        bar.push('█');
    }
    for _ in filled..width {
        bar.push('░');
    }
    bar
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_subject() -> Subject {
        let mut subject = Subject::new(1, "SQL");
        subject.topics.push(Topic {
            id: 2,
            title: "SELECT".to_string(),
            done: true,
        });
        subject.topics.push(Topic {
            id: 3,
            title: "JOIN".to_string(),
            done: false,
        });
        subject.topics.push(Topic {
            id: 4,
            title: "GROUP BY".to_string(),
            done: false,
        });
        subject
    }

    #[test]
    fn subject_progress() {
        let subject = sample_subject();
        assert_eq!(subject.done_count(), 1);
        assert!((subject.progress_percent() - 33.333).abs() < 0.01);
        assert_eq!(subject.unfinished_topics(), vec!["JOIN", "GROUP BY"]);
        let empty = Subject::new(9, "Empty");
        assert_eq!(empty.progress_percent(), 0.0);
    }

    #[test]
    fn store_subject_crud() {
        let mut store = Store::default();
        let id = store.add_subject("Oracle").unwrap();
        assert_eq!(id, 1);
        assert!(store.add_subject("oracle").is_err()); // duplicate, any case
        assert!(store.add_subject("   ").is_err());
        assert!(store.find_subject("ORACLE").is_some());
        assert!(store.find_subject("1").is_some());
        assert!(store.find_subject("nope").is_none());
        let removed = store.remove_subject("Oracle").unwrap();
        assert_eq!(removed.name, "Oracle");
        assert!(store.remove_subject("Oracle").is_err());
    }

    #[test]
    fn ids_are_unique_and_increasing() {
        let mut store = Store::default();
        let a = store.alloc_id();
        let b = store.alloc_id();
        assert!(b > a);
    }

    #[test]
    fn due_cards_sorted_most_overdue_first() {
        let today = Date::parse("2026-12-26").unwrap();
        let mut store = Store::default();
        let mut late = Flashcard::new(1, "SQL", "q1", "a1", today);
        late.due_day = today.days - 5;
        let mut soon = Flashcard::new(2, "SQL", "q2", "a2", today);
        soon.due_day = today.days;
        let mut future = Flashcard::new(3, "SQL", "q3", "a3", today);
        future.due_day = today.days + 3;
        store.cards = vec![soon, future, late];
        let due = store.due_cards(today);
        assert_eq!(due.len(), 2);
        assert_eq!(due[0].id, 1);
        assert_eq!(due[1].id, 2);
        assert_eq!(due[0].overdue_days(today), 5);
    }

    #[test]
    fn progress_bar_shapes() {
        assert_eq!(progress_bar(0.0, 10), "░░░░░░░░░░");
        assert_eq!(progress_bar(100.0, 10), "██████████");
        assert_eq!(progress_bar(50.0, 10), "█████░░░░░");
        assert_eq!(progress_bar(150.0, 4), "████"); // clamped
        assert_eq!(progress_bar(-20.0, 4), "░░░░"); // clamped
        assert_eq!(progress_bar(33.3, 10).chars().count(), 10);
    }

    #[test]
    fn overall_progress() {
        let mut store = Store::default();
        assert_eq!(store.overall_progress_percent(), 0.0);
        store.subjects.push(sample_subject());
        assert!((store.overall_progress_percent() - 33.333).abs() < 0.01);
    }
}
