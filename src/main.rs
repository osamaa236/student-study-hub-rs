//! منصة مذاكرة الطالب — Student Study Hub.
//!
//! An offline command-line study hub written in pure Rust (`std` only,
//! zero external crates):
//!
//! * subjects & topics with progress bars,
//! * spaced-repetition flashcards using the SM-2 algorithm,
//! * a study-session log with streaks and statistics,
//! * exam countdowns with a day-by-day revision-plan generator,
//! * a 4.0-scale GPA calculator (letters, percentages, credits),
//! * a Pomodoro timer,
//! * CSV import/export of flashcards,
//! * persistence to a JSON file via a hand-written serializer/parser.
//!
//! All user-facing messages are bilingual, Arabic first.

mod date;
mod flashcards;
mod gpa;
mod models;
mod planner;
mod stats;
mod storage;

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use date::Date;
use models::{progress_bar, Exam, Flashcard, GradeEntry, Store, StudySession, Topic};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let (data_path, args) = extract_data_flag(raw_args);
    match run(&data_path, &args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("❌ {message}");
            ExitCode::FAILURE
        }
    }
}

/// Pulls `--data <path>` / `--data=<path>` out of the argument list
/// wherever it appears, falling back to the default location
/// (`$STUDY_HUB_DATA` or `./student-study-hub.json`).
fn extract_data_flag(args: Vec<String>) -> (PathBuf, Vec<String>) {
    let mut data_path: Option<PathBuf> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut iter = args.into_iter().peekable();
    while let Some(arg) = iter.next() {
        if arg == "--data" {
            if let Some(path) = iter.next() {
                data_path = Some(PathBuf::from(path));
            }
        } else if let Some(path) = arg.strip_prefix("--data=") {
            data_path = Some(PathBuf::from(path));
        } else {
            rest.push(arg);
        }
    }
    (
        data_path.unwrap_or_else(storage::default_data_path),
        rest,
    )
}

/// Loads the store, dispatches the command, and saves when the
/// command reports that it changed something.
fn run(data_path: &PathBuf, args: &[String]) -> Result<(), String> {
    let command = args.first().map(|s| s.as_str()).unwrap_or("help");
    match command {
        "help" | "--help" | "-h" => {
            print_help();
            return Ok(());
        }
        "version" | "--version" | "-V" => {
            println!("منصة مذاكرة الطالب / student-study-hub {VERSION}");
            return Ok(());
        }
        "pomodoro" => return cmd_pomodoro(&args[1..]),
        _ => {}
    }

    let mut store = storage::load_store(data_path)?;
    let today = Date::today();
    let changed = dispatch(&mut store, today, command, &args[1..])?;
    if changed {
        storage::save_store(data_path, &store)?;
    }
    Ok(())
}

/// Routes a data command. Returns `true` when the store was modified.
fn dispatch(
    store: &mut Store,
    today: Date,
    command: &str,
    args: &[String],
) -> Result<bool, String> {
    match command {
        "subject" | "subjects" => cmd_subject(store, args),
        "topic" | "topics" => cmd_topic(store, args),
        "card" | "cards" | "flashcard" | "flashcards" => cmd_card(store, today, args),
        "session" | "sessions" | "log" => cmd_session(store, today, args),
        "stats" | "statistics" => {
            print_stats(store, today);
            Ok(false)
        }
        "exam" | "exams" => cmd_exam(store, today, args),
        "plan" => cmd_plan(store, today, args),
        "gpa" => cmd_gpa(store, args),
        "export-cards" => cmd_export_cards(store, args),
        "import-cards" => cmd_import_cards(store, today, args),
        "dashboard" | "today" => {
            print_dashboard(store, today);
            Ok(false)
        }
        "info" => {
            print_info(store, today);
            Ok(false)
        }
        other => Err(format!(
            "أمر غير معروف / unknown command: '{other}'\nجرّب / try: student-study-hub help"
        )),
    }
}

// ---------------------------------------------------------------------
// Small argument helpers
// ---------------------------------------------------------------------

/// Joins remaining words into one string (for names with spaces).
fn join_words(words: &[String]) -> String {
    words.join(" ").trim().to_string()
}

/// Reads the value of `--name value` or `--name=value` from `args`.
fn flag_value(args: &[String], name: &str) -> Option<String> {
    let prefix = format!("--{name}=");
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        if arg == &format!("--{name}") {
            return iter.next().cloned();
        }
        if let Some(value) = arg.strip_prefix(&prefix) {
            return Some(value.to_string());
        }
    }
    None
}

/// Positional arguments: everything that is not a `--flag` or a flag's
/// value. `flags_with_values` names the flags that consume a value.
fn positionals(args: &[String], flags_with_values: &[&str]) -> Vec<String> {
    let mut result = Vec::new();
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        if let Some(flag) = arg.strip_prefix("--") {
            let flag_name = flag.split('=').next().unwrap_or(flag);
            if flags_with_values.contains(&flag_name) && !flag.contains('=') {
                let _ = iter.next(); // skip the flag's value
            }
        } else {
            result.push(arg.clone());
        }
    }
    result
}

fn parse_u32(text: &str, what_arabic: &str, what_english: &str) -> Result<u32, String> {
    text.parse::<u32>().map_err(|_| {
        format!("{what_arabic} يجب أن يكون رقماً صحيحاً / {what_english} must be a whole number: '{text}'")
    })
}

fn parse_f64(text: &str, what_arabic: &str, what_english: &str) -> Result<f64, String> {
    text.parse::<f64>().map_err(|_| {
        format!("{what_arabic} يجب أن يكون رقماً / {what_english} must be a number: '{text}'")
    })
}

// ---------------------------------------------------------------------
// Subjects & topics
// ---------------------------------------------------------------------

fn cmd_subject(store: &mut Store, args: &[String]) -> Result<bool, String> {
    let action = args.first().map(|s| s.as_str()).unwrap_or("list");
    match action {
        "add" => {
            let name = join_words(&args[1..]);
            if name.is_empty() {
                return Err(
                    "الاستخدام / usage: subject add <اسم المادة / subject name>".to_string(),
                );
            }
            let id = store.add_subject(&name)?;
            println!("✅ أُضيفت المادة / subject added: {name} (#{id})");
            Ok(true)
        }
        "list" => {
            print_subjects(store);
            Ok(false)
        }
        "remove" | "delete" | "rm" => {
            let key = join_words(&args[1..]);
            if key.is_empty() {
                return Err("الاستخدام / usage: subject remove <name|id>".to_string());
            }
            let removed = store.remove_subject(&key)?;
            println!(
                "🗑️ حُذفت المادة / subject removed: {} ({} موضوع / topics)",
                removed.name,
                removed.topics.len()
            );
            Ok(true)
        }
        other => Err(format!(
            "أمر فرعي غير معروف / unknown subcommand: 'subject {other}' (add | list | remove)"
        )),
    }
}

