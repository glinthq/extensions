//! Only the editable parts of the file live here. Each element keeps its own
//! original spelling and byte offset. A large image elsewhere in the document
//! is never in the buffer that a drag updates.

use excalidraw_core::model::{self, Element, Scene};
use excalidraw_core::{editor::Ids, model::Files};
use glint_extension_api::TextEdit;
use serde_json::{Value, value::RawValue};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;

// An insertion into an existing list or map, a null field, or an
// envelope in which the field is missing. No copy of a file's suffix.
#[derive(Default)]
struct Slot {
    start: usize,
    end: usize,
    prefix: String,
    suffix: String,
}

impl Slot {
    fn read(text: &str, fields: &Properties<'_>, key: &str, left: char, right: char) -> Self {
        let Some(token) = fields.get(key).map(|x| x.get()) else {
            let at = text.trim_end().len() - 1;
            return Self {
                start: at,
                end: at,
                prefix: format!(",\"{key}\":{left}"),
                suffix: right.into(),
            };
        };
        let at = offset(text, token);
        if token == "null" {
            return Self {
                start: at,
                end: at + token.len(),
                prefix: left.into(),
                suffix: right.into(),
            };
        }
        let end = at + token.len() - 1;
        let occupied = !token[1..token.len() - 1].trim().is_empty();
        Self {
            start: end,
            end,
            prefix: if occupied { ",".into() } else { String::new() },
            suffix: String::new(),
        }
    }

    fn shift(&mut self, delta: isize) {
        self.start = self.start.saturating_add_signed(delta);
        self.end = self.end.saturating_add_signed(delta);
    }
}

#[derive(Clone)]
struct Record {
    id: String,
    at: usize,
    raw: String,
    index: Option<String>,
}

#[derive(Default)]
pub(crate) struct Document {
    records: Vec<Record>,
    first: Slot,
    files: Slot,
    pub(crate) file_ids: HashSet<String>,
    blank: bool,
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
    revision(raw, &original, old, fields)
}

fn revision(
    raw: &str,
    original: &Value,
    old: &Element,
    mut fields: BTreeMap<String, Value>,
) -> serde_json::Result<Vec<Patch>> {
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
    patches(raw, fields)
}

fn deleted(raw: &str) -> bool {
    serde_json::from_str::<Value>(raw).is_ok_and(|e| e["isDeleted"] == true)
}

