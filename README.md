# 🏠 منصة مذاكرة الطالب — Student Study Hub

منصة مذاكرة تعمل **دون إنترنت** من سطر الأوامر، مكتوبة بلغة **Rust** بالكامل
وبدون أي مكتبات خارجية (`std` فقط). الرسائل ثنائية اللغة، العربية أولاً.

An **offline** command-line study hub written in pure **Rust** with **zero
external crates** (`std` only). All messages are bilingual, Arabic first.

صُنعت بواسطة / Made by **Osama Onour** — بورتسودان، السودان / Port Sudan, Sudan.

---

## ✨ المميزات / Features

- 📚 **المواد والمواضيع / Subjects & topics** — تتبّع التقدّم مع أشرطة تقدم
  نصية ونسب مئوية لكل مادة وللإجمالي.
- 🃏 **بطاقات تكرار متباعد / Spaced-repetition flashcards** — خوارزمية
  **SM-2** الحقيقية (عامل سهولة، فواصل 1 ← 6 ← ×EF)، جلسة مراجعة تفاعلية
  بتقييم 0–5، وبطاقات مستحقة ومتأخرة.
- ⏱️ **سجل جلسات وإحصائيات / Study log & statistics** — دقائق لكل مادة،
  متوسط يومي، آخر 7 أيام، وسلاسل مذاكرة يومية (streaks) حالية وأطول.
- 📅 **عدّ تنازلي للامتحانات وخطة مراجعة / Exam countdown & revision plan** —
  توزيع المواضيع غير المكتملة يوماً بيوم حتى الامتحان، مع يوم مراجعة نهائية.
- 🎓 **حساب المعدل التراكمي / GPA calculator** — مقياس 4.0، درجات حرفية
  ونسب مئوية، ساعات معتمدة، حساب سريع، توقّع «ماذا لو»، والمعدل اللازم لهدف.
- 🍅 **مؤقّت بومودورو / Pomodoro timer** — عمل/راحة/دورات قابلة للضبط،
  مع تجاوز بالثواني للاختبار والجلسات القصيرة.
- 📤📥 **استيراد وتصدير البطاقات CSV / Flashcard CSV import & export**.
- 💾 **حفظ JSON يدوي / Hand-written JSON persistence** — مسلسِل ومحلّل JSON
  مكتوبان من الصفر (بدون serde)، وحفظ آمن عبر ملف مؤقت ثم إعادة تسمية.
- 🗓️ **حساب تواريخ مدنية من الصفر / Civil-date math from scratch** —
  خوارزمية `days_from_civil` (Howard Hinnant)، بدون chrono.

## 🔨 البناء / Build

يتطلب Rust (إصدار 2021) / Requires Rust (edition 2021):

```bash
git clone https://github.com/osamaonour/student-study-hub-rs.git
cd student-study-hub-rs
cargo build --release
cargo test
```

الملف التنفيذي / The binary: `target/release/student-study-hub`
(على ويندوز / on Windows: `student-study-hub.exe`).

اختيارياً ثبّته في مسارك / Optionally install it on your PATH:

```bash
cargo install --path .
```

## 💾 ملف البيانات / Data file

كل بياناتك في ملف JSON واحد قابل للقراءة والنسخ الاحتياطي.
All your data lives in one human-readable JSON file you can back up.

- الافتراضي / default: `./student-study-hub.json`
- أو / or: `--data <path>` في أي موضع / anywhere in the command
- أو متغير البيئة / or env var: `STUDY_HUB_DATA=<path>`

```bash
student-study-hub --data ~/my-study.json subject list
STUDY_HUB_DATA=~/my-study.json student-study-hub dashboard
```

> ملاحظة: «اليوم» يُحسب بتوقيت UTC. في السودان (UTC+2) قد يتأخر انقلاب
> التاريخ حتى ساعتين بعد منتصف الليل المحلي.
> Note: "today" is the UTC calendar day; in Sudan (UTC+2) the date may
> roll over up to two hours after local midnight.

## 🚀 أمثلة استخدام / Usage examples

فيما يلي كل الأوامر بأمثلة حقيقية. / Every subcommand, with real examples.

### لوحة اليوم / Dashboard

```bash
student-study-hub dashboard
student-study-hub info
student-study-hub help
student-study-hub version
```

### المواد والمواضيع / Subjects & topics

```bash
student-study-hub subject add SQL
student-study-hub subject add "شبكات الحاسوب"
student-study-hub subject list
student-study-hub subject remove SQL        # أو بالرقم / or by id

student-study-hub topic add SQL "جملة SELECT"
student-study-hub topic add SQL "الربط JOIN"
student-study-hub topic add SQL "التجميع GROUP BY"
student-study-hub topic done SQL "جملة SELECT"
student-study-hub topic undone SQL "جملة SELECT"
student-study-hub topic list                # كل المواد / all subjects
student-study-hub topic list SQL            # مادة واحدة / one subject
student-study-hub topic remove SQL "التجميع GROUP BY"
```

### البطاقات / Flashcards (SM-2)

افصل وجه البطاقة عن ظهرها بـ `::` / Separate front and back with `::`:

