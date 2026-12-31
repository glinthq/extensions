use serde_json::{Value, json};

fn view(input: &Value) -> Value {
    serde_json::from_str(&super::update(&input.to_string(), "auto", true).unwrap()).unwrap()
}

fn snapshot() -> Value {
    json!({"version":1, "locale":"en", "now":1795608000000_u64, "offsetSeconds":0,
        "event":{"type":"open"}, "chats":[], "tasks":[]})
}

#[test]
fn display_empty_inbox() {
    let result = view(&snapshot());
    assert_eq!(result["status"]["text"], "Chat Inbox 0");
    assert_eq!(result["sections"], json!([]));
    assert!(result["notify"].is_null());
}

fn chat(id: &str, status: &str) -> Value {
    json!({"id":id, "title":"Picker", "session":format!("s-{id}"), "project":"Sample", "projectId":"p1",
        "agent":"codex","status":status, "updatedAt":1795607400000_u64})
}

fn task(id: &str, status: &str) -> Value {
    json!({"id":id,"title":"Recent files", "number":42,"stage":"plan","projectId":"p1","project":"Sample","status":status})
}

fn question(id: &str) -> Value {
    json!({"id":id, "items":[{"text":"Which file?","choices":["First","Second"],"recommended":1}]})
}

fn next(input: &mut Value, previous: &Value, event: Value) -> Value {
    input["memory"] = previous["memory"].clone();
    input["state"] = previous["state"].clone();
    input["event"] = event;
    view(input)
}

fn row(output: &Value) -> &Value {
    &output["sections"][0]["rows"][0]
}

fn sync(input: &mut Value, previous: &Value) -> Value {
    next(input, previous, json!({"type":"sync"}))
}

/// The event of a row's snooze menu, with its first choice: tomorrow.
fn tomorrow(row: &Value) -> Value {
    let action = &row["actions"][0];
    assert_eq!(action["id"], "snooze");
    json!({"type":"action","owner":row["id"],"id":"snooze","option":action["options"][0]["id"]})
}

fn rows<'a>(output: &'a Value, section: &str) -> Vec<&'a Value> {
    output["sections"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["id"] == section)
        .flat_map(|s| s["rows"].as_array().unwrap())
        .collect()
}

fn targets(output: &Value, section: &str) -> Vec<String> {
    rows(output, section)
        .iter()
        .map(|r| r["target"].as_str().unwrap().to_owned())
        .collect()
}

fn filters(output: &Value) -> Vec<(String, bool)> {
    let of = |f: &Value| (f["id"].as_str().unwrap().into(), f["selected"] == true);
    output["filters"]
        .as_array()
        .unwrap()
        .iter()
        .map(of)
        .collect()
}

fn asks(id: &str, question_id: &str) -> Value {
    let mut c = chat(id, "waiting");
    c["questions"] = json!([question(question_id)]);
    c
}

const NOW: i64 = 1_795_608_000_000;
const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

#[test]
fn sources_keep_the_gate_but_not_a_copy_of_the_chats_request() {
    let mut s = snapshot();
    s["tasks"] = json!([
        task("t", "waiting"),
        task("b", "waiting"),
        task("q", "queued"),
        task("p", "idle"),
        task("d", "done")
    ]);
    s["tasks"][1]["projectId"] = json!("p2");
    s["chats"] = json!([
        chat("a", "waiting"),
        chat("c", "working"),
        chat("dormant", "finished")
    ]);
    s["chats"][0]["task"] = json!("t");
    let v = view(&s);
    assert_eq!(v["status"]["text"], "Chat Inbox 2");
    let groups = v["sections"].as_array().unwrap();
    assert_eq!(groups.len(), 4);
    for (i, name) in ["Needs you", "In progress", "Idle", "Planned"]
        .iter()
        .enumerate()
    {
        assert_eq!(groups[i]["title"], *name);
        assert_eq!(groups[i]["collapsed"], i > 1);
    }
    assert!(
        groups[0]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["target"] == "a" && r["title"].as_str().unwrap().contains("#42"))
    );
    assert!(
        groups[0]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["target"] == "b" && r["reply"].is_null())
    );
}

#[test]
fn questions_only_native_forms_can_answer() {
    let mut s = snapshot();
    s["chats"] = json!([
        chat("a", "waiting"),
        chat("b", "waiting"),
        chat("c", "waiting")
    ]);
    s["chats"][0]["questions"] = json!([question("q1"), question("q2")]);
    s["chats"][1]["permissionCount"] = json!(1);
    s["chats"][2]["formCount"] = json!(2);
    let v = view(&s);
    let rows = v["sections"][0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for id in ["q1", "q2", "b", "c"] {
        let r = rows.iter().find(|r| r["target"] == id).unwrap();
        if id.starts_with('q') {
            assert_eq!(r["reply"], json!({"undoMs":4000}));
        } else {
            assert!(r["reply"].is_null());
        }
    }
    s["chats"][0]["offline"] = json!(true);
    assert!(
        view(&s)["sections"][0]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["reply"].is_null())
    );
}

#[test]
fn filters_child_family_and_global_status() {
    let mut s = snapshot();
    s["chats"] = json!([
        chat("a", "working"),
        chat("b", "waiting"),
        chat("c", "waiting")
    ]);
    s["chats"][1]["parent"] = json!("a");
    s["chats"][2]["projectId"] = json!("p2");
    let v = view(&s);
    let family = v["filters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "family:a")
        .unwrap();
    let v = next(&mut s, &v, json!({"type":"filter","id":family["id"]}));
    assert_eq!(v["status"]["text"], "Chat Inbox 2");
    assert_eq!(row(&v)["target"], "b");
    assert_eq!(v["sections"][0]["count"], 1);
    assert_eq!(v["sections"][1]["count"], 1);
    s["chats"].as_array_mut().unwrap().remove(0);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["sections"][0]["count"], 2);
}

#[test]
fn display_paging_and_locales() {
    let mut s = snapshot();
    s["chats"] = Value::Array((0..17).map(|i| chat(&format!("c{i}"), "waiting")).collect());
    let v = view(&s);
    let group = &v["sections"][0];
    assert_eq!(group["rows"].as_array().unwrap().len(), 10);
    let v = next(
        &mut s,
        &v,
        json!({"type":"action","owner":group["id"],"id":"more"}),
    );
    assert_eq!(v["sections"][0]["rows"].as_array().unwrap().len(), 17);
    s["locale"] = json!("ru");
    assert_eq!(view(&s)["sections"][0]["title"], "Ждут вас");
    for language in ["ko", "zh-TW", "fr"] {
        let out = super::update(&s.to_string(), language, false).unwrap();
        assert!(!out.contains("Needs you") && !out.contains("Ждут вас"));
    }
}

