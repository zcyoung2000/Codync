use super::*;
use serde_json::json;

fn fixture() -> (Snapshot, Context, Artifact) {
    let mut snapshot = Snapshot::default();
    snapshot.online = true;
    snapshot.selected_bot = Some("bot-a".into());
    snapshot.history_request_generation = 7;
    snapshot.bots.push(codync_nshm::BotSummary {
        id: "bot-a".into(),
        name: "A".into(),
        backend: "chat".into(),
        status: "idle".into(),
        activity: String::new(),
        unread: 0,
        config: json!({}),
    });
    let context = Context::from_snapshot(&snapshot).expect("context");
    let artifact = Artifact {
        bot: "bot-a".into(),
        id: "6c90b8b1-9587-4cc5-8a08-aad502e03568".into(),
        title: "Before".into(),
        size: 1,
        sha256: "a".repeat(64),
        created: 1,
        updated: 2,
        revision: 3,
        entry: Some("entry-a".into()),
    };
    (snapshot, context, artifact)
}

#[test]
fn list_from_an_earlier_panel_epoch_cannot_repopulate_new_panel() {
    let (snapshot, context, artifact) = fixture();
    let request = Request {
        context: context.clone(),
        epoch: 1,
        sequence: 1,
        operation: Operation::List,
    };
    let mut state = State {
        context: Some(context),
        epoch: 2,
        sequence: 1,
        ..State::default()
    };
    state.apply_response(
        &snapshot,
        &request,
        Response {
            request: request.clone(),
            result: Ok(Answer::List(vec![Item {
                at: 2,
                content: Content::Artifact(artifact),
            }])),
        },
    );
    assert!(state.items.is_empty());
    assert!(!state.loaded);
}

#[test]
fn list_cannot_land_after_switching_to_another_bot() {
    let (mut snapshot, context, _) = fixture();
    let request = Request {
        context: context.clone(),
        epoch: 1,
        sequence: 1,
        operation: Operation::List,
    };
    let mut state = State {
        context: Some(context),
        epoch: 1,
        sequence: 1,
        ..State::default()
    };
    snapshot.selected_bot = Some("bot-b".into());
    state.apply_response(
        &snapshot,
        &request,
        Response {
            request: request.clone(),
            result: Ok(Answer::List(Vec::new())),
        },
    );
    assert!(!state.loaded);
}

#[test]
fn read_for_a_previous_artifact_cannot_replace_the_selected_artifact() {
    let (snapshot, context, artifact) = fixture();
    let mut selected = artifact.clone();
    selected.id = "9536c9f9-b9e4-4fd3-a278-e4767c92bf2c".into();
    let request = Request {
        context: context.clone(),
        epoch: 1,
        sequence: 2,
        operation: Operation::Read(artifact.clone()),
    };
    let mut state = State {
        context: Some(context),
        epoch: 1,
        sequence: 2,
        selected: Some(selected.clone()),
        items: vec![Item {
            at: 2,
            content: Content::Artifact(artifact.clone()),
        }],
        ..State::default()
    };
    state.apply_response(
        &snapshot,
        &request,
        Response {
            request: request.clone(),
            result: Ok(Answer::Read(Document {
                artifact,
                bytes: Arc::new(vec![b'x']),
            })),
        },
    );
    assert!(state.document.is_none());
    assert_eq!(state.selected, Some(selected));
}

#[test]
fn uncertain_rename_keeps_draft_and_requires_a_fresh_list() {
    let (snapshot, context, artifact) = fixture();
    let request = Request {
        context: context.clone(),
        epoch: 1,
        sequence: 3,
        operation: Operation::Rename {
            artifact: artifact.clone(),
            title: "After".into(),
        },
    };
    let mut state = State {
        context: Some(context.clone()),
        epoch: 1,
        sequence: 3,
        loaded: true,
        selected: Some(artifact.clone()),
        items: vec![Item {
            at: artifact.updated,
            content: Content::Artifact(artifact),
        }],
        title: "After".into(),
        ..State::default()
    };
    state.apply_response(
        &snapshot,
        &request,
        Response {
            request: request.clone(),
            result: Err(library_io::Failure {
                message: "Unconfirmed".into(),
                mutation_uncertain: true,
            }),
        },
    );
    assert!(state.mutation_uncertain);
    assert_eq!(state.title, "After");
    let reread = Request {
        context,
        epoch: 1,
        sequence: 4,
        operation: Operation::List,
    };
    state.sequence = 4;
    state.apply_response(
        &snapshot,
        &reread,
        Response {
            request: reread.clone(),
            result: Ok(Answer::List(Vec::new())),
        },
    );
    assert!(!state.mutation_uncertain);
    assert!(state.loaded);
    assert_eq!(state.title, "After");
}

fn opened(context: Context, artifact: &Artifact) -> State {
    State {
        context: Some(context),
        epoch: 1,
        sequence: 2,
        loaded: true,
        selected: Some(artifact.clone()),
        title: artifact.title.clone(),
        title_base: artifact.title.clone(),
        items: vec![Item {
            at: artifact.updated,
            content: Content::Artifact(artifact.clone()),
        }],
        versions: BTreeMap::from([(artifact.id.clone(), artifact.clone())]),
        ..State::default()
    }
}

