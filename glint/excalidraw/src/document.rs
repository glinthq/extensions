//! Only the editable parts of the file live here. Each element keeps its own
//! original spelling and byte offset. A large image elsewhere in the document
//! is never in the buffer that a drag updates.

use excalidraw_core::model::{self, Element, Scene};
use glint_extension_api::TextEdit;
use serde::Deserialize;
use serde_json::{Value, value::RawValue};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

#[derive(Deserialize)]
struct Envelope<'a> {
    #[serde(borrow, default)]
    elements: Option<Vec<&'a RawValue>>,
}

struct Record {
    id: String,
    at: usize,
    raw: String,
    index: Option<String>,
}

#[derive(Default)]
pub(crate) struct Document {
    records: Vec<Record>,
    separator: String,
    prefix: String,
    newline: &'static str,
    indent: String,
}

fn offset(whole: &str, part: &str) -> usize {
    // RawValue borrows the token from this very str. Use bytes even when
    // an earlier label contains a multibyte character.
    part.as_ptr().addr().saturating_sub(whole.as_ptr().addr())
}

fn padding(text: &str) -> &str {
    text.rsplit_once('\n')
        .map(|(_, line)| line)
        .filter(|line| line.trim().is_empty())
        .unwrap_or("")
}

type Properties<'a> = BTreeMap<String, &'a RawValue>;

struct Patch {
    start: usize,
    end: usize,
    text: String,
}

impl Patch {
    fn edit(self, at: usize) -> TextEdit {
        TextEdit {
            start: (at + self.start) as u64,
            end: (at + self.end) as u64,
            text: self.text,
        }
    }
}

/// Write the shortest decimal used by JSON.stringify, including the
/// thresholds for exponent notation. Existing numbers keep their spelling.
fn write(value: &Value, out: &mut String, line: &str, indent: &str) -> serde_json::Result<()> {
    match value {
        Value::Number(n) if n.is_f64() => {
            if let Some(f) = n.as_f64() {
                out.push_str(ryu_js::Buffer::new().format(f));
            }
        }
        Value::Array(_) | Value::Object(_) => {
            let (start, end) = if value.is_array() {
                ('[', ']')
            } else {
                ('{', '}')
            };
            out.push(start);
            let next = if line.is_empty() {
                String::new()
            } else {
                format!("{line}{indent}")
            };
            let mut any = false;
            let mut item = |key: Option<&String>, v: &Value| -> serde_json::Result<()> {
                if any {
                    out.push(',');
                }
                any = true;
                out.push_str(&next);
                if let Some(key) = key {
                    out.push_str(&serde_json::to_string(key)?);
                    out.push_str(if line.is_empty() { ":" } else { ": " });
                }
                write(v, out, &next, indent)
            };
            if let Some(map) = value.as_object() {
                for (key, v) in map {
                    item(Some(key), v)?;
                }
            }
            if let Some(list) = value.as_array() {
                for v in list {
                    item(None, v)?;
                }
            }
            if any {
                out.push_str(line);
            }
            out.push(end);
        }
        _ => out.push_str(&serde_json::to_string(value)?),
    }
    Ok(())
}

fn json(value: &Value) -> serde_json::Result<String> {
    let mut out = String::new();
    write(value, &mut out, "", "")?;
    Ok(out)
}

/// The core knows a binding's target but may not know all the data on
/// it. Retain those properties when changing its anchor.
fn preserve_extra(key: &str, old: &Value, new: &mut Value) {
    if key == "boundElements" {
        if let (Some(previous), Some(next)) = (old.as_array(), new.as_array_mut()) {
            for entry in next {
                if let Some(was) = previous.iter().find(|v| v["id"] == entry["id"]) {
                    preserve_extra("ref", was, entry);
                }
            }
        }
    } else if key != "customData"
        && let (Some(previous), Some(next)) = (old.as_object(), new.as_object_mut())
    {
        for (k, v) in previous {
            next.entry(k).or_insert_with(|| v.clone());
        }
    }
}

fn valid_point(p: &&Value) -> bool {
    p[0].as_f64().is_some() && p[1].as_f64().is_some()
}

