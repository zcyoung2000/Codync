use super::*;

pub const CAPACITY: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Target {
    pub bot_id: String,
    pub entry_id: String,
    pub seq: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    Toggle(String),
    Read,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    pub generation: u64,
    pub target: Target,
    pub operation: Operation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    CanonicalResponse,
    ExplicitFreshRead,
    LiveEvent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    pub target: Target,
    pub revision: i64,
    pub reactions: Vec<String>,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub outcome: ApiActionOutcome,
    pub observation: Option<Observation>,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub request: Request,
    pub completion: Option<Completion>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Channel {
    pub results: BTreeMap<u64, Slot>,
    pub observations: BTreeMap<Target, Observation>,
}

impl Channel {
    fn observe(&mut self, observation: Observation) {
        if self
            .observations
            .get(&observation.target)
            .is_some_and(|old| old.revision >= observation.revision)
        {
            return;
        }
        if self.observations.len() >= CAPACITY
            && !self.observations.contains_key(&observation.target)
        {
            let Some(key) = self
                .observations
                .keys()
                .find(|target| {
                    !self
                        .results
                        .values()
                        .any(|slot| &slot.request.target == *target)
                })
                .cloned()
            else {
                return;
            };
            self.observations.remove(&key);
        }
        self.observations
            .insert(observation.target.clone(), observation);
    }
}

pub fn eligible<'a>(snapshot: &'a Snapshot, target: &Target) -> Result<&'a Message, &'static str> {
    if !snapshot.online {
        return Err("Host 离线，反应操作未发送。");
    }
    let owner = snapshot
        .bots
        .iter()
        .find(|bot| bot.id == target.bot_id)
        .or_else(|| {
            snapshot
                .selected_thread
                .as_ref()
                .filter(|thread| thread.thread_id == target.bot_id)
                .and_then(|thread| snapshot.bots.iter().find(|bot| bot.id == thread.bot_id))
        })
        .ok_or("消息所属 Bot 已不存在。");
    let owner = owner?;
    if owner.config["deleted"] == true
        || owner.config["offline"] == true
        || owner.status == "offline"
    {
        return Err("消息所属 Bot 当前不可用。");
    }
    let message = snapshot
        .messages
        .iter()
        .chain(&snapshot.thread_messages)
        .find(|message| {
            message.id == target.entry_id
                && message.bot_id == target.bot_id
                && message.seq == target.seq
        })
        .ok_or("该消息已不在当前会话，操作未发送。")?;
    if target.bot_id.is_empty()
        || target.entry_id.is_empty()
        || target.entry_id.starts_with("local-")
        || target.seq < 0
        || message.data["removed"] == true
        || !(message.kind == "user" || (message.kind == "agent" && message.data["final"] == true))
    {
        return Err("仅已送达的用户消息或 Bot 最终回复可使用反应。");
    }
    Ok(message)
}

