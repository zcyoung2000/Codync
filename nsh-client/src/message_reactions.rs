use codync_nshm::reaction_actions::{self, Observation, Operation, Source, Target};
use codync_nshm::{ApiActionAdmissionError, ApiActionOutcome, Message, Snapshot};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Pending {
    id: u64,
    generation: u64,
    emoji: String,
    unknown: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Review {
    id: u64,
    generation: u64,
    selection: u64,
    observation: Option<Observation>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Row {
    generation: u64,
    pending: Option<Pending>,
    review: Option<Review>,
    notice: String,
    unconfirmed: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    rows: BTreeMap<Target, Row>,
}

pub fn target(message: &Message) -> Target {
    Target {
        bot_id: message.bot_id.clone(),
        entry_id: message.id.clone(),
        seq: message.seq,
    }
}

impl Actions {
    fn make_room(&mut self, target: &Target) {
        if self.rows.len() >= reaction_actions::CAPACITY
            && !self.rows.contains_key(target)
            && let Some(key) = self
                .rows
                .iter()
                .find(|(_, row)| row.pending.is_none())
                .map(|(key, _)| key.clone())
        {
            self.rows.remove(&key);
        }
    }

    pub fn report(&mut self, target: &Target, reason: String) {
        self.make_room(target);
        if self.rows.contains_key(target) || self.rows.len() < reaction_actions::CAPACITY {
            self.rows.entry(target.clone()).or_default().notice = reason;
        }
    }

    pub fn can_toggle(&self, snapshot: &Snapshot, target: &Target) -> Result<(), &'static str> {
        reaction_actions::eligible(snapshot, target)?;
        if let Some(pending) = self.rows.get(target).and_then(|row| row.pending.as_ref()) {
            return Err(if pending.unknown {
                "此消息的反应结果仍未确认，请先核对当前状态。"
            } else {
                "此消息的反应仍在提交，请等待本次结果。"
            });
        }
        if self.rows.len() >= reaction_actions::CAPACITY
            && !self.rows.contains_key(target)
            && self.rows.values().all(|row| row.pending.is_some())
        {
            return Err("反应会话数量已达上限，已有未确认状态已保留。");
        }
        Ok(())
    }

    pub fn submit(
        &mut self,
        snapshot: &Snapshot,
        target: &Target,
        emoji: &str,
        dispatch: impl FnOnce(Target, Operation, u64) -> Result<u64, ApiActionAdmissionError>,
    ) -> Result<(), String> {
        self.can_toggle(snapshot, target)?;
        if !["👍", "❤️", "🎉", "👀"].contains(&emoji)
            && !self
                .reactions(snapshot, target)
                .iter()
                .any(|existing| existing == emoji)
        {
            return Err("此表情不在当前可操作列表。".into());
        }
        self.make_room(target);
        if self.rows.len() >= reaction_actions::CAPACITY && !self.rows.contains_key(target) {
            return Err("反应会话数量已达上限，已有未确认操作已保留。".into());
        }
        let row = self.rows.entry(target.clone()).or_default();
        let generation = row.generation.saturating_add(1);
        let id = dispatch(target.clone(), Operation::Toggle(emoji.into()), generation)
            .map_err(|error| error.message())?;
        row.generation = generation;
        row.pending = Some(Pending {
            id,
            generation,
            emoji: emoji.into(),
            unknown: false,
        });
        row.review = None;
        row.notice = "正在更新此消息的反应…".into();
        Ok(())
    }

    pub fn consume(&mut self, snapshot: &Snapshot) -> Vec<u64> {
        let mut acknowledged = Vec::new();
        for (id, slot) in &snapshot.reaction_actions.results {
            let Some(completion) = &slot.completion else {
                continue;
            };
            acknowledged.push(*id);
            let request = &slot.request;
            if request.id != *id {
                continue;
            }
            let Some(row) = self.rows.get_mut(&request.target) else {
                continue;
            };
            let Some(pending) = &mut row.pending else {
                continue;
            };
            if pending.generation != request.generation || row.generation != request.generation {
                continue;
            }
            match &request.operation {
                Operation::Toggle(emoji) if pending.id == *id && pending.emoji == *emoji => {
                    let canonical = completion.observation.as_ref().is_some_and(|observed| {
                        observed.source == Source::CanonicalResponse
                            && observed.target == request.target
                            && observed.revision >= 0
                    });
                    if completion.outcome == ApiActionOutcome::Succeeded && canonical {
                        row.pending = None;
                        row.notice = "Host 已返回此消息的反应状态。".into();
                    } else if matches!(
                        completion.outcome,
                        ApiActionOutcome::Rejected | ApiActionOutcome::NotSent
                    ) {
                        row.pending = None;
                        row.notice = format!("反应未更新：{}。可在核对后重试。", completion.detail);
                    } else {
                        pending.unknown = true;
                        row.notice = format!(
                            "反应结果未确认，请先核对当前状态；不会自动重发。{}",
                            completion.detail
                        );
                    }
                }
                Operation::Read if pending.unknown => {
                    let Some(review) = &mut row.review else {
                        continue;
                    };
                    if review.id != *id || review.generation != request.generation {
                        continue;
                    }
                    if review.selection != snapshot.history_request_generation
                        || reaction_actions::eligible(snapshot, &request.target).is_err()
                    {
                        row.review = None;
                        row.notice =
                            "核对期间目标或会话已变化；原操作仍未确认，请重新核对。".into();
                        continue;
                    }
                    let observed = completion.observation.as_ref().filter(|observed| {
                        observed.target == request.target
                            && observed.source == Source::ExplicitFreshRead
                            && observed.revision >= 0
                    });
                    if completion.outcome == ApiActionOutcome::Succeeded && observed.is_some() {
                        review.observation = observed.cloned();
                        row.notice =
                            "已取得本次读取的反应状态；原操作仍未确认。可选择“以当前状态继续”。"
                                .into();
                    } else {
                        row.review = None;
                        row.notice = format!("核对未完成：{}；原操作仍未确认。", completion.detail);
                    }
                }
                _ => (),
            }
        }
        acknowledged
    }

    pub fn unknown(&self, target: &Target) -> bool {
        self.rows
            .get(target)
            .and_then(|row| row.pending.as_ref())
            .is_some_and(|pending| pending.unknown)
    }

    pub fn notice(&self, target: &Target) -> String {
        self.rows
            .get(target)
            .map(|row| row.notice.clone())
            .unwrap_or_default()
    }

    pub fn reactions(&self, snapshot: &Snapshot, target: &Target) -> Vec<String> {
        if let Some(observation) = snapshot.reaction_actions.observations.get(target) {
            return observation.reactions.clone();
        }
        snapshot
            .messages
            .iter()
            .chain(&snapshot.thread_messages)
            .find(|message| {
                message.id == target.entry_id
                    && message.bot_id == target.bot_id
                    && message.seq == target.seq
            })
            .and_then(|message| message.data["reactions"].as_array())
            .map(|reactions| {
                reactions
                    .iter()
                    .filter_map(|value| value.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn can_read(&self, snapshot: &Snapshot, target: &Target) -> bool {
        self.unknown(target)
            && reaction_actions::eligible(snapshot, target).is_ok()
            && self.rows.get(target).is_some_and(|row| {
                row.review
                    .as_ref()
                    .is_none_or(|review| review.observation.is_some())
            })
    }

    pub fn review_id(&self, target: &Target) -> Option<u64> {
        self.rows
            .get(target)
            .and_then(|row| row.review.as_ref())
            .map(|review| review.id)
    }

    pub fn read(
        &mut self,
        snapshot: &Snapshot,
        target: &Target,
        dispatch: impl FnOnce(Target, Operation, u64) -> Result<u64, ApiActionAdmissionError>,
    ) -> Result<(), String> {
        if !self.can_read(snapshot, target) {
            return Err("当前无法核对该消息，未发送读取请求。".into());
        }
        let row = self.rows.get_mut(target).expect("unknown row");
        let id = dispatch(target.clone(), Operation::Read, row.generation)
            .map_err(|error| error.message())?;
        row.review = Some(Review {
            id,
            generation: row.generation,
            selection: snapshot.history_request_generation,
            observation: None,
        });
        row.notice = "正在新读取 Host 当前反应；原操作仍未确认…".into();
        Ok(())
    }

    pub fn can_continue(&self, snapshot: &Snapshot, target: &Target) -> bool {
        self.unknown(target)
            && reaction_actions::eligible(snapshot, target).is_ok()
            && self
                .rows
                .get(target)
                .and_then(|row| row.review.as_ref())
                .is_some_and(|review| {
                    review.selection == snapshot.history_request_generation
                        && review.observation.as_ref().is_some_and(|observed| {
                            snapshot
                                .reaction_actions
                                .observations
                                .get(target)
                                .is_none_or(|latest| {
                                    latest.revision < observed.revision
                                        || (latest.revision == observed.revision
                                            && latest.reactions == observed.reactions)
                                })
                        })
                })
    }

    pub fn continue_current(
        &mut self,
        snapshot: &Snapshot,
        target: &Target,
        read_id: u64,
    ) -> Result<(), String> {
        if self.review_id(target) != Some(read_id) || !self.can_continue(snapshot, target) {
            return Err("尚无可用的本次新读取，或状态已再次变化；请重新核对。".into());
        }
        let row = self.rows.get_mut(target).expect("review row");
        row.unconfirmed = row.pending.take().map(|pending| pending.id);
        row.review = None;
        row.notice = "已按本次读取状态继续；原操作仍未确认，不会自动重发。".into();
        Ok(())
    }

    pub fn cancel_review(&mut self, target: &Target, read_id: Option<u64>) {
        if self.review_id(target) == read_id
            && let Some(row) = self.rows.get_mut(target)
        {
            row.review = None;
        }
    }
}

#[cfg(test)]
#[path = "message_reactions_tests.rs"]
mod tests;