fn artifact_metadata(artifact: &Artifact) -> serde_json::Value {
    json!({"id": artifact.id, "botId": artifact.bot, "title": artifact.title, "size": artifact.size,
        "sha256": artifact.sha256, "createdAt": artifact.created, "updatedAt": artifact.updated,
        "entryId": artifact.entry, "rev": artifact.revision})
}

#[test]
fn rename_result_after_an_event_keeps_draft_and_refreshes_instead_of_disappearing() {
    let (snapshot, context, artifact) = fixture();
    let mut newer = artifact.clone();
    newer.revision += 2;
    newer.title = "Remote title".into();
    let request = Request {
        context: context.clone(),
        epoch: 1,
        sequence: 2,
        operation: Operation::Rename {
            artifact: artifact.clone(),
            title: "My draft".into(),
        },
    };
    for confirmed in [false, true] {
        let mut state = opened(context.clone(), &artifact);
        state.title = "My draft".into();
        state.observe(newer.clone()).expect("newer event");
        let mut renamed = artifact.clone();
        renamed.title = "My draft".into();
        renamed.revision += 1;
        let result = if confirmed {
            Ok(Answer::Renamed(renamed))
        } else {
            Err(library_io::Failure {
                message: "Unconfirmed".into(),
                mutation_uncertain: true,
            })
        };
        state.apply_response(
            &snapshot,
            &request,
            Response {
                request: request.clone(),
                result,
            },
        );
        assert!(state.mutation_uncertain);
        assert!(state.needs_list);
        assert!(!state.loaded);
        assert_eq!(state.title, "My draft");
        assert!(state.title_conflict);
        assert_eq!(state.selected.as_ref(), Some(&newer));
        state.needs_list = false;
        state
            .accept_list(
                &snapshot,
                vec![Item {
                    at: newer.updated,
                    content: Content::Artifact(newer.clone()),
                }],
            )
            .expect("fresh list confirms current value");
        assert!(!state.mutation_uncertain);
        assert_eq!(state.title, "My draft");
    }
}

#[test]
fn image_decode_uses_its_own_request_generation_and_rejects_replaced_previews() {
    let (_, context, artifact) = fixture();
    let mut state = opened(context.clone(), &artifact);
    let target = ImageTarget {
        bot: context.bot.clone(),
        entry: "user-entry".into(),
        upload: "3a575cc7-479b-46e4-9b23-a7cd5f4c745e".into(),
        name: "a.png".into(),
        size: 1,
    };
    state.image_target = Some(target.clone());
    state.image = Some(Preview {
        target: target.clone(),
        source: ImageSrc::from("data:image/png;base64,AA==".to_owned()),
        width: 1,
        height: 1,
    });
    state.image_sequence = Some(2);
    state.sequence = 3;
    state.image_decoded(&context, &target, 1, 2, Some((1.0, 1.0)));
    assert!(state.image_loaded);
    state.image_loaded = false;
    state.image_sequence = Some(4);
    state.image_decoded(&context, &target, 1, 2, None);
    state.image_decoded(&context, &target, 0, 4, None);
    assert!(state.image.is_some());
    assert!(!state.image_loaded);
    assert!(state.error.is_none());
    state.image_decoded(&context, &target, 1, 4, None);
    assert!(state.image.is_none());
    assert!(state.image_sequence.is_none());
    assert!(state.error.is_some());
}

#[test]
fn quiet_update_invalidates_old_content_without_erasing_title_draft_or_accepting_late_read() {
    let (snapshot, context, artifact) = fixture();
    let mut state = opened(context.clone(), &artifact);
    state.title = "My unsaved name".into();
    state.document = Some(Document {
        artifact: artifact.clone(),
        bytes: Arc::new(vec![b'x']),
    });
    state.consume(
        &json!({"session": "cb6b8173-d3ca-4807-ab47-81334fe9c47f", "through": 0, "records": []}),
    );
    state.needs_list = false;
    state.loaded = true;
    let mut newer = artifact.clone();
    newer.revision += 1;
    newer.updated += 1;
    newer.title = "Renamed remotely".into();
    newer.sha256 = "b".repeat(64);
    state.consume(&json!({"session": "cb6b8173-d3ca-4807-ab47-81334fe9c47f", "through": 1, "records": [
        {"sequence": 1, "kind": "artifact", "botId": "bot-a", "artifact": artifact_metadata(&newer)}
    ]}));
    assert_eq!(state.selected.as_ref(), Some(&newer));
    assert_eq!(state.title, "My unsaved name");
    assert!(state.title_conflict);
    assert!(state.document.is_none());
    assert!(state.needs_read);
    let old = Request {
        context,
        epoch: 1,
        sequence: 2,
        operation: Operation::Read(artifact.clone()),
    };
    state.apply_response(
        &snapshot,
        &old,
        Response {
            request: old.clone(),
            result: Ok(Answer::Read(Document {
                artifact,
                bytes: Arc::new(vec![b'x']),
            })),
        },
    );
    assert!(state.document.is_none());
    assert_eq!(state.selected, Some(newer));
    assert!(state.error.is_none());
}