#[test]
fn state_arrivals_snooze_restore_and_return() {
    let mut s = snapshot();
    s["offsetSeconds"] = json!(18000);
    s["chats"] = json!([chat("a", "working")]);
    let v = view(&s);
    s["chats"] = json!([chat("a", "waiting")]);
    s["chats"][0]["questions"] = json!([question("q")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert!(v["notify"].is_string());
    assert!(row(&v)["meta"].as_str().unwrap().contains('•'));
    let v = next(&mut s, &v, json!({"type":"expand","id":row(&v)["id"]}));
    assert!(!row(&v)["meta"].as_str().unwrap().contains('•'));
    let until = 1795608000000_u64 + 16 * 3600000;
    let v = next(&mut s, &v, tomorrow(row(&v)));
    assert_eq!(v["status"]["text"], "Chat Inbox 0");
    assert_eq!(v["sections"][0]["title"], "Snoozed");
    assert!(!v["state"].to_string().contains("Picker"));
    assert!(!v["state"].to_string().contains("Which file"));
    s["memory"] = Value::Null;
    s["state"] = v["state"].clone();
    s["event"] = json!({"type":"open"});
    s["chats"][0]["id"] = json!("new-chat");
    s["chats"][0]["questions"][0]["id"] = json!("new-ticket");
    s["now"] = json!(until - 32000);
    let v = view(&s);
    assert_eq!(v["wakeAt"], until);
    let manual = next(
        &mut s,
        &v,
        json!({"type":"action","id":"restore","owner":row(&v)["id"]}),
    );
    assert!(manual["notify"].is_null());
    assert_eq!(manual["status"]["text"], "Chat Inbox 1");
    s["now"] = json!(until);
    let v = next(&mut s, &v, json!({"type":"timer"}));
    assert!(v["notify"].is_string());
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert!(v["notify"].is_null());
}

#[test]
fn state_partial_and_changed_requests() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "waiting")]);
    s["chats"][0]["questions"] = json!([question("q")]);
    let v = view(&s);
    assert!(v["notify"].is_null());
    assert!(!row(&v)["meta"].as_str().unwrap().contains('•'));
    let v = next(&mut s, &v, tomorrow(row(&v)));
    let chats = s["chats"].take();
    s["chats"] = json!([]);
    s["partial"] = json!(true);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["status"]["text"], "Chat Inbox 0+");
    s["chats"] = chats;
    s["partial"] = json!(false);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["status"]["text"], "Chat Inbox 0");
    s["chats"][0]["questions"][0]["id"] = json!("replacement");
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["status"]["text"], "Chat Inbox 1");
    assert!(row(&v)["meta"].as_str().unwrap().contains('•'));
}

#[test]
fn limits_keep_even_large_boards_usable() {
    let mut s = snapshot();
    let all = |waiting: bool| {
        let one = |i: usize| {
            let mut item = chat(&format!("chat-42949{i:05}"), "working");
            item["title"] = json!("\n📂".repeat(120));
            item["projectId"] = json!(format!("p{i}"));
            item["agent"] = json!(format!("agent {}/{i}", "é".repeat(100)));
            if waiting {
                item["status"] = json!("waiting");
                item["permissionCount"] = json!(4000);
                item["formCount"] = json!(4000);
            }
            item
        };
        Value::Array((0..1024).map(one).collect())
    };
    s["chats"] = all(false);
    let v = view(&s);
    s["chats"] = all(true);
    s["now"] = json!(NOW + MINUTE);
    for chat in s["chats"].as_array_mut().unwrap() {
        chat["startedAt"] = json!(NOW + 1);
    }
    let mut v = sync(&mut s, &v);
    for action in ["more", "next", "next"] {
        for field in ["memory", "state"] {
            assert!(v[field].to_string().len() <= 65536);
        }
        assert!(v.to_string().len() <= 1048576);
        assert_eq!(v["sections"][0]["count"], 1024);
        assert!(!row(&v)["title"].as_str().unwrap().contains('\n'));
        let shown = v["filters"].as_array().unwrap();
        assert!(shown.len() <= 64);
        for f in shown {
            let id = f["id"].as_str().unwrap();
            assert!(
                id.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
            );
            assert!(f["label"].as_str().unwrap().len() <= 512);
        }
        let press = json!({"type":"action","owner":"needs","id":action});
        v = next(&mut s, &v, press);
    }
}

#[test]
fn state_a_new_request_after_work_never_inherits_a_snooze() {
    let mut s = snapshot();
    s["chats"] = json!([chat("c", "waiting")]);
    s["chats"][0]["questions"] = json!([question("one")]);
    let v = view(&s);
    let v = next(&mut s, &v, tomorrow(row(&v)));
    s["chats"][0] = chat("c", "working");
    let v = next(&mut s, &v, json!({"type":"sync"}));
    s["chats"][0] = chat("c", "waiting");
    s["chats"][0]["questions"] = json!([question("two")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["sections"][0]["id"], "needs");
    assert!(v["notify"].is_string());
    assert!(row(&v)["meta"].as_str().unwrap().contains('•'));
}

#[test]
fn state_identical_prompts_keep_separate_marks() {
    let mut s = snapshot();
    s["chats"] = json!([chat("c", "waiting")]);
    s["chats"][0]["questions"] = json!([question("one")]);
    let v = view(&s);
    let v = next(&mut s, &v, tomorrow(row(&v)));
    s["chats"][0]["questions"] = json!([question("one"), question("two")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["status"]["text"], "Chat Inbox 1");
    assert_eq!(row(&v)["target"], "two");
    assert!(v["notify"].is_string());
    s["chats"][0]["questions"] = json!([question("one")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["status"]["text"], "Chat Inbox 0");
    s["now"] = json!(NOW + MINUTE);
    s["chats"][0]["questions"] = json!([question("three")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert!(v["notify"].is_string());
}

#[test]
fn state_a_delayed_action_cannot_hide_a_different_gate() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting")]);
    let v = view(&s);
    s["tasks"][0]["stage"] = json!("review");
    let v = next(&mut s, &v, tomorrow(row(&v)));
    assert_eq!(v["sections"][0]["id"], "needs");
    s["tasks"] = json!([]);
    s["chats"] = json!([chat("c", "waiting")]);
    s["chats"][0]["permissionCount"] = json!(1);
    let v = view(&s);
    s["chats"][0]["permissionCount"] = json!(2);
    let v = next(&mut s, &v, tomorrow(row(&v)));
    assert_eq!(v["sections"][0]["id"], "needs");
}

#[test]
fn display_a_draft_survives_an_arrival_at_the_page_boundary() {
    let mut s = snapshot();
    s["chats"] = Value::Array(
        (0..10)
            .map(|i| {
                let mut c = chat(&format!("c{i}"), "waiting");
                c["questions"] = json!([question(&format!("q{i}"))]);
                c
            })
            .collect(),
    );
    let v = view(&s);
    let id = &v["sections"][0]["rows"][9]["id"];
    let v = next(&mut s, &v, json!({"type":"expand","id":id}));
    s["chats"]
        .as_array_mut()
        .unwrap()
        .insert(0, chat("a-first", "waiting"));
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert!(
        v["sections"][0]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == *id && !r["reply"].is_null())
    );
}

#[test]
fn sources_keep_active_schedule_failures() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting"), task("p", "idle")]);
    for t in s["tasks"].as_array_mut().unwrap() {
        t["template"] = json!(true);
    }
    let v = view(&s);
    assert_eq!(row(&v)["target"], "t");
    assert_eq!(v["sections"].as_array().unwrap().len(), 1);
}

#[test]
fn calendar_menu_keeps_the_day_it_showed_across_midnight() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "waiting")]);
    let v = view(&s);
    let action = row(&v)["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == "snooze")
        .unwrap();
    let tomorrow = &action["options"][0]["id"];
    let morning = 1795608000000_i64 + 21 * 3600000;
    s["now"] = json!(morning - 25000);
    let v = next(
        &mut s,
        &v,
        json!({"type":"action","id":"snooze","option":tomorrow,"owner":row(&v)["id"]}),
    );
    assert_eq!(v["wakeAt"], morning);
}

