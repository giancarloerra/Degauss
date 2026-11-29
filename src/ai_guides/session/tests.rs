use super::*;
use std::{cell::RefCell, collections::BTreeMap};
#[test]
fn claude_reports_its_low_credit_400_without_echoing_the_raw_response() {
    let billing = json!({"type":"invalid_request_error","message":"Your credit balance is too low to access the Anthropic API. Extra account-specific details."});
    let failure = credit_balance_failure(Provider::Claude, 400, &billing).unwrap();
    assert_eq!(
        (failure.status, failure.code.as_str()),
        (400, "insufficient_quota")
    );
    assert!(failure.text.contains("Plans & Billing") && !failure.text.contains("account-specific"));
    assert!(credit_balance_failure(Provider::OpenAi, 400, &billing).is_none());
    assert!(credit_balance_failure(Provider::Claude, 401, &billing).is_none());
    assert!(credit_balance_failure(
        Provider::Claude,
        400,
        &json!({"type":"invalid_request_error","message":"invalid request parameter"})
    )
    .is_none());
}
struct Probe {
    p: Provider,
    seen: RefCell<Vec<(String, Value)>>,
    fail: RefCell<Option<Failure>>,
    file_missing: RefCell<bool>,
    file_info: RefCell<Value>,
    stop_reason: std::cell::Cell<Option<&'static str>>,
    count: std::cell::Cell<u64>,
    bad_title: std::cell::Cell<bool>,
    answer_history: std::cell::Cell<crate::explore::PlayHistory>,
}
#[test]
fn claude_prompt_too_long_is_an_input_limit_not_a_refusal_or_billing_error() {
    let message = "prompt is too long: 1000001 tokens > 1000000 maximum";
    assert!(input_context_exceeded(
        Provider::Claude,
        400,
        "invalid_request_error",
        message
    ));
    assert!(!input_context_exceeded(
        Provider::OpenAi,
        400,
        "invalid_request_error",
        message
    ));
    assert!(!input_context_exceeded(
        Provider::Claude,
        429,
        "rate_limit_error",
        message
    ));
    assert!(!input_context_exceeded(
        Provider::Claude,
        400,
        "invalid_request_error",
        "max_tokens is too long"
    ));
    let (api, path, exp, brief) = fixture(Provider::Claude);
    exchange(&api, &path, Provider::Claude, &exp, &brief, |_| {}).unwrap();
    *api.fail.borrow_mut() = Some(Failure {
        status: 400,
        code: "context_length_exceeded".into(),
        text: String::new(),
    });
    exchange(&api, &path, Provider::Claude, &exp, &brief, |_| {}).unwrap();
    let turns = api.calls("answer");
    assert_eq!(turns.len(), 3);
    assert_eq!(turns[1]["thread"]["type"], "continue");
    assert_eq!(turns[2]["thread"]["type"], "create");
    assert_eq!(api.calls("upload").len(), 1);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
#[test]
fn legacy_session_reconfirms_titles_and_play_status_once_without_reuploading() {
    for p in [Provider::Claude, Provider::OpenAi] {
        let (api, path, mut exp, brief) = fixture(p);
        let legacy = json!({"digest":exp.digest,"file":"file-test","conversation":"thread_test","attached":true,"tokens":100,"history_digest":"old"});
        let bytes = serde_json::to_vec(&legacy).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(!authorize(&path, &exp.digest, false).unwrap());
        assert_eq!(
            fs::read(&path).unwrap(),
            bytes,
            "Back must not approve a session"
        );
        assert!(authorize(&path, &exp.digest, true).unwrap());
        exchange(&api, &path, p, &exp, &brief, |_| {}).unwrap();
        assert!(api.calls("upload").is_empty() && api.calls("create").is_empty());
        assert!(api.calls("answer")[0]
            .to_string()
            .contains("Current play history"));
        exp.history_digest = "updated".into();
        assert!(authorize(&path, &exp.digest, false).unwrap());
        assert!(!authorize(&path, "different-catalogue", false).unwrap());
        let other_key = super::path(path.parent().unwrap(), p, "second-example-key");
        assert!(!authorize(&other_key, &exp.digest, false).unwrap() && !other_key.exists());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
impl Probe {
    fn new(p: Provider) -> Self {
        Self {
            p,
            seen: Default::default(),
            fail: Default::default(),
            file_missing: Default::default(),
            file_info: Default::default(),
            stop_reason: Default::default(),
            count: std::cell::Cell::new(100),
            bad_title: Default::default(),
            answer_history: Default::default(),
        }
    }
    fn calls(&self, verb: &str) -> Vec<Value> {
        self.seen
            .borrow()
            .iter()
            .filter(|(s, _)| s == verb)
            .map(|(_, v)| v.clone())
            .collect()
    }
}
impl Api for Probe {
    fn call(&self, op: GuideRequest<'_>) -> Remote<Value> {
        let (tag, data) = match op {
            GuideRequest::Upload(v) => ("upload", json!(v)),
            GuideRequest::File(f, false) => ("file", json!(f)),
            GuideRequest::File(f, true) => ("delete-file", json!(f)),
            GuideRequest::Conversation(c, true) => ("delete-chat", json!(c)),
            GuideRequest::Conversation(c, false) => ("chat", json!(c)),
            GuideRequest::Create => ("create", Value::Null),
            GuideRequest::Count(b) => ("count", serde_json::from_str(b).unwrap()),
            GuideRequest::Answer(b) => ("answer", serde_json::from_str(b).unwrap()),
        };
        self.seen.borrow_mut().push((tag.into(), data));
        Ok(match tag {
            "upload" => json!({"id":"file-test"}),
            "create" => json!({"id":"conv_test"}),
            "count" => json!({"input_tokens":self.count.get()}),
            "file" if *self.file_missing.borrow() => {
                return Err(Failure {
                    status: 404,
                    code: String::new(),
                    text: "not found".into(),
                })
            }
            "file" => self.file_info.borrow().clone(),
            "answer" => {
                if let Some(e) = self.fail.borrow_mut().take() {
                    return Err(e);
                }
                let mut games:Vec<_>=(0..16).map(|i|json!({"system":"Arcade","title":format!("Game {i}"),"note":"A reason"})).collect();
                if self.bad_title.replace(false) {
                    games[0]["title"] = json!("Not in the catalogue");
                    games.push(json!({"system":"Arcade","title":"Not in the catalogue","note":"Second mention"}));
                    games.push(
                        json!({"system":"[Arcade]","title":"game 2","note":"Second mention"}),
                    );
                }
                let text =
                    json!({"heading":"Picks","intro":"Installed picks","play_history":self.answer_history.get(),"games":games}).to_string();
                match self.p {
                    Provider::OpenAi => {
                        json!({"id":"resp_test","status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":text}]}]})
                    }
                    Provider::Claude => {
                        json!({"id":format!("msg_{}",self.calls("answer").len()),"stop_reason":self.stop_reason.take().unwrap_or("end_turn"),"content":[{"type":"text","text":text}]})
                    }
                }
            }
            _ => json!({}),
        })
    }
}
fn fixture(p: Provider) -> (Probe, PathBuf, Export, Brief) {
    let dir = std::env::temp_dir().join(format!(
        "degauss-ai-session-{}",
        crate::web::random_token().unwrap()
    ));
    fs::create_dir(&dir).unwrap();
    let cat = Export::new(BTreeMap::from([(
        "Arcade".into(),
        (0..16).map(|i| (format!("Game {i}"), vec![i])).collect(),
    )]))
    .unwrap();
    let brief = Brief {
        asked: super::super::Asked {
            id: "local".into(),
            question: "Sixteen games?".into(),
            whole: true,
        },
        again: false,
        previous: vec![],
    };
    (Probe::new(p), path(&dir, p, "example-key"), cat, brief)
}
#[test]
fn natural_history_scope_checks_exact_ids_and_only_resends_changed_marks() {
    use crate::explore::PlayHistory;
    for p in [Provider::OpenAi, Provider::Claude] {
        let (api, path, mut exp, mut brief) = fixture(p);
        let mark = |e: &mut Export, idx: usize| {
            e.played.insert(idx);
            let mut names: Vec<_> = e.played.iter().map(|id| format!("Game {id}")).collect();
            names.sort();
            e.history_text = json!({"played":{"Arcade":names}}).to_string();
            e.history_digest = super::super::hex(&Sha256::digest(e.history_text.as_bytes()));
        };
        mark(&mut exp, 3);
        brief.asked.question = "Suggest games I have never played".into();
        api.answer_history.set(PlayHistory::Unplayed);
        let unplayed = exchange(&api, &path, p, &exp, &brief, |_| {}).unwrap();
        assert_eq!(unplayed.games.len(), 15);
        assert!(unplayed.intro.contains("matching your play history"));
        assert!(!unplayed.games.iter().any(|g| g.title == "Game 3"));
        let first = api.calls("answer");
        assert_eq!(latest_question(&first[0], p), brief.asked.question);
        assert!(first[0].to_string().contains("Current play history."));
        brief.asked.question = "Which games use a paddle?".into();
        api.answer_history.set(PlayHistory::All);
        assert_eq!(
            exchange(&api, &path, p, &exp, &brief, |_| {})
                .unwrap()
                .games
                .len(),
            16
        );
        assert!(!api.calls("answer")[1]
            .to_string()
            .contains("Current play history."));
        mark(&mut exp, 4);
        brief.asked.question = "Which of these have I played?".into();
        api.answer_history.set(PlayHistory::Played);
        let played = exchange(&api, &path, p, &exp, &brief, |_| {}).unwrap();
        assert_eq!(
            played
                .games
                .iter()
                .map(|g| g.title.as_str())
                .collect::<Vec<_>>(),
            ["Game 3", "Game 4"]
        );
        assert!(api.calls("answer")[2]
            .to_string()
            .contains("Current play history."));
        assert_eq!(api.calls("upload").len(), 1);
        assert_eq!(api.calls("answer").len(), 3);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
fn latest_question(body: &Value, p: Provider) -> &str {
    let msgs = if p == Provider::OpenAi {
        &body["input"]
    } else {
        &body["messages"]
    };
    msgs.as_array().unwrap().last().unwrap()["content"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["text"]
        .as_str()
        .unwrap()
}
#[test]
fn regular_clicks_are_identical_again_is_explicit_and_both_share_a_single_file() {
    for p in [Provider::OpenAi, Provider::Claude] {
        let (api, path, exp, mut b) = fixture(p);
        for again in [false, false, true] {
            b.again = again;
            let g = exchange(&api, &path, p, &exp, &b, |_| {}).unwrap();
            assert_eq!(g.games.len(), 16, "no ten-pick cap");
        }
        let turns = api.calls("answer");
        let instruction = turns[0][if p == Provider::OpenAi {
            "instructions"
        } else {
            "system"
        }]
        .as_str()
        .unwrap();
        assert!(
            instruction.contains("own knowledge of games")
                && instruction.contains("do not need genre tags")
        );
        assert_eq!(api.calls("upload"), [json!(exp.text)]);
        assert_eq!(api.calls("count").len(), 1);
        assert_eq!(latest_question(&turns[0], p), b.asked.question);
        assert_eq!(latest_question(&turns[1], p), b.asked.question);
        assert_eq!(latest_question(&turns[2], p), b.wire_question());
        assert!(turns[0].to_string().contains("file-test"));
        assert!(!turns[1].to_string().contains("file-test"));
        assert!(!turns[2].to_string().contains("previously_recommended"));
        if p == Provider::OpenAi {
            assert_eq!(api.calls("create").len(), 1);
            assert_eq!(turns[0]["conversation"], turns[2]["conversation"]);
            assert!(turns[0].get("max_output_tokens").is_none());
        } else {
            assert_eq!(turns[0]["thread"]["type"], "create");
            assert_eq!(turns[1]["thread"]["previous_message_id"], "msg_1");
            assert_eq!(turns[2]["thread"]["previous_message_id"], "msg_2");
            assert!(turns[1].get("system").is_none());
            assert!(api.calls("count")[0].to_string().contains("Game 15"));
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
#[test]
fn expired_claude_thread_restores_the_file_and_previous_picks_without_changing_normal_question() {
    let p = Provider::Claude;
    let (api, path, exp, b) = fixture(p);
    exchange(&api, &path, p, &exp, &b, |_| {}).unwrap();
    *api.fail.borrow_mut() = Some(Failure {
        status: 404,
        code: "thread_not_found".into(),
        text: "expired".into(),
    });
    exchange(&api, &path, p, &exp, &b, |_| {}).unwrap();
    let a = api.calls("answer");
    assert_eq!(a.len(), 3);
    assert_eq!(api.calls("upload").len(), 1);
    assert_eq!(api.calls("count").len(), 1);
    assert_eq!(a[2]["thread"]["type"], "create");
    assert_eq!(a[2]["messages"][1]["role"], "assistant");
    assert!(a[2]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("Game 15"));
    assert!(a[2].to_string().contains("file-test"));
    assert_eq!(latest_question(&a[2], p), b.asked.question);
    assert!(!a[2].to_string().contains(super::super::AGAIN));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn asking_again_on_a_new_provider_replays_only_still_approved_canonical_titles() {
    for p in [Provider::OpenAi, Provider::Claude] {
        let (api, path, exp, mut brief) = fixture(p);
        brief.again = true;
        brief.previous = vec![
            ("[arcade]".into(), "game 2".into()),
            ("Arcade".into(), "Removed former pick".into()),
        ];
        exchange(&api, &path, p, &exp, &brief, |_| {}).unwrap();
        for op in ["count", "answer"] {
            let b = &api.calls(op)[0];
            let messages = if p == Provider::OpenAi {
                &b["input"]
            } else {
                &b["messages"]
            };
            let replay: Value =
                serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
            assert_eq!(
                replay,
                json!({"previously_recommended":[["Arcade","Game 2"]]})
            );
            assert!(!b.to_string().contains("Removed former pick"));
        }
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
#[test]
fn genuinely_missing_file_is_reuploaded_but_quota_failure_does_not_retry_or_sample() {
    let p = Provider::OpenAi;
    let (api, path, exp, b) = fixture(p);
    exchange(&api, &path, p, &exp, &b, |_| {}).unwrap();
    *api.fail.borrow_mut() = Some(Failure {
        status: 400,
        code: "file_not_found".into(),
        text: "missing file".into(),
    });
    *api.file_missing.borrow_mut() = true;
    exchange(&api, &path, p, &exp, &b, |_| {}).unwrap();
    assert_eq!(api.calls("upload").len(), 2);
    *api.fail.borrow_mut() = Some(Failure {
        status: 429,
        code: "token_rate_limit".into(),
        text: "account limit".into(),
    });
    assert_eq!(
        exchange(&api, &path, p, &exp, &b, |_| {}).unwrap_err().text,
        "account limit"
    );
    assert_eq!(api.calls("answer").len(), 4);
    assert_eq!(api.calls("upload").len(), 2);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
#[test]
fn both_providers_keep_verified_picks_without_retrying_or_replaying_unmatched_names() {
    for p in [Provider::OpenAi, Provider::Claude] {
        let (api, path, export, brief) = fixture(p);
        api.bad_title.set(true);
        let answer = exchange(&api, &path, p, &export, &brief, |_| {}).unwrap();
        assert_eq!(api.calls("answer").len(), 1, "no second paid request");
        assert_eq!(answer.games.len(), 15);
        assert_eq!(answer.games[1].title, "Game 2");
        assert_eq!(answer.games[1].note, "A reason");
        assert_eq!(answer.unmatched.len(), 1);
        assert_eq!(
            (
                &answer.unmatched[0].system[..],
                &answer.unmatched[0].title[..]
            ),
            ("Arcade", "Not in the catalogue")
        );
        let history = load(&path).unwrap().last.unwrap().picks;
        assert_eq!(history.len(), 15);
        assert!(history.iter().all(|p| p.1 != "Not in the catalogue"));
        exchange(&api, &path, p, &export, &brief, |_| {}).unwrap();
        let a = api.calls("answer");
        assert_eq!(api.calls("upload").len(), 1);
        assert!(!a[1].to_string().contains("file-test"));
        if p == Provider::Claude {
            assert_eq!(a[1]["thread"]["previous_message_id"], "msg_1");
        }
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
#[test]
fn context_exhaustion_does_not_repeat_a_paid_turn_or_constrain_the_next_answer() {
    let p = Provider::Claude;
    let (api, path, exp, brief) = fixture(p);
    exchange(&api, &path, p, &exp, &brief, |_| {}).unwrap();
    let mut state = load(&path).unwrap();
    state.tokens = Some(999_999);
    save(&path, &state).unwrap();
    api.stop_reason.set(Some("model_context_window_exceeded"));
    assert!(exchange(&api, &path, p, &exp, &brief, |_| {})
        .unwrap_err()
        .text
        .contains("context limit"));
    assert_eq!(api.calls("answer").len(), 2);
    assert!(!load(&path).unwrap().attached);
    assert!(load(&path).unwrap().last.is_some());
    exchange(&api, &path, p, &exp, &brief, |_| {}).unwrap();
    let turns = api.calls("answer");
    assert_eq!(turns[2]["thread"]["type"], "create");
    assert_eq!(turns[2]["max_tokens"], 128000);
    assert_eq!(latest_question(&turns[2], p), brief.asked.question);
    assert_eq!(api.calls("upload").len(), 1);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
#[test]
fn file_metadata_is_not_proof_that_expired_content_is_still_usable() {
    let p = Provider::Claude;
    let (api, path, exp, brief) = fixture(p);
    exchange(&api, &path, p, &exp, &brief, |_| {}).unwrap();
    for (expiry, expected) in [
        (json!("2000-01-01T01:00:00+01:00"), false),
        (json!(946684800), false),
        (json!("2100-01-01T00:00:00Z"), true),
        (Value::Null, true),
    ] {
        *api.file_info.borrow_mut() = json!({"expires_at":expiry});
        assert_eq!(file_exists(&api, "file-test").unwrap(), expected);
    }
    *api.file_info.borrow_mut() = json!({"expires_at":"not a timestamp"});
    assert!(file_exists(&api, "file-test").is_err());
    *api.file_info.borrow_mut() = json!({"expires_at":"2000-01-01T00:00:00Z"});
    *api.fail.borrow_mut() = Some(Failure {
        status: 400,
        code: "file_not_found".into(),
        text: "expired file".into(),
    });
    exchange(&api, &path, p, &exp, &brief, |_| {}).unwrap();
    assert_eq!(api.calls("upload").len(), 2);
    assert_eq!(api.calls("count").len(), 1);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
#[test]
fn a_shorter_question_can_fit_without_uploading_the_catalogue_again() {
    for p in [Provider::OpenAi, Provider::Claude] {
        let (api, path, exp, mut b) = fixture(p);
        api.count.set(context_limit(p) + 5);
        assert!(exchange(&api, &path, p, &exp, &b, |_| {})
            .unwrap_err()
            .text
            .contains("do not fit"));
        assert!(api.calls("answer").is_empty());
        assert!(load(&path).unwrap().tokens.is_none());
        b.asked.question = "Picks?".into();
        api.count.set(context_limit(p) - 500);
        exchange(&api, &path, p, &exp, &b, |_| {}).unwrap();
        assert_eq!(api.calls("upload").len(), 1);
        assert_eq!(api.calls("count").len(), 2);
        assert_eq!(latest_question(&api.calls("answer")[0], p), "Picks?");
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
#[test]
fn claude_does_not_continue_a_refused_turn_or_silently_retry_without_a_thread() {
    let p = Provider::Claude;
    let (api, path, exp, mut b) = fixture(p);
    exchange(&api, &path, p, &exp, &b, |_| {}).unwrap();
    b.asked.question = "Declined question".into();
    api.stop_reason.set(Some("refusal"));
    assert!(exchange(&api, &path, p, &exp, &b, |_| {})
        .unwrap_err()
        .text
        .contains("declined"));
    assert_eq!(api.calls("answer").len(), 2);
    b.asked.question = "New question".into();
    *api.fail.borrow_mut() = Some(Failure {
        status: 400,
        code: "thread_unsupported_request".into(),
        text: "provider-held conversations unavailable".into(),
    });
    assert!(exchange(&api, &path, p, &exp, &b, |_| {})
        .unwrap_err()
        .text
        .contains("unavailable"));
    let calls = api.calls("answer");
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[2]["thread"]["type"], "create");
    assert!(!calls[2].to_string().contains("Declined question"));
    assert_eq!(latest_question(&calls[2], p), "New question");
    assert!(api.calls("file").is_empty());
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
#[test]
fn only_a_changed_platform_and_title_catalogue_replaces_the_file_and_discussion() {
    for p in [Provider::OpenAi, Provider::Claude] {
        let (api, path, first, brief) = fixture(p);
        exchange(&api, &path, p, &first, &brief, |_| {}).unwrap();
        let mut platforms = first.platforms;
        platforms
            .get_mut("Arcade")
            .unwrap()
            .insert("New installed game".into(), vec![16]);
        let next = Export::new(platforms).unwrap();
        for _ in 0..2 {
            exchange(&api, &path, p, &next, &brief, |_| {}).unwrap();
        }
        assert_eq!(api.calls("upload").len(), 2);
        assert_eq!(api.calls("delete-file").len(), 1);
        assert_eq!(
            api.calls("delete-chat").len(),
            usize::from(p == Provider::OpenAi)
        );
        assert!(!api.calls("answer")[1]
            .to_string()
            .contains("previously_recommended"));
        assert_eq!(load(&path).unwrap().digest, next.digest);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
#[test]
fn matching_is_local_and_does_not_require_any_minimum_or_maximum_number_of_games() {
    let (_, path, exp, _) = fixture(Provider::OpenAi);
    let mut g = Guide {
        play_history: crate::explore::PlayHistory::All,
        heading: "No matches".into(),
        intro: "No titles matched.".into(),
        games: vec![],
        unmatched: vec![],
    };
    assert!(g.validate(&exp).is_ok());
    let pick = super::super::Pick {
        system: "NES".into(),
        title: "Game 1".into(),
        note: "reason".into(),
    };
    g.games.push(pick.clone());
    g.validate(&exp).unwrap();
    assert!(
        g.games.is_empty(),
        "never select the same title on a different platform"
    );
    assert_eq!(g.unmatched[0].system, "NES");
    g.games.push(super::super::Pick {
        system: "Arcade".into(),
        ..pick
    });
    assert!(g.validate(&exp).is_ok());
    g.games.push(g.games[0].clone());
    g.games[1].note.clear();
    g.validate(&exp).unwrap();
    assert_eq!(g.games.len(), 1);
    assert_eq!(
        (&g.games[0].title[..], &g.games[0].note[..]),
        ("Game 1", "reason")
    );
    g.games[0].note.clear();
    assert!(
        g.validate(&exp).is_err(),
        "a genuinely malformed unique pick is still reported"
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn a_platform_heading_and_unambiguous_capitalization_keep_the_real_launch_spelling() {
    let export = Export::new(BTreeMap::from([(
        "Arcade".into(),
        BTreeMap::from([
            ("Eye Of The Moon".into(), vec![0]),
            ("Vs. Orbit".into(), vec![1]),
            ("[Prototype]".into(), vec![2]),
            ("Rally".into(), vec![3]),
            ("RALLY".into(), vec![4]),
        ]),
    )]))
    .unwrap();
    let mut g = Guide {
        play_history: crate::explore::PlayHistory::All,
        heading: "Picks".into(),
        intro: "Try these.".into(),
        unmatched: vec![],
        games: vec![super::super::Pick {
            system: "[Arcade]".into(),
            title: "Eye of the Moon".into(),
            note: "Reason.".into(),
        }],
    };
    g.validate(&export).unwrap();
    assert_eq!(
        (&g.games[0].system[..], &g.games[0].title[..]),
        ("Arcade", "Eye Of The Moon")
    );
    assert_eq!(
        export.lookup(&g.games[0].system, &g.games[0].title),
        Some(0)
    );
    assert_eq!(
        export.matched_pick("arcade", "[Prototype]"),
        Some(("Arcade", "[Prototype]", 2))
    );
    assert_eq!(
        export.matched_pick("Arcade", "Rally"),
        Some(("Arcade", "Rally", 3))
    );
    assert!(export.matched_pick("Arcade", "rally").is_none()); // Two real case variants.
    assert!(export.matched_pick("Arcade", "Orbit").is_none()); // Not the title Vs. Orbit.
    assert!(export.matched_pick("Arcade", "Prototype").is_none()); // Title brackets are literal.
    assert!(export.matched_pick("NES", "Eye Of The Moon").is_none()); // Never switch platforms.
}