fn print_subjects(store: &Store) {
    if store.subjects.is_empty() {
        println!("📭 لا توجد مواد بعد / no subjects yet.");
        println!("   أضف أول مادة / add your first:  subject add SQL");
        return;
    }
    println!("📚 المواد / Subjects");
    println!("────────────────────────────────────────────");
    for subject in &store.subjects {
        let percent = subject.progress_percent();
        println!(
            "#{:<3} {:<24} {} {:>5.1}%  ({}/{} موضوع / topics)",
            subject.id,
            subject.name,
            progress_bar(percent, 20),
            percent,
            subject.done_count(),
            subject.topics.len()
        );
    }
    let overall = store.overall_progress_percent();
    println!("────────────────────────────────────────────");
    println!(
        "الإجمالي / overall: {} {:.1}%",
        progress_bar(overall, 20),
        overall
    );
}

fn cmd_topic(store: &mut Store, args: &[String]) -> Result<bool, String> {
    let action = args.first().map(|s| s.as_str()).unwrap_or("list");
    match action {
        "add" => {
            if args.len() < 3 {
                return Err(
                    "الاستخدام / usage: topic add <subject> <عنوان الموضوع / topic title>"
                        .to_string(),
                );
            }
            let subject_key = args[1].clone();
            let title = join_words(&args[2..]);
            if store.find_subject(&subject_key).is_none() {
                return Err(format!(
                    "المادة غير موجودة / subject not found: {subject_key} (أضفها أولاً / add it first: subject add {subject_key})"
                ));
            }
            let id = store.alloc_id();
            let subject = store
                .find_subject_mut(&subject_key)
                .expect("subject checked above");
            if subject
                .topics
                .iter()
                .any(|t| t.title.to_lowercase() == title.to_lowercase())
            {
                return Err(format!(
                    "الموضوع موجود أصلاً في المادة / topic already exists: {title}"
                ));
            }
            subject.topics.push(Topic {
                id,
                title: title.clone(),
                done: false,
            });
            println!("✅ أُضيف الموضوع / topic added: [{subject_key}] {title} (#{id})");
            Ok(true)
        }
        "done" | "undone" => {
            if args.len() < 3 {
                return Err(format!(
                    "الاستخدام / usage: topic {action} <subject> <topic title|id>"
                ));
            }
            let subject_key = args[1].clone();
            let topic_key = join_words(&args[2..]);
            let subject = store.find_subject_mut(&subject_key).ok_or_else(|| {
                format!("المادة غير موجودة / subject not found: {subject_key}")
            })?;
            let topic = subject.find_topic_mut(&topic_key).ok_or_else(|| {
                format!("الموضوع غير موجود / topic not found: {topic_key}")
            })?;
            topic.done = action == "done";
            let title = topic.title.clone();
            let percent = subject.progress_percent();
            if action == "done" {
                println!("🎉 أحسنت! اكتمل الموضوع / topic done: {title}");
            } else {
                println!("↩️ أُعيد فتح الموضوع / topic reopened: {title}");
            }
            println!(
                "   تقدّم المادة / subject progress: {} {:.1}%",
                progress_bar(percent, 20),
                percent
            );
            Ok(true)
        }
        "list" => {
            let filter = if args.len() > 1 {
                Some(join_words(&args[1..]))
            } else {
                None
            };
            print_topics(store, filter.as_deref());
            Ok(false)
        }
        "remove" | "delete" | "rm" => {
            if args.len() < 3 {
                return Err("الاستخدام / usage: topic remove <subject> <topic>".to_string());
            }
            let subject_key = args[1].clone();
            let topic_key = join_words(&args[2..]);
            let subject = store.find_subject_mut(&subject_key).ok_or_else(|| {
                format!("المادة غير موجودة / subject not found: {subject_key}")
            })?;
            let position = subject
                .topics
                .iter()
                .position(|t| {
                    t.id.to_string() == topic_key
                        || t.title.to_lowercase() == topic_key.to_lowercase()
                })
                .ok_or_else(|| format!("الموضوع غير موجود / topic not found: {topic_key}"))?;
            let removed = subject.topics.remove(position);
            println!("🗑️ حُذف الموضوع / topic removed: {}", removed.title);
            Ok(true)
        }
        other => Err(format!(
            "أمر فرعي غير معروف / unknown subcommand: 'topic {other}' (add | done | undone | list | remove)"
        )),
    }
}

fn print_topics(store: &Store, filter: Option<&str>) {
    let mut printed_any = false;
    for subject in &store.subjects {
        if let Some(key) = filter {
            if subject.name.to_lowercase() != key.to_lowercase()
                && subject.id.to_string() != key
            {
                continue;
            }
        }
        printed_any = true;
        let percent = subject.progress_percent();
        println!(
            "📖 {} — {} {:.1}% ({}/{})",
            subject.name,
            progress_bar(percent, 20),
            percent,
            subject.done_count(),
            subject.topics.len()
        );
        if subject.topics.is_empty() {
            println!("   (لا مواضيع بعد / no topics yet)");
        }
        for topic in &subject.topics {
            let mark = if topic.done { "✅" } else { "⬜" };
            println!("   {mark} #{:<3} {}", topic.id, topic.title);
        }
    }
    if !printed_any {
        match filter {
            Some(key) => println!("📭 المادة غير موجودة / subject not found: {key}"),
            None => println!("📭 لا توجد مواد بعد / no subjects yet."),
        }
    }
}

// ---------------------------------------------------------------------
// Flashcards
// ---------------------------------------------------------------------

fn cmd_card(store: &mut Store, today: Date, args: &[String]) -> Result<bool, String> {
    let action = args.first().map(|s| s.as_str()).unwrap_or("list");
    match action {
        "add" => {
            // card add <subject> <front> :: <back>
            if args.len() < 3 {
                return Err(
                    "الاستخدام / usage: card add <subject> <السؤال / front> :: <الجواب / back>"
                        .to_string(),
                );
            }
            let subject = args[1].clone();
            let joined = join_words(&args[2..]);
            let (front, back) = joined.split_once("::").ok_or_else(|| {
                "افصل السؤال عن الجواب بـ :: / separate front and back with ::".to_string()
            })?;
            let front = front.trim().to_string();
            let back = back.trim().to_string();
            if front.is_empty() || back.is_empty() {
                return Err("وجه البطاقة وظهرها لا يخلوان / front and back must not be empty"
                    .to_string());
            }
            let id = store.alloc_id();
            store
                .cards
                .push(Flashcard::new(id, subject.clone(), front.clone(), back, today));
            println!("🃏 أُضيفت بطاقة / card added (#{id}) [{subject}] {front}");
            println!("   مستحقة اليوم / due today — راجعها بـ / review with: card review");
            Ok(true)
        }
        "list" => {
            let filter = if args.len() > 1 {
                Some(join_words(&args[1..]))
            } else {
                None
            };
            print_cards(store, today, filter.as_deref(), false);
            Ok(false)
        }
        "due" => {
            print_cards(store, today, None, true);
            Ok(false)
        }
        "review" => cmd_card_review(store, today, &args[1..]),
        "remove" | "delete" | "rm" => {
            let key = args.get(1).ok_or_else(|| {
                "الاستخدام / usage: card remove <id>".to_string()
            })?;
            let id: u64 = key.parse().map_err(|_| {
                format!("رقم البطاقة غير صالح / invalid card id: '{key}'")
            })?;
            let position = store
                .cards
                .iter()
                .position(|c| c.id == id)
                .ok_or_else(|| format!("البطاقة غير موجودة / card not found: #{id}"))?;
            let removed = store.cards.remove(position);
            println!("🗑️ حُذفت البطاقة / card removed: {}", removed.front);
            Ok(true)
        }
        other => Err(format!(
            "أمر فرعي غير معروف / unknown subcommand: 'card {other}' (add | list | due | review | remove)"
        )),
    }
}