#[test]
fn random_snooze_and_seen_match_a_plain_list() {
    let seeds = std::env::var("ITERATIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let start = std::env::var("SEED")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    for seed in start..start + seeds {
        let mut random = seed;
        let mut s = snapshot();
        s["chats"] = Value::Array((0..5).map(|j| chat(&format!("c{j}"), "working")).collect());
        let mut v = view(&s);
        let mut active = [false; 5];
        let mut snoozed = [false; 5];
        let mut unread = [false; 5];
        let mut log = Vec::new();
        for _ in 0..64 {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
            let i = usize::try_from((random >> 32) % 5).unwrap();
            let event = (random >> 16) % 5;
            log.push((i, event));
            let id = format!("q{i}");
            let mut e = json!({"type":"sync"});
            match event {
                0 => {
                    active[i] = !active[i];
                    snoozed[i] = false;
                    unread[i] = active[i];
                }
                1 if active[i] => {
                    snoozed[i] = true;
                    unread[i] = false;
                    let day = s["now"].as_i64().unwrap() / DAY + 1;
                    let morning = (day * DAY + 9 * HOUR).to_string();
                    e = json!({"type":"action","owner":id,"id":"snooze","option":morning});
                }
                2 if snoozed[i] => {
                    snoozed[i] = false;
                    e = json!({"type":"action","owner":id,"id":"restore"});
                }
                3 if active[i] => {
                    unread[i] = false;
                    e = json!({"type":"expand","id":id});
                }
                4 => {
                    s["now"] = json!(s["now"].as_i64().unwrap() + 2 * 86400000);
                    snoozed.fill(false);
                    e = json!({"type":"timer"});
                }
                _ => {}
            }
            s["chats"] = Value::Array(
                (0..5)
                    .map(|j| {
                        let mut c = chat(&format!("c{j}"), "working");
                        if active[j] {
                            c["status"] = json!("waiting");
                            c["questions"] = json!([question(&format!("q{j}"))]);
                        }
                        c
                    })
                    .collect(),
            );
            v = next(&mut s, &v, e);
            for j in 0..5 {
                let group = if !active[j] {
                    "working"
                } else if snoozed[j] {
                    "snoozed"
                } else {
                    "needs"
                };
                let target = if active[j] {
                    format!("q{j}")
                } else {
                    format!("c{j}")
                };
                let r = v["sections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|g| g["id"] == group)
                    .flat_map(|g| g["rows"].as_array().unwrap())
                    .find(|r| r["target"] == target);
                assert!(
                    r.is_some(),
                    "seed {seed}, expected {target} in {group}, {log:?}"
                );
                assert_eq!(
                    r.unwrap()["meta"].as_str().unwrap().contains('•'),
                    unread[j],
                    "seed {seed}, {target}, {log:?}"
                );
            }
        }
    }
}

#[test]
fn state_notifications_follow_opt_in_and_name_the_waiting_item() {
    let mut s = snapshot();
    let off = |s: &Value| {
        serde_json::from_str::<Value>(&super::update(&s.to_string(), "auto", false).unwrap())
            .unwrap()
    };
    s["chats"] = json!([chat("c", "working")]);
    let v = off(&s);
    s["state"] = v["state"].clone();
    s["memory"] = v["memory"].clone();
    s["chats"] = json!([chat("c", "waiting")]);
    s["event"] = json!({"type":"sync"});
    let v = off(&s);
    assert!(v["notify"].is_null());
    let v = next(&mut s, &v, json!({"type":"settings"}));
    assert!(v["notify"].is_null());
    s["chats"]
        .as_array_mut()
        .unwrap()
        .push(chat("another", "waiting"));
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert!(v["notify"].as_str().unwrap().contains("Picker"));
    assert!(!v["notify"].as_str().unwrap().contains("Which file"));
}

#[test]
fn state_expired_snoozes_are_not_lost_when_a_folder_is_absent() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting")]);
    let v = view(&s);
    let v = next(&mut s, &v, tomorrow(row(&v)));
    s["tasks"] = json!([]);
    s["now"] = json!(1795608000000_i64 + 86400000);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert!(v["notify"].is_null());
    s["tasks"] = json!([task("t", "waiting")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["status"]["text"], "Chat Inbox 1");
    assert!(!row(&v)["meta"].as_str().unwrap().contains('•'));
}

#[test]
fn display_latest_draft_survives_many_expansions_and_unrelated_paging() {
    let mut s = snapshot();
    s["chats"] = Value::Array(
        (0..10)
            .map(|i| {
                let mut c = chat(&format!("c{i}"), "waiting");
                c["questions"] = json!([question(&format!("q{i}"))]);
                c
            })
            .collect(),
    );
    s["tasks"] = Value::Array((0..11).map(|i| task(&format!("t{i}"), "idle")).collect());
    let mut v = view(&s);
    for i in 0..10 {
        v = next(&mut s, &v, json!({"type":"expand","id":format!("q{i}")}));
    }
    s["chats"]
        .as_array_mut()
        .unwrap()
        .insert(0, chat("a-first", "waiting"));
    for event in [
        json!({"type":"sync"}),
        json!({"type":"action","owner":"planned","id":"more"}),
    ] {
        v = next(&mut s, &v, event);
        assert!(
            v["sections"][0]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == "q9" && !r["reply"].is_null())
        );
    }
}

#[test]
fn state_partial_only_preserves_sources_not_observed() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting"), task("u", "waiting")]);
    let mut v = view(&s);
    for _ in 0..2 {
        v = next(&mut s, &v, tomorrow(row(&v)));
    }
    s["tasks"] = json!([task("t", "working")]);
    s["partial"] = json!(true);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    s["partial"] = json!(false);
    s["tasks"] = json!([task("t", "waiting"), task("u", "waiting")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["status"]["text"], "Chat Inbox 1");
    assert_eq!(row(&v)["target"], "t");
    assert_eq!(v["sections"][1]["rows"][0]["target"], "u");
}

#[test]
fn a_date_in_a_title_is_only_text() {
    let mut s = snapshot();
    s["tasks"] = json!([task("old", "waiting"), task("new", "waiting")]);
    s["tasks"][0]["updatedAt"] = json!(NOW - 2 * DAY);
    s["tasks"][1]["updatedAt"] = json!(NOW - HOUR);
    for title in [
        "Docker step 5/9 fails",
        "Support 24/7 monitoring",
        "Broken since Friday",
        "CI fails today",
        "Send the report by Dec 30",
        "Сдать до 15.12",
    ] {
        s["tasks"][1]["title"] = json!(title);
        let v = view(&s);
        assert_eq!(targets(&v, "needs"), ["old", "new"], "{title}");
        assert!(rows(&v, "needs")[1]["badge"].is_null(), "{title}");
    }
}

