use crate::chat_draft_store;
use codync_nshm::{SendOutcome, Snapshot, ThreadSelection, UploadFile};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

type Target = (String, String, String);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub text: String,
    pub files: Vec<UploadFile>,
    generation: u64,
}

impl Draft {
    fn edited(&mut self) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("thread draft generation exhausted");
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capabilities {
    pub talk: Option<bool>,
    pub files: Option<bool>,
    source: Option<String>,
}

impl Capabilities {
    pub fn read_only_reason(&self) -> Option<&'static str> {
        match self.talk {
            Some(true) => None,
            None => Some("Host 未提供此线程的可写能力，当前仅可阅读。"),
            Some(false) => Some(match self.source.as_deref() {
                Some("routine") => "此线程是例行任务的运行记录，仅可阅读。",
                Some("request") => "此线程是其他 Bot 的请求记录，仅可阅读。",
                _ => "Host 将此线程设为只读。",
            }),
        }
    }
}

pub fn capabilities(snapshot: &Snapshot, target: &ThreadSelection) -> Capabilities {
    let matches = |task: &&Value| {
        task["id"].as_str() == Some(target.task_id.as_str())
            && task["thread"].as_str() == Some(target.thread_id.as_str())
    };
    let parse = |task: &Value| Capabilities {
        talk: task["talk"].as_bool(),
        files: task["talkFiles"].as_bool(),
        source: task["source"]["kind"].as_str().map(str::to_owned),
    };
    if let Some(task) = snapshot
        .bots
        .iter()
        .find(|bot| bot.id == target.bot_id)
        .and_then(|bot| bot.config["work"].as_array())
        .and_then(|tasks| tasks.iter().find(matches))
    {
        return parse(task);
    }
    snapshot
        .page_data
        .get("threads")
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .and_then(|page| {
            page["threads"].as_array()?.iter().find_map(|task| {
                (task["botId"].as_str() == Some(target.bot_id.as_str()) && matches(&task))
                    .then(|| parse(task))
            })
        })
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    Offline,
    TargetChanged,
    ReadOnly,
    UnknownTalk,
    FilesDisabled,
    UnknownFiles,
    InvalidFiles,
    Empty,
    Sending,
    Unconfirmed,
}

impl Blocked {
    pub fn message(self) -> &'static str {
        match self {
            Self::Offline => "Host 未连接，线程草稿已保留。",
            Self::TargetChanged => "线程目标已变化，本次操作未发送。",
            Self::ReadOnly => "此线程仅可阅读，不能发送消息或添加附件。",
            Self::UnknownTalk => "Host 未提供此线程的可写能力，本次操作未发送。",
            Self::FilesDisabled => "此线程不允许附件；已留附件不会被丢弃，移除后可发送纯文本。",
            Self::UnknownFiles => "Host 未提供此线程的附件能力；已留附件不会被丢弃。",
            Self::InvalidFiles => "线程草稿中的附件已缺失或发生变化，请重新添加后再发送。",
            Self::Empty => "请输入线程消息或添加附件。",
            Self::Sending => "此线程消息正在提交，草稿可继续编辑。",
            Self::Unconfirmed => "此前发送结果未确认；请先核对线程历史，不要重复发送原消息。",
        }
    }
}

fn writable(snapshot: &Snapshot, target: &ThreadSelection) -> Result<Capabilities, Blocked> {
    if !snapshot.online {
        return Err(Blocked::Offline);
    }
    if snapshot.selected_thread.as_ref() != Some(target) {
        return Err(Blocked::TargetChanged);
    }
    let capabilities = capabilities(snapshot, target);
    match capabilities.talk {
        Some(true) => Ok(capabilities),
        Some(false) => Err(Blocked::ReadOnly),
        None => Err(Blocked::UnknownTalk),
    }
}