/// Writes `fields` over those that the element has, and the new ones after them.
fn patches(raw: &str, fields: BTreeMap<String, Value>) -> serde_json::Result<Vec<Patch>> {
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

// Grow the integer part when appending. Extending the fraction on
// every paste would make the total length of the indices quadratic.
fn next_key(left: &str, right: Option<&str>) -> String {
    if right.is_none()
        && let Some(key) = adjacent(left, true)
    {
        return key;
    }
    between(left, right)
}

fn adjacent(key: &str, up: bool) -> Option<String> {
    let head = *key.as_bytes().first()?;
    let digits = match head {
        b'a'..=b'z' => head - b'a' + 1,
        b'A'..=b'Z' => b'Z' - head + 1,
        _ => return None,
    };
    let mut part = key.as_bytes().get(..=usize::from(digits))?.to_vec();
    if !up && part.len() < key.len() {
        return String::from_utf8(part).ok();
    }
    const BASE: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    for byte in part[1..].iter_mut().rev() {
        let i = BASE.iter().position(|x| x == byte)?;
        *byte = BASE[if up { (i + 1) % 62 } else { (i + 61) % 62 }];
        if (up && i != 61) || (!up && i != 0) {
            return String::from_utf8(part).ok();
        }
    }
    let head = match (head, up) {
        (b'Z', true) => b'a',
        (b'a', false) => b'Z',
        (b'z', true) | (b'A', false) => return None,
        (_, true) => head + 1,
        (_, false) => head - 1,
    };
    let digits = if head.is_ascii_lowercase() {
        head - b'a' + 1
    } else {
        b'Z' - head + 1
    };
    Some(format!(
        "{}{}",
        char::from(head),
        if up { "0" } else { "z" }.repeat(usize::from(digits))
    ))
}

impl Document {
    pub(crate) fn read(text: &str, scene: &Scene, indices: &[usize]) -> serde_json::Result<Self> {
        let body = text.trim_start_matches('\u{feff}');
        if body.trim().is_empty() {
            let prefix =
                r#"{"type":"excalidraw","version":2,"source":"https://tryglint.dev","elements":["#;
            let suffix = r#"],"appState":{},"files":{}}"#;
            return Ok(Self {
                blank: true,
                first: Slot {
                    start: text.len(),
                    end: text.len(),
                    prefix: prefix.into(),
                    suffix: suffix.into(),
                },
                separator: ",".into(),
                ..Self::default()
            });
        }
        let fields: Properties = serde_json::from_str(body)?;
        let raw: Vec<&RawValue> = match fields.get("elements") {
            Some(token) if token.get() != "null" => serde_json::from_str(token.get())?,
            _ => Vec::new(),
        };
        let file_ids = match fields.get("files") {
            Some(token) if token.get() != "null" => {
                serde_json::from_str::<Properties>(token.get())?
                    .into_keys()
                    .collect()
            }
            _ => HashSet::new(),
        };
        let mut file = Self {
            file_ids,
            first: Slot::read(text, &fields, "elements", '[', ']'),
            files: Slot::read(text, &fields, "files", '{', '}'),
            separator: ",".into(),
            ..Self::default()
        };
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
        self.source_order(ed);
        ed.stack_frames();
    }

    // Order commands group siblings by their frame id. Run those commands
    // on source slots so the paint-only move of a frame never leaks to disk.
    pub(crate) fn source_order(&self, ed: &mut excalidraw_core::editor::Editor) {
        let order: HashMap<_, _> = self
            .records
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id.as_str(), i))
            .collect();
        ed.scene
            .elements
            .sort_by_key(|e| order.get(e.id.as_str()).copied().unwrap_or(usize::MAX));
    }

    fn new_record(
        &self,
        e: &Element,
        index: Option<String>,
        at: usize,
    ) -> serde_json::Result<Record> {
        // A missing endArrowhead means an arrow, while null means no head.
        let mut value = e.to_json();
        value["index"] = index.clone().into();
        value["version"] = 1.into();
        value["versionNonce"] = model::random_int().into();
        value["updated"] = model::now_ms().into();
        let line = if self.prefix.is_empty() {
            String::new()
        } else {
            format!("{}{}", self.newline, self.prefix)
        };
        let mut raw = String::new();
        write(&value, &mut raw, &line, &self.indent)?;
        Ok(Record {
            id: e.id.clone(),
            at,
            raw,
            index,
        })
    }

    /// All returned offsets refer to the document before this gesture.
    pub(crate) fn commit(
        &mut self,
        before: &[Arc<Element>],
        after: &[Arc<Element>],
        files: &Files,
    ) -> serde_json::Result<Vec<TextEdit>> {
        Ok(self.write(before, after, files)?.0)
    }

    /// The edits, and the elements that got a new version by them.
    fn write(
        &mut self,
        before: &[Arc<Element>],
        after: &[Arc<Element>],
        files: &Files,
    ) -> serde_json::Result<(Vec<TextEdit>, Ids)> {
        let mut images = String::new();
        for (id, file) in files {
            if !images.is_empty() {
                images.push(',');
            }
            images.push_str(&serde_json::to_string(id)?);
            images.push(':');
            images.push_str(&serde_json::to_string(&**file)?);
        }
        let (mut edits, revised) = self.elements(before, after)?;
        self.file_ids.extend(files.keys().cloned());
        // A blank document has just acquired an empty files object.
        // It and the first elements belong to one insertion.
        if self.blank
            && let Some(edit) = edits.first_mut()
        {
            let at = edit.text.len() - 2;
            edit.text.insert_str(at, &images);
            let start = self.first.start + at + images.len();
            self.files = Slot {
                start,
                end: start,
                prefix: if images.is_empty() {
                    String::new()
                } else {
                    ",".into()
                },
                suffix: String::new(),
            };
            self.blank = false;
            return Ok((edits, revised));
        }
        let delta = edits
            .iter()
            .filter(|e| e.end <= self.files.start as u64)
            .map(|e| e.text.len() as isize - (e.end - e.start) as isize)
            .sum();
        if !images.is_empty() {
            let slot = &self.files;
            let text = format!("{}{}{}", slot.prefix, images, slot.suffix);
            let at = slot.start + slot.prefix.len() + images.len();
            let change = text.len() as isize - (slot.end - slot.start) as isize;
            for record in &mut self.records {
                if record.at >= slot.end.saturating_add_signed(delta) {
                    record.at = record.at.saturating_add_signed(change);
                }
            }
            edits.push(TextEdit {
                start: slot.start as u64,
                end: slot.end as u64,
                text,
            });
            edits.sort_by_key(|e| e.start);
            self.files = Slot {
                start: at,
                end: at,
                prefix: ",".into(),
                suffix: String::new(),
            };
        }
        self.files.shift(delta);
        Ok((edits, revised))
    }

    fn elements(
        &mut self,
        before: &[Arc<Element>],
        after: &[Arc<Element>],
    ) -> serde_json::Result<(Vec<TextEdit>, Ids)> {
        if self.records.is_empty() && !after.is_empty() {
            let slot = &self.first;
            let mut text = slot.prefix.clone();
            let mut records = Vec::with_capacity(after.len());
            for (i, e) in after.iter().enumerate() {
                if i != 0 {
                    text.push_str(&self.separator);
                }
                let r = self.new_record(e, Some(ordinal(i)), slot.start + text.len())?;
                text.push_str(&r.raw);
                records.push(r);
            }
            text.push_str(&slot.suffix);
            self.records = records;
            let edit = TextEdit {
                start: slot.start as u64,
                end: slot.end as u64,
                text,
            };
            return Ok((vec![edit], after.iter().map(|e| e.id.clone()).collect()));
        }
        let prior: HashMap<_, _> = before.iter().map(|e| (e.id.as_str(), e)).collect();
        let now: HashMap<_, _> = after.iter().map(|e| (e.id.as_str(), e)).collect();
        let mut revised = Ids::new();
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
                revised.insert(record.id.clone());
                replacements.push((i, patches));
            }
        }
        let key_at = |i: usize| self.records[i].index.clone().unwrap_or_else(|| ordinal(i));
        // Others move past a deleted element, which keeps its place and its
        // index. So the last one need not have the highest.
        let top = self.records.len().checked_sub(1).and_then(|last| {
            let highest = self.records.iter().filter_map(|r| r.index.as_ref()).max();
            highest.cloned().max(Some(key_at(last)))
        });
        // Insert new labels beside their container, where the editor drew
        // them. Appending every label at the end changes the stacking order.
        let mut additions = HashMap::<String, Vec<Record>>::new();
        let positions: HashMap<_, _> = self
            .records
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id.as_str(), i))
            .collect();
        for e in after {
            if prior.contains_key(e.id.as_str()) {
                continue;
            }
            // A new shape or a copied group goes above the whole stack,
            // even when the last thing drawn has since been deleted.
            let container = e
                .container_id
                .as_deref()
                .and_then(|id| positions.get(id).copied());
            let Some(pos) = container.or_else(|| self.records.len().checked_sub(1)) else {
                continue;
            };
            let id = self.records[pos].id.as_str();
            let left = match &top {
                Some(top) if container.is_none() => top.clone(),
                _ => key_at(pos),
            };
            // A deleted neighbour does not limit the index, but one that the
            // view cannot read does.
            let next = self.records[pos + 1..].iter().find(|r| {
                now.contains_key(r.id.as_str())
                    || !prior.contains_key(r.id.as_str())
                        && r.index.as_ref().is_none_or(|key| *key > left)
                        && !deleted(&r.raw)
            });
            let right = next.and_then(|record| record.index.as_deref());
            // In a partially indexed file Excalidraw fills each gap as
            // one run. Splitting that run renumbers unrelated elements.
            // Extend the tail instead of changing those implicit keys.
            let gap = self.records[pos].index.is_none() || next.is_some_and(|r| r.index.is_none());
            let sparse = (gap && self.records[pos + 1..].iter().any(|r| r.index.is_some()))
                || (self.records[pos].index.is_none()
                    && self.records[..pos].iter().any(|r| r.index.is_some()));
            let (id, key) = if sparse {
                let Some(last) = self.records.last() else {
                    continue;
                };
                (last.id.as_str(), None)
            } else {
                (
                    id,
                    Some(if pos + 1 == self.records.len() {
                        next_key(&left, right)
                    } else {
                        between(&left, right)
                    }),
                )
            };
            let batch = additions.entry(id.to_owned()).or_default();
            let key = if let Some(last) = batch.last().and_then(|r| r.index.as_deref()) {
                Some(next_key(last, right))
            } else {
                key
            };
            batch.push(self.new_record(e, key, 0)?);
            revised.insert(e.id.clone());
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
        Ok((edits, revised))
    }
}

