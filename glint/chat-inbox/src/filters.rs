//! A project name, agent mark or title is not necessarily unique.
use crate::model::{Item, Section};
use crate::rows::label;
use crate::state::Memory;
use crate::words::Words;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
struct Facet<'a> {
    name: String,
    target: Option<&'a str>,
    count: usize,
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
    filter == "all" || filter == s.id
}

pub fn choices(
    rows: &[Item<'_>],
    w: Words,
    memory: &mut Memory,
    actions: &mut Vec<Value>,
) -> Vec<Value> {
    let mut facets = BTreeMap::new();
    for item in rows {
        let s = item.source;
        let pending = usize::from(item.section == Section::Needs);
        let project = facets
            .entry(format!("project:{}", s.project_id))
            .or_insert_with(|| Facet {
                name: s.project.clone(),
                ..Facet::default()
            });
        project.count += pending;
        if let Some(root) = item.family {
            let family = facets
                .entry(format!("family:{}", root.id))
                .or_insert_with(|| Facet {
                    name: format!("{} · {}", w.family(), root.title),
                    priority: 1,
                    ..Facet::default()
                });
            family.count += pending;
        }
        if s.number.is_none() {
            let chat = facets.entry(s.id.clone()).or_insert_with(|| Facet {
                name: format!("{} / {} · {}", s.project, s.agent, s.title),
                priority: 2,
                target: Some(&s.id),
                count: 0,
            });
            chat.count += pending;
        }
    }
    let projects = facets.values().filter(|f| f.priority == 0).count();
    facets.retain(|_, f| f.priority > 0 || projects > 1);
    let roots: Vec<_> = facets
        .keys()
        .filter_map(|id| id.strip_prefix("family:").map(str::to_owned))
        .collect();
    for root in roots {
        let count = facets.get(&root).map_or(0, |f| f.count);
        if let Some(family) = facets.get_mut(&format!("family:{root}")) {
            family.count += count;
        }
    }
    if !facets.contains_key(&memory.filter) {
        memory.filter = "all".into();
    }
    let mut facets = facets.into_iter().collect::<Vec<_>>();
    facets.sort_by(|(id, a), (other, b)| {
        (a.priority, std::cmp::Reverse(a.count), &a.name, id).cmp(&(
            b.priority,
            std::cmp::Reverse(b.count),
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
        let caption = if f.name.trim().is_empty() {
            w.inbox()
        } else {
            &f.name
        };
        let name = if f.count == 0 {
            caption.to_owned()
        } else {
            format!("{caption} · {}", f.count)
        };
        filters
            .push(json!({"id":id,"label":label(&name,384),"target":f.target,"selected":selected}));
    }
    if filters.len() == 1 {
        filters.clear();
    }
    filters
}
