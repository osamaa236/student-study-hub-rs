//! GPA calculation on the 4.0 scale, with letter grades and percentages.
//!
//! Grade-point table (a common university scheme):
//!
//! | Letter | Points | Percent range |
//! |--------|--------|---------------|
//! | A      | 4.0    | 90–100        |
//! | A-     | 3.7    | 85–89         |
//! | B+     | 3.3    | 80–84         |
//! | B      | 3.0    | 75–79         |
//! | B-     | 2.7    | 70–74         |
//! | C+     | 2.3    | 65–69         |
//! | C      | 2.0    | 60–64         |
//! | C-     | 1.7    | 55–59         |
//! | D+     | 1.3    | 53–54         |
//! | D      | 1.0    | 50–52         |
//! | F      | 0.0    | below 50      |

use crate::models::GradeEntry;

/// All recognised letter grades with their grade points, best first.
pub const LETTER_POINTS: &[(&str, f64)] = &[
    ("A", 4.0),
    ("A-", 3.7),
    ("B+", 3.3),
    ("B", 3.0),
    ("B-", 2.7),
    ("C+", 2.3),
    ("C", 2.0),
    ("C-", 1.7),
    ("D+", 1.3),
    ("D", 1.0),
    ("F", 0.0),
];

/// Grade points for a letter grade (case-insensitive, `A+` counts as `A`).
pub fn letter_to_points(letter: &str) -> Option<f64> {
    let normalised = letter.trim().to_uppercase();
    let normalised = if normalised == "A+" { "A" } else { &normalised };
    LETTER_POINTS
        .iter()
        .find(|(name, _)| *name == normalised)
        .map(|(_, points)| *points)
}

/// Letter grade for a percentage mark in `0..=100`.
pub fn percent_to_letter(percent: f64) -> &'static str {
    if percent >= 90.0 {
        "A"
    } else if percent >= 85.0 {
        "A-"
    } else if percent >= 80.0 {
        "B+"
    } else if percent >= 75.0 {
        "B"
    } else if percent >= 70.0 {
        "B-"
    } else if percent >= 65.0 {
        "C+"
    } else if percent >= 60.0 {
        "C"
    } else if percent >= 55.0 {
        "C-"
    } else if percent >= 53.0 {
        "D+"
    } else if percent >= 50.0 {
        "D"
    } else {
        "F"
    }
}

/// Grade points for a percentage mark.
pub fn percent_to_points(percent: f64) -> f64 {
    letter_to_points(percent_to_letter(percent)).unwrap_or(0.0)
}

/// Closest letter grade for a grade-point value (used for the overall GPA).
pub fn points_to_letter(points: f64) -> &'static str {
    // Thresholds sit halfway between neighbouring grade points.
    if points >= 3.85 {
        "A"
    } else if points >= 3.5 {
        "A-"
    } else if points >= 3.15 {
        "B+"
    } else if points >= 2.85 {
        "B"
    } else if points >= 2.5 {
        "B-"
    } else if points >= 2.15 {
        "C+"
    } else if points >= 1.85 {
        "C"
    } else if points >= 1.5 {
        "C-"
    } else if points >= 1.15 {
        "D+"
    } else if points >= 0.5 {
        "D"
    } else {
        "F"
    }
}

/// Arabic honours/standing description for a GPA value.
pub fn standing_arabic(gpa: f64) -> &'static str {
    if gpa >= 3.7 {
        "امتياز مع مرتبة الشرف"
    } else if gpa >= 3.3 {
        "جيد جداً"
    } else if gpa >= 2.7 {
        "جيد"
    } else if gpa >= 2.0 {
        "مقبول"
    } else if gpa >= 1.0 {
        "ضعيف — يحتاج اجتهاداً أكبر"
    } else {
        "راسب — لا تستسلم، خطط من جديد"
    }
}

/// English standing description for a GPA value.
pub fn standing_english(gpa: f64) -> &'static str {
    if gpa >= 3.7 {
        "Excellent (honours)"
    } else if gpa >= 3.3 {
        "Very good"
    } else if gpa >= 2.7 {
        "Good"
    } else if gpa >= 2.0 {
        "Pass / acceptable"
    } else if gpa >= 1.0 {
        "Weak — needs more effort"
    } else {
        "Failing — regroup and plan again"
    }
}

