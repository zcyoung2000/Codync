//! Debug-only Unix-socket adapter to a generated peer's LIVE encrypted Channel.
//! It never creates an AccountPhase, signs in, reads Keychain or authenticates a phone.
use crate::{
    remote_chat::{Call, RemoteChat},
    remote_chat_ui::{self, Dispatch},
};
use codync_nshm::remote::runtime::{RemoteAction, RemoteReply};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::{FileTypeExt, PermissionsExt},
        net::UnixStream,
    },
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};
#[derive(Default)]
struct Updates {
    generation: u64,
    hello: Option<Value>,
    connected: bool,
    replies: Vec<RemoteReply>,
    events: Vec<Value>,
    notice: String,
}
#[derive(Clone)]
struct Bridge {
    tx: mpsc::Sender<(u64, Value)>,
    updates: Arc<Mutex<Updates>>,
    ids: Arc<AtomicU64>,
}
impl Bridge {
    fn new(socket: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<(u64, Value)>();
        let updates = Arc::new(Mutex::new(Updates::default()));
        let shared = updates.clone();
        std::thread::spawn(move || {
            let Ok(mut stream) = UnixStream::connect(socket) else {
                return;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = true;
            loop {
                let (id, body) = if first {
                    first = false;
                    (0, json!({"op":"connect"}))
                } else {
                    match rx.recv_timeout(Duration::from_millis(45)) {
                        Ok(c) => c,
                        Err(mpsc::RecvTimeoutError::Timeout) => (0, json!({"op":"poll"})),
                        Err(_) => break,
                    }
                };
                let result = (|| -> std::io::Result<Value> {
                    let mut bytes = serde_json::to_vec(&body)?;
                    bytes.push(b'\n');
                    stream.write_all(&bytes)?;
                    let mut line = String::new();
                    let n = reader.by_ref().take(8 * 1024 * 1024).read_line(&mut line)?;
                    if n == 0 {
                        return Err(std::io::ErrorKind::UnexpectedEof.into());
                    }
                    Ok(serde_json::from_str(&line)?)
                })();
                let mut u = shared.lock().unwrap();
                match result {
                    Ok(response) => {
                        u.generation = response["generation"].as_u64().unwrap_or(u.generation);
                        u.connected = response["connected"] == true;
                        if let Some(h) = response.get("hello") {
                            u.hello = Some(h.clone());
                        }
                        if let Some(n) = response["notice"].as_str() {
                            u.notice = n.into();
                        }
                        if id != 0 && matches!(body["op"].as_str(), Some("rpc" | "subscribe")) {
                            u.replies.push(RemoteReply {
                                id,
                                action: RemoteAction::ChannelCall,
                                succeeded: response["ok"] == true,
                                error: None,
                                value: response.get("value").cloned(),
                            });
                        }
                        if let Some(es) = response["events"].as_array() {
                            u.events.extend(es.iter().cloned());
                        }
                        if u.events.len() > 500 || u.replies.len() > 32 {
                            u.connected = false;
                            u.events.clear();
                            u.notice = "隔离工作台队列上限；已停止。".into();
                            break;
                        }
                    }
                    Err(error) => {
                        u.connected = false;
                        u.notice = format!("隔离工作台连接已结束（{:?}）。", error.kind());
                        break;
                    }
                }
            }
        });
        Self {
            tx,
            updates,
            ids: Arc::new(AtomicU64::new(1)),
        }
    }
    fn control(&self, body: Value) {
        let _ = self.tx.send((0, body));
    }
    fn send(&self, call: &Call) -> Result<u64, ()> {
        let id = self.ids.fetch_add(1, Ordering::Relaxed);
        let body = match call.rpc() {
            Some((method, body)) => json!({"op":"rpc","method":method,"body":body}),
            None if matches!(call, Call::Subscribe) => json!({"op":"subscribe"}),
            None => return Err(()),
        };
        self.tx.send((id, body)).map_err(|_| ())?;
        Ok(id)
    }
    fn issue(&self, state: Signal<RemoteChat>, call: Call) {
        if !state.with_untracked(|s| s.allows(&call)) || !self.updates.lock().unwrap().connected {
            return;
        }
        if let Ok(id) = self.send(&call) {
            state.update(|s| s.track(id, call));
        }
    }
}
pub(crate) fn requested() -> bool {
    std::env::var("NSH_QA_CONTROLLED").ok().as_deref() == Some("1")
        && std::env::var_os("NSH_QA_REMOTE_SOCKET").is_some()
}
pub(crate) fn surface_if_env() -> Option<AnyElement> {
    if std::env::var("NSH_QA_CONTROLLED").ok().as_deref() != Some("1") {
        return None;
    }
    let socket = PathBuf::from(std::env::var_os("NSH_QA_REMOTE_SOCKET")?);
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let data = PathBuf::from(std::env::var_os("CODYNC_HOME")?);
    let allowed = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()?
        .join(".nsh/validation-native");
    let meta = std::fs::symlink_metadata(&socket).ok()?;
    if !home.starts_with(allowed)
        || data != home.join(".codync")
        || socket != home.join("f.sock")
        || !meta.file_type().is_socket()
        || meta.permissions().mode() & 0o777 != 0o600
    {
        return None;
    }
    let bridge = Bridge::new(socket);
    let state = signal(RemoteChat::default());
    let draft = signal(String::new());
    let generation = signal(0_u64);
    let evidence = signal(String::new());
    let poll = bridge.clone();
    set_interval(Duration::from_millis(50), move || {
        let (mut replies, mut events, epoch, hello, connected, notice) = {
            let mut u = poll.updates.lock().unwrap();
            (
                std::mem::take(&mut u.replies),
                std::mem::take(&mut u.events),
                u.generation,
                u.hello.clone(),
                u.connected,
                std::mem::take(&mut u.notice),
            )
        };
        if generation.get_untracked() != epoch && connected {
            generation.set(epoch);
            if let Some(h) = hello.as_ref() {
                state.update(|s| s.begin(h["computerId"].as_str().unwrap_or_default(), h));
                draft.set(String::new());
                poll.issue(state, Call::Subscribe);
            }
        }
        let mut model = state.get_untracked();
        let old = model.clone();
        for reply in replies.drain(..) {
            if let Some((bot, text)) = model.complete(&reply)
                && model.selected.as_deref() == Some(&bot)
                && draft.get_untracked() == text
            {
                draft.set(String::new());
            }
        }
        if let Some(h) = hello.as_ref() {
            for event in events.drain(..) {
                model.apply(h["computerId"].as_str().unwrap_or_default(), &event);
            }
        }
        if !connected && model.connected {
            model.disconnected();
        }
        if !notice.is_empty() && model.notice != notice {
            model.notice = notice;
        }
        let calls = model.take_outbox();
        if model != old {
            state.set(model);
        }
        for call in calls {
            poll.issue(state, call);
        }
    });
    let dispatch: Dispatch = {
        let b = bridge.clone();
        std::rc::Rc::new(move |c| b.issue(state, c))
    };
    let disconnect = bridge.clone();
    let reconnect = bridge.clone();
    let revoke = bridge.clone();
    let fault = bridge.clone();
    let reaction_fault = bridge.clone();
    let shared_receipt = bridge.clone();
    let receipt = bridge;
    Some(
        view()
            .flex_1()
            .min_h(px(0.0))
            .gap_2()
            .p_2()
            .child(
                text("隔离远程协议工作台 · 生成的临时 peer · 未登录 Clerk · 确定 ACP")
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(crate::action_button(
                        "加载隔离附件",
                        "加载隔离附件",
                        move || {
                            let s = state.get_untracked();
                            if !s.available() {
                                return;
                            }
                            let Some(bot) = s.selected else {
                                return;
                            };
                            for name in ["qa-image.png", "qa-payload.bin"] {
                                if let Ok(f) =
                                    crate::remote_transfer::Outgoing::from_path(&home.join(name))
                                {
                                    state.update(|s| {
                                        s.add_file(&bot, f);
                                    });
                                }
                            }
                        },
                    ))
                    .child(crate::action_button(
                        "中断隔离通道",
                        "中断隔离通道",
                        move || disconnect.control(json!({"op":"disconnect"})),
                    ))
                    .child(crate::action_button(
                        "重连隔离通道",
                        "重连隔离通道",
                        move || reconnect.control(json!({"op":"connect"})),
                    ))
                    .child(crate::action_button(
                        "撤销隔离 peer",
                        "撤销隔离 peer",
                        move || revoke.control(json!({"op":"revoke"})),
                    ))
                    .child(crate::action_button(
                        "注入反应回执丢失",
                        "注入反应回执丢失",
                        move || reaction_fault.control(json!({"op":"armReactionAckLoss"})),
                    ))
                    .child(crate::action_button(
                        "核对 Agent 文件",
                        "核对 Agent 文件",
                        move || {
                            let s = state.get_untracked();
                            let ok = s.selected.as_ref().is_some_and(|b| {
                                ["qa-image.png", "qa-payload.bin"].iter().all(|name| {
                                    s.transfers.incoming.iter().any(|((bot, key), f)| {
                                        bot == b
                                            && key.starts_with("shared:")
                                            && f.complete
                                            && !f.failed
                                            && f.expected.is_some()
                                            && f.name == format!("agent-{name}")
                                            && std::fs::read(
                                                PathBuf::from(std::env::var_os("HOME").unwrap())
                                                    .join(name),
                                            )
                                            .is_ok_and(|bytes| bytes == *f.bytes)
                                    })
                                })
                            });
                            evidence.set(
                                if ok {
                                    "Agent 文件客户端逐字节核对通过"
                                } else {
                                    "Agent 文件客户端尚未核对通过"
                                }
                                .into(),
                            );
                            shared_receipt.control(
                                json!({"op":"clientEvidence","sharedDownloadBytesMatch":ok}),
                            );
                        },
                    ))
                    .child(crate::action_button(
                        "注入上传回执丢失",
                        "注入上传回执丢失",
                        move || fault.control(json!({"op":"armUploadAckLoss"})),
                    ))
                    .child(crate::action_button(
                        "核对客户端附件",
                        "核对客户端附件",
                        move || {
                            let s = state.get_untracked();
                            let ok = s.selected.as_ref().is_some_and(|b| {
                                ["qa-image.png", "qa-payload.bin"].iter().all(|name| {
                                    s.transfers.incoming.iter().any(|((bot, _), d)| {
                                        bot == b
                                            && d.complete
                                            && d.name == *name
                                            && std::fs::read(
                                                PathBuf::from(std::env::var_os("HOME").unwrap())
                                                    .join(name),
                                            )
                                            .is_ok_and(|bytes| bytes == *d.bytes)
                                    })
                                })
                            });
                            evidence.set(
                                if ok {
                                    "客户端附件逐字节核对通过"
                                } else {
                                    "客户端附件尚未核对通过"
                                }
                                .into(),
                            );
                            receipt.control(json!({"op":"clientEvidence","downloadBytesMatch":ok}));
                        },
                    )),
            )
            .child(dynamic(move || text(evidence.get()).text_xs()))
            .child(remote_chat_ui::surface(state, draft, dispatch))
            .into_element(),
    )
}