fn print_cards(store: &Store, today: Date, filter: Option<&str>, due_only: bool) {
    let summary = flashcards::deck_summary(&store.cards, today);
    let mut shown = 0usize;
    for card in &store.cards {
        if due_only && !card.is_due(today) {
            continue;
        }
        if let Some(key) = filter {
            if card.subject.to_lowercase() != key.to_lowercase() {
                continue;
            }
        }
        shown += 1;
        let due = Date::from_days(card.due_day);
        let status = if due.is_due(today) {
            let overdue = card.overdue_days(today);
            if overdue > 0 {
                format!("مستحقة منذ {overdue} يوم / {overdue}d overdue")
            } else {
                "مستحقة اليوم / due today".to_string()
            }
        } else {
            format!("المراجعة القادمة / next: {due}")
        };
        println!(
            "#{:<3} [{}] {}  ⇒  {}  (تكرارات / reps {}, EF {:.2}، فاصل / interval {}d — {})",
            card.id,
            card.subject,
            card.front,
            card.back,
            card.repetitions,
            card.ease_factor,
            card.interval_days,
            status
        );
    }
    if shown == 0 {
        if due_only {
            println!("🎉 لا بطاقات مستحقة اليوم / no cards due today. أحسنت!");
        } else {
            println!("📭 لا توجد بطاقات / no flashcards yet.");
            println!("   مثال / example: card add SQL \"ما هي SELECT؟\" :: \"أمر استعلام البيانات\"");
        }
    }
    println!(
        "المجموع / deck: {} بطاقة / cards، مستحقة / due {}، جديدة / new {}، ناضجة / mature {}",
        summary.total, summary.due_today, summary.new_cards, summary.mature
    );
}

/// `card review` (interactive) or `card review <id> <0-5>` (one card).
fn cmd_card_review(store: &mut Store, today: Date, args: &[String]) -> Result<bool, String> {
    if args.len() >= 2 {
        let id: u64 = args[0]
            .parse()
            .map_err(|_| format!("رقم البطاقة غير صالح / invalid card id: '{}'", args[0]))?;
        let quality: u8 = args[1].parse().map_err(|_| {
            format!("درجة التقييم يجب أن تكون 0-5 / quality must be 0..=5: '{}'", args[1])
        })?;
        let card = store
            .cards
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("البطاقة غير موجودة / card not found: #{id}"))?;
        let front = card.front.clone();
        let outcome = flashcards::review_card(card, quality, today)?;
        print_review_outcome(&front, &outcome);
        return Ok(true);
    }
    if args.len() == 1 {
        return Err(
            "الاستخدام / usage: card review            (جلسة تفاعلية / interactive)\n             أو / or: card review <id> <0-5>"
                .to_string(),
        );
    }
    interactive_review(store, today)
}

fn print_review_outcome(front: &str, outcome: &flashcards::ReviewOutcome) {
    if outcome.relearned {
        println!(
            "🔁 {front} — ستعيدها غداً / relearn tomorrow (درجة / grade {}: {} / {})",
            outcome.quality,
            flashcards::quality_label_arabic(outcome.quality),
            flashcards::quality_label_english(outcome.quality)
        );
    } else {
        println!(
            "✅ {front} — المراجعة القادمة بعد {} يوم في {} / next review in {}d on {} (EF {:.2})",
            outcome.new_interval_days,
            outcome.due_date,
            outcome.new_interval_days,
            outcome.due_date,
            outcome.new_ease_factor
        );
    }
}

fn interactive_review(store: &mut Store, today: Date) -> Result<bool, String> {
    let due_ids: Vec<u64> = store.due_cards(today).iter().map(|c| c.id).collect();
    if due_ids.is_empty() {
        println!("🎉 لا بطاقات مستحقة اليوم / no cards due today. أحسنت!");
        return Ok(false);
    }
    println!(
        "🃏 جلسة مراجعة / review session: {} بطاقة مستحقة / due cards",
        due_ids.len()
    );
    println!("قيّم تذكّرك من 0 (نسيان تام) إلى 5 (تذكّر فوري) / grade recall 0 (blackout) to 5 (perfect).");
    println!("اكتب q للإنهاء / type q to quit.\n");

    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let mut reviewed = 0usize;
    let mut relearned = 0usize;

    for (index, id) in due_ids.iter().enumerate() {
        let (subject, front, back) = {
            let card = store
                .cards
                .iter()
                .find(|c| c.id == *id)
                .expect("due card exists");
            (
                card.subject.clone(),
                card.front.clone(),
                card.back.clone(),
            )
        };
        println!(
            "── بطاقة {}/{} [{}] ─────────────────────",
            index + 1,
            due_ids.len(),
            subject
        );
        println!("❓ {front}");
        print!("اضغط Enter لعرض الجواب / press Enter to reveal: ");
        std::io::stdout().flush().ok();
        match lines.next() {
            None => break, // EOF: end the session gracefully
            Some(Ok(line)) if line.trim().eq_ignore_ascii_case("q") => break,
            Some(Ok(_)) => {}
            Some(Err(_)) => break,
        }
        println!("💡 {back}");
        let quality = loop {
            print!("درجتك (0-5) / your grade (0-5): ");
            std::io::stdout().flush().ok();
            match lines.next() {
                None => return finish_review(reviewed, relearned),
                Some(Ok(line)) => {
                    let trimmed = line.trim();
                    if trimmed.eq_ignore_ascii_case("q") {
                        return finish_review(reviewed, relearned);
                    }
                    match trimmed.parse::<u8>() {
                        Ok(q) if q <= 5 => break q,
                        _ => println!("أدخل رقماً من 0 إلى 5 / enter a number from 0 to 5"),
                    }
                }
                Some(Err(_)) => return finish_review(reviewed, relearned),
            }
        };
        let card = store
            .cards
            .iter_mut()
            .find(|c| c.id == *id)
            .expect("due card exists");
        let outcome = flashcards::review_card(card, quality, today)?;
        if outcome.relearned {
            relearned += 1;
        }
        reviewed += 1;
        print_review_outcome(&front, &outcome);
        println!();
    }
    finish_review(reviewed, relearned)
}

