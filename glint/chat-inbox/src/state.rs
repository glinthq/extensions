//! State survives a restart. Memory can also identify live chats that
//! have no stable session. A different ticket in this run is always new.
use crate::{
    calendar::Clock,
    model::{Input, Item, Section, fingerprint},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const UNREAD: i64 = -1;
const SEEN: i64 = 0;

// Two opaque 64-bit ids and a local millisecond timestamp fit in 61
// bytes as JSON. Leave space for the controls in the same 64 KiB.
const LIMIT: usize = 1024;

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Saved {
    initialized: bool,
    marks: BTreeMap<u64, (u64, i64)>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Memory {
    pub filter: String,
    pub help: bool,
    pub page: BTreeMap<String, usize>,
    pub facets: usize,
    notifying: bool,
    overflow: bool,
    known: BTreeMap<u64, (u64, i64)>,
    pub expanded: Vec<String>,
}

pub fn controls(input: &Input) -> Memory {
    let mut memory: Memory = serde_json::from_value(input.memory.clone()).unwrap_or_default();
    let e = &input.event;
    let owner = e["owner"].as_str().unwrap_or_default();
    let action = e["id"].as_str().unwrap_or_default();
    match e["type"].as_str() {
        // Each window can have its own open form. Expanding a new
        // row need not send a collapse event for the old one.
        Some("expand") => {
            memory.expanded.retain(|id| id != action);
            memory.expanded.insert(0, action.into());
            memory.expanded.truncate(8);
        }
        Some("collapse") => {
            memory.expanded.retain(|id| id != action);
        }

        Some("filter") => {
            memory.filter = action.to_owned();
            memory.page.clear();
            memory.expanded.clear();
        }
        Some("action") if owner.is_empty() => match action {
            "help" => memory.help = !memory.help,
            "filters-next" => memory.facets = memory.facets.saturating_add(1),
            "filters-back" => memory.facets = memory.facets.saturating_sub(1),
            _ => {}
        },
        Some("action") if Section::ALL.iter().any(|s| s.id() == owner) => {
            let page = memory.page.entry(owner.into()).or_default();
            match action {
                "more" | "next" => *page = page.saturating_add(1),
                "back" => *page = page.saturating_sub(1),
                "less" => *page = 0,
                _ => {}
            }
        }
        _ => {}
    }
    memory
}

pub struct Changes {
    pub saved: Saved,
    pub notify: Option<String>,
    pub wake_at: Option<i64>,
}

pub fn reconcile(
    input: &Input,
    rows: &mut [Item<'_>],
    clock: Clock,
    memory: &mut Memory,
    notifications: bool,
) -> Changes {
    let mut saved: Saved = serde_json::from_value(input.state.clone()).unwrap_or_default();
    memory.expanded.retain(|id| {
        rows.iter()
            .any(|row| row.id == *id && row.question.is_some())
    });
    let previous = std::mem::take(&mut memory.known);
    let old_owners: BTreeSet<_> = previous.values().map(|(owner, _)| *owner).collect();
    let owners: BTreeSet<_> = input
        .chats
        .iter()
        .chain(&input.tasks)
        .map(|s| s.owner())
        .collect();
    let enabled = memory.notifying && notifications && !memory.overflow;
    memory.notifying = notifications;
    let e = &input.event;
    let mut arrivals = 0;
    let mut first = String::new();
    let mut wake_at = (!rows.is_empty()).then(|| clock.now.saturating_add(60000));
    let mut active = BTreeMap::new();
    for row in rows.iter_mut().filter(|r| r.section == Section::Needs) {
        let key = row.key;
        let owner = row.source.owner();
        let live = fingerprint([row.id.as_str()]);
        let last = previous.get(&live);
        // Never restore a persisted preference to a replacement ticket
        // or to one of several indistinguishable questions.
        let stored = saved.marks.remove(&key);
        let mut mark = if let Some((_, mark)) = last {
            *mark
        } else if row.persistent
            && !old_owners.contains(&owner)
            && let Some((_, mark)) = stored
        {
            mark
        } else if saved.initialized {
            UNREAD
        } else {
            SEEN
        };
        let returned = mark > 0 && clock.utc(mark) <= clock.now;
        if returned {
            mark = SEEN;
        }
        if e["type"] == "expand" && e["id"] == row.id && mark == UNREAD {
            mark = SEEN
        }
        let manual = e["type"] == "action" && e["owner"] == row.id;
        if manual {
            match e["id"].as_str() {
                Some("restore") => mark = SEEN,
                Some("tomorrow") => {
                    if let Some((until, _)) = clock.mornings().first() {
                        mark = *until;
                    }
                }
                Some("snooze") => {
                    if let Some(until) = e["option"].as_str().and_then(|v| clock.chosen_morning(v))
                    {
                        mark = until;
                    }
                }
                _ => {}
            }
        }
        if mark > 0 {
            row.until = Some(mark);
            row.section = Section::Snoozed;
            wake_at = Some(wake_at.map_or(clock.utc(mark), |t| t.min(clock.utc(mark))));
        } else {
            row.unseen = mark == UNREAD;
            if enabled && !manual && (returned || last.is_none()) {
                if arrivals == 0 {
                    first = crate::rows::label(&row.title(), 320);
                }
                arrivals += 1;
            }
        }
        memory.known.insert(live, (owner, mark));
        if row.persistent && mark >= SEEN {
            active.insert(key, (owner, mark));
        }
    }
    if input.partial {
        for (live, record) in previous {
            if memory.known.len() >= LIMIT {
                break;
            }
            if !owners.contains(&record.0) {
                memory.known.entry(live).or_insert(record);
            }
        }
    }
    // A visible chat that has moved on invalidates old decisions.
    // A closed project may still have a snooze when it reopens.
    saved.initialized |= !input.partial || !memory.known.is_empty();
    saved.marks.retain(|_, (owner, _)| !owners.contains(owner));
    for (key, mark) in saved.marks {
        if active.len() >= LIMIT {
            break;
        }
        active.insert(key, mark);
    }
    saved.marks = bounded(active);
    memory.overflow = memory.known.len() > LIMIT;
    if memory.overflow {
        memory.known = bounded(std::mem::take(&mut memory.known));
    }
    let notify = match arrivals {
        0 => None,
        1 if !first.is_empty() => Some(format!("{} · {first}", clock.words.needs())),
        _ => Some(format!("{} · {arrivals}", clock.words.needs())),
    };
    Changes {
        saved,
        notify,
        wake_at,
    }
}

// Prefer a snooze to a read mark when many groups share a chat.
fn bounded(entries: BTreeMap<u64, (u64, i64)>) -> BTreeMap<u64, (u64, i64)> {
    if entries.len() <= LIMIT {
        return entries;
    }
    let mut marks = entries.into_iter().collect::<Vec<_>>();
    marks.sort_by_key(|(_, (_, mark))| std::cmp::Reverse(*mark));
    marks.into_iter().take(LIMIT).collect()
}
