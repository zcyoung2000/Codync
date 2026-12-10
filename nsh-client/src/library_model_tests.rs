use super::*;

fn artifact_value(bytes: &[u8]) -> Value {
    json!({
        "id": "6c90b8b1-9587-4cc5-8a08-aad502e03568", "botId": "bot-a", "title": "Report",
        "size": bytes.len(), "sha256": format!("{:x}", Sha256::digest(bytes)),
        "createdAt": 1, "updatedAt": 2, "entryId": "entry-a", "rev": 3,
    })
}

#[test]
fn list_uses_nested_official_metadata_and_rejects_foreign_bot() {
    let artifact = artifact_value(b"<p>Hello</p>");
    let payload = json!({"items": [
        {"kind": "attachment", "at": 1, "entryId": "user-entry", "file": {"id": "upload-a", "name": "photo.png", "size": 20}},
        {"kind": "artifact", "at": 2, "artifact": artifact},
        {"kind": "file", "at": 3, "entryId": "agent-entry", "file": {"id": "file-a", "name": "large.zip", "size": 30_000_000}},
    ]});
    let items = parse_list(&payload, "bot-a").expect("official list");
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].kind(), Filter::File);
    assert!(
        matches!(&items[0].content, Content::File { readable: None, name, .. } if name == "large.zip")
    );
    assert!(matches!(&items[1].content, Content::Artifact(artifact) if artifact.title == "Report"));
    assert_eq!(items[2].kind(), Filter::Attachment);
    assert!(parse_list(&payload, "bot-b").is_err());
}

#[test]
fn duplicate_and_unbounded_lists_do_not_become_empty_success() {
    let row = json!({"kind": "artifact", "at": 2, "artifact": artifact_value(b"html")});
    assert!(parse_list(&json!({"items": [row.clone(), row.clone()]}), "bot-a").is_err());
    assert!(parse_list(&json!({"items": vec![row; MAX_ITEMS + 1]}), "bot-a").is_err());
    assert!(parse_list(&json!({"error": "unknown method"}), "bot-a").is_err());
    assert!(
        parse_list(&json!({"items": []}), "bot-a")
            .expect("empty list")
            .is_empty()
    );
}

#[test]
fn artifact_chunks_cannot_mix_content_revision_or_title_versions() {
    let bytes = vec![b'x'; CHUNK + 1];
    let metadata = artifact_value(&bytes);
    let artifact = Artifact::parse(&metadata, "bot-a").expect("artifact");
    let mut received = Vec::new();
    assert!(
        !append_chunk(
            &artifact,
            &mut received,
            &json!({
                "artifact": metadata, "size": bytes.len(), "data": STANDARD.encode(&bytes[..CHUNK]),
            })
        )
        .expect("first chunk")
    );
    let mut changed = metadata.clone();
    changed["rev"] = json!(4);
    changed["title"] = json!("Renamed elsewhere");
    assert!(
        append_chunk(
            &artifact,
            &mut received,
            &json!({
                "artifact": changed, "size": bytes.len(), "data": STANDARD.encode(&bytes[CHUNK..]),
            })
        )
        .is_err()
    );
    assert!(
        append_chunk(
            &artifact,
            &mut received,
            &json!({
                "artifact": metadata, "size": bytes.len(), "data": STANDARD.encode(&bytes[CHUNK..]),
            })
        )
        .expect("final chunk")
    );
    assert_eq!(received, bytes);
}

#[test]
fn corrupt_or_short_chunks_cannot_produce_verified_preview() {
    let metadata = artifact_value(b"correct");
    let artifact = Artifact::parse(&metadata, "bot-a").expect("artifact");
    let mut received = Vec::new();
    assert!(
        append_chunk(
            &artifact,
            &mut received,
            &json!({
                "artifact": metadata, "size": 7, "data": STANDARD.encode(b"short"),
            })
        )
        .is_err()
    );
    assert!(received.is_empty());
    assert!(
        append_chunk(
            &artifact,
            &mut received,
            &json!({
                "artifact": metadata, "size": 7, "data": STANDARD.encode(b"corrupt"),
            })
        )
        .is_err()
    );
    assert!(received.is_empty());
}

#[test]
fn rename_matches_host_byte_limit_and_sends_only_official_fields() {
    let artifact = Artifact::parse(&artifact_value(b"html"), "bot-a").expect("artifact");
    assert_eq!(
        artifact.rename_body(" New title ").expect("title"),
        json!({
            "botId": "bot-a", "artifactId": artifact.id, "title": "New title",
        })
    );
    assert!(artifact.rename_body("").is_err());
    assert!(artifact.rename_body("bad\ntitle").is_err());
    assert!(artifact.rename_body(&"界".repeat(67)).is_err());
    assert!(artifact.rename_body(&"x".repeat(200)).is_ok());
    assert_eq!(artifact.read_body(CHUNK)["offset"], CHUNK);
}

