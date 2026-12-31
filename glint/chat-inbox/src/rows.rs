//! Only a live group gets a reply form. Choices, text, submission and
//! cancellation belong to Glint even while a row is being refreshed.
use crate::{
    calendar::Clock,
    model::{Item, Pull, Section},
    words::Words,
};
use serde_json::{Value, json};

pub fn label(text: &str, bytes: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.chars() {
        if c.is_control() || c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if out.len() + usize::from(space) + c.len_utf8() > bytes {
            out.truncate(out.floor_char_boundary(bytes.saturating_sub(3).min(out.len())));
            out.push('…');
            break;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    out
}

fn state(pr: &Pull, w: Words) -> (u8, &'static str, &'static str) {
    let checks = &pr.checks;
    match pr.state.as_str() {
        "open" if checks["failing"].as_u64().is_some_and(|n| n > 0) => (0, w.failed(), "danger"),
        "open" if checks == "running" => (1, w.running(), "neutral"),
        "open"
            if checks["done"]["total"].as_u64().is_some_and(|n| n > 0)
                && checks["done"]["passed"] == checks["done"]["total"] =>
        {
            (2, w.passed(), "success")
        }
        "open" => (2, w.open(), "neutral"),
        "draft" => (3, w.draft(), "neutral"),
        "merged" => (5, w.merged(), "success"),
        "closed" => (5, w.closed(), "neutral"),
        _ => (4, "PR", "neutral"),
    }
}

/// The row's badge, and a line for each pull request.
fn reviews(row: &Item<'_>, clock: Clock) -> (Value, Vec<String>) {
    let w = clock.words;
    let mut pulls: Vec<_> = row
        .task
        .and_then(|t| t.pull_request.as_ref())
        .into_iter()
        .collect();
    if let Some(p) = &row.source.pull_request
        && !pulls.iter().any(|other| other.number == p.number)
    {
        pulls.push(p);
    }
    pulls.sort_by_key(|p| state(p, w).0);
    let lines = pulls.iter().map(|p| {
        let done = &p.checks["done"];
        let mut line = format!("PR #{} · {}", p.number, state(p, w).1);
        if let Some(n) = p.checks["failing"].as_u64() {
            line += &format!(" · {n}");
        } else if let (Some(passed), Some(total)) =
            (done["passed"].as_u64(), done["total"].as_u64())
        {
            line += &format!(" · CI {passed}/{total}");
        }
        line
    });
    let badge = if let Some(local) = row.until {
        let day = clock.wake_label(local);
        json!({"text":day,"tooltip":format!("{day} 09:00")})
    } else if let Some(pr) = pulls.first() {
        let (_, name, tone) = state(pr, w);
        json!({"text":name,"tone":tone,"tooltip":format!("PR #{} · {name}",pr.number)})
    } else {
        Value::Null
    };
    (badge, lines.collect())
}

/// Where the chat belongs. Its agent is not said: Glint draws the mark.
fn context(row: &Item<'_>, w: Words, projects: bool) -> Vec<String> {
    let s = row.source;
    let mut parts = Vec::new();
    if let Some(family) = row.family {
        parts.push(format!("↳ {}", family.title));
    }
    for (is, word) in [
        (s.main, w.main()),
        (s.terminal, w.terminal()),
        (s.machine.is_some(), w.remote()),
    ] {
        if is {
            parts.push(word.into());
        }
    }
    if projects && !s.project.is_empty() {
        parts.push(s.project.clone());
    }
    parts
}

/// Why the row waits. Glint writes the question of a chat itself: before the
/// detail of a closed row, above the choices of an open one.
fn reason(row: &Item<'_>, w: Words) -> String {
    let s = row.source;
    if row.question.is_some() {
        return String::new();
    }
    if s.offline {
        return w.offline().into();
    }
    let asks: Vec<_> = [
        (w.permission(), s.permission_count),
        (w.form(), s.form_count),
    ]
    .into_iter()
    .filter(|(_, n)| *n > 0)
    .map(|(name, n)| match n {
        1 => name.to_owned(),
        _ => format!("{name} ×{n}"),
    })
    .collect();
    if !asks.is_empty() {
        return asks.join(" · ");
    }
    if matches!(row.section, Section::Needs | Section::Snoozed) {
        return match s.stage.as_str() {
            "review" if s.reviewed => w.merge(),
            "review" => w.review(),
            "plan" if s.ready => w.plan(),
            // Its agent stopped, its rounds are used up or a step failed:
            // Glint does not say which.
            _ if s.number.is_some() => w.stuck(),
            _ => w.answer(),
        }
        .into();
    }
    if s.status == "queued" {
        return w.queued().into();
    }
    String::new()
}

/// `projects` says that a row has to name its project.
pub fn render(row: &Item<'_>, clock: Clock, mornings: &[Value], projects: bool) -> Value {
    let w = clock.words;
    let (badge, pulls) = reviews(row, clock);
    let title = label(&row.title(), 384);
    let age = row.since.map(|at| clock.age(at));
    let meta = match (row.unseen, age) {
        (true, Some(age)) => format!("• {age}"),
        (true, None) => "•".into(),
        (false, age) => age.unwrap_or_default(),
    };
    let mut detail = vec![reason(row, w)];
    detail.extend(context(row, w, projects));
    detail.retain(|part| !part.trim().is_empty());
    let mut body = Vec::new();
    if let Some(task) = row.task
        && task.id != row.source.id
        && !title.ends_with(task.title.trim())
    {
        body.push(format!("{}: {}", w.task(), label(&task.title, 480)));
    }
    body.extend(pulls);
    let mut result = json!({
        "id":row.id, "target":row.target(),
        "title":if title.is_empty(){w.inbox()}else{&title},
        "detail":label(&detail.join(" · "),640),"meta":meta,"badge":badge,
        "body":body.join("\n")
    });
    if row.question.is_some() {
        result["reply"] = json!({"undoMs":4000});
    }
    match row.section {
        Section::Needs => {
            result["actions"] =
                json!([{"id":"snooze","label":w.snooze(),"icon":"clock","options":mornings}])
        }
        Section::Snoozed => {
            result["actions"] = json!([{"id":"restore","label":w.restore(),"icon":"undo"}])
        }
        _ => {}
    }
    result
}
