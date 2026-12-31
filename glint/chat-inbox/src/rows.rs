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

fn reviews(row: &Item<'_>, clock: Clock) -> (Value, Vec<Value>) {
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
    let mut details = Vec::new();
    for p in &pulls {
        let (_, name, _) = state(p, w);
        let checks = &p.checks;
        let summary = if let Some(n) = checks["failing"].as_u64() {
            format!("{} · {n}", w.failed())
        } else if let (Some(passed), Some(total)) = (
            checks["done"]["passed"].as_u64(),
            checks["done"]["total"].as_u64(),
        ) {
            format!("CI · {passed}/{total}")
        } else {
            name.into()
        };
        details.push(json!({"title":format!("PR #{} · {name}",p.number),"text":summary}));
    }
    let badge = if let Some(local) = row.until {
        json!({"text":clock.wake_label(local),"tooltip":format!("{} 09:00",clock.wake_label(local))})
    } else if let Some(due) = &row.due
        && (due.overdue || pulls.first().is_none_or(|p| state(p, w).0 != 0))
    {
        json!({"text":due.label,"tone":if due.overdue {"danger"} else {"neutral"},"tooltip":clock.date(due.date)})
    } else if let Some(pr) = pulls.first() {
        let (_, name, tone) = state(pr, w);
        json!({"text":name,"tone":tone,"tooltip":format!("PR #{} · {name}",pr.number)})
    } else {
        Value::Null
    };
    (badge, details)
}

fn context(row: &Item<'_>, w: Words) -> String {
    let s = row.source;
    let mut parts = vec![];
    if !s.agent.is_empty() {
        parts.push(s.agent.as_str());
    }
    if let Some(family) = row.family {
        parts.push(family.title.as_str());
    }
    if s.main {
        parts.push(w.main());
    }
    if s.terminal {
        parts.push(w.terminal());
    }
    if s.machine.is_some() {
        parts.push(w.remote());
    }
    if !s.project.is_empty() {
        parts.push(&s.project);
    }
    parts.join(" / ")
}

fn reason(row: &Item<'_>, w: Words) -> String {
    let s = row.source;
    if let Some(group) = row.question {
        return group
            .items
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
    }
    if s.offline {
        return w.offline().into();
    }
    if s.permission_count > 0 || s.form_count > 0 {
        let mut actions = Vec::new();
        if s.permission_count > 0 {
            actions.push(format!("{} ×{}", w.permission(), s.permission_count));
        }
        if s.form_count > 0 {
            actions.push(format!("{} ×{}", w.form(), s.form_count));
        }
        return actions.join(" · ");
    }
    if matches!(row.section, Section::Needs | Section::Snoozed) {
        return match s.stage.as_str() {
            "review" if s.reviewed => w.merge(),
            "review" => w.review(),
            "plan" if s.ready => w.plan(),
            _ if s.number.is_some() => w.task(),
            _ => w.answer(),
        }
        .into();
    }
    String::new()
}

pub fn render(row: &Item<'_>, clock: Clock, options: &[Value]) -> Value {
    let w = clock.words;
    let (badge, mut details) = reviews(row, clock);
    let context = context(row, w);
    let reason = reason(row, w);
    let title = label(&row.title(), 384);
    let age = clock.age(row.since);
    let meta = if row.unseen {
        format!("• {age}")
    } else {
        age
    };
    let detail = if reason.is_empty() {
        context.clone()
    } else if context.is_empty() {
        reason.clone()
    } else {
        format!("{reason} · {context}")
    };
    if let Some(task) = row.task
        && task.id != row.source.id
    {
        details.insert(0,json!({"title":format!("{} #{}",w.task(),task.number.unwrap_or_default()),"text":label(&task.title,480)}));
    }
    let mut result = json!({
        "id":row.id, "target":row.target(),
        "title":if title.is_empty(){w.inbox()}else{&title},
        "detail":label(&detail,640),"meta":meta,"badge":badge,
        "details":details
    });
    if let Some(group) = row.question {
        result["reply"] = json!({"undoMs":4000});
        let suggestions = group
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let recommended = p.choices.get(p.recommended?)?;
                let prefix = if group.items.len() > 1 {
                    format!("{} · ", i + 1)
                } else {
                    String::new()
                };
                Some(format!("{prefix}★ {recommended}"))
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let body = if suggestions.is_empty() {
            context
        } else {
            format!("{context} · {suggestions}")
        };
        result["body"] = json!(label(&body, 384));
    } else {
        result["body"] = json!(label(&detail, 640));
    }
    match row.section {
        Section::Needs => {
            result["actions"] = json!([
                {"id":"tomorrow","label":w.tomorrow(),"key":"r"},
                {"id":"snooze","label":w.snooze(),"options":options}
            ])
        }
        Section::Snoozed => result["actions"] = json!([{"id":"restore","label":w.restore()}]),
        _ => {}
    }
    result
}