fn finish_review(reviewed: usize, relearned: usize) -> Result<bool, String> {
    println!(
        "🏁 انتهت الجلسة / session done: راجعت {reviewed} بطاقة / reviewed {reviewed} cards، تحتاج إعادة / to relearn: {relearned}"
    );
    Ok(reviewed > 0)
}

// ---------------------------------------------------------------------
// CSV import / export
// ---------------------------------------------------------------------

fn cmd_export_cards(store: &Store, args: &[String]) -> Result<bool, String> {
    let path = args.first().ok_or_else(|| {
        "الاستخدام / usage: export-cards <ملف.csv / file.csv>".to_string()
    })?;
    let csv = flashcards::cards_to_csv(&store.cards);
    std::fs::write(path, csv).map_err(|err| {
        format!("تعذّرت كتابة الملف / cannot write file {path}: {err}")
    })?;
    println!(
        "📤 صُدّرت {} بطاقة إلى / exported {} cards to: {path}",
        store.cards.len(),
        store.cards.len()
    );
    Ok(false)
}

fn cmd_import_cards(store: &mut Store, today: Date, args: &[String]) -> Result<bool, String> {
    let path = args.first().ok_or_else(|| {
        "الاستخدام / usage: import-cards <ملف.csv / file.csv> [subject]".to_string()
    })?;
    let default_subject = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "عام".to_string());
    let contents = std::fs::read_to_string(path).map_err(|err| {
        format!("تعذّرت قراءة الملف / cannot read file {path}: {err}")
    })?;
    let (parsed, problems) = flashcards::parse_cards_csv(&contents, &default_subject);
    for problem in &problems {
        eprintln!("⚠️ {problem}");
    }
    let mut added = 0usize;
    let mut skipped_duplicates = 0usize;
    for csv_card in parsed {
        let duplicate = store.cards.iter().any(|c| {
            c.subject == csv_card.subject && c.front == csv_card.front
        });
        if duplicate {
            skipped_duplicates += 1;
            continue;
        }
        let id = store.alloc_id();
        store.cards.push(Flashcard::new(
            id,
            csv_card.subject,
            csv_card.front,
            csv_card.back,
            today,
        ));
        added += 1;
    }
    println!(
        "📥 استُوردت {added} بطاقة / imported {added} cards (تخطّي مكررة / duplicates skipped: {skipped_duplicates}، مشاكل / problems: {})",
        problems.len()
    );
    Ok(added > 0)
}

// ---------------------------------------------------------------------
// Study sessions & statistics
// ---------------------------------------------------------------------

fn cmd_session(store: &mut Store, today: Date, args: &[String]) -> Result<bool, String> {
    let action = args.first().map(|s| s.as_str()).unwrap_or("list");
    match action {
        "log" | "add" => {
            let rest = &args[1..];
            let positional = positionals(rest, &["date", "note"]);
            if positional.len() < 2 {
                return Err(
                    "الاستخدام / usage: session log <subject> <دقائق / minutes> [--date YYYY-MM-DD] [--note \"...\"]"
                        .to_string(),
                );
            }
            let subject = positional[0].clone();
            let minutes = parse_u32(&positional[1], "الدقائق", "minutes")?;
            if minutes == 0 {
                return Err("الدقائق يجب أن تكون أكبر من صفر / minutes must be greater than 0"
                    .to_string());
            }
            let day = match flag_value(rest, "date") {
                Some(text) => Date::parse(&text)?,
                None => today,
            };
            let note = flag_value(rest, "note").unwrap_or_default();
            let id = store.alloc_id();
            store.sessions.push(StudySession {
                id,
                subject: subject.clone(),
                minutes,
                day: day.days,
                note,
            });
            let stats = stats::compute_stats(&store.sessions, today);
            println!(
                "⏱️ سُجّلت جلسة / session logged: {subject} — {} ({}) في {day}",
                stats::format_duration_arabic(minutes as u64),
                stats::format_duration_english(minutes as u64)
            );
            println!(
                "   اليوم / today: {} | سلسلة الأيام / streak: {} يوم / days 🔥",
                stats::format_duration_english(stats.today_minutes),
                stats.current_streak
            );
            Ok(true)
        }
        "list" => {
            if store.sessions.is_empty() {
                println!("📭 لا جلسات مسجلة بعد / no study sessions logged yet.");
                println!("   مثال / example: session log SQL 45");
                return Ok(false);
            }
            let mut sessions: Vec<&StudySession> = store.sessions.iter().collect();
            sessions.sort_by_key(|s| (s.day, s.id));
            println!("⏱️ جلسات المذاكرة / Study sessions");
            for session in sessions.iter().rev().take(20) {
                let date = Date::from_days(session.day);
                let note = if session.note.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", session.note)
                };
                println!(
                    "   {date} ({}) [{:<16}] {:>4} دقيقة / min{note}",
                    date.weekday().arabic_name(),
                    session.subject,
                    session.minutes
                );
            }
            if sessions.len() > 20 {
                println!("   … و {} جلسة أقدم / and {} older sessions", sessions.len() - 20, sessions.len() - 20);
            }
            Ok(false)
        }
        other => Err(format!(
            "أمر فرعي غير معروف / unknown subcommand: 'session {other}' (log | list)"
        )),
    }
}

fn print_stats(store: &Store, today: Date) {
    let stats = stats::compute_stats(&store.sessions, today);
    println!("📊 إحصائيات المذاكرة / Study statistics");
    println!("────────────────────────────────────────────");
    if stats.session_count == 0 {
        println!("📭 لا جلسات بعد / no sessions yet — سجّل أول جلسة / log one: session log SQL 45");
        return;
    }
    println!(
        "المجموع الكلي / total: {} ({}) في {} جلسة / sessions",
        stats::format_duration_arabic(stats.total_minutes),
        stats::format_duration_english(stats.total_minutes),
        stats.session_count
    );
    println!(
        "اليوم / today: {} | آخر 7 أيام / last 7 days: {}",
        stats::format_duration_english(stats.today_minutes),
        stats::format_duration_english(stats.last_seven_days_minutes)
    );
    println!(
        "المتوسط اليومي (أيام نشطة) / avg per active day: {:.0} دقيقة / min",
        stats.average_per_active_day
    );
    println!(
        "المتوسط اليومي (تقويمي) / avg per calendar day: {:.0} دقيقة / min",
        stats.average_per_calendar_day
    );
    println!(
        "أطول جلسة / longest session: {} دقيقة / min | أيام نشطة / active days: {}",
        stats.longest_session_minutes, stats.active_days
    );
    println!(
        "🔥 السلسلة الحالية / current streak: {} يوم / days | الأطول / longest streak: {} يوم / days",
        stats.current_streak, stats.longest_streak
    );

    println!("\nحسب المادة / by subject:");
    let max_subject = stats.per_subject.first().map(|(_, m)| *m).unwrap_or(1);
    for (subject, minutes) in &stats.per_subject {
        let share = if stats.total_minutes > 0 {
            *minutes as f64 * 100.0 / stats.total_minutes as f64
        } else {
            0.0
        };
        let bar_width = (*minutes as f64 / max_subject as f64 * 24.0).round() as usize;
        println!(
            "   {:<20} {} {:>6} ({:>4.1}%)",
            subject,
            "█".repeat(bar_width.max(1)),
            stats::format_duration_english(*minutes),
            share
        );
    }

    println!("\nآخر 7 أيام / last 7 days:");
    let max_day = stats
        .last_seven_days
        .iter()
        .map(|(_, m)| *m)
        .max()
        .unwrap_or(0)
        .max(1);
    for (date, minutes) in &stats.last_seven_days {
        let bar_width = (*minutes as f64 / max_day as f64 * 24.0).round() as usize;
        let marker = if *date == today { " ← اليوم / today" } else { "" };
        println!(
            "   {date} {:<10} {:<24} {:>4} دقيقة / min{marker}",
            date.weekday().arabic_name(),
            "█".repeat(bar_width),
            minutes
        );
    }
}

