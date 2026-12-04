use crate::{
    remote_chat::{Call, RemoteChat},
    remote_transfer::{CHUNK, Incoming, MAX_FILE, Outgoing},
};
use codync_nshm::remote::runtime::{RemoteAction, RemoteReply};
use serde_json::{Value, json};
fn reply(id: u64, value: Value) -> RemoteReply {
    RemoteReply {
        id,
        action: RemoteAction::ChannelCall,
        succeeded: true,
        error: None,
        value: Some(value),
    }
}
fn event(s: &mut RemoteChat, ev: Value) {
    assert!(s.apply("qa-computer", &json!({"id":7,"ev":ev})));
}
fn state() -> RemoteChat {
    let mut s = RemoteChat::default();
    s.begin("qa-computer", &json!({"version":"2.57.2"}));
    s.track(1, Call::Subscribe);
    s.complete(&reply(1, json!({"subscriptionId":7})));
    event(
        &mut s,
        json!({"type":"hello","computerId":"qa-computer","catchUp":0}),
    );
    event(
        &mut s,
        json!({"type":"bot","bot":{"id":"b","name":"QA","backend":"custom","rev":1}}),
    );
    s.select("b");
    s.take_outbox();
    s
}
#[test]
fn late_configuration_reply_cannot_resurrect_deleted_bot() {
    let mut s = state();
    s.track(
        2,
        Call::Patch {
            bot: "b".into(),
            patch: json!({"id":"b","model":"new"}),
        },
    );
    event(&mut s, json!({"type":"botDeleted","id":"b","rev":4}));
    s.complete(&reply(
        2,
        json!({"bot":{"id":"b","backend":"custom","rev":3}}),
    ));
    assert!(!s.bots.contains_key("b"));
    assert!(s.take_outbox().is_empty());
}
#[test]
fn permission_options_scope_and_duplicate_submission_are_checked() {
    let mut s = state();
    let entry = json!({"id":"p","botId":"b","kind":"permission","data":{"status":"pending","options":[{"optionId":"yes","kind":"allow_once"}]}});
    event(&mut s, json!({"type":"entry","entry":entry}));
    let yes = Call::Permission {
        bot: "b".into(),
        entry: "p".into(),
        option: "yes".into(),
    };
    assert!(s.allows(&yes));
    assert!(!s.allows(&Call::Permission {
        bot: "b".into(),
        entry: "p".into(),
        option: "invented".into()
    }));
    s.track(2, yes.clone());
    assert!(!s.allows(&yes));
    s.complete(&reply(2, json!({})));
    assert!(!s.allows(&yes));
    s.disconnected();
    assert!(!s.allows(&yes));
}
#[test]
fn removing_an_inflight_file_stops_its_continuation() {
    let mut s = state();
    let f = Outgoing::new("f.bin", vec![9; CHUNK + 1]).unwrap();
    let id = f.id.clone();
    assert!(s.add_file("b", f));
    let call = s.take_outbox().pop().unwrap();
    s.track(2, call);
    s.remove_file("b", &id);
    assert_eq!(s.orphan_upload_bytes(), CHUNK + 1);
    s.complete(&reply(2, json!({"attachment":null})));
    assert!(s.take_outbox().is_empty());
    assert!(s.transfers.outgoing["b"].is_empty());
}
#[test]
fn reconnect_never_resumes_unknown_uploads_and_explicit_retry_gets_new_id() {
    let mut s = state();
    let f = Outgoing::new("f.bin", vec![1; 10]).unwrap();
    let id = f.id.clone();
    s.add_file("b", f);
    s.take_outbox();
    s.disconnected();
    s.begin("qa-computer", &json!({"version":"2.57.2"}));
    assert!(s.take_outbox().is_empty());
    assert!(s.transfers.outgoing["b"][0].uncertain);
    s.ready = true;
    s.bots
        .insert("b".into(), json!({"id":"b","backend":"custom"}));
    s.retry_file("b", &id);
    assert_ne!(s.transfers.outgoing["b"][0].id, id);
    assert_eq!(s.take_outbox().len(), 1);
}
#[test]
fn stale_model_catalog_does_not_cross_backend_or_login() {
    let mut s = state();
    s.track(
        2,
        Call::Models {
            bot: "b".into(),
            backend: "custom".into(),
            login_profile: Value::Null,
        },
    );
    event(
        &mut s,
        json!({"type":"bot","bot":{"id":"b","backend":"new-agent","rev":3}}),
    );
    s.complete(&reply(2, json!({"models":[{"id":"old"}]})));
    assert!(!s.catalogs.contains_key("b"));
}
#[test]
fn download_budget_is_reserved_by_reported_sizes() {
    let mut s = state();
    let mut a = Incoming::new("a");
    a.total = Some(MAX_FILE);
    let b = a.clone();
    s.transfers.incoming.insert(("b".into(), "a".into()), a);
    s.transfers.incoming.insert(("b".into(), "b".into()), b);
    s.download("b", "c", "c");
    let call = s.take_outbox().pop().unwrap();
    s.track(2, call);
    s.complete(&reply(2, json!({"size":1,"data":"YQ=="})));
    assert!(s.transfers.incoming[&("b".into(), "c".into())].failed);
}
#[test]
fn history_cursor_includes_nonvisible_entries_and_knows_exhaustion() {
    let mut s = state();
    s.track(
        2,
        Call::History {
            bot: "b".into(),
            before: i64::MAX,
        },
    );
    let entries = (1..=100)
        .map(|seq| json!({"id":format!("t{seq}"),"botId":"b","seq":seq,"kind":"tool","data":{}}))
        .collect::<Vec<_>>();
    s.complete(&reply(2, json!({"entries":entries})));
    assert!(s.visible_entries().is_empty());
    assert_eq!(s.history_before("b"), Some(1));
    s.track(
        3,
        Call::History {
            bot: "b".into(),
            before: 1,
        },
    );
    s.complete(&reply(3, json!({"entries":[]})));
    assert_eq!(s.history_before("b"), None);
}
#[test]
fn unknown_host_extension_contract_is_disabled_but_plain_text_works() {
    let mut s = state();
    s.host_version = "unverified".into();
    assert!(!s.feature_contract());
    assert!(!s.allows(&Call::Patch {
        bot: "b".into(),
        patch: json!({"id":"b","model":"x"})
    }));
    assert!(matches!(
        s.prepare_send("b", "hello".into()),
        Some(Call::Send { .. })
    ));
}
#[test]
fn capability_refresh_must_stay_on_authenticated_computer() {
    let mut s = state();
    s.track(2, Call::Capabilities);
    s.complete(&reply(2, json!({"computerId":"other","version":"2.57.2"})));
    assert!(s.needs_resync);
    assert!(!s.can_send());
}
#[test]
fn resync_stops_upload_continuations_even_when_the_old_ack_arrives() {
    let mut s = state();
    let f = Outgoing::new("f.bin", vec![1; 10]).unwrap();
    let id = f.id.clone();
    s.add_file("b", f);
    let call = s.take_outbox().pop().unwrap();
    s.track(2, call);
    event(&mut s, json!({"type":"resync"}));
    s.complete(&reply(
        2,
        json!({"attachment":{"id":id,"name":"f.bin","size":10}}),
    ));
    assert!(s.transfers.outgoing["b"][0].uncertain);
    assert!(!s.transfers.outgoing["b"][0].complete);
    assert!(s.take_outbox().is_empty());
}
#[test]
fn callbacks_accept_only_the_exact_registered_origin_without_fragments() {
    let base = crate::ACCOUNT_CALLBACK_URL;
    assert!(crate::is_account_callback(&format!(
        "{base}?__clerk_ticket=test"
    )));
    assert!(!crate::is_account_callback(&format!(
        "{base}?ticket=test#extra"
    )));
    assert!(!crate::is_account_callback(&format!(
        "{base}.evil?ticket=test"
    )));
    assert!(!crate::is_account_callback(&format!(
        "{base}?ticket=test\n"
    )));
}