pub fn observation(entry: &Value, target: &Target, source: Source) -> Result<Observation, String> {
    if entry["id"].as_str() != Some(target.entry_id.as_str())
        || entry["botId"].as_str() != Some(target.bot_id.as_str())
        || entry["seq"].as_i64() != Some(target.seq)
        || entry["data"]["removed"] == true
        || !(entry["kind"] == "user"
            || (entry["kind"] == "agent" && entry["data"]["final"] == true))
    {
        return Err("Host 返回的反应消息身份或类型不匹配，未确认操作。".into());
    }
    let revision = entry["rev"]
        .as_i64()
        .filter(|rev| *rev >= 0)
        .ok_or("Host 未返回可比较的真实 entry.rev，未确认操作。")?;
    let reactions = match &entry["data"]["reactions"] {
        Value::Null => Vec::new(),
        Value::Array(values) if values.len() <= 8 => values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .filter(|emoji| !emoji.is_empty() && emoji.len() <= 32)
                    .map(str::to_owned)
                    .ok_or_else(|| "Host 反应列表格式无效。".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err("Host 反应列表格式无效。".into()),
    };
    Ok(Observation {
        target: target.clone(),
        revision,
        reactions,
        source,
    })
}

pub(super) fn enqueue(
    state: &Arc<Mutex<Snapshot>>,
    request: Request,
    dispatch: impl FnOnce(Request) -> bool,
) -> Result<u64, ApiActionAdmissionError> {
    {
        let mut current = state.lock().expect("state lock");
        if current.reaction_actions.results.len() >= CAPACITY {
            return Err(ApiActionAdmissionError::CapacityReached);
        }
        current.reaction_actions.results.insert(
            request.id,
            Slot {
                request: request.clone(),
                completion: None,
            },
        );
    }
    let id = request.id;
    if !dispatch(request) {
        let mut current = state.lock().expect("state lock");
        if let Some(slot) = current.reaction_actions.results.get_mut(&id) {
            slot.completion = Some(Completion {
                outcome: ApiActionOutcome::NotSent,
                observation: None,
                detail: "反应请求未进入命令队列。".into(),
            });
        }
    }
    Ok(id)
}

pub(super) fn observe_event(current: &mut Snapshot, entry: &Value) {
    let target = Target {
        bot_id: entry["botId"].as_str().unwrap_or_default().into(),
        entry_id: entry["id"].as_str().unwrap_or_default().into(),
        seq: entry["seq"].as_i64().unwrap_or(-1),
    };
    if (current.reaction_actions.observations.contains_key(&target)
        || current
            .reaction_actions
            .results
            .values()
            .any(|slot| slot.request.target == target))
        && let Ok(observed) = observation(entry, &target, Source::LiveEvent)
    {
        current.reaction_actions.observe(observed);
    }
}

pub(super) fn execute(config: &Config, state: &Arc<Mutex<Snapshot>>, request: Request) {
    let result = (|| {
        eligible(&state.lock().expect("state lock"), &request.target).map_err(|reason| {
            ApiCallError {
                outcome: ApiActionOutcome::NotSent,
                message: reason.into(),
            }
        })?;
        if !is_loopback_url(&config.base_url) {
            return Err(ApiCallError {
                outcome: ApiActionOutcome::NotSent,
                message: "反应仅使用已配置的本机 Host。".into(),
            });
        }
        let token = read_token(config).ok_or_else(|| ApiCallError {
            outcome: ApiActionOutcome::NotSent,
            message: "无法读取 Host 凭据，操作未发送。".into(),
        })?;
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|error| ApiCallError {
                outcome: ApiActionOutcome::NotSent,
                message: error.to_string(),
            })?;
        let (method, body, source) = match &request.operation {
            Operation::Toggle(emoji) => (
                "react",
                json!({"entryId":request.target.entry_id,"emoji":emoji}),
                Source::CanonicalResponse,
            ),
            Operation::Read => {
                let before = request
                    .target
                    .seq
                    .checked_add(1)
                    .ok_or_else(|| ApiCallError {
                        outcome: ApiActionOutcome::NotSent,
                        message: "消息序号无法用于有界核对。".into(),
                    })?;
                (
                    "history",
                    json!({"botId":request.target.bot_id,"beforeSeq":before,"limit":1}),
                    Source::ExplicitFreshRead,
                )
            }
        };
        let answer = api_call_classified(&client, config, &token, method, body)?;
        let entry = match request.operation {
            Operation::Toggle(_) => &answer["entry"],
            Operation::Read => answer["entries"]
                .as_array()
                .and_then(|entries| {
                    entries.iter().find(|entry| {
                        entry["id"].as_str() == Some(request.target.entry_id.as_str())
                    })
                })
                .ok_or_else(|| ApiCallError {
                    outcome: ApiActionOutcome::Unknown,
                    message: "本次有界历史读取未定位到原消息；不代表已删除，请保留未确认状态。"
                        .into(),
                })?,
        };
        observation(entry, &request.target, source).map_err(|message| ApiCallError {
            outcome: ApiActionOutcome::Unknown,
            message,
        })
    })();
    let completion = match result {
        Ok(observed) => Completion {
            outcome: ApiActionOutcome::Succeeded,
            observation: Some(observed),
            detail: match request.operation {
                Operation::Toggle(_) => "Host 已返回本次反应操作的消息状态。",
                Operation::Read => "已完成本次新读取；不证明原反应操作成功。",
            }
            .into(),
        },
        Err(error) => Completion {
            outcome: error.outcome,
            observation: None,
            detail: error.message,
        },
    };
    let mut current = state.lock().expect("state lock");
    if current
        .reaction_actions
        .results
        .get(&request.id)
        .is_some_and(|slot| slot.request == request)
    {
        if let Some(observed) = &completion.observation {
            current.reaction_actions.observe(observed.clone());
        }
        if let Some(slot) = current.reaction_actions.results.get_mut(&request.id) {
            slot.completion = Some(completion);
        }
    }
}

#[cfg(test)]
#[path = "reaction_actions_tests.rs"]
mod tests;