#[test]
fn source_preview_is_bounded_literal_text_even_with_active_html() {
    let bytes = b"<script>fetch('file:///private')</script><img src='https://example.invalid/x'>\0"
        .to_vec();
    let artifact = Artifact::parse(&artifact_value(&bytes), "bot-a").expect("artifact");
    let document = Document {
        artifact: artifact.clone(),
        bytes: Arc::new(bytes),
    };
    let (source, truncated) = document.source_preview();
    assert!(source.contains("<script>fetch('file:///private')</script>"));
    assert!(source.ends_with('\u{fffd}'));
    assert!(!truncated);
    let long = Document {
        artifact,
        bytes: Arc::new(vec![b'x'; PREVIEW_CHARS + 1]),
    };
    let (source, truncated) = long.source_preview();
    assert_eq!(source.len(), PREVIEW_CHARS);
    assert!(truncated);
}

#[test]
fn context_rejects_bot_switch_away_and_back_history_generation() {
    let context = Context {
        bot: "bot-a".into(),
        history_generation: 2,
        thread: None,
        host_version: "2.57.2".into(),
    };
    let mut snapshot = Snapshot::default();
    snapshot.online = true;
    snapshot.selected_bot = Some("bot-a".into());
    snapshot.host_version = "2.57.2".into();
    snapshot.history_request_generation = 2;
    snapshot.bots.push(codync_nshm::BotSummary {
        id: "bot-a".into(),
        name: "A".into(),
        backend: "chat".into(),
        status: "idle".into(),
        activity: String::new(),
        unread: 0,
        config: json!({}),
    });
    assert!(context.current(&snapshot));
    snapshot.history_request_generation = 4;
    assert!(!context.current(&snapshot));
    snapshot.history_request_generation = 2;
    snapshot.online = false;
    assert!(!context.current(&snapshot));
}

#[test]
fn date_groups_are_explicit_utc_boundaries() {
    let now = 20 * 86_400_000 + 123;
    assert_eq!(date_group(20 * 86_400_000, now), "今天 (UTC)");
    assert_eq!(date_group(19 * 86_400_000, now), "昨天 (UTC)");
    assert_eq!(date_group(14 * 86_400_000, now), "最近七天 (UTC)");
    assert_eq!(date_group(14 * 86_400_000 - 1, now), "更早 (UTC)");
}

#[test]
fn card_requires_structured_final_agent_identity_and_keeps_old_card_target() {
    let context = Context {
        bot: "bot-a".into(),
        history_generation: 1,
        thread: None,
        host_version: "2.57.2".into(),
    };
    let mut message = Message {
        id: "entry-a".into(),
        bot_id: "bot-a".into(),
        kind: "agent".into(),
        seq: 1,
        text: "Artifact: Report".into(),
        status: String::new(),
        data: json!({"final": true, "artifact": {"id": artifact_value(b"html")["id"], "title": "Report", "updatedAt": 2}}),
    };
    let card = Card::from_message(&message, &context).expect("official card");
    assert_eq!(card.entry, "entry-a");
    message.data["artifact"]["title"] = json!("Quiet update");
    message.data["artifact"]["updatedAt"] = json!(3);
    assert_eq!(
        Card::from_message(&message, &context)
            .expect("updated")
            .artifact,
        card.artifact
    );
    message.data["author"] = json!("bot-b");
    assert!(Card::from_message(&message, &context).is_none());
    message.data = json!({"final": true, "text": "Artifact: Report"});
    assert!(Card::from_message(&message, &context).is_none());
    message.data = json!({"final": false, "artifact": {"id": card.artifact, "title": "Report", "updatedAt": 2}});
    assert!(Card::from_message(&message, &context).is_none());
}

fn event_window(through: u64, records: Vec<Value>) -> Value {
    json!({"session": "cb6b8173-d3ca-4807-ab47-81334fe9c47f", "through": through, "records": records})
}

#[test]
fn bounded_event_window_preserves_multiple_targets_and_ignores_replayed_records() {
    let mut cursor = events::Cursor::default();
    let first = artifact_value(b"one");
    let mut second = artifact_value(b"two");
    second["id"] = json!("9536c9f9-b9e4-4fd3-a278-e4767c92bf2c");
    let frame = event_window(
        3,
        vec![
            json!({"sequence": 1, "kind": "artifact", "botId": "bot-a", "artifact": first}),
            json!({"sequence": 2, "kind": "files", "botId": "bot-b"}),
            json!({"sequence": 3, "kind": "artifact", "botId": "bot-a", "artifact": second}),
        ],
    );
    let changes = cursor.consume(&frame, "bot-a").expect("window");
    assert!(changes.invalidated);
    assert_eq!(changes.artifacts.len(), 2);
    let repeated = cursor.consume(&frame, "bot-a").expect("replayed window");
    assert!(!repeated.invalidated);
    assert!(repeated.artifacts.is_empty());
    assert!(cursor.consume(&event_window(0, vec![]), "bot-a").is_err());
}