// ---------------------------------------------------------------------
// Exams & revision plan
// ---------------------------------------------------------------------

fn cmd_exam(store: &mut Store, today: Date, args: &[String]) -> Result<bool, String> {
    let action = args.first().map(|s| s.as_str()).unwrap_or("list");
    match action {
        "add" => {
            if args.len() < 3 {
                return Err(
                    "الاستخدام / usage: exam add <subject> <YYYY-MM-DD> [عنوان / title]"
                        .to_string(),
                );
            }
            let subject = args[1].clone();
            let date = Date::parse(&args[2])?;
            let title = if args.len() > 3 {
                join_words(&args[3..])
            } else {
                "امتحان".to_string()
            };
            let id = store.alloc_id();
            store.exams.push(Exam {
                id,
                subject: subject.clone(),
                title: title.clone(),
                day: date.days,
            });
            let days_left = today.days_until(date);
            let (arabic, english) = planner::urgency_label(days_left);
            println!("📅 أُضيف الامتحان / exam added (#{id}): [{subject}] {title} — {date} ({})", date.weekday().arabic_name());
            println!("   تبقّى / days left: {days_left} يوم / days — {arabic} / {english}");
            println!("   أنشئ خطة مراجعة / build a plan: plan {id}");
            Ok(true)
        }
        "list" => {
            print_exams(store, today);
            Ok(false)
        }
        "remove" | "delete" | "rm" => {
            let key = args
                .get(1)
                .ok_or_else(|| "الاستخدام / usage: exam remove <id>".to_string())?;
            let id: u64 = key
                .parse()
                .map_err(|_| format!("رقم الامتحان غير صالح / invalid exam id: '{key}'"))?;
            let position = store
                .exams
                .iter()
                .position(|e| e.id == id)
                .ok_or_else(|| format!("الامتحان غير موجود / exam not found: #{id}"))?;
            let removed = store.exams.remove(position);
            println!(
                "🗑️ حُذف الامتحان / exam removed: [{}] {}",
                removed.subject, removed.title
            );
            Ok(true)
        }
        other => Err(format!(
            "أمر فرعي غير معروف / unknown subcommand: 'exam {other}' (add | list | remove)"
        )),
    }
}

fn print_exams(store: &Store, today: Date) {
    if store.exams.is_empty() {
        println!("📭 لا امتحانات مسجلة / no exams recorded yet.");
        println!("   مثال / example: exam add SQL 2027-01-15 الامتحان النهائي");
        return;
    }
    println!("📅 الامتحانات القادمة / Exams");
    println!("────────────────────────────────────────────");
    for exam in store.exams_sorted() {
        let date = Date::from_days(exam.day);
        let days_left = exam.days_left(today);
        let (arabic, english) = planner::urgency_label(days_left);
        println!(
            "#{:<3} [{:<16}] {:<20} {date} ({}) — تبقّى {days_left} يوم / {days_left}d left — {arabic} / {english}",
            exam.id,
            exam.subject,
            exam.title,
            date.weekday().arabic_name()
        );
    }
}

fn cmd_plan(store: &mut Store, today: Date, args: &[String]) -> Result<bool, String> {
    let positional = positionals(args, &["from", "minutes-per-topic"]);
    let key = positional.first().ok_or_else(|| {
        "الاستخدام / usage: plan <exam id|subject> [--from YYYY-MM-DD] [--minutes-per-topic 45]"
            .to_string()
    })?;
    let exam = store
        .exams
        .iter()
        .find(|e| {
            e.id.to_string() == *key || e.subject.to_lowercase() == key.to_lowercase()
        })
        .cloned()
        .ok_or_else(|| format!("الامتحان غير موجود / exam not found: {key} (جرّب / try: exam list)"))?;
    let start = match flag_value(args, "from") {
        Some(text) => Date::parse(&text)?,
        None => today,
    };
    let minutes_per_topic: u32 = match flag_value(args, "minutes-per-topic") {
        Some(text) => parse_u32(&text, "الدقائق لكل موضوع", "minutes per topic")?,
        None => 45,
    };

    let subject = store.find_subject(&exam.subject);
    let plan = planner::plan_for_exam(&exam, subject, start);
    let exam_date = Date::from_days(exam.day);
    let (arabic, english) = planner::urgency_label(plan.days_left);

    println!(
        "🗓️ خطة مراجعة / revision plan: [{}] {} — الامتحان / exam {exam_date} ({})",
        exam.subject,
        exam.title,
        exam_date.weekday().arabic_name()
    );
    println!(
        "تبقّى / days left: {} يوم / days — {arabic} / {english}",
        plan.days_left
    );
    if subject.is_none() {
        println!(
            "⚠️ المادة '{}' غير موجودة في قائمة المواد، فلا مواضيع لتوزيعها / subject not in your subject list, so there are no topics to distribute.",
            exam.subject
        );
        println!("   أضفها ومواضيعها / add it: subject add {} ثم / then topic add {} <title>", exam.subject, exam.subject);
    } else if plan.topic_count == 0 {
        println!("🎉 كل مواضيع المادة مكتملة / all topics are done — ركّز على المراجعة والبطاقات / focus on review and flashcards.");
    } else {
        println!(
            "مواضيع متبقية / unfinished topics: {} موزعة على {} يوم دراسة / spread over {} study days",
            plan.topic_count,
            plan.days.len(),
            plan.days.len()
        );
    }
    println!("────────────────────────────────────────────");

    if plan.days.is_empty() {
        println!("الامتحان مضى / the exam has already passed. بالتوفيق في القادم!");
        return Ok(false);
    }
    let mut total_suggested: u64 = 0;
    for day in &plan.days {
        let suggested = planner::suggested_minutes(day, minutes_per_topic);
        total_suggested += suggested as u64;
        let label = if day.is_final_review && day.topics.is_empty() {
            "🏁 مراجعة نهائية + امتحان تجريبي / final review + mock exam".to_string()
        } else if day.topics.is_empty() {
            "🌿 يوم خفيف: بطاقات ومراجعة سريعة / light day: flashcards & quick review"
                .to_string()
        } else {
            day.topics.join("، ")
        };
        println!(
            "{} ({:<10}) ~{:>3} دقيقة / min  {}",
            day.date,
            day.date.weekday().arabic_name(),
            suggested,
            label
        );
    }
    println!("────────────────────────────────────────────");
    println!(
        "إجمالي وقت المراجعة المقترح / total suggested revision: {} ({})",
        stats::format_duration_arabic(total_suggested),
        stats::format_duration_english(total_suggested)
    );
    Ok(false)
}

