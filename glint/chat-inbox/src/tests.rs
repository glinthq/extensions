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
    for (i, name) in ["Needs you", "In progress", "Waiting", "Planned"]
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
            assert!(r["body"].as_str().unwrap().contains("Second"));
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
fn calendar_cues_rollover_and_fresh_relative_dates() {
    let mut s = snapshot();
    s["chats"] = json!([chat("a", "waiting")]);
    for (title, expected) in [
        ("before Nov. 20th", "Overdue"),
        ("until 25/11", "Today"),
        ("1er décembre", "Dec 1"),
        ("by 2026-11-20", "Overdue"),
        ("avant le 24/11/26", "Overdue"),
        ("3rd of Jan", "Jan 3"),
        ("demain", "Tomorrow"),
        ("à rendre vendredi", "Friday"),
        ("до 26 ноября", "Nov 26"),
        ("nearby 24/11", ""),
        ("v1.2.3, 2/13", ""),
        ("31/02", ""),
    ] {
        s["chats"][0]["title"] = json!(title);
        let v = view(&s);
        let label = row(&v)["badge"]["text"].as_str().unwrap_or("");
        if expected.is_empty() {
            assert_eq!(label, "", "{title}");
        } else {
            assert!(label.contains(expected), "{title} → {label}");
        }
    }
    s["chats"][0]["title"] = json!("tomorrow");
    s["now"] = json!(1795608000000_u64 + 3 * 86400000);
    assert!(row(&view(&s))["badge"].is_null());
}