#[test]
fn a_badge_shows_the_pull_request_and_its_checks() {
    let mut s = snapshot();
    s["tasks"] = json!([task("a", "waiting")]);
    for (state, checks, text, tone) in [
        ("open", json!({"failing":1}), "CI failed", "danger"),
        ("open", json!("running"), "CI running", "neutral"),
        (
            "open",
            json!({"done":{"passed":1,"total":2}}),
            "PR open",
            "neutral",
        ),
        (
            "open",
            json!({"done":{"passed":2,"total":2}}),
            "CI passed",
            "success",
        ),
        ("merged", json!(null), "PR merged", "success"),
    ] {
        s["tasks"][0]["pullRequest"] = json!({"number":7,"state":state,"checks":checks});
        let v = view(&s);
        assert_eq!(row(&v)["badge"]["text"], text);
        assert_eq!(row(&v)["badge"]["tone"], tone);
        assert!(row(&v)["body"].as_str().unwrap().contains("PR #7"));
    }
}

#[test]
fn a_question_is_as_old_as_itself_not_as_the_agents_work() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "working")]);
    s["chats"][0]["startedAt"] = json!(NOW - 3 * HOUR);
    let v = view(&s);
    assert_eq!(rows(&v, "working")[0]["meta"], "3h");
    s["now"] = json!(NOW + MINUTE);
    s["chats"][0] = asks("a", "q");
    s["chats"][0]["startedAt"] = json!(NOW - 3 * HOUR);
    let v = sync(&mut s, &v);
    assert_eq!(row(&v)["meta"], "• 1m");
    s["now"] = json!(NOW + MINUTE + 2 * HOUR);
    let v = sync(&mut s, &v);
    assert_eq!(row(&v)["meta"], "• 2h");
    assert!(v["description"].as_str().unwrap().contains("2h"));
}

#[test]
fn an_age_nobody_knows_is_not_shown() {
    let mut s = snapshot();
    s["chats"] = json!([asks("a", "q"), chat("b", "working")]);
    s["chats"][0]["startedAt"] = json!(NOW - 3 * HOUR);
    let v = view(&s);
    assert_eq!(row(&v)["meta"], "");
    assert_eq!(v["description"], "");
    s["now"] = json!(NOW + HOUR);
    s["chats"][1] = asks("b", "r");
    let v = sync(&mut s, &v);
    s["now"] = json!(NOW + 2 * HOUR);
    let v = sync(&mut s, &v);
    // It waited before Glint looked, so it is the older one, and nobody
    // knows how long the longest wait is.
    assert_eq!(targets(&v, "needs"), ["q", "r"]);
    assert_eq!(rows(&v, "needs")[1]["meta"], "• 1h");
    assert_eq!(v["description"], "");
}

#[test]
fn a_task_waits_from_when_it_was_seen_to_stop() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "working"), task("u", "waiting")]);
    s["tasks"][0]["updatedAt"] = json!(NOW - 3 * HOUR);
    s["tasks"][1]["updatedAt"] = json!(NOW - HOUR);
    let v = view(&s);
    s["tasks"][0]["status"] = json!("waiting");
    let v = sync(&mut s, &v);
    assert_eq!(targets(&v, "needs"), ["u", "t"]);
    assert_eq!(rows(&v, "needs")[1]["meta"], "• 1m");
    assert_eq!(v["description"], "Longest wait: 1h");
    // Glint writes to a task for other reasons too, such as a check of CI.
    s["now"] = json!(NOW + HOUR);
    s["tasks"][1]["updatedAt"] = json!(NOW + HOUR);
    let v = sync(&mut s, &v);
    assert_eq!(targets(&v, "needs"), ["u", "t"]);
    assert_eq!(v["description"], "Longest wait: 2h");
}

#[test]
fn a_question_stands_above_tasks_that_wait_longer() {
    let mut s = snapshot();
    let old = |i: i64| {
        let mut t = task(&format!("t{i}"), "waiting");
        t["updatedAt"] = json!(NOW - i * DAY);
        t
    };
    s["tasks"] = Value::Array((1..13).map(old).collect());
    s["chats"] = json!([chat("a", "working")]);
    let v = view(&s);
    assert_eq!(targets(&v, "needs")[..2], ["t12", "t11"]);
    s["chats"] = json!([asks("a", "q")]);
    let v = sync(&mut s, &v);
    assert_eq!(targets(&v, "needs")[..2], ["q", "t12"]);
}

#[test]
fn one_filter_for_an_agent_with_its_number() {
    let mut s = snapshot();
    s["chats"] = json!([asks("a", "q"), chat("b", "working"), asks("c", "r")]);
    for c in [0, 1] {
        s["chats"][c]["agent"] = json!("claude");
    }
    let v = view(&s);
    let shown = v["filters"].as_array().unwrap();
    assert_eq!(shown.len(), 3);
    assert_eq!(shown[0]["id"], "all");
    let claude = shown.iter().find(|f| f["label"] == "Claude").unwrap();
    assert_eq!(claude["count"], 1);
    assert!(["a", "b"].contains(&claude["target"].as_str().unwrap()));
    let v = next(&mut s, &v, json!({"type":"filter","id":claude["id"]}));
    assert_eq!(targets(&v, "needs"), ["q"]);
    assert_eq!(targets(&v, "working"), ["b"]);
    assert_eq!(v["status"]["text"], "Chat Inbox 2");
}

#[test]
fn a_filter_that_keeps_everything_is_not_offered() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "working"), chat("b", "waiting")]);
    s["chats"][1]["parent"] = json!("a");
    assert_eq!(view(&s)["filters"], json!([]));
    s["chats"][1]["projectId"] = json!("p2");
    s["chats"][1]["project"] = json!("Other");
    let ids: Vec<_> = filters(&view(&s)).into_iter().map(|f| f.0).collect();
    assert_eq!(ids, ["all", "project:p2", "project:p1"]);
}

#[test]
fn a_chosen_filter_stays_while_its_chats_rest() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "working"), chat("b", "waiting")]);
    s["chats"][1]["projectId"] = json!("p2");
    let v = view(&s);
    let v = next(&mut s, &v, json!({"type":"filter","id":"project:p1"}));
    s["chats"][0]["status"] = json!("finished");
    let v = sync(&mut s, &v);
    assert!(filters(&v).contains(&("project:p1".into(), true)));
    assert_eq!(v["sections"], json!([]));
    assert_ne!(v["title"], "All caught up");
    assert_ne!(v["empty"], "No active chats or tasks");
    s["chats"][0]["status"] = json!("working");
    let v = sync(&mut s, &v);
    assert_eq!(targets(&v, "working"), ["a"]);
    // The project was closed: there is nothing left to come back.
    s["chats"].as_array_mut().unwrap().remove(0);
    let v = sync(&mut s, &v);
    assert_eq!(targets(&v, "needs"), ["b"]);
}

