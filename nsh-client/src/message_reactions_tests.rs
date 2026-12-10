use super::*;
use codync_nshm::{
    BotSummary,
    reaction_actions::{Completion, Request, Slot},
};
use serde_json::json;

fn snapshot() -> Snapshot {
    Snapshot {
        online: true,
        selected_bot: Some("a".into()),
        bots: ["a", "b"]
            .map(|id| BotSummary {
                id: id.into(),
                name: "same name".into(),
                backend: "fixture".into(),
                status: "idle".into(),
                activity: String::new(),
                unread: 0,
                config: json!({}),
            })
            .into(),
        messages: vec![Message {
            id: "entry".into(),
            bot_id: "a".into(),
            seq: 12,
            kind: "agent".into(),
            text: "reply".into(),
            status: String::new(),
            data: json!({"final":true,"reactions":[]}),
        }],
        ..Snapshot::default()
    }
}

fn target() -> Target {
    Target {
        bot_id: "a".into(),
        entry_id: "entry".into(),
        seq: 12,
    }
}

fn submit(actions: &mut Actions, snapshot: &Snapshot, id: u64) -> Request {
    let mut request = None;
    actions
        .submit(
            snapshot,
            &target(),
            "👍",
            |target, operation, generation| {
                request = Some(Request {
                    id,
                    generation,
                    target,
                    operation,
                });
                Ok(id)
            },
        )
        .unwrap();
    request.unwrap()
}

fn observe(request: &Request, source: Source, revision: i64) -> Observation {
    Observation {
        target: request.target.clone(),
        revision,
        reactions: vec!["👍".into()],
        source,
    }
}

fn complete(
    actions: &mut Actions,
    snapshot: &mut Snapshot,
    request: &Request,
    outcome: ApiActionOutcome,
    observation: Option<Observation>,
) {
    snapshot.reaction_actions.results.insert(
        request.id,
        Slot {
            request: request.clone(),
            completion: Some(Completion {
                outcome,
                observation,
                detail: "fixture outcome".into(),
            }),
        },
    );
    assert!(actions.consume(snapshot).contains(&request.id));
    snapshot.reaction_actions.results.remove(&request.id);
}

#[test]
fn non_message_offline_deleted_or_invalid_identity_never_dispatches() {
    let mut cases = Vec::new();
    for kind in ["notice", "permission", "tool", "thought"] {
        let mut current = snapshot();
        current.messages[0].kind = kind.into();
        cases.push(current);
    }
    let mut current = snapshot();
    current.online = false;
    cases.push(current);
    let mut current = snapshot();
    current.messages[0].data["final"] = json!(false);
    cases.push(current);
    let mut current = snapshot();
    current.messages[0].data["removed"] = json!(true);
    cases.push(current);
    let mut current = snapshot();
    current.messages[0].id = "local-temporary".into();
    cases.push(current);
    let mut current = snapshot();
    current.messages.clear();
    cases.push(current);
    let mut current = snapshot();
    current.bots.retain(|bot| bot.id != "a");
    cases.push(current);
    for current in cases {
        let mut dispatched = 0;
        let result = Actions::default().submit(&current, &target(), "👍", |_, _, _| {
            dispatched += 1;
            Ok(1)
        });
        assert!(
            result.is_err(),
            "invalid row admitted: {:?}",
            current.messages
        );
        assert_eq!(dispatched, 0);
    }
}

#[test]
fn unselected_owner_is_captured_by_id_and_same_name_cannot_redirect() {
    let mut current = snapshot();
    current.selected_bot = Some("b".into());
    let request = submit(&mut Actions::default(), &current, 7);
    assert_eq!(request.target.bot_id, "a");
    let mut wrong = target();
    wrong.bot_id = "b".into();
    assert!(
        Actions::default()
            .submit(&current, &wrong, "👍", |_, _, _| panic!("wrong owner"))
            .is_err()
    );
}

#[test]
fn one_entry_blocks_other_emoji_while_pending() {
    let mut actions = Actions::default();
    let current = snapshot();
    submit(&mut actions, &current, 1);
    assert!(
        actions
            .submit(&current, &target(), "❤️", |_, _, _| panic!(
                "duplicate toggle"
            ))
            .is_err()
    );
}

#[test]
fn unknown_stays_locked_across_selection_edits_and_sse() {
    let mut actions = Actions::default();
    let mut current = snapshot();
    let request = submit(&mut actions, &current, 1);
    complete(
        &mut actions,
        &mut current,
        &request,
        ApiActionOutcome::Unknown,
        None,
    );
    current.selected_bot = Some("b".into());
    current.history_request_generation += 2;
    current.messages[0].text = "changed display".into();
    current
        .reaction_actions
        .observations
        .insert(target(), observe(&request, Source::LiveEvent, 8));
    assert!(actions.unknown(&target()));
    assert!(
        actions
            .submit(&current, &target(), "👍", |_, _, _| panic!(
                "unknown repeated"
            ))
            .is_err()
    );
    assert!(!actions.can_continue(&current, &target()));
}