/// Parses a grade written either as a letter (`A`, `b+`) or as a
/// percentage (`87`, `87%`, `87.5`). Returns `(letter, grade_points)`.
pub fn parse_grade(text: &str) -> Result<(String, f64), String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("الدرجة فارغة / grade is empty".to_string());
    }
    if let Some(points) = letter_to_points(trimmed) {
        let letter = trimmed.to_uppercase();
        let letter = if letter == "A+" { "A".to_string() } else { letter };
        return Ok((letter, points));
    }
    let numeric = trimmed.strip_suffix('%').unwrap_or(trimmed);
    if let Ok(percent) = numeric.parse::<f64>() {
        if !(0.0..=100.0).contains(&percent) {
            return Err(format!(
                "النسبة يجب أن تكون بين 0 و 100 / percent must be 0..=100, got {percent}"
            ));
        }
        return Ok((
            percent_to_letter(percent).to_string(),
            percent_to_points(percent),
        ));
    }
    Err(format!(
        "درجة غير مفهومة / unrecognised grade: '{text}' (مثال / e.g. A, B+, 87, 87%)"
    ))
}

/// Result of a GPA computation.
#[derive(Debug, Clone, PartialEq)]
pub struct GpaResult {
    /// Weighted GPA on the 4.0 scale.
    pub gpa: f64,
    /// The same GPA expressed as a percentage of 4.0.
    pub percent: f64,
    /// Total credit hours counted.
    pub total_credits: f64,
    /// Total quality points (Σ points × credits).
    pub quality_points: f64,
    /// Number of courses counted.
    pub course_count: usize,
    /// Closest overall letter grade.
    pub letter: &'static str,
}

/// Computes the credit-weighted GPA of `grades`.
/// Returns `None` when there are no courses or zero total credits.
pub fn compute_gpa(grades: &[GradeEntry]) -> Option<GpaResult> {
    let total_credits: f64 = grades.iter().map(|g| g.credit_hours).sum();
    if grades.is_empty() || total_credits <= 0.0 {
        return None;
    }
    let quality_points: f64 = grades
        .iter()
        .map(|g| g.grade_points * g.credit_hours)
        .sum();
    let gpa = quality_points / total_credits;
    Some(GpaResult {
        gpa,
        percent: gpa / 4.0 * 100.0,
        total_credits,
        quality_points,
        course_count: grades.len(),
        letter: points_to_letter(gpa),
    })
}

/// What GPA would result from adding a hypothetical course?
/// Useful for "what if I get an A in Networks?" planning.
pub fn projected_gpa(
    grades: &[GradeEntry],
    extra_credits: f64,
    extra_points: f64,
) -> Option<f64> {
    let total_credits: f64 = grades.iter().map(|g| g.credit_hours).sum::<f64>() + extra_credits;
    if total_credits <= 0.0 {
        return None;
    }
    let quality: f64 = grades
        .iter()
        .map(|g| g.grade_points * g.credit_hours)
        .sum::<f64>()
        + extra_points * extra_credits;
    Some(quality / total_credits)
}