/// A part of a text made by edits: kept from the text before, or new.
enum Piece {
    Kept(u64, u64),
    New(String),
}

/// Two lists of edits as one. The places of the second are in the text that
/// the first makes.
fn joined(first: Vec<TextEdit>, second: Vec<TextEdit>) -> Vec<TextEdit> {
    let mut rest = VecDeque::new();
    let mut at = 0;
    for edit in first {
        rest.push_back(Piece::Kept(at, edit.start));
        rest.push_back(Piece::New(edit.text));
        at = edit.end;
    }
    // Nobody here knows where the text ends, and nothing is changed after
    // the last edit.
    rest.push_back(Piece::Kept(at, u64::MAX));

    let mut pieces = Vec::new();
    let mut at = 0;
    for edit in second {
        pieces.extend(take(&mut rest, edit.start - at));
        take(&mut rest, edit.end - edit.start);
        pieces.push(Piece::New(edit.text));
        at = edit.end;
    }
    pieces.extend(rest);

    let mut edits = Vec::new();
    let mut at = 0;
    let mut text = String::new();
    for piece in pieces {
        match piece {
            Piece::New(new) => text.push_str(&new),
            Piece::Kept(start, end) if start < end => {
                if at < start || !text.is_empty() {
                    edits.push(TextEdit {
                        start: at,
                        end: start,
                        text: std::mem::take(&mut text),
                    });
                }
                at = end;
            }
            Piece::Kept(..) => {}
        }
    }
    edits
}