// ---------------------------------------------------------------------
// GPA
// ---------------------------------------------------------------------

fn cmd_gpa(store: &mut Store, args: &[String]) -> Result<bool, String> {
    let action = args.first().map(|s| s.as_str()).unwrap_or("list");
    match action {
        "add" => {
            // gpa add <course...> <credits> <grade>
            if args.len() < 4 {
                return Err(
                    "الاستخدام / usage: gpa add <اسم المقرر / course> <ساعات معتمدة / credits> <درجة / grade: A | B+ | 87>"
                        .to_string(),
                );
            }
            let grade_text = args[args.len() - 1].clone();
            let credits_text = args[args.len() - 2].clone();
            let course = join_words(&args[1..args.len() - 2]);
            let credits = parse_f64(&credits_text, "الساعات المعتمدة", "credit hours")?;
            if credits <= 0.0 {
                return Err("الساعات المعتمدة يجب أن تكون أكبر من صفر / credit hours must be > 0"
                    .to_string());
            }
            let (letter, points) = gpa::parse_grade(&grade_text)?;
            let id = store.alloc_id();
            store.grades.push(GradeEntry {
                id,
                course: course.clone(),
                credit_hours: credits,
                grade_points: points,
                letter: letter.clone(),
            });
            println!(
                "🎓 أُضيف المقرر / course added (#{id}): {course} — {credits} ساعة / credits، درجة / grade {letter} ({points:.1})"
            );
            print_gpa_summary(store);
            Ok(true)
        }
        "list" | "calc" | "show" => {
            print_grades(store);
            Ok(false)
        }
        "remove" | "delete" | "rm" => {
            let key = args
                .get(1)
                .ok_or_else(|| "الاستخدام / usage: gpa remove <id>".to_string())?;
            let id: u64 = key
                .parse()
                .map_err(|_| format!("رقم المقرر غير صالح / invalid course id: '{key}'"))?;
            let position = store
                .grades
                .iter()
                .position(|g| g.id == id)
                .ok_or_else(|| format!("المقرر غير موجود / course not found: #{id}"))?;
            let removed = store.grades.remove(position);
            println!("🗑️ حُذف المقرر / course removed: {}", removed.course);
            print_gpa_summary(store);
            Ok(true)
        }
        "quick" => {
            // gpa quick 3:A 4:B+ 2:87   — one-off calculation, not saved.
            if args.len() < 2 {
                return Err(
                    "الاستخدام / usage: gpa quick <credits:grade>...  مثال / e.g. gpa quick 3:A 4:B+ 2:87"
                        .to_string(),
                );
            }
            let mut entries: Vec<GradeEntry> = Vec::new();
            for (index, token) in args[1..].iter().enumerate() {
                let (credits_text, grade_text) = token.split_once(':').ok_or_else(|| {
                    format!("صيغة غير صحيحة / bad format: '{token}' (credits:grade)")
                })?;
                let credits = parse_f64(credits_text, "الساعات", "credits")?;
                let (letter, points) = gpa::parse_grade(grade_text)?;
                entries.push(GradeEntry {
                    id: index as u64,
                    course: format!("مقرر {}", index + 1),
                    credit_hours: credits,
                    grade_points: points,
                    letter,
                });
            }
            match gpa::compute_gpa(&entries) {
                Some(result) => print_gpa_result(&result),
                None => println!("لا ساعات معتمدة لحساب المعدل / no credit hours to compute a GPA."),
            }
            Ok(false)
        }
        "project" => {
            // gpa project <credits> <grade> — what-if, not saved.
            if args.len() < 3 {
                return Err(
                    "الاستخدام / usage: gpa project <ساعات / credits> <درجة متوقعة / expected grade>"
                        .to_string(),
                );
            }
            let credits = parse_f64(&args[1], "الساعات", "credits")?;
            let (letter, points) = gpa::parse_grade(&args[2])?;
            match gpa::projected_gpa(&store.grades, credits, points) {
                Some(projected) => println!(
                    "🔮 لو أخذت {letter} في {credits} ساعة يصبح معدلك {projected:.2} / if you score {letter} over {credits} credits your GPA becomes {projected:.2}"
                ),
                None => println!("لا ساعات لحساب التوقع / no credits to project from."),
            }
            Ok(false)
        }
        "target" => {
            // gpa target <target-gpa> <future-credits>
            if args.len() < 3 {
                return Err(
                    "الاستخدام / usage: gpa target <المعدل المستهدف / target GPA> <ساعات قادمة / future credits>"
                        .to_string(),
                );
            }
            let target = parse_f64(&args[1], "المعدل المستهدف", "target GPA")?;
            let future_credits = parse_f64(&args[2], "الساعات القادمة", "future credits")?;
            match gpa::required_average(&store.grades, future_credits, target) {
                Some(required) => {
                    let letter = gpa::points_to_letter(required);
                    println!(
                        "🎯 لبلوغ معدل {target:.2} تحتاج متوسط {required:.2} ({letter}) في الساعات القادمة ({future_credits}) / to reach {target:.2} you need to average {required:.2} ({letter}) over the next {future_credits} credits"
                    );
                }
                None => println!(
                    "⚠️ معدل {target:.2} غير قابل للتحقيق في {future_credits} ساعة قادمة حتى بدرجات A كاملة / {target:.2} is unreachable within {future_credits} future credits, even with straight As. جرّب هدفاً أقرب أو ساعات أكثر / try a nearer target or more credits."
                ),
            }
            Ok(false)
        }
        other => Err(format!(
            "أمر فرعي غير معروف / unknown subcommand: 'gpa {other}' (add | list | remove | quick | project | target)"
        )),
    }
}

fn print_grades(store: &Store) {
    if store.grades.is_empty() {
        println!("📭 لا مقررات مسجلة بعد / no courses recorded yet.");
        println!("   مثال / example: gpa add \"قواعد البيانات\" 3 A");
        println!("   حساب سريع دون حفظ / one-off: gpa quick 3:A 4:B+ 2:87");
        return;
    }
    println!("🎓 المقررات / Courses");
    println!("────────────────────────────────────────────");
    for grade in &store.grades {
        println!(
            "#{:<3} {:<28} {:>4.1} ساعة / credits  {:<3} ({:.1} نقطة / points)",
            grade.id, grade.course, grade.credit_hours, grade.letter, grade.grade_points
        );
    }
    println!("────────────────────────────────────────────");
    print_gpa_summary(store);
}