/// Coordinates are local to the first point. Moving or deleting that
/// point changes the local coordinates of every surviving vertex.
fn point_extras(raw: &Value, old: &Element, new: &Element, value: &mut Value) {
    use excalidraw_core::{editor::global_points, geom::dist};
    let Some(points) = value.as_array_mut() else {
        return;
    };
    let original: Vec<_> = raw
        .as_array()
        .into_iter()
        .flatten()
        .filter(valid_point)
        .collect();
    if !original
        .iter()
        .any(|p| p.as_array().is_some_and(|v| v.len() > 2))
    {
        return;
    }
    let before = global_points(old);
    let after = global_points(new);
    let mut from = 0;
    for (index, point) in points.iter_mut().enumerate() {
        let source = if before.len() == after.len() {
            index
        } else {
            let Some(p) = after.get(index) else { continue };
            let Some(offset) = before[from..].iter().position(|q| dist(*p, *q) < 1e-6) else {
                continue;
            };
            from += offset + 1;
            from - 1
        };
        if let Some(tokens) = original.get(source).and_then(|p| p.as_array())
            && let Some(xy) = point.as_array_mut()
        {
            xy.extend(tokens.iter().skip(2).cloned());
        }
    }
}

fn values(e: &Element) -> serde_json::Result<Value> {
    serde_json::to_value(e)
}

/// Compare two snapshots of the repaired model, never the original JSON
/// against a freshly serialized scene. In particular, defaults, index,
/// unknown properties and repairs to other elements do not leak into edits.
fn changes(raw: &str, old: &Element, new: Option<&Element>) -> serde_json::Result<Vec<Patch>> {
    let original: Value = serde_json::from_str(raw)?;
    let before = values(old)?;
    let mut fields = BTreeMap::new();
    if let Some(new) = new {
        let after = values(new)?;
        if let (Some(a), Some(b)) = (before.as_object(), after.as_object()) {
            for key in a.keys().chain(b.keys()) {
                if matches!(
                    key.as_str(),
                    "version" | "updated" | "versionNonce" | "index"
                ) || a.get(key) == b.get(key)
                {
                    continue;
                }
                let mut v = after[key].clone();
                preserve_extra(key, &original[key], &mut v);
                // Recomputing a binding can return the same value that
                // the file already spells. Do not bump a revision for it.
                if json(&v)? != json(&original[key])? {
                    fields.insert(key.clone(), v);
                }
            }
        }
        if fields.is_empty() {
            return Ok(Vec::new());
        }
        // Legacy lines can have an origin offset in their first point.
        // The core absorbs it into x/y. Persist these as a unit, or each
        // subsequent open would add the same offset again.
        if old.is_linear()
            && old.angle == 0.0
            && original["points"]
                .as_array()
                .into_iter()
                .flatten()
                .find(valid_point)
                .is_some_and(|p| {
                    [0, 1]
                        .iter()
                        .any(|&i| p[i].as_f64().is_some_and(|x| x != 0.))
                })
        {
            for key in ["x", "y", "points"] {
                let mut value = after[key].clone();
                preserve_extra(key, &original[key], &mut value);
                if json(&original[key])? != json(&value)? {
                    fields.insert(key.into(), value);
                }
            }
        }
        if let Some(points) = fields.get_mut("points") {
            point_extras(&original["points"], old, new, points);
        }
        // A missing reverse reference may have been repaired on read.
        // Persist it only now that its owner is actually changing.
        for key in ["boundElements", "containerId", "startBinding", "endBinding"] {
            if fields.contains_key(key) {
                continue;
            }
            let mut v = after[key].clone();
            preserve_extra(key, &original[key], &mut v);
            if json(&original[key])? != json(&v)? {
                fields.insert(key.into(), v);
            }
        }
    } else {
        // A tombstone keeps the file's order and all unknown data.
        fields.insert("isDeleted".into(), Value::Bool(true));
        for key in ["boundElements", "startBinding", "endBinding", "containerId"] {
            if !original[key].is_null() {
                fields.insert(key.into(), Value::Null);
            }
        }
    }
    if original["id"].as_str().is_none_or(str::is_empty) {
        fields.insert("id".into(), old.id.clone().into());
    }
    let integer = |key: &str| {
        original[key].as_i64().or_else(|| {
            original[key]
                .as_f64()
                .filter(|n| n.fract() == 0.)
                .and_then(|n| ryu_js::Buffer::new().format(n).parse::<i64>().ok())
        })
    };
    let version = integer("version").unwrap_or(0).saturating_add(1);
    let mut nonce = model::random_int();
    if Some(nonce) == integer("versionNonce") {
        nonce = if nonce == 1 { 2 } else { 1 };
    }
    let updated = model::now_ms().max(integer("updated").unwrap_or(0).saturating_add(1));
    fields.insert("version".into(), version.into());
    fields.insert("versionNonce".into(), nonce.into());
    fields.insert("updated".into(), updated.into());
    let positions: Properties = serde_json::from_str(raw)?;
    let mut patches = Vec::new();
    let mut added = String::new();
    let start = raw.len() - raw[1..].trim_start().len();
    let whitespace = &raw[1..start];
    let colon = if raw.contains("\": ") { ": " } else { ":" };
    for (key, v) in fields {
        if let Some(token) = positions.get(&key) {
            let start = offset(raw, token.get());
            patches.push(Patch {
                start,
                end: start + token.get().len(),
                text: json(&v)?,
            });
        } else {
            added.push(',');
            added.push_str(whitespace);
            added.push_str(&serde_json::to_string(&key)?);
            added.push_str(colon);
            added.push_str(&json(&v)?);
        }
    }
    if !added.is_empty() {
        let at = raw[..raw.len() - 1].trim_end().len();
        patches.push(Patch {
            start: at,
            end: at,
            text: added,
        });
    }
    patches.sort_by_key(|p| p.start);
    Ok(patches)
}