#[test]
fn a_chosen_family_stays_as_long_as_its_first_chat() {
    let mut s = snapshot();
    s["chats"] = json!([asks("a", "q"), chat("b", "working"), asks("z", "r")]);
    s["chats"][1]["parent"] = json!("a");
    let v = view(&s);
    let v = next(&mut s, &v, json!({"type":"filter","id":"family:a"}));
    let chosen = |v: &Value| {
        let mut filters = v["filters"].as_array().unwrap().iter();
        filters.find(|f| f["selected"] == true).cloned()
    };
    assert_eq!(chosen(&v).unwrap()["count"], 1);
    // The second chat is done, then its tab is closed.
    s["chats"][1]["status"] = json!("finished");
    let v = sync(&mut s, &v);
    assert_eq!(chosen(&v).unwrap()["id"], "family:a");
    assert_eq!(chosen(&v).unwrap()["count"], 1);
    s["chats"].as_array_mut().unwrap().remove(1);
    let v = sync(&mut s, &v);
    assert_eq!(chosen(&v).unwrap()["id"], "family:a");
    assert_eq!(targets(&v, "needs"), ["q"]);
    s["chats"].as_array_mut().unwrap().remove(0);
    let v = sync(&mut s, &v);
    assert_eq!(targets(&v, "needs"), ["r"]);
}

#[test]
fn a_notice_within_the_hosts_pause_comes_later() {
    let mut s = snapshot();
    s["chats"] = json!([
        chat("a", "working"),
        chat("b", "working"),
        chat("c", "working")
    ]);
    let v = view(&s);
    s["chats"][0] = asks("a", "q");
    let v = sync(&mut s, &v);
    assert!(v["notify"].is_string());
    s["now"] = json!(NOW + 5_000);
    s["chats"][1] = asks("b", "r");
    s["chats"][1]["title"] = json!("Second");
    let v = sync(&mut s, &v);
    assert!(v["notify"].is_null());
    let at = v["wakeAt"].as_i64().unwrap();
    assert!((NOW + 30_001..=NOW + 40_000).contains(&at));
    s["now"] = json!(at);
    let v = next(&mut s, &v, json!({"type":"timer"}));
    assert!(v["notify"].as_str().unwrap().contains("Second"));
    // What the person opened meanwhile needs no notice.
    s["chats"][2] = asks("c", "t");
    let v = sync(&mut s, &v);
    let v = next(&mut s, &v, json!({"type":"expand","id":"t"}));
    s["now"] = json!(at + 2 * MINUTE);
    let v = next(&mut s, &v, json!({"type":"timer"}));
    assert!(v["notify"].is_null());
}

#[test]
fn a_project_opened_again_is_not_news() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting")]);
    let v = view(&s);
    let v = next(&mut s, &v, json!({"type":"expand","id":row(&v)["id"]}));
    let tasks = s["tasks"].take();
    s["tasks"] = json!([]);
    let v = sync(&mut s, &v);
    s["tasks"] = tasks;
    let v = sync(&mut s, &v);
    assert!(v["notify"].is_null());
    assert!(!row(&v)["meta"].as_str().unwrap().contains('•'));
    // Nor is what waited in a project that was never open here.
    s["tasks"]
        .as_array_mut()
        .unwrap()
        .push(task("u", "waiting"));
    s["tasks"][1]["projectId"] = json!("p2");
    let v = sync(&mut s, &v);
    assert!(v["notify"].is_null());
    for r in rows(&v, "needs") {
        assert!(!r["meta"].as_str().unwrap().contains('•'));
    }
}

#[test]
fn the_first_task_of_an_empty_board_is_news() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "working")]);
    let v = view(&s);
    s["tasks"] = json!([task("t", "waiting")]);
    s["tasks"][0]["updatedAt"] = json!(NOW - 3 * HOUR);
    let v = sync(&mut s, &v);
    assert_eq!(v["notify"], "Needs you · #42 Recent files");
    assert_eq!(row(&v)["meta"], "• 1m");
}

#[test]
fn a_board_read_late_is_not_news() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "working")]);
    s["partial"] = json!(true);
    let v = view(&s);
    s["partial"] = json!(false);
    s["tasks"] = json!([task("t", "waiting")]);
    let v = sync(&mut s, &v);
    assert!(v["notify"].is_null());
    assert!(!row(&v)["meta"].as_str().unwrap().contains('•'));
}

#[test]
fn the_first_chat_of_a_project_can_be_news() {
    let mut s = snapshot();
    let v = view(&s);
    s["now"] = json!(NOW + MINUTE);
    s["chats"] = json!([asks("a", "q")]);
    s["chats"][0]["startedAt"] = json!(NOW + MINUTE / 2);
    let v = sync(&mut s, &v);
    assert!(v["notify"].is_string());
    assert_eq!(row(&v)["meta"], "• 1m");
}

#[test]
fn one_of_two_permissions_answered_is_no_new_request() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "working")]);
    let v = view(&s);
    s["chats"] = json!([chat("a", "waiting")]);
    s["chats"][0]["permissionCount"] = json!(2);
    let v = sync(&mut s, &v);
    assert!(v["notify"].is_string());
    let v = next(&mut s, &v, json!({"type":"expand","id":row(&v)["id"]}));
    s["now"] = json!(NOW + HOUR);
    s["chats"][0]["permissionCount"] = json!(1);
    let v = sync(&mut s, &v);
    assert!(v["notify"].is_null());
    assert_eq!(row(&v)["meta"], "1h");
    s["chats"][0]["permissionCount"] = json!(2);
    let v = sync(&mut s, &v);
    // One more is news, and the first has waited for as long as before.
    assert!(v["notify"].is_string());
    assert_eq!(row(&v)["meta"], "• 1h");
}

#[test]
fn a_row_says_each_thing_once() {
    let mut s = snapshot();
    s["chats"] = json!([asks("a", "q"), chat("b", "waiting"), chat("c", "waiting")]);
    s["chats"][1]["permissionCount"] = json!(1);
    s["chats"][2]["permissionCount"] = json!(3);
    s["chats"][0]["task"] = json!("t");
    s["tasks"] = json!([task("t", "waiting")]);
    let v = view(&s);
    let of = |v: &Value, target: &str| {
        let found = rows(v, "needs").into_iter().find(|r| r["target"] == target);
        found.unwrap().clone()
    };
    let q = of(&v, "q");
    assert_eq!(q["title"], "#42 Picker");
    assert_eq!(q["detail"], "Which file?");
    assert!(q["body"].as_str().unwrap().contains("Recent files"));
    assert!(q["details"].is_null());
    assert_eq!(of(&v, "b")["detail"], "Permission in chat");
    assert_eq!(of(&v, "c")["detail"], "Permission in chat ×3");
    // The project matters once there are two.
    s["chats"][1]["projectId"] = json!("p2");
    s["chats"][1]["project"] = json!("Other");
    let v = view(&s);
    assert_eq!(of(&v, "q")["detail"], "Which file? · Sample");
    assert_eq!(of(&v, "b")["detail"], "Permission in chat · Other");
}

