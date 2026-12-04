//! UI evidence only. A successful sign-in is not device registration or phone acceptance.
use codync_nshm::remote::runtime::{AccountPhase, RemoteAction, RemoteReply, RemoteSnapshot};
use std::collections::BTreeMap;
#[derive(Clone, Default, PartialEq)]
pub struct Journey {
    actor: Option<String>,
    registered: bool,
    pending: BTreeMap<u64, String>,
}
impl Journey {
    pub fn observe(&mut self, s: &RemoteSnapshot) {
        let actor = if s.account_phase == AccountPhase::SignedIn {
            s.user.as_ref().map(|u| u.id.clone())
        } else {
            None
        };
        if actor != self.actor {
            self.actor = actor;
            self.registered = false;
            self.pending.clear();
        }
    }
    pub fn track_registration(&mut self, id: u64, s: &RemoteSnapshot) {
        self.observe(s);
        if let Some(actor) = self.actor.clone() {
            self.pending.insert(id, actor);
        }
    }
    pub fn complete(&mut self, reply: &RemoteReply, s: &RemoteSnapshot) {
        self.observe(s);
        if matches!(
            reply.action,
            RemoteAction::SignOut
                | RemoteAction::ConfigureAccount
                | RemoteAction::FinishSignIn
                | RemoteAction::RestoreAccount
        ) && reply.succeeded
        {
            self.registered = false;
            self.pending.clear();
        }
        if let Some(actor) = self.pending.remove(&reply.id)
            && reply.action == RemoteAction::RegisterDevice
            && reply.succeeded
            && self.actor.as_ref() == Some(&actor)
        {
            self.registered = true;
        }
    }
    pub fn registration(&self) -> &'static str {
        if self.registered {
            "本次登录的设备登记回执已确认；不代表 Host 入账或手机授权"
        } else if !self.pending.is_empty() {
            "正在登记此安装，尚未收到回执"
        } else {
            "本次登录尚未确认设备登记；不会推断此前状态"
        }
    }
}
pub fn callback_attempt(s: &RemoteSnapshot) -> Option<u64> {
    if !matches!(
        s.account_phase,
        AccountPhase::WaitingForBrowser | AccountPhase::VerificationRequired
    ) || s.pending.values().any(|a| {
        matches!(
            a,
            RemoteAction::FinishSignIn
                | RemoteAction::CancelSignIn
                | RemoteAction::SignOut
                | RemoteAction::ConfigureAccount
                | RemoteAction::RestoreAccount
        )
    }) {
        return None;
    }
    s.sign_in_attempt
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn user(id: &str) -> RemoteSnapshot {
        RemoteSnapshot {
            account_phase: AccountPhase::SignedIn,
            user: Some(serde_json::from_value(json!({"id":id,"email_addresses":[]})).unwrap()),
            ..Default::default()
        }
    }
    fn registered(id: u64) -> RemoteReply {
        RemoteReply {
            id,
            action: RemoteAction::RegisterDevice,
            succeeded: true,
            error: None,
            value: None,
        }
    }
    #[test]
    fn registration_evidence_does_not_cross_users_or_signout() {
        let mut j = Journey::default();
        let a = user("qa-a");
        j.track_registration(1, &a);
        j.complete(&registered(1), &user("qa-b"));
        assert!(!j.registered);
        j.track_registration(2, &a);
        j.complete(&registered(2), &a);
        assert!(j.registered);
        j.observe(&RemoteSnapshot::default());
        assert!(!j.registered);
    }
    #[test]
    fn duplicate_callback_and_boundary_changes_are_not_submitted() {
        let mut s = RemoteSnapshot {
            account_phase: AccountPhase::WaitingForBrowser,
            sign_in_attempt: Some(7),
            ..Default::default()
        };
        assert_eq!(callback_attempt(&s), Some(7));
        s.pending.insert(1, RemoteAction::FinishSignIn);
        assert_eq!(callback_attempt(&s), None);
        s.pending.clear();
        s.account_phase = AccountPhase::SignedOut;
        assert_eq!(callback_attempt(&s), None);
    }
}