/// Average grade points needed over `future_credits` to reach
/// `target_gpa`, given the courses already completed.
/// Returns `None` when the target is mathematically unreachable (> 4.0)
/// or already secured even with straight Fs... in the secured case the
/// required average is `Some(0.0)`.
pub fn required_average(
    grades: &[GradeEntry],
    future_credits: f64,
    target_gpa: f64,
) -> Option<f64> {
    if future_credits <= 0.0 {
        return None;
    }
    let done_credits: f64 = grades.iter().map(|g| g.credit_hours).sum();
    let done_quality: f64 = grades
        .iter()
        .map(|g| g.grade_points * g.credit_hours)
        .sum();
    let needed_quality = target_gpa * (done_credits + future_credits) - done_quality;
    let required = needed_quality / future_credits;
    if required > 4.0 {
        None
    } else {
        Some(required.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(course: &str, credits: f64, letter: &str) -> GradeEntry {
        GradeEntry {
            id: 0,
            course: course.to_string(),
            credit_hours: credits,
            grade_points: letter_to_points(letter).unwrap(),
            letter: letter.to_string(),
        }
    }

    #[test]
    fn letter_table() {
        assert_eq!(letter_to_points("A"), Some(4.0));
        assert_eq!(letter_to_points("a"), Some(4.0));
        assert_eq!(letter_to_points("A+"), Some(4.0));
        assert_eq!(letter_to_points("B+"), Some(3.3));
        assert_eq!(letter_to_points("F"), Some(0.0));
        assert_eq!(letter_to_points("E"), None);
        assert_eq!(letter_to_points(""), None);
    }

    #[test]
    fn percent_boundaries() {
        assert_eq!(percent_to_letter(100.0), "A");
        assert_eq!(percent_to_letter(90.0), "A");
        assert_eq!(percent_to_letter(89.9), "A-");
        assert_eq!(percent_to_letter(85.0), "A-");
        assert_eq!(percent_to_letter(80.0), "B+");
        assert_eq!(percent_to_letter(75.0), "B");
        assert_eq!(percent_to_letter(70.0), "B-");
        assert_eq!(percent_to_letter(65.0), "C+");
        assert_eq!(percent_to_letter(60.0), "C");
        assert_eq!(percent_to_letter(55.0), "C-");
        assert_eq!(percent_to_letter(53.0), "D+");
        assert_eq!(percent_to_letter(50.0), "D");
        assert_eq!(percent_to_letter(49.9), "F");
        assert_eq!(percent_to_letter(0.0), "F");
        assert_eq!(percent_to_points(92.0), 4.0);
    }

    #[test]
    fn parse_grade_forms() {
        assert_eq!(parse_grade("A").unwrap(), ("A".to_string(), 4.0));
        assert_eq!(parse_grade("b+").unwrap().0, "B+");
        assert_eq!(parse_grade("87").unwrap().0, "A-");
        assert_eq!(parse_grade("87%").unwrap().0, "A-");
        assert_eq!(parse_grade(" 92.5 ").unwrap().0, "A");
        assert!(parse_grade("101").is_err());
        assert!(parse_grade("-5").is_err());
        assert!(parse_grade("xyz").is_err());
        assert!(parse_grade("").is_err());
    }

    #[test]
    fn weighted_gpa() {
        // 3cr A (12.0) + 3cr B (9.0) + 2cr C (4.0) = 25 / 8 = 3.125
        let grades = vec![
            entry("SQL", 3.0, "A"),
            entry("Networks", 3.0, "B"),
            entry("Maths", 2.0, "C"),
        ];
        let result = compute_gpa(&grades).unwrap();
        assert!((result.gpa - 3.125).abs() < 1e-9);
        assert!((result.percent - 78.125).abs() < 1e-9);
        assert_eq!(result.total_credits, 8.0);
        assert_eq!(result.course_count, 3);
        assert_eq!(result.letter, "B"); // 3.125 is below the 3.15 B+ threshold
    }

    #[test]
    fn gpa_edge_cases() {
        assert!(compute_gpa(&[]).is_none());
        let zero_credit = vec![GradeEntry {
            id: 1,
            course: "Seminar".to_string(),
            credit_hours: 0.0,
            grade_points: 4.0,
            letter: "A".to_string(),
        }];
        assert!(compute_gpa(&zero_credit).is_none());
        let perfect = vec![entry("A", 3.0, "A"), entry("B", 4.0, "A")];
        assert_eq!(compute_gpa(&perfect).unwrap().gpa, 4.0);
        assert_eq!(compute_gpa(&perfect).unwrap().letter, "A");
    }

    #[test]
    fn projection_and_required_average() {
        let grades = vec![entry("SQL", 3.0, "B")]; // 9 quality / 3 credits
        // Adding 3cr A: (9 + 12) / 6 = 3.5
        assert!((projected_gpa(&grades, 3.0, 4.0).unwrap() - 3.5).abs() < 1e-9);
        // To reach 3.5 overall with 3 future credits: need (3.5*6-9)/3 = 4.0
        assert!((required_average(&grades, 3.0, 3.5).unwrap() - 4.0).abs() < 1e-9);
        // 3.9 is unreachable: (3.9*6-9)/3 = 4.8 > 4.0
        assert!(required_average(&grades, 3.0, 3.9).is_none());
        // Already secured target needs 0.
        assert_eq!(required_average(&grades, 3.0, 1.0), Some(0.0));
        assert!(required_average(&grades, 0.0, 3.0).is_none());
    }

    #[test]
    fn standing_labels() {
        assert_eq!(standing_english(3.9), "Excellent (honours)");
        assert_eq!(standing_english(2.0), "Pass / acceptable");
        assert!(!standing_arabic(3.9).is_empty());
        assert_eq!(points_to_letter(4.0), "A");
        assert_eq!(points_to_letter(0.0), "F");
        assert_eq!(points_to_letter(3.0), "B");
    }
}
