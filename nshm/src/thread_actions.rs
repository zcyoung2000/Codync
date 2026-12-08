use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct TaskAttention {
    pub target: ThreadSelection,
    pub generation: u64,
    pub loading: bool,
    pub notice: String,
    pub entries: Vec<Message>,
}

pub fn task(snapshot: &Snapshot, target: &ThreadSelection) -> Option<Value> {
    task_by_id(snapshot, &target.bot_id, &target.task_id)
        .filter(|task| task["thread"].as_str().unwrap_or_default() == target.thread_id)
}

pub fn task_by_id(snapshot: &Snapshot, bot_id: &str, task_id: &str) -> Option<Value> {
    snapshot
        .bots
        .iter()
        .find(|bot| bot.id == bot_id)
        .and_then(|bot| bot.config["work"].as_array())
        .and_then(|tasks| tasks.iter().find(|task| task["id"] == task_id))
        .cloned()
        .or_else(|| {
            let page: Value = serde_json::from_str(snapshot.page_data.get("threads")?).ok()?;
            page["threads"]
                .as_array()?
                .iter()
                .find(|task| task["botId"] == bot_id && task["id"] == task_id)
                .cloned()
        })
}

pub fn rename_allowed(snapshot: &Snapshot, target: &ThreadSelection) -> Result<(), &'static str> {
    require_online(snapshot)?;
    let hello = snapshot
        .page_data
        .get("hello")
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok());
    if !hello.is_some_and(|hello| hello["renameThreads"] == true) {
        return Err("当前 Host 未确认支持重命名线程；请刷新能力后再试。");
    }
    let task = task(snapshot, target).ok_or("此工作任务已变化或移出列表，请刷新核对。")?;
    if matches!(task["source"]["kind"].as_str(), Some("routine" | "request")) {
        return Err("此线程由例行任务或其他 Bot 请求命名，不能在这里重命名。");
    }
    Ok(())
}

pub fn drop_allowed(snapshot: &Snapshot, target: &ThreadSelection) -> Result<(), &'static str> {
    require_online(snapshot)?;
    let task = task(snapshot, target).ok_or("此工作任务已变化或移出列表，请刷新核对。")?;
    if matches!(task["status"].as_str(), Some("working" | "needsYou")) {
        return Err("正在执行或等待处理的任务请先停止，再移出工作列表。");
    }
    if !matches!(
        task["status"].as_str(),
        Some("waiting" | "done" | "failed" | "stopped")
    ) {
        return Err("Host 尚未提供可移出的任务状态，请刷新核对。");
    }
    Ok(())
}

fn require_online(snapshot: &Snapshot) -> Result<(), &'static str> {
    if snapshot.online {
        Ok(())
    } else {
        Err("Host 未连接；本次操作未发送。")
    }
}

pub fn normalized_title(title: &str) -> Result<String, &'static str> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err("请输入线程名称。");
    }
    if title.chars().count() > 80 {
        return Err("线程名称最多 80 个字符。");
    }
    Ok(title)
}

pub(super) fn validate_lifecycle(
    snapshot: &Snapshot,
    method: &str,
    body: &mut Value,
) -> Result<(), &'static str> {
    let bot_id = body["botId"].as_str().ok_or("缺少所属 Bot ID")?;
    let task_id = body["taskId"].as_str().ok_or("缺少工作任务 ID")?;
    let task = task_by_id(snapshot, bot_id, task_id).ok_or("工作任务已不存在；本次操作未发送。")?;
    let target = ThreadSelection {
        bot_id: bot_id.into(),
        task_id: task_id.into(),
        thread_id: task["thread"].as_str().unwrap_or_default().into(),
    };
    match method {
        "renameWork" => {
            rename_allowed(snapshot, &target)?;
            body["title"] = json!(normalized_title(
                body["title"].as_str().unwrap_or_default()
            )?);
        }
        "dropWork" => drop_allowed(snapshot, &target)?,
        _ => unreachable!(),
    }
    Ok(())
}