#[test]
fn event_loss_session_reset_and_noncontiguous_or_oversized_windows_are_explicit() {
    let mut cursor = events::Cursor::default();
    cursor
        .consume(
            &event_window(
                1,
                vec![json!({"sequence": 1, "kind": "files", "botId": "bot-a"})],
            ),
            "bot-a",
        )
        .expect("first");
    let gap = event_window(
        4,
        vec![json!({"sequence": 4, "kind": "files", "botId": "bot-b"})],
    );
    assert!(
        cursor
            .consume(&gap, "bot-a")
            .expect("gap invalidation")
            .invalidated
    );
    let broken = event_window(
        7,
        vec![
            json!({"sequence": 5, "kind": "files", "botId": "bot-a"}),
            json!({"sequence": 7, "kind": "files", "botId": "bot-a"}),
        ],
    );
    assert!(cursor.consume(&broken, "bot-a").is_err());
    let records = (1..=events::MAX_RECORDS + 1)
        .map(|sequence| json!({"sequence": sequence, "kind": "files", "botId": "bot-a"}))
        .collect();
    assert!(
        cursor
            .consume(
                &event_window((events::MAX_RECORDS + 1) as u64, records),
                "bot-a"
            )
            .is_err()
    );
    let mut reset = event_window(0, vec![]);
    reset["session"] = json!("ba16be07-26b2-4e75-af75-d31c2d668d60");
    assert!(
        cursor
            .consume(&reset, "bot-a")
            .expect("new connection")
            .invalidated
    );
}

fn image_target(size: usize) -> images::Target {
    images::Target {
        bot: "bot-a".into(),
        entry: "entry-user".into(),
        upload: "3a575cc7-479b-46e4-9b23-a7cd5f4c745e".into(),
        name: "photo.png".into(),
        size,
    }
}

#[test]
fn upload_chunks_bind_declared_size_offset_and_exact_base64_length() {
    let bytes = vec![7_u8; CHUNK + 1];
    let target = image_target(bytes.len());
    assert_eq!(
        target.body(CHUNK),
        json!({"botId": "bot-a", "uploadId": target.upload, "offset": CHUNK})
    );
    let mut received = Vec::new();
    assert!(
        !images::append(
            &target,
            &mut received,
            0,
            &json!({"size": bytes.len(), "data": STANDARD.encode(&bytes[..CHUNK])})
        )
        .expect("first")
    );
    let before = received.clone();
    assert!(
        images::append(
            &target,
            &mut received,
            0,
            &json!({"size": bytes.len(), "data": "Bw=="})
        )
        .is_err()
    );
    assert!(
        images::append(
            &target,
            &mut received,
            CHUNK,
            &json!({"size": bytes.len() + 1, "data": "Bw=="})
        )
        .is_err()
    );
    assert!(
        images::append(
            &target,
            &mut received,
            CHUNK,
            &json!({"size": bytes.len(), "data": "B*=="})
        )
        .is_err()
    );
    assert!(
        images::append(
            &target,
            &mut received,
            CHUNK,
            &json!({"size": bytes.len(), "data": "Bw==AA=="})
        )
        .is_err()
    );
    assert_eq!(received, before);
    assert!(
        images::append(
            &target,
            &mut received,
            CHUNK,
            &json!({"size": bytes.len(), "data": "Bw=="})
        )
        .expect("last")
    );
    assert_eq!(received, bytes);
}

#[test]
fn attachment_preview_rejects_active_markup_oversized_pixels_and_unbounded_metadata() {
    let markup = b"<svg onload='fetch(\"file:///private\")'></svg>".to_vec();
    assert!(images::preview(image_target(markup.len()), markup).is_err());
    let png = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/lYkAAAAASUVORK5CYII=").expect("fixture bytes");
    let mut oversized = png.clone();
    oversized[16..20].copy_from_slice(&12001_u32.to_be_bytes());
    assert!(images::preview(image_target(oversized.len()), oversized).is_err());
    let preview = images::preview(image_target(png.len()), png).expect("bounded bitmap source");
    assert_eq!((preview.width, preview.height), (1, 1));
    let mut target = image_target(images::MAX_IMAGE + 1);
    assert!(!target.valid());
    target.size = 10;
    target.name = "photo.svg".into();
    assert!(!target.valid());
}
