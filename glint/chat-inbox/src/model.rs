//! Keep one row per independent decision. Work reports a chat waiting
//! for its owner as a task waiting for the same owner.
use crate::{
    calendar::{Clock, Deadline},
    words::Words,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Input {
    pub version: u32,
    pub now: i64,
    pub offset_seconds: i32,
    pub locale: String,
    pub event: Value,
    pub partial: bool,
    pub memory: Value,
    pub state: Value,
    pub chats: Vec<Source>,
    pub tasks: Vec<Source>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub title: String,
    pub project: String,
    pub project_id: String,
    pub status: String,
    pub machine: Option<String>,
    pub updated_at: Option<i64>,
    pub pull_request: Option<Pull>,
    pub agent: String,
    pub session: Option<String>,
    pub parent: Option<String>,
    pub task: Option<String>,
    pub main: bool,
    pub terminal: bool,
    pub offline: bool,
    pub started_at: Option<i64>,
    pub questions: Vec<Group>,
    pub permission_count: u32,
    pub form_count: u32,
    pub number: Option<u32>,
    pub stage: String,
    pub ready: bool,
    pub reviewed: bool,
    pub template: bool,
}

#[derive(Deserialize)]
pub struct Pull {
    pub number: u64,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub checks: Value,
}

#[derive(Deserialize)]
pub struct Group {
    pub id: String,
    pub items: Vec<Prompt>,
}

#[derive(Deserialize)]
pub struct Prompt {
    pub text: String,
    #[serde(default)]
    pub choices: Vec<String>,
    pub recommended: Option<usize>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Debug)]
pub enum Section {
    Needs,
    Working,
    Waiting,
    Planned,
    Snoozed,
}

impl Section {
    pub const ALL: [Self; 5] = [
        Self::Needs,
        Self::Working,
        Self::Waiting,
        Self::Planned,
        Self::Snoozed,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Needs => "needs",
            Self::Working => "working",
            Self::Waiting => "waiting",
            Self::Planned => "planned",
            Self::Snoozed => "snoozed",
        }
    }
    pub fn title(self, w: Words) -> &'static str {
        match self {
            Self::Needs => w.needs(),
            Self::Working => w.working(),
            Self::Waiting => w.waiting(),
            Self::Planned => w.planned(),
            Self::Snoozed => w.snoozed(),
        }
    }
}

pub struct Item<'a> {
    pub source: &'a Source,
    pub task: Option<&'a Source>,
    pub family: Option<&'a Source>,
    pub question: Option<&'a Group>,
    pub section: Section,
    pub since: Option<i64>,
    pub due: Option<Deadline>,
    pub unseen: bool,
    pub until: Option<i64>,
    pub key: u64,
    pub id: String,
    pub persistent: bool,
}

impl Source {
    pub fn owner(&self) -> u64 {
        fingerprint([
            self.project_id.as_str(),
            self.session.as_deref().unwrap_or(&self.id),
        ])
    }
}

impl Item<'_> {
    pub fn target(&self) -> &str {
        self.question.map_or(&self.source.id, |q| &q.id)
    }
    pub fn title(&self) -> String {
        let title = self.source.title.trim();
        if let Some(n) = self.task.and_then(|t| t.number) {
            let name = self
                .task
                .filter(|_| title.is_empty())
                .map_or(title, |t| t.title.as_str());
            format!("#{n} {name}")
        } else {
            title.to_owned()
        }
    }
}

// A version-independent FNV-1a fingerprint for preferences. Only host-issued
// live ids are used as navigation or reply targets. Save no question text.
pub fn fingerprint<'a>(parts: impl IntoIterator<Item = &'a str>) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for part in parts {
        for byte in part.bytes().chain([0xff]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    hash
}

fn item<'a>(
    source: &'a Source,
    task: Option<&'a Source>,
    family: Option<&'a Source>,
    question: Option<&'a Group>,
    section: Section,
) -> Item<'a> {
    let since = source.started_at.or(source.updated_at);
    let key = if source.number.is_some() {
        fingerprint([
            &*source.id,
            &source.stage,
            if source.ready { "ready" } else { "" },
            if source.reviewed { "reviewed" } else { "" },
        ])
    } else {
        let identity = source.session.as_deref().unwrap_or(&source.id);
        let counts;
        let kind = if question.is_some() {
            "question"
        } else {
            counts = format!("{}:{}", source.permission_count, source.form_count);
            &counts
        };
        let prompts = question
            .into_iter()
            .flat_map(|q| q.items.iter())
            .flat_map(|p| {
                std::iter::once(p.text.as_str()).chain(p.choices.iter().map(String::as_str))
            });
        fingerprint(
            [source.project_id.as_str(), identity, kind]
                .into_iter()
                .chain(prompts),
        )
    };
    Item {
        source,
        task,
        family,
        question,
        section,
        since,
        due: None,
        unseen: false,
        until: None,
        key,
        // The same task can move on to another gate before Glint
        // delivers a gesture. A question already has its own live id.
        id: question.map_or_else(|| format!("{}.{key:x}", source.id), |q| q.id.clone()),
        persistent: source.session.is_some() || source.number.is_some(),
    }
}