pub(super) fn project_lifecycle(
    snapshot: &mut Snapshot,
    method: &str,
    body: &Value,
    previous_title: Option<&str>,
) {
    let bot_id = body["botId"].as_str().unwrap_or_default();
    let task_id = body["taskId"].as_str().unwrap_or_default();
    let title = task_by_id(snapshot, bot_id, task_id)
        .and_then(|task| task["title"].as_str().map(str::to_owned))
        .filter(|title| previous_title.is_some_and(|previous| title != previous))
        .map_or_else(|| body["title"].clone(), Value::String);
    let update = |tasks: &mut Vec<Value>| {
        if method == "dropWork" {
            tasks.retain(|task| task["id"] != task_id);
        } else {
            for task in tasks.iter_mut().filter(|task| task["id"] == task_id) {
                task["title"] = title.clone();
            }
        }
    };
    if let Some(bot) = snapshot.bots.iter_mut().find(|bot| bot.id == bot_id)
        && let Some(tasks) = bot.config["work"].as_array_mut()
    {
        update(tasks);
    }
    if let Some(raw) = snapshot.page_data.get_mut("threads")
        && let Ok(mut page) = serde_json::from_str::<Value>(raw)
        && let Some(tasks) = page["threads"].as_array_mut()
    {
        if method == "dropWork" {
            tasks.retain(|task| !(task["botId"] == bot_id && task["id"] == task_id));
        } else {
            for task in tasks
                .iter_mut()
                .filter(|task| task["botId"] == bot_id && task["id"] == task_id)
            {
                task["title"] = title.clone();
            }
        }
        *raw = page.to_string();
    }
    if snapshot
        .selected_thread
        .as_ref()
        .is_some_and(|target| target.bot_id == bot_id && target.task_id == task_id)
    {
        if method == "renameWork" {
            snapshot.thread_title = title.as_str().unwrap_or_default().into();
        } else {
            snapshot.thread_status = "dropped".into();
        }
    }
}

pub fn attention_allowed(
    snapshot: &Snapshot,
    target: &ThreadSelection,
) -> Result<(), &'static str> {
    require_online(snapshot)?;
    if snapshot.selected_thread.as_ref() != Some(target) {
        return Err("当前打开的线程已变化，请重新选择处理目标。");
    }
    if !snapshot
        .bots
        .iter()
        .any(|bot| bot.id == target.bot_id && bot.config["plain"] != true)
    {
        return Err("找不到此线程所属的 Bot 聊天。");
    }
    if task(snapshot, target).is_none_or(|task| task["status"] != "needsYou") {
        return Err("此任务已不再等待处理，请核对最新状态。");
    }
    Ok(())
}

fn pending(message: &Message) -> bool {
    if message.data["removed"] == true {
        return false;
    }
    let connection = &message.data["connectionRequest"];
    if !connection.is_null() {
        return connection["kind"] == "agent" && connection["status"] == "pending";
    }
    (message.kind == "permission" || message.data["decision"] == true)
        && message.data["status"] == "pending"
}

impl TaskAttention {
    pub fn card(&self) -> Option<&Message> {
        let newest = self
            .entries
            .iter()
            .filter(|message| pending(message))
            .max_by_key(|message| message.seq)?;
        if !newest.data["connectionRequest"].is_null() {
            self.entries
                .iter()
                .filter(|message| {
                    pending(message)
                        && message.data["connectionRequest"]["entryIds"]
                            .as_array()
                            .is_some_and(|ids| !ids.is_empty())
                })
                .max_by_key(|message| message.seq)
                .or(Some(newest))
        } else {
            Some(newest)
        }
    }
}

pub(super) fn observe_entry(snapshot: &mut Snapshot, entry: &Value) {
    if (entry["data"]["status"]
        .as_str()
        .is_some_and(|status| status != "pending")
        || entry["data"]["removed"] == true)
        && let Some(id) = entry["id"].as_str()
    {
        snapshot.task_attention_actions.remove(id);
    }
    let Some(attention) = snapshot.task_attention.as_mut() else {
        return;
    };
    if let Some(message) = task_entry(entry, &attention.target) {
        upsert_message_locked(&mut attention.entries, message);
    }
}

fn task_entry(entry: &Value, target: &ThreadSelection) -> Option<Message> {
    if entry["botId"] != target.bot_id || entry["data"]["task"] != target.task_id {
        return None;
    }
    if entry["kind"] != "permission"
        && entry["data"]["decision"] != true
        && entry["data"]["connectionRequest"].is_null()
    {
        return None;
    }
    Some(Message {
        id: entry["id"].as_str()?.into(),
        bot_id: target.bot_id.clone(),
        seq: entry["seq"].as_i64()?,
        rev: entry["rev"].as_i64().filter(|rev| *rev >= 0),
        kind: entry["kind"].as_str()?.into(),
        text: entry["data"]["text"].as_str().unwrap_or_default().into(),
        status: entry["data"]["status"].as_str().unwrap_or_default().into(),
        data: entry["data"].clone(),
    })
}