#[test]
fn new_artifact_event_survives_an_older_list_and_newer_list_rejects_old_event() {
    let (snapshot, context, artifact) = fixture();
    let mut state = opened(context, &artifact);
    let mut newer = artifact.clone();
    newer.revision += 1;
    newer.updated += 1;
    state.observe(newer.clone()).expect("event");
    state
        .accept_list(
            &snapshot,
            vec![Item {
                at: artifact.updated,
                content: Content::Artifact(artifact.clone()),
            }],
        )
        .expect("merge");
    assert_eq!(state.selected.as_ref(), Some(&newer));
    let mut latest = newer.clone();
    latest.revision += 1;
    latest.updated += 1;
    state
        .accept_list(
            &snapshot,
            vec![Item {
                at: latest.updated,
                content: Content::Artifact(latest.clone()),
            }],
        )
        .expect("new list");
    state.observe(newer).expect("old event ignored");
    assert_eq!(state.selected, Some(latest));
}

#[test]
fn file_invalidation_coalesces_and_list_started_before_invalidation_cannot_be_current() {
    let (snapshot, context, artifact) = fixture();
    let mut state = opened(context.clone(), &artifact);
    state.title = "Unsaved".into();
    state.invalidate();
    state.invalidate();
    assert!(state.needs_list);
    let request = Request {
        context,
        epoch: 1,
        sequence: 2,
        operation: Operation::List,
    };
    state.apply_response(
        &snapshot,
        &request,
        Response {
            request: request.clone(),
            result: Ok(Answer::List(Vec::new())),
        },
    );
    assert!(!state.loaded);
    assert!(state.needs_list);
    assert_eq!(state.title, "Unsaved");
    assert_eq!(state.selected, Some(artifact));
}

#[test]
fn stale_target_failure_and_late_upload_answer_cannot_touch_a_new_target() {
    let (snapshot, context, artifact) = fixture();
    let mut state = opened(context.clone(), &artifact);
    let target = ImageTarget {
        bot: context.bot.clone(),
        entry: "user-entry".into(),
        upload: "3a575cc7-479b-46e4-9b23-a7cd5f4c745e".into(),
        name: "a.png".into(),
        size: 10,
    };
    state.image_target = Some(ImageTarget {
        entry: "new-entry".into(),
        ..target.clone()
    });
    let old = Request {
        context,
        epoch: 1,
        sequence: 2,
        operation: Operation::Image(target),
    };
    state.apply_response(
        &snapshot,
        &old,
        Response {
            request: old.clone(),
            result: Err(library_io::Failure {
                message: "Old image failed".into(),
                mutation_uncertain: false,
            }),
        },
    );
    assert!(state.error.is_none());
    assert!(state.image.is_none());
    assert_eq!(
        state
            .image_target
            .as_ref()
            .map(|target| target.entry.as_str()),
        Some("new-entry")
    );
}

#[test]
fn viewer_does_not_keep_itself_alive_in_a_different_bot_or_outside_chat() {
    let (mut snapshot, context, artifact) = fixture();
    let mut state = opened(context, &artifact);
    state.viewer = true;
    assert!(state.desired_context(&snapshot, false, true).is_some());
    assert!(state.desired_context(&snapshot, false, false).is_none());
    snapshot.history_request_generation += 1;
    assert!(state.desired_context(&snapshot, false, true).is_none());
    state.synchronize(&snapshot, false, true);
    assert!(!state.viewer);
    assert!(state.selected.is_none());
}

#[test]
fn chat_card_opens_without_details_and_resolves_latest_metadata_instead_of_fabricating_it() {
    let (mut snapshot, context, artifact) = fixture();
    let message = Message {
        id: "old-card-entry".into(),
        bot_id: context.bot.clone(),
        seq: 1,
        kind: "agent".into(),
        text: "Artifact: Before".into(),
        status: String::new(),
        data: json!({"final": true, "artifact": {"id": artifact.id, "title": "Before", "updatedAt": 2}}),
    };
    snapshot.messages.push(message.clone());
    let card = Card::from_message(&message, &context).expect("card");
    let mut state = State::default();
    state
        .open_card(&snapshot, card.clone())
        .expect("independent open intent");
    assert!(state.viewer);
    assert!(state.needs_list);
    assert!(state.selected.is_none());
    assert!(state.desired_context(&snapshot, false, true).is_some());
    let mut newest = artifact;
    newest.entry = Some("newest-card-entry".into());
    newest.updated = 3;
    newest.revision += 1;
    newest.title = "Newest".into();
    state.needs_list = false;
    state
        .accept_list(
            &snapshot,
            vec![Item {
                at: newest.updated,
                content: Content::Artifact(newest.clone()),
            }],
        )
        .expect("latest metadata");
    assert_eq!(state.selected.as_ref(), Some(&newest));
    assert_eq!(state.title, "Newest");
    assert!(state.needs_read);
    let old_state = state.clone();
    snapshot.messages.clear();
    assert!(state.open_card(&snapshot, card).is_err());
    assert!(state == old_state);
}
