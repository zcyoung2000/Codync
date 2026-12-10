use codync_nshm::{BotSummary, Snapshot};
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    owner_bot_id: Option<String>,
    folder: Option<String>,
}

impl Choices {
    pub fn select_bot(&mut self, bot_id: Option<String>) {
        if self.owner_bot_id != bot_id {
            self.owner_bot_id = bot_id;
            self.folder = None;
        }
    }

    pub fn folder(&self) -> Option<&str> {
        self.folder.as_deref()
    }

    pub fn choose_folder(
        &mut self,
        bot_id: &str,
        folder: Option<String>,
    ) -> Result<(), &'static str> {
        if self.owner_bot_id.as_deref() != Some(bot_id) {
            return Err("线程工作目录选择已过期，请重新选择 Bot。");
        }
        self.folder = folder;
        Ok(())
    }

    pub fn available_folders<'a>(
        snapshot: &'a Snapshot,
        bot_id: &str,
    ) -> Result<Vec<&'a str>, &'static str> {
        let hello = hello(snapshot).ok_or("Host 线程能力尚未就绪。")?;
        if hello["projects"] != true {
            return Err("当前 Host 未提供线程工作目录选择能力。");
        }
        let bot = snapshot
            .bots
            .iter()
            .find(|bot| bot.id == bot_id)
            .ok_or("所选 Bot 已不存在，请刷新后重试。")?;
        let mut folders = Vec::new();
        if let Some(projects) = bot.config["projects"].as_array() {
            folders.extend(
                projects
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|path| !path.trim().is_empty()),
            );
        }
        if let Some(cwd) = bot.config["cwd"]
            .as_str()
            .filter(|path| !path.trim().is_empty())
            && !folders.contains(&cwd)
        {
            folders.push(cwd);
        }
        Ok(folders)
    }

    pub fn setup(&self, snapshot: &Snapshot, bot_id: &str) -> Result<Value, &'static str> {
        if self.owner_bot_id.as_deref() != Some(bot_id) {
            return Err("线程设置目标已变化，请重新选择工作目录。");
        }
        let Some(folder) = self.folder.as_deref() else {
            return Ok(Value::Null);
        };
        if !snapshot.online {
            return Err("Host 未连接；无法核对线程工作目录。");
        }
        if !Self::available_folders(snapshot, bot_id)?.contains(&folder) {
            return Err("该工作目录不属于当前 Bot，请重新选择。");
        }
        Ok(json!({"cwd": folder}))
    }
}

fn hello(snapshot: &Snapshot) -> Option<Value> {
    snapshot
        .page_data
        .get("hello")
        .and_then(|raw| serde_json::from_str(raw).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snapshot() -> Snapshot {
        Snapshot {
            online: true,
            page_data: [(
                "hello".into(),
                json!({"startThread": true, "projects": true}).to_string(),
            )]
            .into(),
            bots: vec![BotSummary {
                id: "bot-a".into(),
                name: "A".into(),
                backend: "claude".into(),
                status: "idle".into(),
                activity: String::new(),
                unread: 0,
                config: json!({"cwd":"/home/a","projects":["/work/one","/work/two"]}),
            }],
            ..Snapshot::default()
        }
    }

    #[test]
    fn setup_omits_unmodified_bot_defaults_and_sends_only_a_current_project() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        assert_eq!(choices.setup(&snapshot, "bot-a").unwrap(), Value::Null);
        choices
            .choose_folder("bot-a", Some("/work/two".into()))
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap(),
            json!({"cwd":"/work/two"})
        );
    }

    #[test]
    fn setup_rejects_offline_stale_and_foreign_folder_choices() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_folder("bot-a", Some("/work/one".into()))
            .unwrap();
        let mut offline = snapshot.clone();
        offline.online = false;
        assert!(choices.setup(&offline, "bot-a").is_err());
        assert!(choices.setup(&snapshot, "other-bot").is_err());
        assert!(
            choices
                .choose_folder("other-bot", Some("/tmp".into()))
                .is_err()
        );
        let mut changed = snapshot.clone();
        changed.bots[0].config["projects"] = json!(["/work/other"]);
        assert!(choices.setup(&changed, "bot-a").is_err());
    }

    #[test]
    fn selecting_another_bot_discards_prior_folder_and_missing_capability_refuses_override() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_folder("bot-a", Some("/work/one".into()))
            .unwrap();
        choices.select_bot(Some("bot-b".into()));
        assert_eq!(choices.folder(), None);
        let mut unsupported = snapshot;
        unsupported
            .page_data
            .insert("hello".into(), json!({"startThread":true}).to_string());
        assert!(Choices::available_folders(&unsupported, "bot-a").is_err());
    }
}
