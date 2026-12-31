//! What the person did with each decision and what they were told. `Saved`
//! survives a restart. `Memory` lasts for this run and can also identify
//! live chats that have no stable session.
use crate::{
    calendar::Clock,
    model::{Input, Items, Section, Source, fingerprint},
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

/// How many days the mark of something that is no longer there is kept:
/// its project can be opened again, a chat closed with its question cannot.
const KEPT: i64 = 60;

const DAY: i64 = 86_400_000;

/// Glint drops a notice that comes within 30 seconds of the last one.
const PAUSE: i64 = 35_000;

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Saved {
    /// What was looked at in some session, and the last day of it. A decision
    /// that is new there since then is unread. The first look at a project
    /// starts as read.
    places: BTreeMap<u64, i64>,
    marks: BTreeMap<u64, Kept>,
    /// More was read than the marks had room for.
    full: bool,
    /// The sections the person opened or closed.
    pub folds: BTreeMap<String, bool>,
}

/// The mark of a decision and the day it was last there.
#[derive(Clone, Copy, Deserialize, Serialize)]
struct Kept {
    #[serde(rename = "o")]
    owner: u64,
    #[serde(rename = "m")]
    mark: i64,
    #[serde(rename = "d", default)]
    day: i64,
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
    items: &mut Items<'_>,
    clock: Clock,
    memory: &mut Memory,
    notifications: bool,
) -> Changes {
    let rows = &mut items.rows;
    let mut saved: Saved = serde_json::from_value(input.state.clone()).unwrap_or_default();
    let e = &input.event;
    if e["type"] == "section"
        && let Some(open) = e["open"].as_bool()
        && let Some(section) = Section::ALL.iter().find(|s| e["id"] == s.id())
    {
        saved.folds.insert(section.id().into(), open);
    }
    let day = clock.now.div_euclid(DAY);
    // Then nobody can tell what is new from what had no room.
    let full = memory.overflow || saved.full;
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
    let sources = || input.chats.iter().chain(&input.tasks);
    // A task behind a request of its chat still waits, though it has no row.
    let owners: BTreeSet<_> = sources()
        .map(Source::owner)
        .filter(|owner| !items.behind.contains(owner))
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
        // One more is, and the first still waits for as long as before.
        let before = old_asks.get(&owner).copied().filter(|_| asks != (0, 0));
        let fewer = before.filter(|r| asks.0 <= r.asks.0 && asks.1 <= r.asks.1);
        let more = before.filter(|r| asks.0 >= r.asks.0 && asks.1 >= r.asks.1);
        let last = previous.get(&live).or(fewer);
        // What waited before the first look is neither news nor of a known
        // age. In a project seen for the first time only a request of a
        // turn that began after the last look is known to be new. A memory
        // that could not hold every decision knows neither.
        let place = source.place();
        let new = last.is_none()
            && !memory.overflow
            && (memory.places.contains(&place)
                || source
                    .started_at
                    .is_some_and(|start| memory.at.is_some_and(|looked| start >= looked)));
        // Never restore a persisted preference to a replacement ticket
        // or to one of several indistinguishable questions.
        let stored = saved.marks.remove(&key).filter(|_| {
            let replaces = old_owners.contains(&owner);
            last.is_none() && row.persistent && !replaces
        });
        // A task that waited before keeps the time of its last change.
        if let Some(record) = last.or(more) {
            row.since = record.since;
        } else if new && stored.is_none() {
            row.since = Some(clock.now);
        }
        let mut mark = if let Some(record) = last {
            record.mark
        } else if let Some(kept) = stored {
            kept.mark
        } else if new || (!full && saved.places.contains_key(&place)) {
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
            unsaid.push((live, crate::rows::label(&row.title(), 320)));
        }
        memory.known.insert(live, record);
        if row.persistent && mark >= SEEN {
            active.insert(key, Kept { owner, mark, day });
        }
    }
    // What is there never makes room for what is not.
    memory.overflow = memory.known.len() > LIMIT;
    let mut known = bounded(std::mem::take(&mut memory.known), LIMIT, |r| r.mark);
    let mut absent = previous;
    absent.retain(|live, record| {
        !known.contains_key(live)
            && !owners.contains(&record.owner)
            && (input.partial || items.behind.contains(&record.owner))
    });
    let room = LIMIT - known.len();
    known.append(&mut bounded(absent, room, |r| r.mark));
    memory.known = known;
    // A visible chat that has moved on invalidates old decisions.
    // A closed project may still have a snooze when it reopens.
    saved.marks.retain(|_, kept| {
        let last = kept.day.max(kept.mark.div_euclid(DAY));
        !owners.contains(&kept.owner) && day - last <= KEPT
    });
    saved.full = active.len() > LIMIT;
    active.append(&mut saved.marks);
    // A snooze goes before a read mark, and what was there last before the rest.
    saved.marks = bounded(active, LIMIT, |kept| (kept.mark, kept.day));
    memory.at = Some(clock.now);
    // Glint says when it has not read a list yet. Else it is empty.
    let places: BTreeSet<_> = sources()
        .flat_map(|source| source.places(!input.partial))
        .collect();
    memory.places = places.into_iter().take(PLACES).collect();
    // A place goes with its marks, or all that was read there would be new.
    saved.places.retain(|_, last| day - *last <= KEPT);
    saved.places.extend(memory.places.iter().map(|p| (*p, day)));
    saved.places = bounded(std::mem::take(&mut saved.places), PLACES, |last| *last);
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
            for (live, _) in unsaid {
                if let Some(record) = memory.known.get_mut(&live) {
                    record.unsaid = false;
                }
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
fn notice(unsaid: &[(u64, String)], clock: Clock) -> String {
    let what = match unsaid {
        [(_, title)] if !title.is_empty() => title.clone(),
        _ => unsaid.len().to_string(),
    };
    format!("{} · {what}", clock.words.needs())
}

/// The entries of the highest rank when many decisions share the space.
fn bounded<T, R: Ord>(
    entries: BTreeMap<u64, T>,
    limit: usize,
    rank: impl Fn(&T) -> R,
) -> BTreeMap<u64, T> {
    if entries.len() <= limit {
        return entries;
    }
    let mut entries = entries.into_iter().collect::<Vec<_>>();
    entries.sort_by_key(|(_, entry)| std::cmp::Reverse(rank(entry)));
    entries.truncate(limit);
    entries.into_iter().collect()
}