fn family<'a>(chat: &'a Source, by_id: &BTreeMap<&str, &'a Source>) -> Option<&'a Source> {
    let mut root = chat;
    for _ in 0..by_id.len() {
        let Some(parent) = root.parent.as_deref().and_then(|id| by_id.get(id)) else {
            break;
        };
        if parent.project_id != chat.project_id {
            break;
        }
        root = parent;
    }
    (root.id != chat.id).then_some(root)
}

pub fn items(input: &Input, clock: Clock) -> Vec<Item<'_>> {
    use Section::*;
    let tasks: BTreeMap<_, _> = input
        .tasks
        .iter()
        .filter(|t| {
            (!t.template || matches!(t.status.as_str(), "waiting" | "working"))
                && t.status != "done"
                && t.stage != "done"
        })
        .map(|t| (t.id.as_str(), t))
        .collect();
    let chats: BTreeMap<_, _> = input.chats.iter().map(|s| (s.id.as_str(), s)).collect();
    let mut covered = BTreeSet::new();
    let mut rows = Vec::new();
    for chat in &input.chats {
        let task = chat
            .task
            .as_deref()
            .and_then(|id| tasks.get(id))
            .copied()
            .filter(|t| t.project_id == chat.project_id);
        let family = family(chat, &chats);
        let questions = !chat.offline && !chat.questions.is_empty();
        let needs = chat.status == "waiting"
            || chat.permission_count > 0
            || chat.form_count > 0
            || questions;
        if let Some(t) = task
            && (needs || (chat.status == "working" && t.status == "working"))
        {
            covered.insert(&t.id);
        }
        if questions {
            for group in &chat.questions {
                rows.push(item(chat, task, family, Some(group), Needs));
            }
            if chat.permission_count == 0 && chat.form_count == 0 {
                continue;
            }
        }
        let section = if needs {
            Needs
        } else if chat.status == "working" {
            Working
        } else if chat.offline {
            Waiting
        } else {
            continue;
        };
        rows.push(item(chat, task, family, None, section));
    }
    for task in tasks.values() {
        if covered.contains(&task.id) {
            continue;
        }
        let section = match task.status.as_str() {
            "waiting" => Needs,
            "working" => Working,
            "queued" => Waiting,
            _ if matches!(task.stage.as_str(), "plan" | "inbox") => Planned,
            _ => Waiting,
        };
        rows.push(item(task, Some(task), None, None, section));
    }
    // Two simultaneous, identical prompts need separate snoozes. Neither
    // has a unique stable identity across restarts.
    let mut unique = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for row in &rows {
        if !unique.insert(row.key) {
            duplicates.insert(row.key);
        }
    }
    for row in &mut rows {
        if duplicates.contains(&row.key) {
            row.persistent = false;
        }
    }
    dates(&mut rows, clock);
    rows
}

// Long questions can occupy almost the entire 3 MiB snapshot. Leave
// time in the host's two-second budget to draw and handle a gesture.
// If all texts do not fit, scan a prefix of each rather than ignoring
// whole projects at the end of the list.
fn dates(rows: &mut [Item<'_>], clock: Clock) {
    fn texts<'a>(row: &'a Item<'_>) -> impl Iterator<Item = &'a str> {
        std::iter::once(row.source.title.as_str())
            .chain(
                row.task
                    .filter(|t| t.id != row.source.id)
                    .map(|t| t.title.as_str()),
            )
            .chain(
                row.question
                    .into_iter()
                    .flat_map(|q| q.items.iter().map(|p| p.text.as_str())),
            )
    }
    const BUDGET: usize = 196_608;
    let (size, count) = rows
        .iter()
        .flat_map(texts)
        .fold((0, 0), |(size, count), s| (size + s.len(), count + 1));
    let limit = if size > BUDGET {
        BUDGET / count.max(1)
    } else {
        BUDGET
    };
    for row in rows {
        let due = texts(row).find_map(|text| {
            let prefix = &text[..text.floor_char_boundary(limit.min(text.len()))];
            let prefix = if prefix.len() < text.len() {
                prefix
                    .rsplit_once(char::is_whitespace)
                    .map_or("", |(complete, _)| complete)
            } else {
                prefix
            };
            clock.deadline(prefix, row.since)
        });
        row.due = due;
    }
}