#[test]
fn a_request_names_its_project_while_the_others_rest() {
    let mut s = snapshot();
    s["chats"] = json!([
        asks("a", "q"),
        chat("b", "finished"),
        chat("c", "working"),
        chat("d", "working")
    ]);
    s["chats"][1]["projectId"] = json!("p2");
    s["chats"][3]["agent"] = json!("claude");
    let v = view(&s);
    assert_eq!(row(&v)["detail"], "Which file? · Sample");
    // Every row left by the filter is of one project, there are still two.
    s["chats"][3]["projectId"] = json!("p2");
    let v = sync(&mut s, &v);
    let agent =
        |f: &Value| f["id"].as_str().unwrap().starts_with("agent:") && f["label"] == "Codex";
    let codex = v["filters"].as_array().unwrap().iter().find(|f| agent(f));
    let codex = codex.unwrap()["id"].clone();
    let v = next(&mut s, &v, json!({"type":"filter","id":codex}));
    assert_eq!(row(&v)["detail"], "Which file? · Sample");
    let v = next(&mut s, &v, json!({"type":"filter","id":"project:p1"}));
    assert_eq!(row(&v)["detail"], "Which file?");
}

#[test]
fn the_heading_has_only_what_the_list_does_not() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting"), task("u", "waiting")]);
    s["tasks"][0]["updatedAt"] = json!(NOW - 5 * HOUR);
    s["tasks"][1]["updatedAt"] = json!(NOW - HOUR);
    s["chats"] = json!([chat("a", "working")]);
    let v = view(&s);
    s["chats"] = json!([asks("a", "q")]);
    let v = sync(&mut s, &v);
    assert_eq!(v["title"], "Needs you · 3");
    assert_eq!(v["description"], "Longest wait: 5h");
    assert_eq!(v["status"]["tooltip"], "In chats 1 · In tasks 2");
    assert_eq!(v["actions"], json!([]));
    assert_eq!(v["sections"][0]["tone"], "warning");
}

#[test]
fn a_page_button_says_what_it_shows() {
    let mut s = snapshot();
    s["chats"] = Value::Array((0..70).map(|i| chat(&format!("c{i}"), "waiting")).collect());
    let labels = |v: &Value| -> Vec<String> {
        let actions = v["sections"][0]["actions"].as_array().unwrap();
        actions
            .iter()
            .map(|a| a["label"].as_str().unwrap().into())
            .collect()
    };
    let press = |id: &str| json!({"type":"action","owner":"needs","id":id});
    let v = view(&s);
    assert_eq!(labels(&v), ["Show more · 20"]);
    let v = next(&mut s, &v, press("more"));
    assert_eq!(rows(&v, "needs").len(), 30);
    assert_eq!(labels(&v), ["Next · 31–60", "Show less"]);
    let v = next(&mut s, &v, press("next"));
    let v = next(&mut s, &v, press("next"));
    assert_eq!(rows(&v, "needs").len(), 10);
    assert_eq!(labels(&v), ["Back · 31–60", "Show less"]);
}

#[test]
fn a_new_list_opens_on_its_first_page() {
    let mut s = snapshot();
    let many = |n: usize| (0..n).map(|i| asks(&format!("c{i:02}"), &format!("q{i:02}")));
    s["chats"] = json!(many(40).collect::<Vec<_>>());
    let page = |id: &str| json!({"type":"action","owner":"needs","id":id});
    let second = |s: &mut Value, v: &Value| {
        let v = next(s, v, page("more"));
        let v = next(s, &v, page("next"));
        assert_eq!(rows(&v, "needs").len(), 10);
        v
    };
    let v = view(&s);
    let v = second(&mut s, &v);
    s["chats"] = json!([]);
    let v = sync(&mut s, &v);
    s["chats"] = json!(many(35).collect::<Vec<_>>());
    let v = sync(&mut s, &v);
    assert_eq!(targets(&v, "needs")[0], "q00");
    // The filter goes with its project, and its page with the filter.
    s["chats"] = json!(many(80).collect::<Vec<_>>());
    for i in 40..80 {
        s["chats"][i]["projectId"] = json!("p2");
    }
    let v = sync(&mut s, &v);
    let v = next(&mut s, &v, json!({"type":"filter","id":"project:p2"}));
    let v = second(&mut s, &v);
    s["chats"].as_array_mut().unwrap().truncate(40);
    let v = sync(&mut s, &v);
    assert_eq!(targets(&v, "needs")[0], "q00");
}

#[test]
fn requests_of_one_chat_keep_their_order() {
    let mut s = snapshot();
    s["chats"] = json!([asks("a", "z")]);
    s["chats"][0]["questions"] = json!([question("z"), question("m"), question("b")]);
    assert_eq!(targets(&view(&s), "needs"), ["z", "m", "b"]);
}

#[test]
fn a_question_of_a_helper_covers_the_task_it_works_on() {
    let mut s = snapshot();
    // The main chat started the chat of the task, which started a helper.
    s["chats"] = json!([chat("m", "finished"), chat("a", "finished"), asks("b", "q")]);
    s["chats"][1]["parent"] = json!("m");
    s["chats"][1]["task"] = json!("t");
    s["chats"][2]["parent"] = json!("a");
    s["chats"][2]["title"] = json!("Helper");
    s["tasks"] = json!([task("t", "waiting")]);
    let v = view(&s);
    assert_eq!(v["status"]["text"], "Chat Inbox 1");
    assert_eq!(row(&v)["title"], "#42 Helper");
    s["chats"][2] = chat("b", "working");
    s["chats"][2]["parent"] = json!("a");
    s["tasks"][0]["status"] = json!("working");
    assert_eq!(targets(&view(&s), "working"), ["b"]);
    // A helper that lost its connection says nothing about the task.
    s["chats"][2]["offline"] = json!(true);
    s["chats"][2]["status"] = json!("idle");
    s["tasks"][0]["status"] = json!("idle");
    let v = view(&s);
    assert_eq!(targets(&v, "waiting"), ["b"]);
    assert_eq!(targets(&v, "planned"), ["t"]);
}

#[test]
fn a_ready_plan_waits_beside_the_question_of_its_chat() {
    for helper in [false, true] {
        let mut s = snapshot();
        s["chats"] = json!([chat("a", "finished"), chat("b", "finished")]);
        s["chats"][0]["task"] = json!("t");
        s["chats"][1]["parent"] = json!("a");
        let asking = usize::from(helper);
        s["chats"][asking]["status"] = json!("waiting");
        s["chats"][asking]["questions"] = json!([question("q")]);
        s["tasks"] = json!([task("t", "waiting")]);
        s["tasks"][0]["ready"] = json!(true);
        let v = view(&s);
        assert_eq!(targets(&v, "needs"), ["q", "t"]);
        let snooze = tomorrow(row(&v));
        let v = next(&mut s, &v, snooze);
        assert_eq!(targets(&v, "needs"), ["t"]);
        assert_eq!(row(&v)["detail"], "Review plan");
    }
}

