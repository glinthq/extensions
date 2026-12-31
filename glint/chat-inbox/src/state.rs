//! What the person did with each decision and what they were told. `Saved`
//! survives a restart. `Memory` lasts for this run and can also identify
//! live chats that have no stable session.
use crate::{
    calendar::Clock,
    model::{Input, Item, Section, Source, fingerprint},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const UNREAD: i64 = -1;
const SEEN: i64 = 0;

/// The most decisions either record holds: with this many the memory stays
/// below the 64 KiB that Glint keeps, whatever the numbers in it are.
const LIMIT: usize = 400;

/// The most places (a project's chats or its tasks) a record names.
const PLACES: usize = 256;

/// Glint drops a notice that comes within 30 seconds of the last one.
const PAUSE: i64 = 35_000;

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Saved {
    /// What was looked at in some session. A decision that is new there
    /// since then is unread. The first look at a project starts as read.
    places: BTreeSet<u64>,
    marks: BTreeMap<u64, (u64, i64)>,
    /// The sections the person opened or closed.
    pub folds: BTreeMap<String, bool>,
}

/// One decision of this run. The short names keep the memory small.
#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(default)]
struct Record {
    #[serde(rename = "o")]
    owner: u64,
    /// `UNREAD`, `SEEN` or the local time it is set aside until.
    #[serde(rename = "m")]
    mark: i64,
    /// When it was first seen. Nothing if it was there before the first look.
    #[serde(rename = "s", skip_serializing_if = "Option::is_none")]
    since: Option<i64>,
    /// How many permissions and forms its chat waited for.
    #[serde(rename = "a", skip_serializing_if = "is_default")]
    asks: (u32, u32),
    /// The person is still to be told of it.
    #[serde(rename = "u", skip_serializing_if = "is_default")]
    unsaid: bool,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Memory {
    pub filter: String,
    pub page: BTreeMap<String, usize>,
    pub facets: usize,
    pub expanded: Vec<String>,
    notifying: bool,
    overflow: bool,
    known: BTreeMap<u64, Record>,
    /// When the last snapshot was read, and what it had.
    at: Option<i64>,
    places: BTreeSet<u64>,
    /// When the last notice was sent.
    said: Option<i64>,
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
    let e = &input.event;
    if e["type"] == "section"
        && let Some(open) = e["open"].as_bool()
        && let Some(section) = Section::ALL.iter().find(|s| e["id"] == s.id())
    {
        saved.folds.insert(section.id().into(), open);
    }
    memory.expanded.retain(|id| {
        rows.iter()
            .any(|row| row.id == *id && row.question.is_some())
    });
    let previous = std::mem::take(&mut memory.known);
    let old_owners: BTreeSet<_> = previous.values().map(|r| r.owner).collect();
    let old_asks: BTreeMap<_, _> = previous
        .values()
        .filter(|r| r.asks != (0, 0))
        .map(|r| (r.owner, r))
        .collect();
    let owners: BTreeSet<_> = input
        .chats
        .iter()
        .chain(&input.tasks)
        .map(|s| s.owner())
        .collect();
    let enabled = memory.notifying && notifications && !memory.overflow;
    memory.notifying = notifications;
    let mut wake_at = (!rows.is_empty()).then(|| clock.now.saturating_add(60000));
    let mut active = BTreeMap::new();
    let mut unsaid = Vec::new();
    for row in rows.iter_mut().filter(|r| r.section == Section::Needs) {
        let source = row.source;
        let key = row.key;
        let owner = source.owner();
        let live = fingerprint([row.id.as_str()]);
        let asks = match row.question {
            Some(_) => (0, 0),
            None => (source.permission_count, source.form_count),
        };
        // The person allowed one of two permissions: the other is no news.
        let rest = || {
            let before = old_asks.get(&owner).copied();
            before.filter(|r| asks != (0, 0) && asks.0 <= r.asks.0 && asks.1 <= r.asks.1)
        };
        let last = previous.get(&live).or_else(rest);
        // What waited before the first look is neither news nor of a known
        // age. In a project seen for the first time only a request of a
        // turn that began after the last look is known to be new. A memory
        // that could not hold every decision knows neither.
        let [place, _] = source.places();
        let new = last.is_none()
            && !memory.overflow
            && (memory.places.contains(&place)
                || source
                    .started_at
                    .is_some_and(|start| memory.at.is_some_and(|looked| start >= looked)));
        if source.number.is_none() {
            row.since = match last {
                Some(record) => record.since,
                None => new.then_some(clock.now),
            };
        }
        // Never restore a persisted preference to a replacement ticket
        // or to one of several indistinguishable questions.
        let stored = saved.marks.remove(&key);
        let mut mark = if let Some(record) = last {
            record.mark
        } else if row.persistent
            && !old_owners.contains(&owner)
            && let Some((_, mark)) = stored
        {
            mark
        } else if new || saved.places.contains(&place) {
            UNREAD
        } else {
            SEEN
        };
        let returned = mark > 0 && clock.utc(mark) <= clock.now;
        if returned {
            mark = SEEN;
        }
        let touched = (e["type"] == "expand" && e["id"] == row.id)
            || (e["type"] == "action" && e["owner"] == row.id);
        if touched && mark == UNREAD {
            mark = SEEN;
        }
        if touched && e["type"] == "action" {
            match e["id"].as_str() {
                Some("restore") => mark = SEEN,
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
        }
        let arrived = returned || (new && mark == UNREAD);
        let tell = enabled && !touched && mark <= 0;
        let record = Record {
            owner,
            mark,
            since: row.since,
            asks,
            unsaid: tell && (arrived || last.is_some_and(|r| r.unsaid)),
        };
        if record.unsaid {
            unsaid.push(crate::rows::label(&row.title(), 320));
        }
        memory.known.insert(live, record);
        if row.persistent && mark >= SEEN {
            active.insert(key, (owner, mark));
        }
    }
    if input.partial {
        for (live, record) in previous {
            if memory.known.len() >= LIMIT {
                break;
            }
            if !owners.contains(&record.owner) {
                memory.known.entry(live).or_insert(record);
            }
        }
    }
    // A visible chat that has moved on invalidates old decisions.
    // A closed project may still have a snooze when it reopens.
    saved.marks.retain(|_, (owner, _)| !owners.contains(owner));
    for (key, mark) in saved.marks {
        if active.len() >= LIMIT {
            break;
        }
        active.insert(key, mark);
    }
    saved.marks = bounded(active, |(_, mark)| *mark);
    memory.at = Some(clock.now);
    let places: BTreeSet<_> = input
        .chats
        .iter()
        .chain(&input.tasks)
        .flat_map(Source::places)
        .collect();
    memory.places = places.into_iter().take(PLACES).collect();
    let earlier = std::mem::take(&mut saved.places);
    saved.places = memory.places.clone();
    let room = PLACES - saved.places.len();
    saved
        .places
        .extend(earlier.difference(&memory.places).take(room));
    memory.overflow = memory.known.len() > LIMIT;
    memory.known = bounded(std::mem::take(&mut memory.known), |record| record.mark);
    let mut notify = None;
    if !unsaid.is_empty() {
        // A clock that was set back must not hold the notice for hours.
        let passed = memory.said.map(|said| clock.now - said);
        if let Some(passed) = passed.filter(|passed| (0..PAUSE).contains(passed)) {
            let at = clock.now + PAUSE - passed;
            wake_at = Some(wake_at.map_or(at, |t| t.min(at)));
        } else {
            notify = Some(notice(&unsaid, clock));
            memory.said = Some(clock.now);
            for record in memory.known.values_mut() {
                record.unsaid = false;
            }
        }
    }
    Changes {
        saved,
        notify,
        wake_at,
    }
}

/// One decision is named by its title, several are counted.
fn notice(titles: &[String], clock: Clock) -> String {
    let what = match titles {
        [title] if !title.is_empty() => title.clone(),
        _ => titles.len().to_string(),
    };
    format!("{} · {what}", clock.words.needs())
}

/// Prefer a snooze to a read mark when many decisions share the space.
fn bounded<T>(entries: BTreeMap<u64, T>, mark: impl Fn(&T) -> i64) -> BTreeMap<u64, T> {
    if entries.len() <= LIMIT {
        return entries;
    }
    let mut entries = entries.into_iter().collect::<Vec<_>>();
    entries.sort_by_key(|(_, entry)| std::cmp::Reverse(mark(entry)));
    entries.truncate(LIMIT);
    entries.into_iter().collect()
}
