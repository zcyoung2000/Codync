use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use codync_nshm::{
    BotSummary, Message, ThreadSelection,
    shared_files::{CHUNK, Target},
};
use serde_json::json;
use sha2::{Digest as _, Sha256};

fn snapshot(bytes: &[u8]) -> Snapshot {
    Snapshot {
        online: true,
        selected_bot: Some("owner".into()),
        history_request_generation: 2,
        bots: vec![BotSummary {
            id: "owner".into(),
            name: "Fixture".into(),
            backend: "fixture".into(),
            status: String::new(),
            activity: String::new(),
            unread: 0,
            config: json!({}),
        }],
        messages: vec![Message {
            id: "entry".into(),
            bot_id: "owner".into(),
            seq: 1,
            kind: "agent".into(),
            text: String::new(),
            status: String::new(),
            data: json!({"final":true,"author":"owner","files":[{
                "id":"f80551bc-7e73-4fae-99ac-09e51b775843","name":"file.txt","size":bytes.len(),"sha256":format!("{:x}",Sha256::digest(bytes))
            }]}),
        }],
        ..Snapshot::default()
    }
}

fn target(snapshot: &Snapshot) -> Target {
    Target::resolve(snapshot, "entry", "f80551bc-7e73-4fae-99ac-09e51b775843").unwrap()
}

fn thread_target(snapshot: &Snapshot) -> Target {
    Target::resolve_thread(snapshot, "entry", "f80551bc-7e73-4fae-99ac-09e51b775843").unwrap()
}

fn complete_state(bytes: &[u8]) -> (Snapshot, Target, State) {
    let current = snapshot(bytes);
    let selected = target(&current);
    let mut state = State::default();
    assert!(state.reserve(&current, &selected));
    if bytes.is_empty() {
        assert!(
            state
                .apply(&current, &selected, 0, &json!({"size":0,"data":""}))
                .is_none()
        );
    } else {
        let mut offset = 0;
        for chunk in bytes.chunks(CHUNK) {
            let next = state.apply(
                &current,
                &selected,
                offset,
                &json!({"size":bytes.len(),"data":STANDARD.encode(chunk)}),
            );
            offset += chunk.len();
            if offset < bytes.len() {
                assert_eq!(next, Some(offset));
            } else {
                assert!(next.is_none());
            }
        }
    }
    (current, selected, state)
}

#[test]
fn local_shared_files_verify_multichunk_empty_and_preview_before_exposure() {
    for bytes in [Vec::new(), b"abc".to_vec(), vec![b'a'; CHUNK + 3]] {
        let current = snapshot(&bytes);
        let selected = target(&current);
        let mut state = State::default();
        assert!(state.reserve(&current, &selected));
        assert!(state.transfers[&selected].incoming.text_preview().is_none());
        let first = bytes.len().min(CHUNK);
        let next = state.apply(
            &current,
            &selected,
            0,
            &json!({"size":bytes.len(),"data":STANDARD.encode(&bytes[..first])}),
        );
        if let Some(offset) = next {
            assert_eq!(offset, CHUNK);
            assert!(state.transfers[&selected].incoming.text_preview().is_none());
            assert!(
                state
                    .apply(
                        &current,
                        &selected,
                        offset,
                        &json!({"size":bytes.len(),"data":STANDARD.encode(&bytes[offset..])})
                    )
                    .is_none()
            );
        }
        let incoming = &state.transfers[&selected].incoming;
        assert!(incoming.complete);
        assert_eq!(incoming.bytes.as_slice(), bytes.as_slice());
        assert!(incoming.text_preview().unwrap().len() <= 4000);
    }
}

#[test]
fn local_shared_files_reject_corruption_gaps_truncation_and_size_changes() {
    for (offset, value) in [
        (0, json!({"size":3,"data":"eHl6"})),
        (1, json!({"size":3,"data":"YWJj"})),
        (0, json!({"size":4,"data":"YWJj"})),
        (0, json!({"size":3,"data":"YQ=="})),
        (0, json!({"size":3,"data":"!bad"})),
        (0, json!({"size":3,"data":""})),
    ] {
        let current = snapshot(b"abc");
        let selected = target(&current);
        let mut state = State::default();
        assert!(state.reserve(&current, &selected));
        assert!(state.apply(&current, &selected, offset, &value).is_none());
        let incoming = &state.transfers[&selected].incoming;
        assert!(incoming.failed && !incoming.complete);
        assert!(incoming.bytes.is_empty());
        assert!(incoming.text_preview().is_none());
    }
}