// Unindexed files get successive base-62 positions on import, starting
// at a0. Give a new label its own position so inserting it does not
// renumber every untouched element after its container.
fn ordinal(mut n: usize) -> String {
    const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut count = 1;
    let mut block = DIGITS.len();
    while n >= block
        && let Some(next) = block.checked_mul(DIGITS.len())
    {
        n -= block;
        block = next;
        count += 1;
    }
    let mut key = String::new();
    key.push(char::from(
        b'a' + u8::try_from(count - 1).unwrap_or_default(),
    ));
    let mut unit = block / DIGITS.len();
    while unit > 0 {
        key.push(char::from(DIGITS[n / unit % DIGITS.len()]));
        unit /= DIGITS.len();
    }
    key
}

fn between(left: &str, right: Option<&str>) -> String {
    let mut key = left.to_string();
    if let Some(suffix) = right.and_then(|key| key.strip_prefix(left)) {
        // A fractional suffix may have any number of leading zeroes.
        // An extra zero puts this key below even the closest neighbour.
        key.extend(suffix.chars().take_while(|c| *c == '0'));
        key.push('0');
    }
    key.push('V');
    key
}

impl Document {
    pub(crate) fn read(text: &str, scene: &Scene, indices: &[usize]) -> serde_json::Result<Self> {
        let body = text.trim_start_matches('\u{feff}');
        if body.trim().is_empty() {
            return Ok(Self::default());
        }
        let input: Envelope = serde_json::from_str(body)?;
        let raw = input.elements.unwrap_or_default();
        let mut file = Self::default();
        let Some(first) = raw.first() else {
            return Ok(file);
        };
        let first = first.get();
        file.prefix = padding(&text[..offset(text, first)]).to_string();
        file.newline = if text[..offset(text, first)].contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        if !file.prefix.is_empty() {
            file.separator = format!(",{}{}", file.newline, file.prefix);
            let key = &first[..first.len() - first.trim_start_matches('{').trim_start().len()];
            file.indent = padding(key)
                .strip_prefix(&file.prefix)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if file.prefix.contains('\t') {
                        "\t"
                    } else {
                        "  "
                    }
                })
                .to_string();
        } else {
            file.separator = ",".into();
        }
        let mut seen = HashSet::new();
        for (element, &index) in scene.elements.iter().zip(indices) {
            let Some(raw) = raw.get(index) else { continue };
            let token = raw.get();
            if seen.insert(element.id.clone()) {
                file.records.push(Record {
                    id: element.id.clone(),
                    at: offset(text, token),
                    raw: token.to_owned(),
                    index: element
                        .extra
                        .get("index")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                });
            }
        }
        Ok(file)
    }

    /// Restore source order before applying the same frame ordering as on
    /// open. Leaving a frame must also undo its temporary stacking change.
    pub(crate) fn stack(&self, ed: &mut excalidraw_core::editor::Editor) {
        let order: HashMap<_, _> = self
            .records
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id.as_str(), i))
            .collect();
        ed.scene
            .elements
            .sort_by_key(|e| order.get(e.id.as_str()).copied().unwrap_or(usize::MAX));
        ed.stack_frames();
    }

    /// All returned offsets refer to the document before this gesture.
    pub(crate) fn commit(
        &mut self,
        before: &[Arc<Element>],
        after: &[Arc<Element>],
    ) -> serde_json::Result<Vec<TextEdit>> {
        let prior: HashMap<_, _> = before.iter().map(|e| (e.id.as_str(), e)).collect();
        let now: HashMap<_, _> = after.iter().map(|e| (e.id.as_str(), e)).collect();
        let mut replacements = Vec::new();
        for (i, record) in self.records.iter().enumerate() {
            let Some(old) = prior.get(record.id.as_str()) else {
                continue;
            };
            let new = now.get(record.id.as_str());
            if new.is_some_and(|new| Arc::ptr_eq(old, new) || old == new) {
                continue;
            }
            let patches = changes(&record.raw, old, new.map(|e| e.as_ref()))?;
            if !patches.is_empty() {
                replacements.push((i, patches));
            }
        }
        // Insert new labels beside their container, where the editor drew
        // them. Appending every label at the end changes the stacking order.
        let mut additions = HashMap::<String, Vec<Record>>::new();
        let mut anchor = None;
        for e in after {
            if prior.contains_key(e.id.as_str()) {
                anchor = Some(e.id.as_str());
                continue;
            }
            let Some(id) = anchor else { continue };
            let Some(pos) = self.records.iter().position(|record| record.id == id) else {
                continue;
            };
            let left = self.records[pos]
                .index
                .clone()
                .unwrap_or_else(|| ordinal(pos));
            let right = self
                .records
                .get(pos + 1)
                .and_then(|record| record.index.as_deref());
            // In a partially indexed file Excalidraw fills each gap as
            // one run. Splitting that run renumbers unrelated elements.
            // Extend the tail instead of changing those implicit keys.
            let sparse = (self.records[pos].index.is_none() || right.is_none())
                && self.records[pos + 1..].iter().any(|r| r.index.is_some());
            let (id, key) = if sparse {
                let Some(last) = self.records.last() else {
                    continue;
                };
                (last.id.as_str(), None)
            } else {
                (id, Some(between(&left, right)))
            };
            let mut value = values(e)?;
            if let Some(key) = &key {
                value["index"] = key.clone().into();
            }
            value["version"] = 1.into();
            value["versionNonce"] = model::random_int().into();
            value["updated"] = model::now_ms().into();
            let line = if self.prefix.is_empty() {
                String::new()
            } else {
                format!("{}{}", self.newline, self.prefix)
            };
            let mut spelling = String::new();
            write(&value, &mut spelling, &line, &self.indent)?;
            additions.entry(id.to_owned()).or_default().push(Record {
                id: e.id.clone(),
                at: 0,
                raw: spelling,
                index: key,
            });
        }
        let mut extra = Vec::new();
        // All fallible work is done. Rebase the few local slices and shift
        // following offsets, without ever moving the document's suffix.
        let mut delta = 0isize;
        let mut edits = Vec::new();
        let mut replacements = replacements.into_iter().peekable();
        for (i, record) in self.records.iter_mut().enumerate() {
            let original = record.at;
            let end = original + record.raw.len();
            record.at = record.at.saturating_add_signed(delta);
            if let Some((_, patches)) = replacements.next_if(|(n, _)| *n == i) {
                let old_len = record.raw.len();
                for patch in patches.iter().rev() {
                    record
                        .raw
                        .replace_range(patch.start..patch.end, &patch.text);
                }
                delta += record.raw.len() as isize - old_len as isize;
                edits.extend(patches.into_iter().map(|p| p.edit(original)));
            }
            if let Some(labels) = additions.remove(record.id.as_str()) {
                let mut text = String::new();
                for mut added in labels {
                    text.push_str(&self.separator);
                    added.at = end.saturating_add_signed(delta) + text.len();
                    text.push_str(&added.raw);
                    extra.push((i + 1, added));
                }
                delta += text.len() as isize;
                edits.push(TextEdit {
                    start: end as u64,
                    end: end as u64,
                    text,
                });
            }
        }
        for (at, record) in extra.into_iter().rev() {
            self.records.insert(at, record);
        }
        Ok(edits)
    }
}