pub(super) fn load_attention(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    target: ThreadSelection,
) {
    let generation = {
        let mut current = state.lock().expect("state lock");
        if let Err(reason) = attention_allowed(&current, &target) {
            current.notice = reason.into();
            return;
        }
        let generation = current
            .task_attention
            .as_ref()
            .map_or(1, |attention| attention.generation.saturating_add(1));
        current.task_attention = Some(TaskAttention {
            target: target.clone(),
            generation,
            loading: true,
            notice: "正在定位此任务在 Bot 聊天中的待办卡…".into(),
            entries: Vec::new(),
        });
        generation
    };
    let result = (|| -> Result<(), String> {
        let token = read_token(config).ok_or("Host 凭据不可用；未加载待办。")?;
        let client = Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|error| error.to_string())?;
        let mut before = i64::MAX;
        for _page in 0..5 {
            let answer = api_call(
                &client,
                config,
                &token,
                "history",
                json!({"botId": target.bot_id, "beforeSeq": before, "limit": 100}),
            )?;
            let entries = answer["entries"]
                .as_array()
                .ok_or("Host 未返回有效历史列表。")?;
            let mut current = state.lock().expect("state lock");
            let Some(attention) = current.task_attention.as_mut().filter(|attention| {
                attention.generation == generation && attention.target == target
            }) else {
                return Ok(());
            };
            for entry in entries {
                if let Some(message) = task_entry(entry, &target)
                    && !attention.entries.iter().any(|live| live.id == message.id)
                {
                    attention.entries.push(message);
                }
            }
            if attention.card().is_some() {
                return Ok(());
            }
            let next = entries
                .iter()
                .filter_map(|entry| entry["seq"].as_i64())
                .min()
                .unwrap_or(before);
            if entries.len() < 100 || next >= before {
                break;
            }
            before = next;
        }
        Err("未找到此任务的待办卡（最多查找 500 条历史）；任务可能已处理，或待办在更早历史中。未发送任何决定。".into())
    })();
    let mut current = state.lock().expect("state lock");
    if let Some(attention) = current
        .task_attention
        .as_mut()
        .filter(|attention| attention.generation == generation && attention.target == target)
    {
        attention.loading = false;
        attention.notice = result
            .err()
            .unwrap_or_else(|| "仅显示此 Bot / 工作任务的待办；不会改变已打开线程或草稿。".into());
    }
    let terminal = current
        .task_attention
        .as_ref()
        .into_iter()
        .flat_map(|attention| &attention.entries)
        .filter(|entry| !pending(entry))
        .map(|entry| entry.id.clone())
        .collect::<Vec<_>>();
    for id in terminal {
        current.task_attention_actions.remove(&id);
    }
}

pub(super) fn handle_action(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    id: u64,
    target: ThreadSelection,
    method: String,
    body: Value,
) {
    let entry_id = body["entryId"].as_str().unwrap_or_default().to_owned();
    {
        let mut current = state.lock().expect("state lock");
        let valid = validate_attention_action(&current, &target, &method, &body).and_then(|()| {
            if current.task_attention_actions.contains_key(&entry_id) {
                Err("此待办已有待确认决定，请刷新核对，勿重复提交。")
            } else if current.task_attention_actions.len() >= MAX_TRACKED_API_ACTIONS {
                Err("待确认的线程待办过多，请先核对已有结果。")
            } else {
                Ok(())
            }
        });
        if let Err(reason) = valid {
            let notice = format!("处理线程待办未发送：{reason}");
            current.notice = notice.clone();
            insert_api_action_receipt(
                &mut current,
                id,
                "处理线程待办".into(),
                Some(target.bot_id),
                ApiActionOutcome::Rejected,
                notice,
            );
            return;
        }
        current.task_attention_actions.insert(entry_id.clone(), id);
    }
    api_action(config, state, method, body, "处理线程待办".into(), Some(id));
    let mut current = state.lock().expect("state lock");
    if current.api_action_receipts.get(&id).is_some_and(|receipt| {
        matches!(
            receipt.outcome,
            ApiActionOutcome::NotSent | ApiActionOutcome::Rejected
        )
    }) {
        current.task_attention_actions.remove(&entry_id);
    } else if current.task_attention_actions.get(&entry_id) == Some(&id)
        && let Some(receipt) = current.api_action_receipts.get_mut(&id)
        && receipt.outcome == ApiActionOutcome::Succeeded
    {
        receipt.outcome = ApiActionOutcome::Unknown;
        receipt.message =
            "Host 已接收决定，尚未观察到此待办的终态；请刷新核对，勿重复提交。".into();
        current.notice = receipt.message.clone();
    }
}

pub(super) fn validate_attention_action(
    snapshot: &Snapshot,
    target: &ThreadSelection,
    method: &str,
    body: &Value,
) -> Result<(), &'static str> {
    attention_allowed(snapshot, target)?;
    let card = snapshot
        .task_attention
        .as_ref()
        .filter(|attention| attention.target == *target)
        .and_then(TaskAttention::card)
        .ok_or("此任务没有可处理的待办卡，请刷新核对。")?;
    if body["entryId"] != card.id || !card.data["connectionRequest"].is_null() {
        return Err("待办卡已变化或需要登录处理；本次决定未发送。");
    }
    match method {
        "respondPermission" if card.kind == "permission" => {
            permission_action_target(snapshot, body)?;
        }
        "respondDecision" if card.data["decision"] == true => {
            if !card.data["choices"]
                .as_array()
                .is_some_and(|options| options.iter().any(|option| option == &body["option"]))
            {
                return Err("此选项不属于当前任务的待办卡。");
            }
        }
        _ => return Err("待办类型不匹配；本次决定未发送。"),
    }
    Ok(())
}

#[cfg(test)]
#[path = "thread_actions_tests.rs"]
mod tests;