#[test]
fn a_task_behind_a_request_of_its_chat_keeps_its_mark_and_age() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting")]);
    s["tasks"][0]["stage"] = json!("build");
    s["tasks"][0]["updatedAt"] = json!(NOW - 3 * DAY);
    s["chats"] = json!([chat("a", "working"), chat("b", "working")]);
    s["chats"][0]["task"] = json!("t");
    s["chats"][1]["parent"] = json!("a");
    let v = view(&s);
    assert_eq!(targets(&v, "needs"), ["t"]);
    let read = next(&mut s, &v, json!({"type":"expand","id":row(&v)["id"]}));
    let snooze = tomorrow(row(&v));
    let snoozed = next(&mut s, &v, snooze);
    for (before, section) in [(read, "needs"), (snoozed, "snoozed")] {
        s["now"] = json!(NOW + HOUR);
        s["chats"][1]["status"] = json!("waiting");
        s["chats"][1]["permissionCount"] = json!(1);
        let v = sync(&mut s, &before);
        assert_eq!(targets(&v, "needs"), ["b"]);
        s["now"] = json!(NOW + 2 * HOUR);
        s["chats"][1]["status"] = json!("working");
        s["chats"][1]["permissionCount"] = json!(0);
        let v = sync(&mut s, &v);
        assert_eq!(targets(&v, section), ["t"]);
        assert_eq!(rows(&v, section)[0]["meta"], "3d");
        assert!(v["notify"].is_null());
    }
}

#[test]
fn a_task_linked_to_the_main_chat_is_not_that_of_every_chat() {
    let mut s = snapshot();
    s["chats"] = json!([chat("m", "finished"), asks("x", "q")]);
    s["chats"][0]["main"] = json!(true);
    s["chats"][0]["task"] = json!("t");
    s["chats"][1]["parent"] = json!("m");
    s["tasks"] = json!([task("t", "waiting")]);
    let v = view(&s);
    assert_eq!(targets(&v, "needs"), ["q", "t"]);
    assert_eq!(row(&v)["title"], "Picker");
}

#[test]
fn a_task_without_a_title_has_its_number_once() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting")]);
    s["tasks"][0]["title"] = json!("#42");
    assert_eq!(row(&view(&s))["title"], "#42");
}

#[test]
fn an_unread_source_is_not_an_empty_list() {
    let mut s = snapshot();
    s["partial"] = json!(true);
    let v = view(&s);
    assert_eq!(v["empty"], "Nothing active in the available sources");
    s["chats"] = json!([chat("a", "finished")]);
    let v = next(&mut s, &v, json!({"type":"filter","id":"project:p1"}));
    assert_eq!(v["empty"], "Nothing active under this filter");
}

/// One waiting task a day, each in a project that is closed after it.
fn projects_come_and_go(s: &mut Value, days: std::ops::Range<i64>, mut v: Value) -> Value {
    for day in days {
        s["now"] = json!(NOW + day * DAY);
        s["tasks"] = json!([task(&format!("old{day}"), "waiting")]);
        s["tasks"][0]["projectId"] = json!(format!("old{day}"));
        v = sync(s, &v);
    }
    v
}

#[test]
fn a_snooze_in_a_closed_project_outlives_many_marks() {
    for mine in 0..20 {
        let mut s = snapshot();
        let mut board: Vec<_> = (0..250)
            .map(|i| task(&format!("a{i}"), "waiting"))
            .collect();
        board[0]["id"] = json!(format!("0{mine}"));
        s["tasks"] = json!(board);
        let v = view(&s);
        let shown = rows(&v, "needs")[0].clone();
        let option = shown["actions"][0]["options"].as_array().unwrap().last();
        let v = next(
            &mut s,
            &v,
            json!({"type":"action","owner":shown["id"],"id":"snooze","option":option.unwrap()["id"]}),
        );
        assert_eq!(v["status"]["text"], "Chat Inbox 249");
        let other = (0..275).map(|i| {
            let mut t = task(&format!("b{i}"), "waiting");
            t["projectId"] = json!("p2");
            t
        });
        s["tasks"] = json!(other.collect::<Vec<_>>());
        let v = sync(&mut s, &v);
        s["tasks"] = json!(board);
        assert_eq!(sync(&mut s, &v)["status"]["text"], "Chat Inbox 249");
    }
}

#[test]
fn marks_of_what_is_long_gone_are_dropped() {
    let mut s = snapshot();
    let v = projects_come_and_go(&mut s, 0..200, Value::Null);
    let kept = v["state"]["marks"].as_object().unwrap().len();
    assert!((60..=62).contains(&kept), "{kept}");
}

#[test]
fn a_project_away_for_long_starts_as_read_again() {
    for (days, option) in [(59, 0), (70, 0), (70, 2)] {
        let mut s = snapshot();
        s["tasks"] = json!([task("t", "waiting"), task("u", "waiting")]);
        let v = view(&s);
        let first = row(&v).clone();
        let v = next(
            &mut s,
            &v,
            json!({"type":"action","owner":first["id"],"id":"snooze",
                "option":first["actions"][0]["options"][option]["id"]}),
        );
        let board = s["tasks"].clone();
        let v = projects_come_and_go(&mut s, 1..days, v);
        s["now"] = json!(NOW + days * DAY);
        s["memory"] = Value::Null;
        s["state"] = v["state"].clone();
        s["event"] = json!({"type":"open"});
        s["tasks"] = board;
        let v = view(&s);
        for row in rows(&v, "needs") {
            assert!(!row["meta"].as_str().unwrap().contains('•'), "{days}");
        }
    }
}

#[test]
fn a_task_that_comes_back_is_not_as_young_as_its_return() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "working")]);
    s["tasks"] = json!([task("t", "waiting")]);
    s["tasks"][0]["updatedAt"] = json!(NOW - 3 * DAY);
    let v = view(&s);
    let board = s["tasks"].take();
    s["tasks"] = json!([]);
    let v = sync(&mut s, &v);
    s["tasks"] = board;
    assert_eq!(row(&sync(&mut s, &v))["meta"], "3d");
}

/// Tasks that wait in a project of their own.
fn board(project: &str, count: usize) -> Vec<Value> {
    let of = |i| {
        let mut t = task(&format!("{project}-{i}"), "waiting");
        t["projectId"] = json!(project);
        t
    };
    (0..count).map(of).collect()
}

#[test]
fn a_closed_project_takes_no_room_from_what_is_open() {
    let mut s = snapshot();
    s["partial"] = json!(true);
    s["chats"] = json!([chat("a", "working")]);
    let both = [board("p1", 146), board("p2", 250)].concat();
    s["tasks"] = json!(both);
    let v = view(&s);
    s["tasks"] = json!(board("p1", 146));
    let v = sync(&mut s, &v);
    s["chats"] = json!([asks("a", "q")]);
    let v = sync(&mut s, &v);
    assert_eq!(v["notify"], "Needs you · Picker");
    // The board grows past what both records can hold together.
    s["tasks"] = json!(board("p1", 160));
    let mut v = sync(&mut s, &v);
    for hours in 1..4 {
        s["now"] = json!(NOW + hours * HOUR);
        v = sync(&mut s, &v);
        assert_eq!(row(&v)["meta"], format!("• {hours}h"));
    }
}

#[test]
fn many_marks_of_a_closed_project_do_not_hide_what_is_new() {
    let mut s = snapshot();
    s["tasks"] = json!(board("p2", 400));
    let v = view(&s);
    s["tasks"] = json!([]);
    s["chats"] = json!([chat("a", "working")]);
    s["now"] = json!(NOW + DAY);
    let v = sync(&mut s, &v);
    s["state"] = v["state"].clone();
    s["memory"] = Value::Null;
    s["event"] = json!({"type":"open"});
    s["chats"] = json!([asks("a", "q")]);
    assert_eq!(row(&view(&s))["meta"], "•");
}

