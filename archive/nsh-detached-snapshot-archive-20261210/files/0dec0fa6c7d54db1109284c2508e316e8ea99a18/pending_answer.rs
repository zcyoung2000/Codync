use super::*;

pub const LABEL: &str = "回答待办问题";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub bot_id: String,
    pub task_id: Option<String>,
    pub entry_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub key: Key,
    pub question_version: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub id: u64,
    pub target: Target,
    pub nonce: String,
    pub expected_choice: String,
    pub outcome: ApiActionOutcome,
    pub in_flight: bool,
    pub notice: String,
    user_confirmed: bool,
    card_confirmed: bool,
}

pub fn accepts_own_words(card: &Message) -> bool {
    card.kind == "notice"
        && card.data["decision"] == true
        && card.data["status"] == "pending"
        && card.data["removed"] != true
        && card.data["thread"].is_null()
        && card.data["connectionRequest"].is_null()
        && matches!(card.data["ownWords"], Value::Null | Value::Bool(true))
        && card.data["question"]
            .as_str()
            .is_some_and(|question| !question.trim().is_empty())
        && (card.data["choices"].is_null()
            || card.data["choices"]
                .as_array()
                .is_some_and(|choices| choices.iter().all(Value::is_string)))
}

impl Target {
    pub fn from_card(card: &Message) -> Option<Self> {
        accepts_own_words(card).then(|| Self {
            key: Key {
                bot_id: card.bot_id.clone(),
                task_id: card.data["task"].as_str().map(str::to_owned),
                entry_id: card.id.clone(),
            },
            question_version: version(&card.data),
        })
    }
}

fn version(data: &Value) -> Value {
    json!({"question":data["question"],"choices":data["choices"],"ownWords":data["ownWords"],
        "thread":data["thread"],"task":data["task"],"connectionRequest":data["connectionRequest"]})
}

pub fn blocked(snapshot: &Snapshot, bot_id: &str) -> bool {
    snapshot.pending_answers.values().any(|answer| {
        answer.target.key.bot_id == bot_id
            && (answer.in_flight || answer.outcome == ApiActionOutcome::Unknown)
    })
}

fn current_card<'a>(snapshot: &'a Snapshot, target: &Target) -> Result<&'a Message, &'static str> {
    if !snapshot.online {
        return Err("Host 离线，回答未发送；草稿保留。");
    }
    if snapshot.selected_bot.as_deref() != Some(&target.key.bot_id)
        || !snapshot.bots.iter().any(|bot| bot.id == target.key.bot_id)
    {
        return Err("所属 Bot 已切换或不存在，回答未发送。");
    }
    let card = snapshot
        .messages
        .iter()
        .filter(|card| {
            card.bot_id == target.key.bot_id
                && card.kind == "notice"
                && card.data["decision"] == true
                && card.data["status"] == "pending"
                && card.data["thread"].is_null()
        })
        .max_by_key(|card| card.seq)
        .ok_or("问题已结束或删除，回答未发送。")?;
    if Target::from_card(card).as_ref() != Some(target) {
        return Err("问题、类型或版本已变化，请核对当前问题；回答未发送。");
    }
    Ok(card)
}

pub fn validate(snapshot: &Snapshot, target: &Target, text: &str) -> Result<String, &'static str> {
    let card = current_card(snapshot, target)?;
    if blocked(snapshot, &target.key.bot_id)
        || snapshot
            .task_attention_actions
            .contains_key(&target.key.entry_id)
    {
        return Err("此 Bot 已有待确认回答；不能改字或切问题盲目重发。");
    }
    let text = text.trim();
    if text.is_empty() || text.starts_with('/') {
        return Err("请输入非空回答；问题输入不会执行斜杠命令。");
    }
    let choices = card.data["choices"]
        .as_array()
        .map_or(&[][..], |choices| choices.as_slice());
    let choice = choices
        .iter()
        .filter_map(Value::as_str)
        .find(|choice| choice.to_lowercase() == text.to_lowercase())
        .or_else(|| {
            text.parse::<usize>()
                .ok()
                .and_then(|position| position.checked_sub(1))
                .and_then(|position| choices.get(position))
                .and_then(Value::as_str)
        })
        .unwrap_or(text);
    Ok(choice.to_owned())
}

fn publish(snapshot: &mut Snapshot, id: u64) {
    let Some(answer) = snapshot.pending_answers.get(&id) else {
        return;
    };
    let (bot, outcome, notice) = (
        answer.target.key.bot_id.clone(),
        answer.outcome,
        answer.notice.clone(),
    );
    if snapshot.api_action_reservations.contains(&id)
        || snapshot.api_action_receipts.contains_key(&id)
    {
        insert_api_action_receipt(snapshot, id, LABEL.into(), Some(bot), outcome, notice);
    }
}

pub(super) fn observe_entry(snapshot: &mut Snapshot, entry: &Value) {
    let mut changed = Vec::new();
    for answer in snapshot.pending_answers.values_mut() {
        if entry["botId"].as_str() != Some(&answer.target.key.bot_id) {
            continue;
        }
        if entry["id"] == answer.target.key.entry_id {
            answer.card_confirmed = entry["data"]["status"] == "answered"
                && entry["data"]["selected"] == answer.expected_choice
                && entry["data"]["removed"] != true
                && entry["kind"] == "notice"
                && entry["data"]["decision"] == true
                && version(&entry["data"]) == answer.target.question_version;
        }
        if entry["kind"] == "user" && entry["data"]["clientNonce"] == answer.nonce {
            answer.user_confirmed = entry["data"]["decisionId"] == answer.target.key.entry_id
                && entry["data"]["decisionChoice"] == answer.expected_choice
                && entry["data"]["from"] == "decision"
                && entry["data"]["status"] == "sent"
                && entry["data"]["removed"] != true
                && entry["data"]["thread"].is_null()
                && entry["data"]["task"].is_null();
        }
        if answer.user_confirmed && answer.card_confirmed {
            answer.outcome = ApiActionOutcome::Succeeded;
            answer.notice = "Host 事件已确认此回答归属本问题且问题已回答。".into();
            changed.push(answer.id);
        }
    }
    for id in changed {
        publish(snapshot, id);
    }
}