#[test]
fn canonical_is_required_and_failure_preserves_payload_for_retry() {
    for outcome in [ApiActionOutcome::Rejected, ApiActionOutcome::NotSent] {
        let mut actions = Actions::default();
        let mut current = snapshot();
        let original = current.messages.clone();
        let request = submit(&mut actions, &current, 1);
        complete(&mut actions, &mut current, &request, outcome, None);
        assert_eq!(current.messages, original);
        assert!(actions.can_toggle(&current, &target()).is_ok());
    }
    let mut actions = Actions::default();
    let mut current = snapshot();
    let request = submit(&mut actions, &current, 1);
    complete(
        &mut actions,
        &mut current,
        &request,
        ApiActionOutcome::Succeeded,
        None,
    );
    assert!(actions.unknown(&target()));
}

#[test]
fn canonical_success_only_completes_exact_request_without_message_projection() {
    let mut actions = Actions::default();
    let mut current = snapshot();
    let before = current.messages.clone();
    let request = submit(&mut actions, &current, 1);
    let mut wrong = request.clone();
    wrong.id = 2;
    complete(
        &mut actions,
        &mut current,
        &wrong,
        ApiActionOutcome::Succeeded,
        Some(observe(&request, Source::CanonicalResponse, 8)),
    );
    assert!(actions.can_toggle(&current, &target()).is_err());
    complete(
        &mut actions,
        &mut current,
        &request,
        ApiActionOutcome::Succeeded,
        Some(observe(&request, Source::CanonicalResponse, 8)),
    );
    assert!(actions.can_toggle(&current, &target()).is_ok());
    assert_eq!(current.messages, before);
}

fn unknown() -> (Actions, Snapshot, Request) {
    let mut actions = Actions::default();
    let mut current = snapshot();
    let request = submit(&mut actions, &current, 1);
    complete(
        &mut actions,
        &mut current,
        &request,
        ApiActionOutcome::Unknown,
        None,
    );
    (actions, current, request)
}

fn read(actions: &mut Actions, current: &Snapshot, id: u64) -> Request {
    let mut request = None;
    actions
        .read(current, &target(), |target, operation, generation| {
            request = Some(Request {
                id,
                target,
                operation,
                generation,
            });
            Ok(id)
        })
        .unwrap();
    request.unwrap()
}

#[test]
fn same_value_fresh_read_does_not_prove_original_toggle_and_requires_explicit_choice() {
    let (mut actions, mut current, original) = unknown();
    current
        .reaction_actions
        .observations
        .insert(target(), observe(&original, Source::LiveEvent, 8));
    assert!(!actions.can_continue(&current, &target()));
    let reading = read(&mut actions, &current, 2);
    assert_eq!(reading.operation, Operation::Read);
    complete(
        &mut actions,
        &mut current,
        &reading,
        ApiActionOutcome::Succeeded,
        Some(observe(&reading, Source::ExplicitFreshRead, 8)),
    );
    assert!(actions.unknown(&target()));
    assert!(actions.can_toggle(&current, &target()).is_err());
    actions
        .continue_current(&current, &target(), reading.id)
        .unwrap();
    assert_eq!(actions.rows[&target()].unconfirmed, Some(1));
    assert!(actions.notice(&target()).contains("原操作仍未确认"));
    let new_request = submit(&mut actions, &current, 3);
    complete(
        &mut actions,
        &mut current,
        &original,
        ApiActionOutcome::Succeeded,
        Some(observe(&original, Source::CanonicalResponse, 9)),
    );
    assert_eq!(
        actions.rows[&target()].pending.as_ref().unwrap().id,
        new_request.id
    );
}

#[test]
fn canceled_or_aba_selection_read_cannot_unlock_unknown() {
    for cancel in [false, true] {
        let (mut actions, mut current, _) = unknown();
        let reading = read(&mut actions, &current, 2);
        if cancel {
            actions.cancel_review(&target(), Some(reading.id));
        } else {
            current.history_request_generation += 2;
        }
        complete(
            &mut actions,
            &mut current,
            &reading,
            ApiActionOutcome::Succeeded,
            Some(observe(&reading, Source::ExplicitFreshRead, 8)),
        );
        assert!(
            actions
                .continue_current(&current, &target(), reading.id)
                .is_err()
        );
        assert!(actions.unknown(&target()));
    }
}

