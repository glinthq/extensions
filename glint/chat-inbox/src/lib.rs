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
    let mut rows = model::items(&input, clock);
    let mut memory = state::controls(&input);
    let changes = state::reconcile(&input, &mut rows, clock, &mut memory, notifications);
    let mut actions = vec![json!({"id":"help","label":format!("{}  ?",w.keys()),"key":"?"})];
    let filters = filters::choices(&rows, w, &mut memory, &mut actions);
    let count = rows
        .iter()
        .filter(|row| row.section == Section::Needs)
        .count();
    let suffix = if input.partial { "+" } else { "" };
    let tone = if count == 0 { "neutral" } else { "warning" };
    let tooltip = if input.partial {
        w.partial()
    } else if count == 0 {
        w.all_clear()
    } else {
        w.needs()
    };
    rows.retain(|r| filters::matches(r, &memory.filter));
    let (title, description) = summary(&rows, clock, memory.help, input.partial);
    let sections = sections(&rows, clock, &mut memory);
    let result = json!({
        "title":title,"description":description,"empty":w.empty(),
        "status":{"text":format!("{} {count}{suffix}",w.inbox()),"tone":tone,"tooltip":tooltip},
        "filters":filters,"actions":actions,"sections":sections,
        "state":changes.saved,"memory":memory,"wakeAt":changes.wake_at,"notify":changes.notify
    });
    Ok(result.to_string())
}

fn summary(rows: &[Item<'_>], clock: Clock, help: bool, partial: bool) -> (String, String) {
    let w = clock.words;
    let mut chats = std::collections::BTreeSet::new();
    let (mut count, mut unread) = (0, 0);
    let mut oldest = None;
    for row in rows.iter().filter(|r| r.section == Section::Needs) {
        count += 1;
        unread += usize::from(row.unseen);
        if row.source.number.is_none() {
            chats.insert(&row.source.id);
        }
        if let Some(at) = row.since {
            oldest = Some(oldest.unwrap_or(at).min(at));
        }
    }
    let title = if count == 0 && !partial {
        w.all_clear().to_owned()
    } else {
        format!("{} · {count}{}", w.needs(), if partial { "+" } else { "" })
    };
    let mut details = Vec::new();
    if partial {
        details.push(w.partial().into());
    }
    if chats.len() > 1 {
        details.push(format!("{} {}", w.chats(), chats.len()));
    }
    if count > 0 {
        details.push(format!("{} {unread}", w.unread()));
    }
    if oldest.is_some() {
        details.push(format!("{} {}", w.oldest(), clock.age(oldest)));
    }
    if help {
        details.push(w.help().into());
    }
    (title, details.join(" · "))
}

fn sections(rows: &[Item<'_>], clock: Clock, memory: &mut Memory) -> Vec<Value> {
    let w = clock.words;
    let choices: Vec<_> = clock
        .mornings()
        .into_iter()
        .map(|(_, option)| option)
        .collect();
    let mut sections = Vec::new();
    for section in Section::ALL {
        let mut group = rows
            .iter()
            .filter(|r| r.section == section)
            .collect::<Vec<_>>();
        if group.is_empty() {
            continue;
        }
        group.sort_by_key(|row| {
            (
                row.until,
                row.due.as_ref().map_or(chrono::NaiveDate::MAX, |d| d.date),
                row.since.unwrap_or(i64::MAX),
                row.task.and_then(|t| t.number),
                row.target(),
            )
        });
        let count = group.len();
        let id = section.id();
        let cap = if section == Section::Needs { 10 } else { 6 };
        // A small first page leaves the other headings within reach.
        // Larger lists need paging to stay below the host's byte limit.
        const PAGE: usize = 30;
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
            actions.push(json!({"id":"more","label":format!("{} · {}",w.more(),count-cap)}));
        }
        if *page > 1 {
            actions.push(json!({"id":"back","label":w.back()}));
        }
        if *page > 0 {
            if start + take < count {
                actions.push(json!({"id":"next","label":w.next()}));
            }
            actions.push(json!({"id":"less","label":w.less()}));
        }
        // Glint keeps a draft only while its form stays in the view.
        // A new deadline can push an open row past the end of its page.
        let entries = group
            .into_iter()
            .enumerate()
            .filter(|(i, row)| {
                (start..start + take).contains(i) || memory.expanded.contains(&row.id)
            })
            .map(|(_, row)| rows::render(row, clock, &choices))
            .collect::<Vec<_>>();
        sections.push(json!({"id":id,"title":section.title(w),"count":count,
            "collapsed":!matches!(section,Section::Needs|Section::Working),"rows":entries,"actions":actions}));
    }
    sections
}
