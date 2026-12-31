//! A strip above the list: one mark for each agent, then the projects and
//! the chats that belong together. A name is not necessarily unique, so a
//! filter is known by its id.
use crate::model::{Input, Item, Section, Source, fingerprint};
use crate::rows::label;
use crate::state::Memory;
use crate::words::Words;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
struct Facet<'a> {
    name: String,
    target: Option<&'a str>,
    /// How many of its rows need the person, and how many rows it has.
    needs: usize,
    rows: usize,
    priority: u8,
}

pub fn matches(item: &Item<'_>, filter: &str) -> bool {
    let s = item.source;
    if let Some(root) = filter.strip_prefix("family:") {
        return root == s.id || item.family.is_some_and(|p| p.id == root);
    }
    if let Some(project) = filter.strip_prefix("project:") {
        return project == s.project_id;
    }
    filter == "all" || (!s.agent.is_empty() && filter == agent_id(s))
}

/// The id of an agent a person added can hold what an id of a filter cannot.
fn agent_id(s: &Source) -> String {
    format!("agent:{:x}", fingerprint([s.agent.as_str()]))
}

fn agent_name(id: &str) -> String {
    let mut letters = id.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn agent(s: &Source) -> Facet<'_> {
    Facet {
        name: agent_name(&s.agent),
        target: Some(&s.id),
        ..Facet::default()
    }
}

fn project(s: &Source) -> Facet<'_> {
    Facet {
        name: s.project.clone(),
        priority: 1,
        ..Facet::default()
    }
}

fn family<'a>(root: &Source, w: Words) -> Facet<'a> {
    Facet {
        name: format!("{} · {}", w.family(), root.title),
        priority: 2,
        ..Facet::default()
    }
}

/// The filter the person chose while its chats rest: it has no rows, and is
/// still what they chose. Nothing when its source left Glint.
fn at_rest<'a>(filter: &str, input: &'a Input, w: Words) -> Option<Facet<'a>> {
    let (kind, id) = filter.split_once(':')?;
    match kind {
        "agent" => input
            .chats
            .iter()
            .find(|s| agent_id(s) == filter)
            .map(agent),
        "project" => {
            let mut sources = input.chats.iter().chain(&input.tasks);
            sources.find(|s| s.project_id == id).map(project)
        }
        "family" => {
            let root = input.chats.iter().find(|s| s.id == id)?;
            let mut chats = input.chats.iter();
            let more = chats.any(|s| s.parent.as_deref() == Some(id));
            more.then(|| family(root, w))
        }
        _ => None,
    }
}

pub fn choices(
    input: &Input,
    rows: &[Item<'_>],
    w: Words,
    memory: &mut Memory,
    actions: &mut Vec<Value>,
) -> Vec<Value> {
    let mut facets: BTreeMap<String, Facet<'_>> = BTreeMap::new();
    for item in rows {
        let s = item.source;
        let mut of = vec![(format!("project:{}", s.project_id), project(s))];
        if !s.agent.is_empty() {
            of.push((agent_id(s), agent(s)));
        }
        if let Some(root) = item.family {
            of.push((format!("family:{}", root.id), family(root, w)));
        }
        for (id, new) in of {
            let facet = facets.entry(id).or_insert(new);
            facet.rows += 1;
            facet.needs += usize::from(item.section == Section::Needs);
        }
    }
    // The first chat of a family has no parent to be counted by.
    for item in rows {
        if let Some(family) = facets.get_mut(&format!("family:{}", item.source.id)) {
            family.rows += 1;
            family.needs += usize::from(item.section == Section::Needs);
        }
    }
    if !facets.contains_key(&memory.filter)
        && let Some(facet) = at_rest(&memory.filter, input, w)
    {
        facets.insert(memory.filter.clone(), facet);
    }
    if !facets.contains_key(&memory.filter) {
        memory.filter = "all".into();
    }
    let alone = |priority| facets.values().filter(|f| f.priority == priority).count() < 2;
    let (one_agent, one_project) = (alone(0), alone(1));
    facets.retain(|id, f| {
        *id == memory.filter
            || match f.priority {
                0 => !one_agent,
                1 => !one_project,
                _ => f.rows < rows.len(),
            }
    });
    if facets.is_empty() {
        return Vec::new();
    }
    let mut facets = facets.into_iter().collect::<Vec<_>>();
    facets.sort_by(|(id, a), (other, b)| {
        (a.priority, std::cmp::Reverse(a.needs), &a.name, id).cmp(&(
            b.priority,
            std::cmp::Reverse(b.needs),
            &b.name,
            other,
        ))
    });
    let mut filters = vec![json!({"id":"all","label":w.all(),"selected":memory.filter=="all"})];
    // Keep the chosen filter visible when its count changes its place.
    const PAGE: usize = 62;
    memory.facets = memory.facets.min(facets.len().saturating_sub(1) / PAGE);
    let start = memory.facets * PAGE;
    if start > 0 {
        actions.push(json!({"id":"filters-back","label":w.back()}));
    }
    if start + PAGE < facets.len() {
        actions.push(json!({"id":"filters-next","label":w.next()}));
    }
    for (index, (id, f)) in facets.into_iter().enumerate() {
        let selected = id == memory.filter;
        if !selected && !(start..start + PAGE).contains(&index) {
            continue;
        }
        let name = label(&f.name, 384);
        let name = if name.is_empty() { w.inbox() } else { &name };
        let mut filter = json!({"id":id,"label":name,"target":f.target,"selected":selected});
        if f.needs > 0 {
            filter["count"] = json!(f.needs);
        }
        filters.push(filter);
    }
    filters
}