fn print_gpa_summary(store: &Store) {
    match gpa::compute_gpa(&store.grades) {
        Some(result) => print_gpa_result(&result),
        None => println!("لا مقررات لحساب المعدل بعد / no courses yet to compute a GPA."),
    }
}

fn print_gpa_result(result: &gpa::GpaResult) {
    println!(
        "المعدل التراكمي / cumulative GPA: {:.2} / 4.00  ({:.1}%، تقدير / letter {})",
        result.gpa, result.percent, result.letter
    );
    println!(
        "الساعات المعتمدة / total credits: {:.1} في {} مقرر / courses — {} / {}",
        result.total_credits,
        result.course_count,
        gpa::standing_arabic(result.gpa),
        gpa::standing_english(result.gpa)
    );
}

// ---------------------------------------------------------------------
// Pomodoro
// ---------------------------------------------------------------------

fn cmd_pomodoro(args: &[String]) -> Result<(), String> {
    let work_minutes: u64 = match flag_value(args, "work") {
        Some(text) => parse_u32(&text, "دقائق العمل", "work minutes")? as u64,
        None => 25,
    };
    let break_minutes: u64 = match flag_value(args, "break") {
        Some(text) => parse_u32(&text, "دقائق الراحة", "break minutes")? as u64,
        None => 5,
    };
    let cycles: u32 = match flag_value(args, "cycles") {
        Some(text) => parse_u32(&text, "عدد الدورات", "cycles")?,
        None => 4,
    };
    // Seconds overrides make the timer testable and usable for
    // very short sprints: --work-seconds / --break-seconds.
    let work_seconds: u64 = match flag_value(args, "work-seconds") {
        Some(text) => parse_u32(&text, "ثواني العمل", "work seconds")? as u64,
        None => work_minutes * 60,
    };
    let break_seconds: u64 = match flag_value(args, "break-seconds") {
        Some(text) => parse_u32(&text, "ثواني الراحة", "break seconds")? as u64,
        None => break_minutes * 60,
    };
    if cycles == 0 {
        return Err("عدد الدورات يجب أن يكون 1 على الأقل / cycles must be at least 1".to_string());
    }
    if work_seconds == 0 {
        return Err("مدة العمل يجب أن تكون أكبر من صفر / work duration must be > 0".to_string());
    }

    println!(
        "🍅 بومودورو / Pomodoro: عمل / work {}، راحة / break {}، دورات / cycles {}",
        format_clock(work_seconds),
        format_clock(break_seconds),
        cycles
    );
    println!("ركّز على مهمة واحدة / focus on one task. Ctrl+C للإيقاف / to stop.\n");

    for cycle in 1..=cycles {
        run_phase(
            &format!("🍅 دورة {cycle}/{cycles} — وقت التركيز / focus"),
            work_seconds,
        );
        println!("\u{07}✅ انتهت دورة التركيز {cycle} / focus cycle {cycle} done!");
        if cycle < cycles && break_seconds > 0 {
            run_phase("☕ استراحة / break — قم وتمدد واشرب ماء", break_seconds);
            println!("\u{07}🔔 انتهت الاستراحة / break over — عودة للتركيز / back to focus.");
        }
    }
    let total_focus = work_seconds * cycles as u64;
    println!(
        "\n🏁 أحسنت! أكملت {cycles} دورة بومودورو / completed {cycles} Pomodoro cycles — تركيز كلي / total focus {}",
        format_clock(total_focus)
    );
    println!(
        "سجّل جلستك / log it: session log <subject> {}",
        (total_focus / 60).max(1)
    );
    Ok(())
}

/// Counts one Pomodoro phase down second by second.
fn run_phase(label: &str, total_seconds: u64) {
    println!("{label} ({})", format_clock(total_seconds));
    let mut remaining = total_seconds;
    while remaining > 0 {
        print!("\r   ⏳ المتبقي / remaining: {}   ", format_clock(remaining));
        std::io::stdout().flush().ok();
        std::thread::sleep(Duration::from_secs(1));
        remaining -= 1;
    }
    print!("\r   ⏳ المتبقي / remaining: 00:00   \n");
    std::io::stdout().flush().ok();
}