#[test]
fn what_waited_at_the_first_look_stays_read_on_a_huge_board() {
    let mut s = snapshot();
    let board = (0..512).map(|i| task(&format!("t{i}"), "waiting"));
    s["tasks"] = json!(board.collect::<Vec<_>>());
    let v = view(&s);
    let v = sync(&mut s, &v);
    let dots = |v: &Value| {
        let shown = rows(v, "needs");
        shown
            .iter()
            .filter(|r| r["meta"].as_str().unwrap().contains('•'))
            .count()
    };
    let page = |id: &str| json!({"type":"action","owner":"needs","id":id});
    let mut v = next(&mut s, &v, page("more"));
    for _ in 0..18 {
        assert_eq!(dots(&v), 0);
        v = next(&mut s, &v, page("next"));
    }
    s["memory"] = Value::Null;
    s["event"] = json!({"type":"open"});
    assert_eq!(dots(&view(&s)), 0);
}

#[test]
fn a_chat_without_a_connection_covers_its_queued_task() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "idle")]);
    s["chats"][0]["offline"] = json!(true);
    s["chats"][0]["task"] = json!("t");
    s["tasks"] = json!([task("t", "queued")]);
    let v = view(&s);
    assert_eq!(targets(&v, "waiting"), ["a"]);
    // A task that waits for the person is not hidden by it.
    s["tasks"] = json!([task("t", "waiting")]);
    assert_eq!(targets(&view(&s), "needs"), ["t"]);
}

#[test]
fn a_task_says_why_it_is_in_its_group() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting"), task("q", "queued"), task("i", "idle")]);
    for i in 0..3 {
        s["tasks"][i]["stage"] = json!("in-progress");
    }
    let v = view(&s);
    assert_eq!(row(&v)["detail"], "Can’t go on without you");
    let details: Vec<_> = rows(&v, "waiting").iter().map(|r| &r["detail"]).collect();
    assert!(details.contains(&&json!("Queued")));
    assert!(!details.contains(&&json!("Task")));
}

#[test]
fn a_fold_is_kept_over_a_restart() {
    let mut s = snapshot();
    s["tasks"] = json!([task("p", "idle"), task("w", "working")]);
    let v = view(&s);
    let v = next(
        &mut s,
        &v,
        json!({"type":"section","id":"planned","open":true}),
    );
    let v = next(
        &mut s,
        &v,
        json!({"type":"section","id":"working","open":false}),
    );
    s["memory"] = Value::Null;
    s["state"] = v["state"].clone();
    s["event"] = json!({"type":"open"});
    let v = view(&s);
    assert_eq!(v["sections"][0]["id"], "working");
    assert_eq!(v["sections"][0]["collapsed"], true);
    assert_eq!(v["sections"][1]["collapsed"], false);
}

#[test]
fn a_snooze_is_one_menu_with_a_key_for_tomorrow() {
    let mut s = snapshot();
    s["chats"] = json!([chat("c", "waiting")]);
    let v = view(&s);
    let actions = row(&v)["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0]["icon"], "clock");
    let first = &actions[0]["options"][0];
    assert_eq!(first["key"], "r");
    assert!(first["label"].as_str().unwrap().contains("Tomorrow"));
    let v = next(&mut s, &v, tomorrow(row(&v)));
    assert_eq!(row(&v)["actions"][0]["id"], "restore");
    assert_eq!(row(&v)["actions"][0]["icon"], "undo");
}

#[test]
fn russian_names_are_the_ones_of_glint() {
    let mut s = snapshot();
    s["locale"] = json!("ru");
    s["chats"] = json!([chat("a", "waiting")]);
    s["chats"][0]["main"] = json!(true);
    s["tasks"] = json!([task("q", "queued")]);
    s["tasks"][0]["updatedAt"] = json!(NOW - 2 * DAY);
    let v = view(&s);
    assert_eq!(v["status"]["text"], "Входящие 1");
    assert!(row(&v)["detail"].as_str().unwrap().contains("Главный чат"));
    assert_eq!(v["sections"][1]["title"], "Простаивают");
    assert_eq!(rows(&v, "waiting")[0]["detail"], "В очереди");
    assert_eq!(rows(&v, "waiting")[0]["meta"], "2 д");
}

#[test]
fn a_status_fits_the_status_bar_in_every_language() {
    let mut s = snapshot();
    s["partial"] = json!(true);
    s["chats"] = Value::Array((0..99).map(|i| chat(&format!("c{i}"), "waiting")).collect());
    for language in ["en", "ru", "fr", "ko", "zh-TW"] {
        let out = super::update(&s.to_string(), language, false).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        // Glint cuts a status at 24 letters.
        assert!(v["status"]["text"].as_str().unwrap().chars().count() <= 24);
    }
}

/// Each arrival is told once, never twice within the host's pause, and only
/// while the person has not opened it.
#[test]
fn random_notices_match_a_plain_list() {
    for seed in 0..40_u64 {
        let mut random = seed;
        let mut s = snapshot();
        let mut open = [false; 4];
        let show = |open: &[bool; 4], round: &[u32; 4]| {
            let one = |j: usize| match open[j] {
                true => asks(&format!("c{j}"), &format!("q{j}-{}", round[j])),
                false => chat(&format!("c{j}"), "working"),
            };
            Value::Array((0..4).map(one).collect())
        };
        let mut round = [0; 4];
        s["chats"] = show(&open, &round);
        let mut v = view(&s);
        let mut unsaid = std::collections::BTreeSet::new();
        let mut last = i64::MIN / 2;
        let mut now = NOW;
        for step in 0..80 {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
            let i = usize::try_from((random >> 32) % 4).unwrap();
            let mut event = json!({"type":"sync"});
            match (random >> 16) % 4 {
                0 | 1 => {
                    open[i] = !open[i];
                    round[i] += 1;
                    unsaid.remove(&i);
                    if open[i] {
                        unsaid.insert(i);
                    }
                }
                2 if open[i] => {
                    unsaid.remove(&i);
                    event = json!({"type":"expand","id":format!("q{i}-{}", round[i])});
                }
                _ => {}
            }
            now += i64::try_from((random >> 40) % 25_000).unwrap();
            s["now"] = json!(now);
            s["chats"] = show(&open, &round);
            v = next(&mut s, &v, event);
            if let Some(text) = v["notify"].as_str() {
                assert!(now - last > 30_000, "seed {seed}, step {step}");
                let told = if text.contains("Picker") {
                    1
                } else {
                    text.rsplit(' ').next().unwrap().parse().unwrap()
                };
                assert_eq!(told, unsaid.len(), "seed {seed}, step {step}: {text}");
                unsaid.clear();
                last = now;
            } else if !unsaid.is_empty() {
                assert!(
                    now - last < 40_000,
                    "seed {seed}, step {step}: nobody was told"
                );
                assert!(v["wakeAt"].as_i64().unwrap() <= last + 40_000);
            }
        }
    }
}
