use super::*;

pub const LABEL: &str = "读取 Bot 当前配置";

#[derive(Clone, Debug, PartialEq)]
pub struct Observation {
    pub revision: i64,
    pub bot: Option<BotSummary>,
}

pub(super) fn execute(config: &Config, state: &Arc<Mutex<Snapshot>>, id: u64, bot_id: String) {
    let result = read(config, &bot_id);
    let mut current = state.lock().expect("state lock");
    if let Ok(observation) = &result
        && let Some(bot) = &observation.bot
        && let Some(existing) = current.bots.iter_mut().find(|row| row.id == bot_id)
        && let (Some(old_rev), Some(read_rev)) =
            (existing.config["rev"].as_i64(), bot.config["rev"].as_i64())
        && old_rev < read_rev
    {
        *existing = bot.clone();
    }
    let (outcome, message) = match &result {
        Ok(observation) if observation.bot.is_none() => (
            ApiActionOutcome::Succeeded,
            "本次 Host 完整快照中该 Bot 已删除或不存在；原操作结果仍未确认。".into(),
        ),
        Ok(_) => (
            ApiActionOutcome::Succeeded,
            "已重新读取 Host 当前设置；这不证明原操作成功。".into(),
        ),
        Err(reason) => (ApiActionOutcome::Unknown, format!("核对读取失败：{reason}")),
    };
    current.bot_config_reads.insert(id, result);
    insert_api_action_receipt(
        &mut current,
        id,
        LABEL.into(),
        Some(bot_id),
        outcome,
        message,
    );
}

fn read(config: &Config, bot_id: &str) -> Result<Observation, String> {
    if bot_id.is_empty() || !is_loopback_url(&config.base_url) {
        return Err("读取目标或本机 Host 地址无效".into());
    }
    let token = read_token(config).ok_or("无法读取 Host Token；请检查连接")?;
    let response = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|error| error.to_string())?
        .get(format!("{}/events?since=0&client=desktop", config.base_url))
        .header("Cache-Control", "no-cache")
        .bearer_auth(token)
        .send()
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let mut reader = BufReader::new(response.take(8 * 1024 * 1024));
    let mut line = String::new();
    let mut data = String::new();
    let mut remaining = None;
    let mut revision = 0;
    let mut target = None;
    loop {
        line.clear();
        if reader
            .read_line(&mut line)
            .map_err(|error| error.to_string())?
            == 0
        {
            return Err("Host 快照未完整结束；未使用缓存或旧事件代替".into());
        }
        if let Some(value) = line.strip_prefix("data:") {
            data.push_str(value.trim_start().trim_end_matches(['\r', '\n']));
            data.push('\n');
        } else if line.trim().is_empty() && !data.is_empty() {
            let event: Value =
                serde_json::from_str(data.trim()).map_err(|error| error.to_string())?;
            data.clear();
            let kind = event["type"]
                .as_str()
                .filter(|kind| !kind.is_empty())
                .ok_or("快照事件缺少类型，无法确认完整性")?;
            if remaining.is_none() {
                if kind != "hello" {
                    return Err("Host 新快照缺少 hello 边界".into());
                }
                revision = event["rev"]
                    .as_i64()
                    .filter(|rev| *rev >= 0)
                    .ok_or("快照 revision 无效")?;
                remaining = Some(
                    event["catchUp"]
                        .as_u64()
                        .filter(|count| *count <= 100_000)
                        .ok_or("快照 catchUp 无效")?,
                );
            } else {
                if kind == "hello" {
                    return Err("Host 快照边界重复".into());
                }
                if kind == "bot" {
                    let bot = &event["bot"];
                    let id = bot["id"]
                        .as_str()
                        .filter(|id| !id.is_empty())
                        .ok_or("Bot 事件缺少身份，无法确认目标是否存在")?;
                    let bot_rev = bot["rev"]
                        .as_i64()
                        .filter(|rev| *rev >= 0 && *rev <= revision)
                        .ok_or("Bot revision 与快照不匹配")?;
                    if event["rev"].as_i64() != Some(bot_rev) {
                        return Err("Bot 事件身份版本无效".into());
                    }
                    if bot.get("deleted").is_some_and(|value| !value.is_boolean()) {
                        return Err("Bot 删除状态格式无效".into());
                    }
                    if id == bot_id {
                        target = if bot["deleted"] == true {
                            None
                        } else {
                            Some(bot_from_value(bot).ok_or("Bot 数据无效")?)
                        };
                    }
                }
                remaining = remaining.map(|count| count.saturating_sub(1));
            }
            if remaining == Some(0) {
                return Ok(Observation {
                    revision,
                    bot: target,
                });
            }
        }
    }
}
