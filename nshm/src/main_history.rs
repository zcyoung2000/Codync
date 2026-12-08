use super::*;
use std::collections::VecDeque;

const UPDATE_JOURNAL_CAPACITY: usize = 32;
const UPDATE_ENTRY_LIMIT: usize = 16 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateJournal {
    through: u64,
    dropped_through: u64,
    records: VecDeque<Value>,
    overflowed: bool,
}

impl UpdateJournal {
    pub fn through(&self) -> u64 {
        self.through
    }

    pub fn observe_entry(&mut self, entry: &Value) {
        let bot_id = entry["botId"].as_str().filter(|id| !id.is_empty());
        let Some(bot_id) = bot_id else {
            self.push(json!({"botId":null,"kind":"invalidate"}));
            return;
        };
        let Some(id) = entry["id"].as_str().filter(|id| !id.is_empty()) else {
            self.push(json!({"botId":bot_id,"kind":"invalidate"}));
            return;
        };
        let Some(seq) = entry["seq"].as_i64().filter(|seq| *seq > 0) else {
            self.push(json!({"botId":bot_id,"kind":"invalidate"}));
            return;
        };

        let change = if entry["data"]["removed"] == true {
            Some(json!({"botId":bot_id,"kind":"remove","id":id,"seq":seq,
                "rev":entry["rev"].as_i64().filter(|rev| *rev >= 0)}))
        } else if let Some(message) = crate::message_from_entry(entry) {
            let value = json!({"id":message.id,"botId":message.bot_id,"seq":message.seq,
                "rev":message.rev,"kind":message.kind,"text":message.text,
                "status":message.status,"data":message.data});
            if serde_json::to_vec(&value).is_ok_and(|bytes| bytes.len() <= UPDATE_ENTRY_LIMIT) {
                Some(json!({"botId":bot_id,"kind":"upsert","entry":value}))
            } else {
                Some(json!({"botId":bot_id,"kind":"invalidate"}))
            }
        } else if matches!(entry["kind"].as_str(), Some("user" | "agent" | "permission" | "notice")) {
            Some(json!({"botId":bot_id,"kind":"remove","id":id,"seq":seq,
                "rev":entry["rev"].as_i64().filter(|rev| *rev >= 0)}))
        } else {
            None
        };

        if let Some(change) = change {
            self.push(change);
        }
    }

    pub fn project(&self) -> Value {
        json!({"through":self.through.to_string(),
            "droppedThrough":self.dropped_through.to_string(),
            "overflowed":self.overflowed,"records":self.records})
    }

    fn push(&mut self, mut record: Value) {
        let Some(sequence) = self.through.checked_add(1) else {
            self.overflowed = true;
            self.records.clear();
            self.dropped_through = u64::MAX;
            return;
        };
        self.through = sequence;
        record["sequence"] = sequence.to_string().into();
        if !serde_json::to_vec(&record).is_ok_and(|bytes| bytes.len() <= UPDATE_ENTRY_LIMIT) {
            let bot_id = record["botId"].as_str().filter(|id| !id.is_empty() && id.len() <= 200);
            record = json!({"sequence":sequence.to_string(),"botId":bot_id,"kind":"invalidate"});
        }
        if self.records.len() == UPDATE_JOURNAL_CAPACITY
            && let Some(dropped) = self.records.pop_front()
        {
            self.dropped_through = dropped["sequence"]
                .as_str()
                .and_then(|value| value.parse().ok())
                .unwrap_or(sequence);
        }
        self.records.push_back(record);
    }
}