/// Formats seconds as `MM:SS` (hours appear when needed: `H:MM:SS`).
fn format_clock(total_seconds: u64) -> String {
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

// ---------------------------------------------------------------------
// Dashboard & info
// ---------------------------------------------------------------------

fn print_dashboard(store: &Store, today: Date) {
    println!(
        "🏠 منصة مذاكرة الطالب / Student Study Hub — {today} ({} / {})",
        today.weekday().arabic_name(),
        today.weekday().english_name()
    );
    println!("════════════════════════════════════════════");

    let overall = store.overall_progress_percent();
    println!(
        "📚 تقدّم المواد / subjects progress: {} {:.1}% ({} مادة / subjects)",
        progress_bar(overall, 24),
        overall,
        store.subjects.len()
    );

    let summary = flashcards::deck_summary(&store.cards, today);
    println!(
        "🃏 البطاقات / flashcards: {} مستحقة اليوم / due today (من / of {}، متأخرة / overdue {})",
        summary.due_today, summary.total, summary.overdue
    );

    let stats = stats::compute_stats(&store.sessions, today);
    println!(
        "⏱️ مذاكرة اليوم / studied today: {} | 🔥 سلسلة / streak: {} يوم / days | المجموع / total: {}",
        stats::format_duration_english(stats.today_minutes),
        stats.current_streak,
        stats::format_duration_english(stats.total_minutes)
    );

    match gpa::compute_gpa(&store.grades) {
        Some(result) => println!(
            "🎓 المعدل التراكمي / GPA: {:.2} / 4.00 ({})",
            result.gpa, result.letter
        ),
        None => println!("🎓 المعدل التراكمي / GPA: لا مقررات بعد / no courses yet"),
    }

    let upcoming: Vec<&Exam> = store
        .exams_sorted()
        .into_iter()
        .filter(|e| !Date::from_days(e.day).is_before(today))
        .collect();
    if upcoming.is_empty() {
        println!("📅 لا امتحانات قادمة مسجلة / no upcoming exams recorded.");
    } else {
        println!("📅 أقرب الامتحانات / nearest exams:");
        for exam in upcoming.iter().take(3) {
            println!(
                "   [{}] {} — {} (تبقّى {} يوم / {}d left)",
                exam.subject,
                exam.title,
                Date::from_days(exam.day),
                exam.days_left(today),
                exam.days_left(today)
            );
        }
    }

    println!("════════════════════════════════════════════");
    if summary.due_today > 0 {
        println!("👉 ابدأ بمراجعة البطاقات / start with your cards: card review");
    } else if stats.today_minutes == 0 {
        println!("👉 لم تذاكر اليوم بعد / nothing studied yet today: pomodoro");
    } else {
        println!("👉 واصل التقدم / keep going: plan <exam id> أو / or stats");
    }
}

fn print_info(store: &Store, today: Date) {
    let counts = storage::store_counts(store);
    println!("ℹ️ منصة مذاكرة الطالب / student-study-hub {VERSION}");
    println!("اليوم / today: {today} ({})", today.weekday().arabic_name());
    for (name, count) in &counts {
        println!("   {name}: {count}");
    }
    println!("ملف البيانات / data file: --data <path> أو متغير البيئة / or env STUDY_HUB_DATA");
}

// ---------------------------------------------------------------------
// Help
// ---------------------------------------------------------------------

fn print_help() {
    println!(
        r#"🏠 منصة مذاكرة الطالب — Student Study Hub {VERSION}
منصة مذاكرة تعمل دون إنترنت: مواد ومواضيع، بطاقات تكرار متباعد (SM-2)،
سجل جلسات وإحصائيات، عدّ تنازلي للامتحانات وخطط مراجعة، حساب المعدل، وبومودورو.
Offline study hub: subjects & topics, spaced-repetition flashcards (SM-2),
study log & statistics, exam countdown & revision plans, GPA, Pomodoro.

الاستخدام / USAGE:
  student-study-hub [--data <path>] <command> [args...]
  ملف البيانات الافتراضي / default data file: ./student-study-hub.json
  أو متغير البيئة / or env var: STUDY_HUB_DATA=<path>

المواد والمواضيع / SUBJECTS & TOPICS:
  subject add <name>                     إضافة مادة / add a subject
  subject list                           عرض المواد مع شريط التقدم / list with progress bars
  subject remove <name|id>               حذف مادة / remove a subject
  topic add <subject> <title...>         إضافة موضوع / add a topic
  topic done <subject> <title|id>        إتمام موضوع / mark topic done
  topic undone <subject> <title|id>      إعادة فتح موضوع / reopen a topic
  topic list [subject]                   عرض المواضيع / list topics
  topic remove <subject> <title|id>      حذف موضوع / remove a topic

البطاقات (تكرار متباعد SM-2) / FLASHCARDS:
  card add <subject> <front> :: <back>   إضافة بطاقة / add a card
  card list [subject]                    عرض البطاقات / list cards
  card due                               البطاقات المستحقة اليوم / cards due today
  card review                            جلسة مراجعة تفاعلية (درجة 0-5) / interactive review
  card review <id> <0-5>                 مراجعة بطاقة واحدة / review one card
  card remove <id>                       حذف بطاقة / remove a card
  export-cards <file.csv>                تصدير البطاقات CSV / export cards to CSV
  import-cards <file.csv> [subject]      استيراد بطاقات CSV / import cards from CSV

جلسات المذاكرة / STUDY SESSIONS:
  session log <subject> <minutes> [--date YYYY-MM-DD] [--note "..."]
                                         تسجيل جلسة / log a session
  session list                           آخر الجلسات / recent sessions
  stats                                  إحصائيات وسلاسل أيام / statistics & streaks

الامتحانات وخطة المراجعة / EXAMS & PLAN:
  exam add <subject> <YYYY-MM-DD> [title...]   إضافة امتحان / add an exam
  exam list                              العد التنازلي / countdown list
  exam remove <id>                       حذف امتحان / remove an exam
  plan <exam id|subject> [--from YYYY-MM-DD] [--minutes-per-topic 45]
                                         خطة مراجعة يومية / day-by-day revision plan

المعدل التراكمي / GPA:
  gpa add <course...> <credits> <grade>  إضافة مقرر (A | B+ | 87) / add a course
  gpa list                               المقررات والمعدل / courses & cumulative GPA
  gpa remove <id>                        حذف مقرر / remove a course
  gpa quick <credits:grade>...           حساب سريع دون حفظ / one-off, e.g. 3:A 4:B+
  gpa target <target> <future credits>   المتوسط اللازم لهدف / average needed for a target
  gpa project <credits> <grade>          توقّع المعدل / what-if projection

بومودورو / POMODORO:
  pomodoro [--work 25] [--break 5] [--cycles 4]
           [--work-seconds N] [--break-seconds N]
                                         مؤقّت تركيز / focus timer (seconds override for tests)

أخرى / OTHER:
  dashboard                              لوحة اليوم / today's overview
  info                                   معلومات وعدّادات / info & counts
  help                                   هذه المساعدة / this help
  version                                الإصدار / version

أمثلة سريعة / QUICK EXAMPLES:
  student-study-hub subject add SQL
  student-study-hub topic add SQL "جملة SELECT"
  student-study-hub topic done SQL "جملة SELECT"
  student-study-hub card add SQL "ما هي SELECT؟" :: "أمر استعلام البيانات"
  student-study-hub session log SQL 45
  student-study-hub exam add SQL 2027-01-15 "الامتحان النهائي"
  student-study-hub plan SQL
  student-study-hub gpa add "قواعد البيانات" 3 A
  student-study-hub pomodoro --work 25 --break 5 --cycles 4"#
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_flag_extraction() {
        let (path, rest) = extract_data_flag(vec![
            "--data".to_string(),
            "/tmp/x.json".to_string(),
            "subject".to_string(),
            "list".to_string(),
        ]);
        assert_eq!(path, PathBuf::from("/tmp/x.json"));
        assert_eq!(rest, vec!["subject", "list"]);

        let (path, rest) = extract_data_flag(vec![
            "stats".to_string(),
            "--data=/tmp/y.json".to_string(),
        ]);
        assert_eq!(path, PathBuf::from("/tmp/y.json"));
        assert_eq!(rest, vec!["stats"]);
    }

    #[test]
    fn flag_and_positional_parsing() {
        let args: Vec<String> = ["SQL", "45", "--date", "2026-12-25", "--note=مراجعة"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(flag_value(&args, "date").as_deref(), Some("2026-12-25"));
        assert_eq!(flag_value(&args, "note").as_deref(), Some("مراجعة"));
        assert_eq!(flag_value(&args, "missing"), None);
        assert_eq!(
            positionals(&args, &["date", "note"]),
            vec!["SQL".to_string(), "45".to_string()]
        );
    }

    #[test]
    fn clock_formatting() {
        assert_eq!(format_clock(0), "00:00");
        assert_eq!(format_clock(65), "01:05");
        assert_eq!(format_clock(1500), "25:00");
        assert_eq!(format_clock(3661), "1:01:01");
    }

    #[test]
    fn dispatch_subject_topic_flow() {
        let mut store = Store::default();
        let today = Date::parse("2026-12-26").unwrap();
        let args = |words: &[&str]| words.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(dispatch(&mut store, today, "subject", &args(&["add", "SQL"])).unwrap());
        assert!(dispatch(
            &mut store,
            today,
            "topic",
            &args(&["add", "SQL", "SELECT", "statement"])
        )
        .unwrap());
        assert_eq!(store.subjects[0].topics[0].title, "SELECT statement");
        assert!(dispatch(
            &mut store,
            today,
            "topic",
            &args(&["done", "SQL", "SELECT statement"])
        )
        .unwrap());
        assert!(store.subjects[0].topics[0].done);
        assert!(dispatch(&mut store, today, "bogus", &[]).is_err());
    }
}