/// Cuts the first bytes off.
fn take(rest: &mut VecDeque<Piece>, mut bytes: u64) -> Vec<Piece> {
    let mut taken = Vec::new();
    while bytes > 0
        && let Some(piece) = rest.pop_front()
    {
        let len = match &piece {
            Piece::Kept(start, end) => end - start,
            Piece::New(text) => text.len() as u64,
        };
        if len <= bytes {
            bytes -= len;
            taken.push(piece);
            continue;
        }
        let (head, tail) = match piece {
            Piece::Kept(start, end) => (
                Piece::Kept(start, start + bytes),
                Piece::Kept(start + bytes, end),
            ),
            Piece::New(mut text) => {
                let tail = text.split_off(bytes as usize);
                (Piece::New(text), Piece::New(tail))
            }
        };
        taken.push(head);
        rest.push_front(tail);
        bytes = 0;
    }
    taken
}

impl Document {
    /// Writes changed elements and their new order together. Grouping and
    /// wrapping do both, and one command is one step to undo.
    pub(crate) fn rearrange(
        &mut self,
        before: &[Arc<Element>],
        after: &[Arc<Element>],
        moved: &Ids,
    ) -> serde_json::Result<Vec<TextEdit>> {
        let (changed, revised) = self.write(before, after, &Files::new())?;
        let ordered = self.reorder(after, moved, &revised)?;
        Ok(if ordered.is_empty() {
            changed
        } else {
            joined(changed, ordered)
        })
    }

    /// Exchange only the live slots, leaving unknown and retired records
    /// where they were. A neighbour keeps its original spelling and version,
    /// and what the same gesture has `revised` keeps its new version.
    fn reorder(
        &mut self,
        after: &[Arc<Element>],
        moved: &Ids,
        revised: &Ids,
    ) -> serde_json::Result<Vec<TextEdit>> {
        let by_id: HashMap<_, _> = self
            .records
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id.as_str(), i))
            .collect();
        let order: Vec<_> = after
            .iter()
            .filter_map(|e| by_id.get(e.id.as_str()).copied())
            .collect();
        let mut slots = order.clone();
        slots.sort_unstable();
        slots.dedup();
        if slots == order || slots.len() != order.len() {
            return Ok(vec![]);
        }
        let mut next = self.records.clone();
        for (&dest, &src) in slots.iter().zip(&order) {
            next[dest].clone_from(&self.records[src]);
            next[dest].at = self.records[dest].at;
        }
        let mut left = None::<String>;
        let mut anchors = slots
            .iter()
            .enumerate()
            .filter(|&(_, &i)| !moved.contains(&next[i].id))
            .map(|(j, &i)| (j, next[i].index.clone()))
            .collect::<VecDeque<_>>();
        let mut gap = false;
        for (j, &i) in slots.iter().enumerate() {
            if anchors.front().is_some_and(|(at, _)| *at == j) {
                left = anchors.pop_front().and_then(|(_, key)| key);
                gap = left.is_none();
                continue;
            }
            // An implicit position may belong to a partially indexed run.
            // Do not invent a position based on the source array offset.
            let right = anchors.front().and_then(|(_, key)| key.as_deref());
            let key = if gap || (!anchors.is_empty() && right.is_none()) {
                None
            } else if let Some(previous) = &left {
                Some(next_key(previous, right))
            } else {
                right.and_then(|s| adjacent(s, false))
            };
            let r = &mut next[i];
            if r.index != key {
                let fields = BTreeMap::from([("index".into(), key.clone().into())]);
                let changes = if revised.contains(&r.id) {
                    patches(&r.raw, fields)?
                } else {
                    revision(&r.raw, &serde_json::from_str(&r.raw)?, &after[j], fields)?
                };
                for p in changes.into_iter().rev() {
                    r.raw.replace_range(p.start..p.end, &p.text);
                }
                r.index = key.clone();
            }
            left = key;
        }
        let mut delta = 0isize;
        let mut edits = Vec::new();
        for (old, new) in self.records.iter().zip(&mut next) {
            new.at = old.at.saturating_add_signed(delta);
            if old.raw == new.raw {
                continue;
            }
            let end = old.at + old.raw.len();
            edits.push(TextEdit {
                start: old.at as u64,
                end: end as u64,
                text: new.raw.clone(),
            });
            delta += new.raw.len() as isize - old.raw.len() as isize;
        }
        if self.records.last().is_some_and(|r| r.at < self.files.start) {
            self.files.shift(delta);
        }
        self.records = next;
        Ok(edits)
    }
}