```bash
student-study-hub card add SQL "ما هي SELECT؟" :: "أمر استعلام البيانات من جدول"
student-study-hub card add SQL "ما الفرق بين WHERE و HAVING؟" :: "WHERE تصفّي الصفوف قبل التجميع، HAVING بعده"
student-study-hub card list
student-study-hub card list SQL
student-study-hub card due
student-study-hub card review               # جلسة تفاعلية: Enter لعرض الجواب ثم درجة 0-5
student-study-hub card review 7 5           # مراجعة بطاقة واحدة برقمها ودرجة
student-study-hub card remove 7
```

درجات التقييم / Quality grades: `0` نسيان تام / blackout، `1`–`2` إجابة
خاطئة / wrong، `3` صحيحة بصعوبة / correct with difficulty، `4` صحيحة بعد
تردد / hesitation، `5` تذكّر فوري / perfect recall. الدرجة أقل من 3 تعيد
البطاقة إلى الغد؛ غير ذلك تتوسع الفواصل: يوم، 6 أيام، ثم × عامل السهولة.
Grades below 3 relearn tomorrow; otherwise intervals grow 1 → 6 → ×EF.

### استيراد وتصدير CSV / CSV import & export

```bash
student-study-hub export-cards cards.csv
student-study-hub import-cards cards.csv
student-study-hub import-cards new-cards.csv SQL   # مادة افتراضية لصفوف بلا مادة
```

صيغة الملف / File format (`subject,front,back`، والصف ذو العمودين
`front,back` مقبول أيضاً / two-column rows are also accepted):

```csv
subject,front,back
SQL,ما هي SELECT؟,أمر استعلام البيانات
شبكات,ما هو TCP؟,بروتوكول نقل موثوق
```

### جلسات المذاكرة والإحصائيات / Sessions & statistics

```bash
student-study-hub session log SQL 45
student-study-hub session log SQL 30 --note "مراجعة JOIN"
student-study-hub session log "شبكات الحاسوب" 60 --date 2026-12-25
student-study-hub session list
student-study-hub stats
```

`stats` يعرض المجموع، متوسطات يومية، التوزيع حسب المادة، آخر 7 أيام،
والسلسلة الحالية والأطول. / `stats` shows totals, daily averages,
per-subject breakdown, the last 7 days, and current/longest streaks.

### الامتحانات وخطة المراجعة / Exams & revision plan

```bash
student-study-hub exam add SQL 2027-01-15 "الامتحان النهائي"
student-study-hub exam add "شبكات الحاسوب" 2027-01-20
student-study-hub exam list
student-study-hub exam remove 12

student-study-hub plan SQL
student-study-hub plan 12
student-study-hub plan SQL --from 2026-12-28 --minutes-per-topic 30
```

الخطة توزّع مواضيع المادة غير المكتملة بالتساوي على أيام الدراسة المتبقية
وتحجز اليوم الأخير قبل الامتحان للمراجعة النهائية وامتحان تجريبي (عندما
تكون هناك 3 أيام دراسة على الأقل). / The plan spreads the subject's
unfinished topics evenly over the remaining study days and reserves the
last day before the exam for final review + a mock exam (with ≥3 study days).

### المعدل التراكمي / GPA

```bash
student-study-hub gpa add "قواعد البيانات" 3 A
student-study-hub gpa add "شبكات الحاسوب" 4 B+
student-study-hub gpa add "الرياضيات" 2 87        # نسبة مئوية مقبولة / percent OK
student-study-hub gpa list
student-study-hub gpa remove 15

student-study-hub gpa quick 3:A 4:B+ 2:87         # حساب سريع دون حفظ / one-off
student-study-hub gpa project 3 A                 # ماذا لو أخذت A في 3 ساعات؟
student-study-hub gpa target 3.5 12               # المتوسط اللازم لبلوغ 3.5
```

جدول الدرجات / Grade table: A=4.0 (90+)، A-=3.7 (85+)، B+=3.3 (80+)،
B=3.0 (75+)، B-=2.7 (70+)، C+=2.3 (65+)، C=2.0 (60+)، C-=1.7 (55+)،
D+=1.3 (53+)، D=1.0 (50+)، F=0.0 (أقل من 50 / below 50).

### بومودورو / Pomodoro

```bash
student-study-hub pomodoro                                # 25/5 × 4 دورات
student-study-hub pomodoro --work 50 --break 10 --cycles 3
student-study-hub pomodoro --work-seconds 10 --break-seconds 3 --cycles 2   # اختبار سريع
```

## 🗂️ بنية المشروع / Project structure

```
src/
  main.rs        واجهة سطر الأوامر ثنائية اللغة / bilingual CLI
  models.rs      نموذج البيانات وأشرطة التقدم / data model & progress bars
  flashcards.rs  خوارزمية SM-2 و CSV / SM-2 algorithm & CSV
  planner.rs     العد التنازلي وخطة المراجعة / countdown & revision planner
  gpa.rs         حساب المعدل / GPA calculation
  stats.rs       إحصائيات وسلاسل المذاكرة / statistics & streaks
  storage.rs     JSON يدوي وحفظ الملف / hand-written JSON & file storage
  date.rs        حساب التواريخ المدنية / civil-date arithmetic
```

كل وحدة تحمل اختباراتها / Every module carries its own unit tests:

```bash
cargo test
```

## 📄 الرخصة / License

MIT © 2026 Osama Onour — انظر / see [LICENSE](LICENSE).
