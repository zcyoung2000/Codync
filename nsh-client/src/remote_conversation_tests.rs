use crate::{
    remote_chat::{Call, RemoteChat},
    remote_conversation::{ReplyDraft, SharedFile},
    remote_transfer::{CHUNK, Incoming, MAX_FILE},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use codync_nshm::remote::runtime::{RemoteAction, RemoteReply};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
fn state() -> RemoteChat {
    let mut s = RemoteChat::default();
    s.begin("computer", &json!({"version":"2.57.2"}));
    s.ready = true;
    s.selected = Some("b".into());
    s.bots
        .insert("b".into(), json!({"id":"b","backend":"custom"}));
    s.entries.insert("e".into(),json!({"id":"e","botId":"b","kind":"agent","seq":1,"rev":3,"data":{"final":true,"text":"answer"}}));
    s
}
fn ack(id: u64, v: Value) -> RemoteReply {
    RemoteReply {
        id,
        action: RemoteAction::ChannelCall,
        succeeded: true,
        error: None,
        value: Some(v),
    }
}
fn meta(bytes: &[u8]) -> Value {
    json!({"id":"ce8301b8-b329-4cf6-a03d-b4f1a4f07001","name":"shared.bin","size":bytes.len(),"sha256":format!("{:x}",Sha256::digest(bytes))})
}
fn published(s: &mut RemoteChat, m: Value) {
    s.entries.get_mut("e").unwrap()["data"]["author"] = json!("b");
    s.entries.get_mut("e").unwrap()["data"]["files"] = json!([m]);
}
#[test]
fn quote_is_sent_as_identity_and_optional_excerpt_not_a_fabricated_quote() {
    let mut s = state();
    assert!(s.quote("b", "e", Some("feature snippet".into())));
    let c = s.prepare_send("b", "reply".into()).unwrap();
    let (m, b) = c.rpc().unwrap();
    assert_eq!(m, "send");
    assert_eq!(b["replyTo"], "e");
    assert_eq!(b["replyPart"], "feature snippet");
    assert!(b["replyTo"].is_string());
    s.entries.get_mut("e").unwrap()["botId"] = json!("other");
    assert!(!s.allows(&c));
    assert!(s.prepare_send("b", "reply".into()).is_none());
}
#[test]
fn quote_scope_and_late_send_ack_preserve_newer_quote_and_draft() {
    let mut s = state();
    assert!(!s.quote("other", "e", None));
    assert!(!s.quote("b", "e", Some("x".repeat(4001))));
    assert!(s.quote("b", "e", None));
    let c = s.prepare_send("b", "old".into()).unwrap();
    s.track(1, c);
    s.drafts.insert("b".into(), "new".into());
    assert!(s.quote("b", "e", Some("new part".into())));
    s.complete(&ack(1, json!({})));
    assert_eq!(s.drafts["b"], "new");
    assert_eq!(s.replies["b"].part.as_deref(), Some("new part"));
    s.begin("computer", &json!({"version":"2.57.2"}));
    assert!(s.replies.is_empty());
    assert!(s.take_outbox().is_empty());
}
#[test]
fn reselecting_the_same_quote_is_new_intent_and_old_ack_cannot_clear_it() {
    let mut s = state();
    assert!(s.quote("b", "e", None));
    let c = s.prepare_send("b", "old".into()).unwrap();
    assert!(c.rpc().unwrap().1.get("generation").is_none());
    let old = s.replies["b"].generation.clone();
    s.track(1, c);
    assert!(s.quote("b", "e", None));
    assert_ne!(s.replies["b"].generation, old);
    s.drafts.insert("b".into(), "new".into());
    s.complete(&ack(1, json!({})));
    assert!(s.replies.contains_key("b"));
    assert_eq!(s.drafts["b"], "new");
}
#[test]
fn reactions_wait_for_canonical_host_entry_and_share_one_pending_key() {
    let mut s = state();
    let c = Call::React {
        bot: "b".into(),
        entry: "e".into(),
        emoji: "👍".into(),
    };
    assert!(s.allows(&c));
    s.track(1, c.clone());
    assert!(!s.allows(&Call::React {
        bot: "b".into(),
        entry: "e".into(),
        emoji: "❤️".into()
    }));
    assert!(s.entries["e"]["data"]["reactions"].is_null());
    s.put_entry(&json!({"id":"e","botId":"b","kind":"agent","rev":8,"data":{"final":true,"text":"newer","reactions":["❤️"]}}));
    s.complete(&ack(1,json!({"entry":{"id":"e","botId":"b","kind":"agent","rev":4,"data":{"final":true,"reactions":["👍"]}}})));
    assert_eq!(s.entries["e"]["data"]["reactions"], json!(["❤️"]));
    let wrong = Call::React {
        bot: "other".into(),
        entry: "e".into(),
        emoji: "👍".into(),
    };
    assert!(!s.allows(&wrong));
}
#[test]
fn queue_actions_never_remove_optimistically_and_block_opposite_double_submission() {
    let mut s = state();
    s.entries.insert(
        "q".into(),
        json!({"id":"q","botId":"b","kind":"user","data":{"status":"queued","text":"wait"}}),
    );
    let c = Call::Queue {
        bot: "b".into(),
        entry: "q".into(),
        now: false,
    };
    assert!(s.allows(&c));
    assert_eq!(s.queued_entries().len(), 1);
    assert!(!s.visible_entries().iter().any(|e| e["id"] == "q"));
    s.track(1, c.clone());
    assert!(!s.allows(&Call::Queue {
        bot: "b".into(),
        entry: "q".into(),
        now: true
    }));
    s.complete(&ack(1, json!({})));
    assert_eq!(s.queued_entries().len(), 1);
    assert!(!s.allows(&c));
    s.put_entry(&json!({"id":"q","botId":"b","kind":"user","rev":5,"data":{"removed":true,"status":"cancelled"}}));
    assert!(s.queued_entries().is_empty());
    assert!(!s.allows(&c));
}
#[test]
fn shared_metadata_rejects_paths_invalid_ids_hashes_and_oversize() {
    let good = meta(b"hello");
    assert!(SharedFile::parse(&good).is_some());
    for (k, v) in [
        ("name", json!("../oops")),
        ("id", json!("not-uuid")),
        ("sha256", json!("F".repeat(64))),
        ("size", json!(MAX_FILE + 1)),
    ] {
        let mut bad = good.clone();
        bad[k] = v;
        assert!(SharedFile::parse(&bad).is_none());
    }
}
#[test]
fn shared_download_requires_full_chunks_and_verified_digest_before_preview() {
    let bytes = vec![b'a'; CHUNK + 9];
    let info = SharedFile::parse(&meta(&bytes)).unwrap();
    let mut d = Incoming::new(&info.name);
    d.expected = Some(info.clone());
    assert!(
        !d.append(
            0,
            &json!({"size":bytes.len(),"data":STANDARD.encode(&bytes[..CHUNK])})
        )
        .unwrap()
    );
    assert!(d.text_preview().is_none());
    assert!(
        d.append(
            CHUNK,
            &json!({"size":bytes.len(),"data":STANDARD.encode(&bytes[CHUNK..])})
        )
        .unwrap()
    );
    assert_eq!(*d.bytes, bytes);
    let mut bad = Incoming::new("f");
    bad.expected = Some(info);
    assert!(
        bad.append(0, &json!({"size":bytes.len(),"data":"YQ=="}))
            .is_err()
    );
    assert!(bad.image_data_url().is_none());
    let file = SharedFile::parse(&meta(b"a")).unwrap();
    let mut bad = Incoming::new("f");
    bad.expected = Some(file);
    assert!(bad.append(0, &json!({"size":1,"data":"Yg=="})).is_err());
    assert!(bad.failed && !bad.complete && bad.bytes.is_empty());
    assert!(bad.text_preview().is_none());
}
#[test]
fn empty_shared_file_is_verified_and_entry_scope_authorizes_each_continuation() {
    let mut s = state();
    let m = meta(b"");
    published(&mut s, m.clone());
    s.download_shared("b", "e", m["id"].as_str().unwrap());
    let c = s.take_outbox().pop().unwrap();
    assert!(s.allows(&c));
    assert_eq!(c.rpc().unwrap().0, "readFile");
    s.track(1, c);
    s.complete(&ack(1, json!({"size":0,"data":""})));
    assert!(s.transfers.incoming.values().next().unwrap().complete);
    let mut other = state();
    published(&mut other, meta(&vec![3; CHUNK + 1]));
    let id = other.entries["e"]["data"]["files"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    other.download_shared("b", "e", &id);
    let c = other.take_outbox().pop().unwrap();
    other.track(2, c);
    other.entries.get_mut("e").unwrap()["data"]["author"] = json!("other");
    other.complete(&ack(
        2,
        json!({"size":CHUNK+1,"data":STANDARD.encode(vec![3;CHUNK])}),
    ));
    assert!(other.transfers.incoming.values().all(|f| f.failed));
    assert!(other.take_outbox().is_empty());
}
#[test]
fn disconnect_resync_and_unknown_contract_never_replay_conversation_actions() {
    let mut s = state();
    let c = Call::React {
        bot: "b".into(),
        entry: "e".into(),
        emoji: "👍".into(),
    };
    s.host_version = "next".into();
    assert!(!s.allows(&c));
    assert!(!s.quote("b", "e", None));
    assert!(s.prepare_send("b", "text".into()).is_some());
    s.host_version = "2.57.2".into();
    s.track(1, c);
    s.clear();
    s.complete(&ack(
        1,
        json!({"entry":{"id":"e","botId":"b","kind":"agent","data":{"final":true}}}),
    ));
    assert!(s.entries.is_empty());
    assert!(s.take_outbox().is_empty());
    let q = ReplyDraft {
        generation: "local-only".into(),
        id: "missing".into(),
        part: None,
    };
    assert!(!s.reply_valid("b", &q));
}
#[test]
fn shared_budget_is_reserved_before_network_and_upload_ids_do_not_alias_shared_ids() {
    let mut s = state();
    let mut m = meta(b"");
    m["size"] = json!(MAX_FILE);
    published(&mut s, m.clone());
    let id = m["id"].as_str().unwrap();
    s.download_shared("b", "e", id);
    assert!(
        s.transfers
            .incoming
            .keys()
            .all(|(_, k)| k.starts_with("shared:e:"))
    );
    let c = s.take_outbox().pop().unwrap();
    // Advertised sizes reserve the shared download budget before any bytes arrive.
    for (entry, size) in [("e2", MAX_FILE), ("e3", 1)] {
        let mut row = s.entries["e"].clone();
        row["id"] = json!(entry);
        row["data"]["files"][0]["id"] = json!(uuid::Uuid::new_v4().to_string());
        row["data"]["files"][0]["size"] = json!(size);
        let id = row["data"]["files"][0]["id"].as_str().unwrap().to_owned();
        s.entries.insert(entry.into(), row);
        s.download_shared("b", entry, &id);
        assert_eq!(s.take_outbox().len(), usize::from(size == MAX_FILE));
    }
    assert_eq!(s.transfers.incoming.len(), 2);
    assert!(s.transfers.incoming.values().all(|f| f.bytes.is_empty()));
    s.disconnected();
    assert!(!s.allows(&c));
    assert!(s.transfers.incoming.values().all(|f| f.failed));
}
