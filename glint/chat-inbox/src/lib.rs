//! Chat Inbox for Glint. The guest projects a snapshot into a native
//! panel. It never receives an answer or starts a chat turn.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod calendar;
mod filters;
mod model;
mod rows;
mod state;
#[cfg(test)]
mod tests;
mod words;

use calendar::Clock;
use model::{Input, Item, Section};
use serde_json::{Value, json};
use state::Memory;
use std::collections::BTreeMap;
use words::Words;

mod guest {
    use glint_extension_api::{Extension, host};

    struct Inbox;
    impl Extension for Inbox {
        fn update_panel(id: String, input: String) -> Result<String, String> {
            if id != "chat-inbox.show" {
                return Err("Unknown panel.".into());
            }
            let language = host::setting("chat-inbox.language")
                .and_then(|s| serde_json::from_str::<String>(&s).ok())
                .unwrap_or_default();
            super::update(
                &input,
                &language,
                host::setting("chat-inbox.notifications").as_deref() == Some("true"),
            )
        }
    }
    glint_extension_api::register!(Inbox);
}

fn update(input: &str, language: &str, notifications: bool) -> Result<String, String> {
    let input: Input = serde_json::from_str(input).map_err(|_| "Invalid Chat Inbox snapshot.")?;
    if input.version != 1 {
        return Err("Unsupported panel version.".into());
    }
    let w = Words::new(language, &input.locale);
    let clock = Clock::new(input.now, input.offset_seconds, w);
    let mut items = model::items(&input);
    let mut memory = state::controls(&input);
    let changes = state::reconcile(&input, &mut items, clock, &mut memory, notifications);
    let mut rows = items.rows;
    let mut actions = Vec::new();
    let filters = filters::choices(&input, &rows, w, &mut memory, &mut actions);
    // The status bar counts everything, whatever the filter is.
    let status = status(&rows, w, input.partial);
    rows.retain(|r| filters::matches(r, &memory.filter));
    let filtered = memory.filter != "all";
    let (title, description) = heading(&rows, clock, filtered, input.partial);
    let projects = !memory.filter.starts_with("project:") && several_projects(&input);
    let sections = sections(&rows, clock, projects, &mut memory, &changes.saved.folds);
    let empty = match (filtered, input.partial) {
        (true, _) => w.empty_here(),
        (_, true) => w.empty_known(),
        _ => w.empty(),
    };
    let result = json!({
        "title":title,"description":description,
        "empty":empty,
        "status":status,"filters":filters,"actions":actions,"sections":sections,
        "state":changes.saved,"memory":memory,"wakeAt":changes.wake_at,"notify":changes.notify
    });
    Ok(result.to_string())
}

fn needing<'a>(rows: &'a [Item<'a>]) -> impl Iterator<Item = &'a Item<'a>> {
    rows.iter().filter(|row| row.section == Section::Needs)
}

/// A plus after a number: Glint could not read every source.
fn suffix(partial: bool) -> &'static str {
    if partial { "+" } else { "" }
}

fn status(rows: &[Item<'_>], w: Words, partial: bool) -> Value {
    let tasks = needing(rows).filter(|r| r.source.number.is_some()).count();
    let count = needing(rows).count();
    let mut tooltip = [(w.in_chats(), count - tasks), (w.in_tasks(), tasks)]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(place, n)| format!("{place} {n}"))
        .collect::<Vec<_>>();
    if partial {
        tooltip.push(w.partial().into());
    } else if count == 0 {
        tooltip.push(w.all_clear().into());
    }
    json!({
        "text":format!("{} {count}{}",w.inbox(),suffix(partial)),
        "tone":if count == 0 {"neutral"} else {"warning"},
        "tooltip":tooltip.join(" · ")
    })
}

fn heading(rows: &[Item<'_>], clock: Clock, filtered: bool, partial: bool) -> (String, String) {
    let w = clock.words;
    let title = match needing(rows).count() {
        // Neither "0" nor "all caught up" is known. Glint says what is missing.
        0 if partial => String::new(),
        0 if filtered => w.clear_here().to_owned(),
        0 => w.all_clear().to_owned(),
        count => format!("{} · {count}{}", w.needs(), suffix(partial)),
    };
    // What waited before the first look has no age, and is the oldest.
    let oldest = needing(rows).map(|row| row.since).min().flatten();
    let description = oldest.map(|at| format!("{}: {}", w.longest(), clock.age(at)));
    (title, description.unwrap_or_default())
}

/// Whether several projects are open, also when only one has rows.
fn several_projects(input: &Input) -> bool {
    let mut ids = input
        .chats
        .iter()
        .chain(&input.tasks)
        .map(|s| &s.project_id);
    let first = ids.next();
    ids.any(|id| Some(id) != first)
}

// A small first page leaves the other headings within reach. Larger lists
// need paging to stay below the host's byte limit.
const PAGE: usize = 30;

fn sections(
    rows: &[Item<'_>],
    clock: Clock,
    projects: bool,
    memory: &mut Memory,
    folds: &BTreeMap<String, bool>,
) -> Vec<Value> {
    let w = clock.words;
    let mornings = clock.mornings();
    let mut sections = Vec::new();
    for section in Section::ALL {
        let mut group = rows
            .iter()
            .filter(|r| r.section == section)
            .collect::<Vec<_>>();
        if group.is_empty() {
            memory.page.remove(section.id());
            continue;
        }
        // An agent stands still until its question is answered, a task can
        // wait. What has no time was there before the first look. Requests
        // of one chat stay as Glint has them, the oldest first.
        group.sort_by_key(|row| {
            (
                row.until,
                row.source.number.is_some(),
                row.since,
                row.task.and_then(|t| t.number),
                &row.source.id,
            )
        });
        let count = group.len();
        let id = section.id();
        let cap = if section == Section::Needs { 10 } else { 6 };
        let page = memory.page.entry(id.into()).or_default();
        *page = if count <= cap {
            0
        } else {
            (*page).min(count.div_ceil(PAGE))
        };
        let start = page.saturating_sub(1) * PAGE;
        let take = if *page == 0 { cap } else { PAGE };
        let mut actions = Vec::new();
        if *page == 0 && count > cap {
            let adds = count.min(PAGE) - cap;
            actions.push(json!({"id":"more","label":format!("{} · {adds}",w.more())}));
        }
        if *page > 1 {
            let label = format!("{} · {}–{start}", w.back(), start + 1 - PAGE);
            actions.push(json!({"id":"back","label":label}));
        }
        if *page > 0 {
            let (from, to) = (start + take + 1, count.min(start + 2 * take));
            if from <= count {
                let label = format!("{} · {from}–{to}", w.next());
                actions.push(json!({"id":"next","label":label}));
            }
            actions.push(json!({"id":"less","label":w.less()}));
        }
        // Glint keeps a draft only while its form stays in the view.
        // A new request can push an open row past the end of its page.
        let entries = group
            .into_iter()
            .enumerate()
            .filter(|(i, row)| {
                (start..start + take).contains(i) || memory.expanded.contains(&row.id)
            })
            .map(|(_, row)| rows::render(row, clock, &mornings, projects))
            .collect::<Vec<_>>();
        let open = folds.get(id).copied();
        let open = open.unwrap_or(matches!(section, Section::Needs | Section::Working));
        let mut group = json!({"id":id,"title":section.title(w),"count":count,
            "collapsed":!open,"rows":entries,"actions":actions});
        if section == Section::Needs {
            group["tone"] = json!("warning");
        }
        sections.push(group);
    }
    sections
}