pub(super) fn execute(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    id: u64,
    target: Target,
    text: String,
) {
    let expected = {
        let current = state.lock().expect("state lock");
        validate(&current, &target, &text)
    };
    let expected = match expected {
        Ok(expected) => expected,
        Err(reason) => {
            let mut current = state.lock().expect("state lock");
            insert_api_action_receipt(
                &mut current,
                id,
                LABEL.into(),
                Some(target.key.bot_id),
                ApiActionOutcome::NotSent,
                reason.into(),
            );
            return;
        }
    };
    let transport = read_token(config)
        .ok_or("未读取到隔离/本机 Host 凭据，回答未发送。".to_owned())
        .and_then(|token| {
            Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                .build()
                .map(|client| (token, client))
                .map_err(|error| format!("HTTP 客户端未就绪，回答未发送：{error}"))
        });
    let (token, client) = match transport {
        Ok(transport) => transport,
        Err(reason) => {
            let mut current = state.lock().expect("state lock");
            insert_api_action_receipt(
                &mut current,
                id,
                LABEL.into(),
                Some(target.key.bot_id),
                ApiActionOutcome::NotSent,
                reason,
            );
            return;
        }
    };
    let nonce = format!("nsh-question-{}", uuid::Uuid::new_v4());
    {
        let mut current = state.lock().expect("state lock");
        if let Err(reason) = validate(&current, &target, &text) {
            insert_api_action_receipt(
                &mut current,
                id,
                LABEL.into(),
                Some(target.key.bot_id),
                ApiActionOutcome::NotSent,
                reason.into(),
            );
            return;
        }
        if current.pending_answers.len() >= MAX_TRACKED_API_ACTIONS {
            insert_api_action_receipt(
                &mut current,
                id,
                LABEL.into(),
                Some(target.key.bot_id),
                ApiActionOutcome::NotSent,
                "待核对回答已达上限，本次未发送。".into(),
            );
            return;
        }
        current.pending_answers.insert(
            id,
            Answer {
                id,
                target: target.clone(),
                nonce: nonce.clone(),
                expected_choice: expected,
                outcome: ApiActionOutcome::Unknown,
                in_flight: true,
                notice: "正在提交回答；等待当前问题的精确事件确认。".into(),
                user_confirmed: false,
                card_confirmed: false,
            },
        );
    }
    let result = api_call_classified(
        &client,
        config,
        &token,
        "send",
        json!({
            "botId":target.key.bot_id,"text":text.trim(),"clientNonce":nonce
        }),
    );
    let mut current = state.lock().expect("state lock");
    if let Ok(response) = &result
        && let Some(entry) = response.get("entry")
    {
        observe_entry(&mut current, entry);
    }
    if let Some(answer) = current.pending_answers.get_mut(&id) {
        answer.in_flight = false;
        if answer.outcome != ApiActionOutcome::Succeeded {
            answer.outcome = result
                .as_ref()
                .err()
                .map_or(ApiActionOutcome::Unknown, |error| error.outcome);
            answer.notice = match &result {
                Err(error) if matches!(error.outcome, ApiActionOutcome::NotSent | ApiActionOutcome::Rejected) =>
                    format!("回答未被提交：{}。草稿保留，可修正后重试。", error.message),
                _ => "回答结果尚未确认；即使消息已发送，也不等于已回答此问题。草稿保留，请核对当前问题和聊天记录，不自动重发。".into(),
            };
        }
    }
    publish(&mut current, id);
}

pub(super) fn acknowledge(snapshot: &mut Snapshot, id: u64) {
    if snapshot
        .pending_answers
        .get(&id)
        .is_some_and(|answer| !answer.in_flight && answer.outcome != ApiActionOutcome::Unknown)
    {
        snapshot.pending_answers.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(data: Value) -> Message {
        Message {
            id: "question".into(),
            bot_id: "owner".into(),
            seq: 10,
            kind: "notice".into(),
            text: "A question".into(),
            status: "pending".into(),
            data,
        }
    }

    #[test]
    fn main_chat_question_accepts_official_legacy_and_explicit_own_words() {
        for own_words in [Value::Null, json!(true)] {
            assert!(accepts_own_words(&question(json!({
                "decision":true,"status":"pending","question":"Which result?",
                "choices":[],"ownWords":own_words
            }))));
        }
    }

    #[test]
    fn choices_only_and_thread_cards_never_offer_free_text() {
        for extra in [
            json!({"ownWords":false}),
            json!({"thread":{"id":"thread","taskId":"task"}}),
        ] {
            let mut data = json!({"decision":true,"status":"pending","question":"Which result?","choices":["A","B"]});
            data.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            assert!(!accepts_own_words(&question(data)));
        }
    }
}

#[cfg(test)]
#[path = "pending_answer_tests.rs"]
mod protocol_tests;