#[test]
fn review_chip_and_deadline_priority() {
    let mut s = snapshot();
    s["tasks"] = json!([task("a", "waiting"), task("b", "waiting")]);
    s["tasks"][0]["title"] = json!("ship 1 Dec");
    s["tasks"][1]["title"] = json!("ship 29/11");
    s["tasks"][1]["pullRequest"] = json!({"number":7,"state":"open","checks":{"failing":1}});
    let v = view(&s);
    assert_eq!(row(&v)["target"], "b");
    assert_eq!(row(&v)["badge"]["tone"], "danger");
    s["tasks"][1]["title"] = json!("before 20/11");
    assert!(
        row(&view(&s))["badge"]["text"]
            .as_str()
            .unwrap()
            .contains("Overdue")
    );
    s["tasks"][1]["title"] = json!("Check");
    s["tasks"][1]["pullRequest"]["checks"] = json!({"done":{"passed":1,"total":2}});
    let v = view(&s);
    assert_ne!(v["sections"][0]["rows"][1]["badge"]["tone"], "success");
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
fn display_paging_help_and_locales() {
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
    let v = next(&mut s, &v, json!({"type":"action","owner":"","id":"help"}));
    assert!(v["description"].as_str().unwrap().contains("J"));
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
    let v = view(&s);
    s["chats"] = json!([chat("a", "waiting")]);
    s["chats"][0]["questions"] = json!([question("q")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert!(v["notify"].is_string());
    assert!(row(&v)["meta"].as_str().unwrap().contains('•'));
    let v = next(&mut s, &v, json!({"type":"expand","id":row(&v)["id"]}));
    assert!(!row(&v)["meta"].as_str().unwrap().contains('•'));
    let until = 1795608000000_u64 + 16 * 3600000;
    let v = next(
        &mut s,
        &v,
        json!({"type":"action","id":"tomorrow","owner":row(&v)["id"]}),
    );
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
    let v = next(
        &mut s,
        &v,
        json!({"type":"action","id":"tomorrow","owner":row(&v)["id"]}),
    );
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
    s["chats"] = Value::Array(
        (0..1024)
            .map(|i| {
                let mut item = chat(&format!("c{i}"), "waiting");
                item["title"] = json!("\n📂".repeat(120));
                item
            })
            .collect(),
    );
    let v = view(&s);
    assert_eq!(v["sections"][0]["count"], 1024);
    assert!(v["filters"].as_array().unwrap().len() <= 64);
    for field in ["memory", "state"] {
        assert!(v[field].to_string().len() <= 65536);
    }
    assert!(v.to_string().len() <= 1048576);
    assert!(!row(&v)["title"].as_str().unwrap().contains('\n'));
}

#[test]
fn state_a_new_request_after_work_never_inherits_a_snooze() {
    let mut s = snapshot();
    s["chats"] = json!([chat("c", "waiting")]);
    s["chats"][0]["questions"] = json!([question("one")]);
    let v = view(&s);
    let v = next(
        &mut s,
        &v,
        json!({"type":"action","owner":row(&v)["id"],"id":"tomorrow"}),
    );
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
    let v = next(
        &mut s,
        &v,
        json!({"type":"action","owner":row(&v)["id"],"id":"tomorrow"}),
    );
    s["chats"][0]["questions"] = json!([question("one"), question("two")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["status"]["text"], "Chat Inbox 1");
    assert_eq!(row(&v)["target"], "two");
    assert!(v["notify"].is_string());
    s["chats"][0]["questions"] = json!([question("one")]);
    let v = next(&mut s, &v, json!({"type":"sync"}));
    assert_eq!(v["status"]["text"], "Chat Inbox 0");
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
    let v = next(
        &mut s,
        &v,
        json!({"type":"action","owner":row(&v)["id"],"id":"tomorrow"}),
    );
    assert_eq!(v["sections"][0]["id"], "needs");
    s["tasks"] = json!([]);
    s["chats"] = json!([chat("c", "waiting")]);
    s["chats"][0]["permissionCount"] = json!(1);
    let v = view(&s);
    s["chats"][0]["permissionCount"] = json!(2);
    let v = next(
        &mut s,
        &v,
        json!({"type":"action","owner":row(&v)["id"],"id":"tomorrow"}),
    );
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
    let mut urgent = chat("urgent", "waiting");
    urgent["title"] = json!("Due today");
    s["chats"].as_array_mut().unwrap().push(urgent);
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
                    e = json!({"type":"action","owner":id,"id":"tomorrow"});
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
fn limits_long_prompts_do_not_hide_a_deadline_in_another_chat() {
    let mut s = snapshot();
    s["chats"] = Value::Array(
        (0..660)
            .map(|i| {
                let mut c = chat(&format!("c{i}"), "waiting");
                c["questions"] = json!([question(&format!("q{i}"))]);
                c["questions"][0]["items"][0]["text"] = json!("д ".repeat(1300));
                c
            })
            .collect(),
    );
    s["chats"][659]["title"] = json!("Before Nov 20");
    let v = view(&s);
    assert_eq!(row(&v)["target"], "q659");
    assert_eq!(row(&v)["badge"]["tone"], "danger");
}

#[test]
fn state_notifications_follow_opt_in_and_name_the_waiting_item() {
    let mut s = snapshot();
    let off = |s: &Value| {
        serde_json::from_str::<Value>(&super::update(&s.to_string(), "auto", false).unwrap())
            .unwrap()
    };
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
fn display_row_buttons_explain_their_action() {
    let mut s = snapshot();
    s["chats"] = json!([chat("c", "waiting")]);
    let v = view(&s);
    let actions = row(&v)["actions"].as_array().unwrap();
    assert!(
        actions
            .iter()
            .any(|a| a["key"] == "r" && a["label"].as_str().unwrap().contains("Tomorrow"))
    );
    assert!(
        v["actions"][0]["label"]
            .as_str()
            .unwrap()
            .contains("Shortcuts")
    );
}

#[test]
fn state_expired_snoozes_are_not_lost_when_a_folder_is_absent() {
    let mut s = snapshot();
    s["tasks"] = json!([task("t", "waiting")]);
    let v = view(&s);
    let v = next(
        &mut s,
        &v,
        json!({"type":"action","owner":row(&v)["id"],"id":"tomorrow"}),
    );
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
    let mut urgent = chat("urgent", "waiting");
    urgent["title"] = json!("Due today");
    s["chats"].as_array_mut().unwrap().push(urgent);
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
        v = next(
            &mut s,
            &v,
            json!({"type":"action","owner":row(&v)["id"],"id":"tomorrow"}),
        );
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
