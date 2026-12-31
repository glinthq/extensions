//! Keep one row per independent decision. Work reports a chat waiting
//! for its owner as a task waiting for the same owner.
use crate::words::Words;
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
            Self::Waiting => w.idle(),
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
    /// When it began to wait or to work. A chat's request has no time of its
    /// own: `state` knows when it was first seen.
    pub since: Option<i64>,
    pub unseen: bool,
    pub until: Option<i64>,
    pub key: u64,
    pub id: String,
    pub persistent: bool,
}

/// The rows, and the owners of the tasks that wait behind one of them: a
/// chat's request stands for its task too.
pub struct Items<'a> {
    pub rows: Vec<Item<'a>>,
    pub behind: BTreeSet<u64>,
}

impl Source {
    fn list(&self, tasks: bool) -> u64 {
        let kind = if tasks { "tasks" } else { "chats" };
        fingerprint([kind, self.project_id.as_str()])
    }

    /// Its project's chats or its project's tasks, which Glint reads apart.
    pub fn place(&self) -> u64 {
        self.list(self.number.is_some())
    }

    /// The lists of its project that were read. An open project always has
    /// its chats, and with `all` its tasks as well.
    pub fn places(&self, all: bool) -> impl Iterator<Item = u64> {
        let tasks = all || self.number.is_some();
        [Some(self.list(false)), tasks.then(|| self.list(true))]
            .into_iter()
            .flatten()
    }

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
                .map_or(title, |t| t.title.trim());
            // Glint calls a task without a title by its number.
            let number = format!("#{n}");
            if name == number {
                return number;
            }
            format!("{number} {name}")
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
    // A turn starts long before it comes to a question, and the time of a
    // chat in Glint's list is only its place there.
    let since = match section {
        _ if source.number.is_some() => source.updated_at,
        Section::Working => source.started_at,
        _ => None,
    };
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
        unseen: false,
        until: None,
        key,
        // The same task can move on to another gate before Glint
        // delivers a gesture. A question already has its own live id.
        id: question.map_or_else(|| format!("{}.{key:x}", source.id), |q| q.id.clone()),
        persistent: source.session.is_some() || source.number.is_some(),
    }
}

/// The chat, the one that started it, and so on within its project.
fn lineage<'a>(
    chat: &'a Source,
    by_id: &BTreeMap<&str, &'a Source>,
) -> impl Iterator<Item = &'a Source> {
    let parent = |chat: &&'a Source| {
        let parent = by_id.get(chat.parent.as_deref()?).copied()?;
        (parent.project_id == chat.project_id).then_some(parent)
    };
    std::iter::successors(Some(chat), parent).take(by_id.len() + 1)
}

pub fn items(input: &Input) -> Items<'_> {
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
    let mut behind = BTreeSet::new();
    let mut rows = Vec::new();
    for chat in &input.chats {
        // Work also waits for the chats that a task's chat started. The main
        // chat hands work out: a task linked to it is not that of them all.
        let (mut root, mut of) = (chat, None);
        for chat in lineage(chat, &chats) {
            root = chat;
            of = of.or(chat.task.as_deref().filter(|_| !chat.main));
        }
        let task = of
            .and_then(|id| tasks.get(id))
            .copied()
            .filter(|t| t.project_id == chat.project_id);
        let family = (root.id != chat.id).then_some(root);
        let questions = !chat.offline && !chat.questions.is_empty();
        let needs = chat.status == "waiting"
            || chat.permission_count > 0
            || chat.form_count > 0
            || questions;
        // One row for a chat and its task, unless the task says more: its
        // plan is ready whatever the chat asks, or it waits or works while
        // the chat has no connection.
        if let Some(t) = task
            && !(t.status == "waiting" && t.stage == "plan" && t.ready)
            && (needs
                || (chat.status == "working" && t.status == "working")
                || (chat.offline
                    && chat.task.is_some()
                    && !matches!(t.status.as_str(), "waiting" | "working")))
        {
            covered.insert(&t.id);
            if t.status == "waiting" {
                behind.insert(t.owner());
            }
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
    Items { rows, behind }
}