pub fn can_attach(snapshot: &Snapshot, target: &ThreadSelection) -> Result<(), Blocked> {
    match writable(snapshot, target)?.files {
        Some(true) => Ok(()),
        Some(false) => Err(Blocked::FilesDisabled),
        None => Err(Blocked::UnknownFiles),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Submission {
    target: ThreadSelection,
    draft: Draft,
    unconfirmed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThreadComposer {
    drafts: BTreeMap<Target, Draft>,
    submissions: BTreeMap<u64, Submission>,
    notices: BTreeMap<Target, &'static str>,
}

impl ThreadComposer {
    fn key(target: &ThreadSelection) -> Target {
        (
            target.bot_id.clone(),
            target.task_id.clone(),
            target.thread_id.clone(),
        )
    }

    pub fn draft(&self, target: &ThreadSelection) -> Draft {
        self.drafts
            .get(&Self::key(target))
            .cloned()
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub fn restore_text_if_missing(&mut self, target: &ThreadSelection, text: String) -> bool {
        let key = Self::key(target);
        if self.drafts.contains_key(&key) || text.is_empty() {
            return false;
        }
        self.drafts.insert(
            key,
            Draft {
                text,
                files: Vec::new(),
                generation: 0,
            },
        );
        true
    }

    pub fn restore_draft_if_missing(
        &mut self,
        target: &ThreadSelection,
        stored: chat_draft_store::Draft,
    ) -> bool {
        let key = Self::key(target);
        if self.drafts.contains_key(&key) || stored == chat_draft_store::Draft::default() {
            return false;
        }
        self.drafts.insert(
            key,
            Draft {
                text: stored.text,
                files: stored
                    .files
                    .iter()
                    .map(chat_draft_store::StoredFileReference::unverified_upload_reference)
                    .collect(),
                generation: 0,
            },
        );
        true
    }

    pub fn persisted_texts(&self) -> Vec<(ThreadSelection, String)> {
        self.drafts
            .iter()
            .filter(|((bot_id, task_id, thread_id), draft)| {
                !self.submissions.values().any(|submission| {
                    submission.target.bot_id == **bot_id
                        && submission.target.task_id == **task_id
                        && submission.target.thread_id == **thread_id
                        && submission.draft.text == draft.text
                })
            })
            .map(|((bot_id, task_id, thread_id), draft)| {
                (
                    ThreadSelection {
                        bot_id: bot_id.clone(),
                        task_id: task_id.clone(),
                        thread_id: thread_id.clone(),
                    },
                    draft.text.clone(),
                )
            })
            .collect()
    }

    pub fn persisted_drafts(&self) -> Vec<(ThreadSelection, chat_draft_store::Draft)> {
        self.drafts
            .iter()
            .filter(|((bot_id, task_id, thread_id), draft)| {
                !self.submissions.values().any(|submission| {
                    submission.target.bot_id == **bot_id
                        && submission.target.task_id == **task_id
                        && submission.target.thread_id == **thread_id
                        && submission.draft == **draft
                })
            })
            .map(|((bot_id, task_id, thread_id), draft)| {
                (
                    ThreadSelection {
                        bot_id: bot_id.clone(),
                        task_id: task_id.clone(),
                        thread_id: thread_id.clone(),
                    },
                    chat_draft_store::Draft {
                        text: draft.text.clone(),
                        files: draft
                            .files
                            .iter()
                            .map(chat_draft_store::StoredFileReference::from_upload)
                            .collect(),
                        reply_quote: None,
                    },
                )
            })
            .collect()
    }

    pub fn edit_text(&mut self, target: &ThreadSelection, text: String) {
        let draft = self.drafts.entry(Self::key(target)).or_default();
        draft.text = text;
        draft.edited();
    }

    pub fn add_files(
        &mut self,
        snapshot: &Snapshot,
        target: &ThreadSelection,
        files: Vec<UploadFile>,
    ) -> Result<(), Blocked> {
        can_attach(snapshot, target)?;
        let draft = self.drafts.entry(Self::key(target)).or_default();
        let previous_len = draft.files.len();
        for file in files {
            if !draft
                .files
                .iter()
                .any(|existing| existing.path == file.path)
            {
                draft.files.push(file);
            }
        }
        if draft.files.len() != previous_len {
            draft.edited();
        }
        Ok(())
    }

    pub fn remove_file(&mut self, target: &ThreadSelection, path: &Path) {
        let draft = self.drafts.entry(Self::key(target)).or_default();
        let previous_len = draft.files.len();
        draft.files.retain(|file| file.path != path);
        if draft.files.len() != previous_len {
            draft.edited();
        }
    }

    pub fn check_send(&self, snapshot: &Snapshot, target: &ThreadSelection) -> Result<(), Blocked> {
        let capabilities = writable(snapshot, target)?;
        let draft = self.draft(target);
        if draft.text.trim().is_empty() && draft.files.is_empty() {
            return Err(Blocked::Empty);
        }
        if !draft.files.is_empty() {
            match capabilities.files {
                Some(true) => {}
                Some(false) => return Err(Blocked::FilesDisabled),
                None => return Err(Blocked::UnknownFiles),
            }
            let references = draft
                .files
                .iter()
                .map(chat_draft_store::StoredFileReference::from_upload)
                .collect::<Vec<_>>();
            if chat_draft_store::validate_files_for_dispatch(&references).is_err() {
                return Err(Blocked::InvalidFiles);
            }
        }
        if let Some(submission) = self
            .submissions
            .values()
            .find(|submission| submission.target == *target)
        {
            if !submission.unconfirmed {
                return Err(Blocked::Sending);
            }
            return Err(Blocked::Unconfirmed);
        }
        Ok(())
    }

    pub fn send(
        &mut self,
        snapshot: &Snapshot,
        target: &ThreadSelection,
        dispatch: impl FnOnce(String, Vec<UploadFile>, ThreadSelection) -> u64,
    ) -> Result<u64, Blocked> {
        self.check_send(snapshot, target)?;
        let draft = self.draft(target);
        let id = dispatch(draft.text.clone(), draft.files.clone(), target.clone());
        self.submissions.insert(
            id,
            Submission {
                target: target.clone(),
                draft,
                unconfirmed: false,
            },
        );
        self.notices.remove(&Self::key(target));
        Ok(id)
    }

    pub fn pending_ids(&self) -> Vec<u64> {
        self.submissions.keys().copied().collect()
    }

    pub fn complete(&mut self, id: u64, succeeded: bool) {
        self.resolve(
            id,
            if succeeded {
                SendOutcome::Sent
            } else {
                SendOutcome::Unknown
            },
        );
    }

    pub fn consume(&mut self, snapshot: &Snapshot) -> Vec<u64> {
        let mut acknowledged = Vec::new();
        for id in self.pending_ids() {
            if let Some(receipt) = snapshot.send_receipts.get(&id) {
                if receipt.id == id
                    && receipt.bot_id == self.submissions[&id].target.thread_id
                    && self.resolve(id, receipt.outcome)
                {
                    acknowledged.push(id);
                }
            } else if let Some(succeeded) = snapshot.send_results.get(&id) {
                self.complete(id, *succeeded);
                if *succeeded {
                    acknowledged.push(id);
                }
            }
        }
        acknowledged
    }

    fn resolve(&mut self, id: u64, outcome: SendOutcome) -> bool {
        if outcome == SendOutcome::Sending {
            return false;
        }
        if outcome == SendOutcome::Unknown {
            if let Some(submission) = self.submissions.get_mut(&id) {
                submission.unconfirmed = true;
            }
            return false;
        }
        let Some(submission) = self.submissions.remove(&id) else {
            return false;
        };
        if outcome != SendOutcome::Sent {
            self.notices.insert(
                Self::key(&submission.target),
                match outcome {
                    SendOutcome::Rejected => "Host 已拒绝此线程消息；草稿已保留，可修正后重试。",
                    _ => "此线程消息尚未发送；草稿已保留，可重试。",
                },
            );
            return true;
        }
        self.notices.remove(&Self::key(&submission.target));
        let draft = self
            .drafts
            .entry(Self::key(&submission.target))
            .or_default();
        if draft.generation == submission.draft.generation {
            draft.text.clear();
            draft.files.clear();
            draft.edited();
        }
        true
    }

    pub fn delivery_notice(&self, target: &ThreadSelection) -> Option<&'static str> {
        if self
            .submissions
            .values()
            .any(|submission| submission.target == *target && !submission.unconfirmed)
        {
            Some(Blocked::Sending.message())
        } else if self
            .submissions
            .values()
            .any(|submission| submission.target == *target)
        {
            Some(Blocked::Unconfirmed.message())
        } else {
            self.notices.get(&Self::key(target)).copied()
        }
    }

    pub fn needs_review(&self, target: &ThreadSelection) -> bool {
        self.submissions
            .values()
            .any(|submission| submission.target == *target && submission.unconfirmed)
    }
}

#[cfg(test)]
#[path = "thread_composer_tests.rs"]
mod tests;