pub(super) fn stale_main_entry(snapshot: &Snapshot, entry: &Value) -> bool {
    if snapshot.selected_bot.as_deref() != entry["botId"].as_str() {
        return false;
    }
    let incoming = entry["rev"].as_i64();
    let removed_revision = entry["id"].as_str()
        .and_then(|id| snapshot.main_history.removed_revisions.get(id));
    let was_removed = entry["id"].as_str().is_some_and(|id| snapshot.main_history.removed(id));
    if was_removed && removed_revision.is_none() {
        return true;
    }
    if removed_revision.is_some_and(|revision| incoming.is_none_or(|incoming| *revision > incoming)) {
        return true;
    }
    snapshot.messages.iter().chain(&snapshot.trace_messages).any(|held| {
        Some(held.id.as_str()) == entry["id"].as_str()
            && Some(held.bot_id.as_str()) == entry["botId"].as_str()
            && held.rev.is_some_and(|revision| incoming.is_none_or(|incoming| revision > incoming))
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MainHistory {
    pub bot_id: Option<String>,
    pub window_id: Option<u64>,
    pub before_seq: i64,
    pub initial_loading: bool,
    pub loading: bool,
    pub exhausted: bool,
    pub error: Option<String>,
    generation: u64,
    serial: u64,
    removed: BTreeSet<String>,
    removed_revisions: BTreeMap<String, i64>,
    observed: BTreeSet<String>,
}

impl Default for MainHistory {
    fn default() -> Self {
        Self {
            bot_id: None,
            window_id: None,
            before_seq: i64::MAX,
            initial_loading: false,
            loading: false,
            exhausted: false,
            error: None,
            generation: 0,
            serial: 0,
            removed: BTreeSet::new(),
            removed_revisions: BTreeMap::new(),
            observed: BTreeSet::new(),
        }
    }
}

impl MainHistory {
    pub fn initial(bot_id: String, generation: u64) -> Self {
        Self {
            bot_id: Some(bot_id),
            generation,
            initial_loading: true,
            ..Self::default()
        }
    }

    pub fn belongs_to_main_chat(&self, snapshot: &Snapshot) -> bool {
        self.bot_id.is_some()
            && self.bot_id == snapshot.selected_bot
            && self.generation == snapshot.history_request_generation
    }

    pub fn can_load(&self, snapshot: &Snapshot) -> bool {
        self.belongs_to_main_chat(snapshot)
            && snapshot.online
            && !self.initial_loading
            && !self.loading
            && !self.exhausted
    }

    pub(super) fn finish_initial(&mut self, answer: &Value) {
        self.initial_loading = false;
        match page_boundary(answer, self.bot_id.as_deref().unwrap_or_default(), i64::MAX) {
            Ok((before, exhausted)) => {
                self.window_id = Some(self.generation);
                self.before_seq = before;
                self.exhausted = exhausted;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    pub(super) fn removed(&self, id: &str) -> bool {
        self.removed.contains(id)
    }

    pub(super) fn restore_after_selection(
        &mut self,
        live: &Self,
        same_chat: bool,
        generation: u64,
    ) {
        self.generation = generation;
        self.loading = false;
        self.initial_loading = false;
        if same_chat {
            self.removed.retain(|id| !live.observed.contains(id));
            self.removed.extend(live.removed.iter().cloned());
            self.removed_revisions.retain(|id, _| !live.observed.contains(id));
            self.removed_revisions.extend(live.removed_revisions.iter().map(|(id, revision)| (id.clone(), *revision)));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OlderRequest {
    bot_id: String,
    generation: u64,
    serial: u64,
    before_seq: i64,
}

fn current_request(current: &Snapshot, request: &OlderRequest) -> bool {
    current.main_history.belongs_to_main_chat(current)
        && current.selected_bot.as_deref() == Some(request.bot_id.as_str())
        && current.main_history.generation == request.generation
        && current.main_history.serial == request.serial
        && current.main_history.before_seq == request.before_seq
        && current.main_history.loading
}

pub(super) fn enqueue(
    state: &Arc<Mutex<Snapshot>>,
    target: Option<(&str, u64)>,
    dispatch: impl FnOnce(OlderRequest) -> bool,
) -> bool {
    let request = {
        let mut current = state.lock().expect("state lock");
        if !current.main_history.can_load(&current)
            || target.is_some_and(|(bot, generation)| {
                current.selected_bot.as_deref() != Some(bot)
                    || current.history_request_generation != generation
            })
        {
            return false;
        }
        let history = &mut current.main_history;
        history.serial = history.serial.wrapping_add(1);
        history.loading = true;
        history.error = None;
        OlderRequest {
            bot_id: history.bot_id.clone().expect("selected history Bot"),
            generation: history.generation,
            serial: history.serial,
            before_seq: history.before_seq,
        }
    };
    if dispatch(request.clone()) {
        true
    } else {
        fail(state, &request, "历史请求未发送；请重试。".into());
        false
    }
}

pub(super) fn page_boundary(
    answer: &Value,
    bot_id: &str,
    before: i64,
) -> Result<(i64, bool), String> {
    let entries = answer["entries"]
        .as_array()
        .ok_or("Host 未返回有效的历史 entries。")?;
    let mut next = before;
    for entry in entries {
        let seq = entry["seq"]
            .as_i64()
            .filter(|seq| *seq > 0 && *seq < before);
        if entry["botId"].as_str() != Some(bot_id)
            || entry["id"].as_str().is_none_or(str::is_empty)
            || seq.is_none()
        {
            return Err("Host 历史的 Bot、消息身份或分页游标不匹配；原消息已保留。".into());
        }
        next = next.min(seq.expect("validated sequence"));
    }
    let exhausted = match answer.get("hasMore") {
        Some(Value::Bool(false)) => true,
        Some(Value::Bool(true)) if entries.is_empty() => {
            return Err("Host 声明仍有历史但返回空页；请重试。".into());
        }
        Some(Value::Bool(true)) => false,
        None | Some(Value::Null) => entries.is_empty(),
        _ => return Err("Host 返回的历史 hasMore 无效；请重试。".into()),
    };
    Ok((next, exhausted))
}

fn fail(state: &Arc<Mutex<Snapshot>>, request: &OlderRequest, error: String) {
    let mut current = state.lock().expect("state lock");
    if current_request(&current, request) {
        current.main_history.loading = false;
        current.main_history.error = Some(error);
    }
}

pub(super) fn load(config: &Config, state: &Arc<Mutex<Snapshot>>, request: OlderRequest) {
    if !current_request(&state.lock().expect("state lock"), &request) {
        return;
    }
    let result = (|| {
        let token = read_token(config).ok_or("缺少 Host 凭据；连接后可重试。")?;
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|error| error.to_string())?;
        let answer = api_call(
            &client,
            config,
            &token,
            "history",
            json!({"botId":request.bot_id,"beforeSeq":request.before_seq,"limit":200}),
        )?;
        let (before, exhausted) = page_boundary(&answer, &request.bot_id, request.before_seq)?;
        Ok::<_, String>((answer, before, exhausted))
    })();
    let (answer, before, exhausted) = match result {
        Ok(result) => result,
        Err(error) => {
            fail(state, &request, format!("加载更早消息失败：{error}"));
            return;
        }
    };
    let mut current = state.lock().expect("state lock");
    if !current_request(&current, &request) {
        return;
    }
    let entries = answer["entries"].as_array().expect("validated page");
    let mut messages = Vec::new();
    let mut traces = Vec::new();
    for message in entries.iter().filter_map(message_from_entry) {
        upsert_message_locked(&mut messages, message);
    }
    for trace in entries.iter().filter_map(trace_message_from_entry) {
        upsert_message_locked(&mut traces, trace);
    }
    let mut removed: BTreeSet<_> = entries
        .iter()
        .filter(|entry| entry["data"]["removed"] == true)
        .filter_map(|entry| entry["id"].as_str().map(str::to_owned))
        .collect();
    for message in std::mem::take(&mut current.messages) {
        removed.remove(&message.id);
        upsert_message_locked(&mut messages, message);
    }
    for message in std::mem::take(&mut current.trace_messages) {
        if message.data["removed"] != true {
            removed.remove(&message.id);
        }
        upsert_message_locked(&mut traces, message);
    }
    messages.retain(|message| {
        !removed.contains(&message.id)
            && !current.main_history.removed(&message.id)
            && !traces
                .iter()
                .any(|trace| trace.id == message.id && trace.data["removed"] == true)
    });
    messages.sort_by_key(|message| message.seq);
    traces.sort_by_key(|message| message.seq);
    current.messages = messages;
    current.trace_messages = traces;
    current.main_history.before_seq = before;
    current.main_history.exhausted = exhausted;
    current.main_history.loading = false;
    current.main_history.error = None;
}

pub(super) fn observe_entry(current: &mut Snapshot, entry: &Value) {
    if current.main_history.bot_id.is_some()
        && entry["botId"].as_str() == current.main_history.bot_id.as_deref()
        && let Some(id) = entry["id"].as_str()
    {
        current.main_history.observed.insert(id.into());
        if entry["data"]["removed"] == true {
            current.main_history.removed.insert(id.into());
            if let Some(revision) = entry["rev"].as_i64().filter(|revision| *revision >= 0) {
                current.main_history.removed_revisions.insert(id.into(), revision);
            }
        } else {
            current.main_history.removed.remove(id);
            current.main_history.removed_revisions.remove(id);
        }
    }
}