#[test]
fn local_shared_files_late_results_cannot_cross_target_or_version() {
    let initial = snapshot(b"abc");
    let selected = target(&initial);
    for change in 0..5 {
        let mut state = State::default();
        assert!(state.reserve(&initial, &selected));
        let mut current = initial.clone();
        match change {
            0 => current.selected_bot = Some("other".into()),
            1 => current.history_request_generation += 1,
            2 => current.online = false,
            3 => current.messages[0].data["files"][0]["name"] = json!("new.txt"),
            _ => current.messages[0].data["removed"] = json!(true),
        }
        state.apply(&current, &selected, 0, &json!({"size":3,"data":"YWJj"}));
        assert!(state.transfers.is_empty());
    }
}

#[test]
fn local_shared_files_reservation_caps_bytes_and_count_without_reading() {
    for size in [0, MAX_FILE] {
        let mut current = snapshot(b"");
        current.messages[0].data["files"][0]["size"] = json!(size);
        let template = current.messages[0].clone();
        for index in 1..9 {
            let mut message = template.clone();
            message.id = format!("entry-{index}");
            current.messages.push(message);
        }
        let mut state = State::default();
        let limit = if size == 0 { MAX_CACHED_FILES } else { 2 };
        for (index, message) in current.messages.iter().enumerate() {
            let selected = Target::resolve(
                &current,
                &message.id,
                "f80551bc-7e73-4fae-99ac-09e51b775843",
            )
            .unwrap();
            assert_eq!(state.reserve(&current, &selected), index < limit);
        }
        assert_eq!(state.transfers.len(), limit);
        assert!(state.notice.contains("40 MiB / 8"));
    }
}

#[test]
fn local_shared_files_keep_read_upload_and_read_file_protocols_distinct() {
    let current = snapshot(b"abc");
    let selected = target(&current);
    let upload = crate::remote_chat::Call::ReadUpload {
        bot: "owner".into(),
        id: selected.file().id.clone(),
        offset: CHUNK,
    };
    let shared = crate::remote_chat::Call::ReadShared {
        bot: "owner".into(),
        entry: "entry".into(),
        file: selected.file().clone(),
        offset: CHUNK,
    };
    assert_eq!(
        upload.rpc().unwrap(),
        (
            "readUpload",
            json!({"botId":"owner","uploadId":selected.file().id,"offset":CHUNK})
        )
    );
    assert_eq!(
        shared.rpc().unwrap(),
        (
            "readFile",
            json!({"entryId":"entry","fileId":selected.file().id,"offset":CHUNK})
        )
    );
}

#[test]
fn local_shared_files_save_only_complete_verified_bytes_atomically() {
    for bytes in [Vec::new(), b"verified bytes".to_vec(), vec![0, 1, 0xff]] {
        let (current, selected, state) = complete_state(&bytes);
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("chosen.bin");
        std::fs::write(&destination, b"old contents").unwrap();

        state
            .save_verified(&current, &selected, &destination)
            .unwrap();

        assert_eq!(std::fs::read(&destination).unwrap(), bytes);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}

#[test]
fn local_shared_files_save_revalidates_scope_and_receipt() {
    let (current, selected, complete) = complete_state(b"verified");
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("chosen.bin");
    let mut incomplete = State::default();
    assert!(incomplete.reserve(&current, &selected));
    assert!(
        incomplete
            .save_verified(&current, &selected, &destination)
            .is_err()
    );

    let mut offline = current.clone();
    offline.online = false;
    assert!(
        complete
            .save_verified(&offline, &selected, &destination)
            .is_err()
    );

    let mut corrupted = complete.clone();
    Arc::make_mut(
        &mut corrupted
            .transfers
            .get_mut(&selected)
            .unwrap()
            .incoming
            .bytes,
    )[0] ^= 1;
    assert!(
        corrupted
            .save_verified(&current, &selected, &destination)
            .is_err()
    );
    assert!(!destination.exists());
}

#[test]
fn local_shared_files_save_keeps_thread_receipts_bound_to_selected_thread() {
    let mut current = snapshot(b"thread bytes");
    current.selected_thread = Some(ThreadSelection {
        bot_id: "owner".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    });
    current.thread_messages = current.messages.clone();
    current.thread_messages[0].bot_id = "thread".into();
    current.thread_messages[0].data["author"] = json!("thread");
    let selected = thread_target(&current);
    assert_eq!(selected.owner_bot(), "thread");
    let mut state = State::default();
    assert!(state.reserve(&current, &selected));
    assert!(
        state
            .apply(
                &current,
                &selected,
                0,
                &json!({"size":12,"data":STANDARD.encode(b"thread bytes")}),
            )
            .is_none()
    );

    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("thread.txt");
    state
        .save_verified(&current, &selected, &destination)
        .unwrap();
    assert_eq!(std::fs::read(&destination).unwrap(), b"thread bytes");

    let mut changed_thread = current;
    changed_thread.selected_thread.as_mut().unwrap().thread_id = "other".into();
    assert!(
        state
            .save_verified(&changed_thread, &selected, &destination)
            .is_err()
    );
}