#[test]
fn deleted_offline_or_failed_read_preserves_unknown() {
    for mode in 0..3 {
        let (mut actions, mut current, _) = unknown();
        let reading = read(&mut actions, &current, 2);
        if mode == 0 {
            current.messages.clear();
        } else if mode == 1 {
            current.online = false;
        }
        complete(
            &mut actions,
            &mut current,
            &reading,
            if mode == 2 {
                ApiActionOutcome::Unknown
            } else {
                ApiActionOutcome::Succeeded
            },
            if mode == 2 {
                None
            } else {
                Some(observe(&reading, Source::ExplicitFreshRead, 8))
            },
        );
        assert!(actions.unknown(&target()));
        assert!(!actions.can_continue(&current, &target()));
    }
}

#[test]
fn newer_real_revision_invalidates_old_read_for_continuation() {
    let (mut actions, mut current, _) = unknown();
    let reading = read(&mut actions, &current, 2);
    complete(
        &mut actions,
        &mut current,
        &reading,
        ApiActionOutcome::Succeeded,
        Some(observe(&reading, Source::ExplicitFreshRead, 8)),
    );
    current
        .reaction_actions
        .observations
        .insert(target(), observe(&reading, Source::LiveEvent, 9));
    assert!(!actions.can_continue(&current, &target()));
}

#[test]
fn admission_failure_does_not_leave_a_phantom_pending_lock() {
    let mut actions = Actions::default();
    let current = snapshot();
    assert!(
        actions
            .submit(&current, &target(), "👍", |_, _, _| Err(
                ApiActionAdmissionError::CapacityReached
            ))
            .is_err()
    );
    assert!(actions.rows.get(&target()).unwrap().pending.is_none());
    assert!(actions.can_toggle(&current, &target()).is_ok());
}

#[test]
fn old_read_cannot_replace_new_review_and_different_entry_is_independent() {
    let (mut actions, mut current, _) = unknown();
    let old = read(&mut actions, &current, 2);
    actions.cancel_review(&target(), Some(old.id));
    let new = read(&mut actions, &current, 3);
    complete(
        &mut actions,
        &mut current,
        &old,
        ApiActionOutcome::Succeeded,
        Some(observe(&old, Source::ExplicitFreshRead, 8)),
    );
    assert_eq!(actions.rows[&target()].review.as_ref().unwrap().id, new.id);
    assert!(!actions.can_continue(&current, &target()));
    let mut other = current.messages[0].clone();
    other.id = "other".into();
    other.seq = 13;
    current.messages.push(other.clone());
    assert!(
        actions
            .submit(&current, &super::target(&other), "👍", |_, _, _| Ok(4))
            .is_ok()
    );
    assert!(actions.unknown(&target()));
}

#[test]
fn stale_continue_or_cancel_callback_cannot_consume_new_review() {
    let (mut actions, mut current, _) = unknown();
    let old = read(&mut actions, &current, 2);
    actions.cancel_review(&target(), Some(old.id));
    let new = read(&mut actions, &current, 3);
    complete(
        &mut actions,
        &mut current,
        &new,
        ApiActionOutcome::Succeeded,
        Some(observe(&new, Source::ExplicitFreshRead, 8)),
    );
    actions.cancel_review(&target(), Some(old.id));
    assert!(
        actions
            .continue_current(&current, &target(), old.id)
            .is_err()
    );
    assert_eq!(actions.review_id(&target()), Some(new.id));
    actions
        .continue_current(&current, &target(), new.id)
        .unwrap();
}

#[test]
fn finished_rows_can_be_reclaimed_but_unknown_rows_are_never_evicted() {
    let (mut actions, mut current, _) = unknown();
    for index in 0..reaction_actions::CAPACITY + 2 {
        let mut other = current.messages[0].clone();
        other.id = format!("other-{index}");
        other.seq = index as i64 + 20;
        let target = super::target(&other);
        current.messages.push(other);
        let mut request = None;
        actions
            .submit(
                &current,
                &target,
                "👍",
                |target, operation, generation| {
                    request = Some(Request {
                        id: index as u64 + 10,
                        target,
                        operation,
                        generation,
                    });
                    Ok(index as u64 + 10)
                },
            )
            .unwrap();
        let request = request.unwrap();
        complete(
            &mut actions,
            &mut current,
            &request,
            ApiActionOutcome::Succeeded,
            Some(observe(&request, Source::CanonicalResponse, 8)),
        );
    }
    assert_eq!(actions.rows.len(), reaction_actions::CAPACITY);
    assert!(actions.unknown(&target()));
}
