//! UI evidence only. A successful sign-in is not device registration or phone acceptance.
use codync_nshm::remote::runtime::{AccountPhase, RemoteAction, RemoteReply, RemoteSnapshot};
use std::collections::BTreeMap;
#[derive(Clone, Copy, PartialEq)]
pub enum ConsentKind {
    SignIn,
    Register,
    SignOut,
}
#[derive(Clone)]
pub struct Consent {
    epoch: u64,
    serial: u64,
    kind: ConsentKind,
}
#[derive(Clone, Default, PartialEq)]
pub struct Journey {
    actor: Option<String>,
    epoch: u64,
    boundary: u64,
    next_consent: u64,
    active_consent: Option<u64>,
    registered: bool,
    pending: BTreeMap<u64, (String, u64)>,
}
fn boundary(action: RemoteAction) -> bool {
    matches!(
        action,
        RemoteAction::ConfigureAccount
            | RemoteAction::RestoreAccount
            | RemoteAction::BeginSignIn
            | RemoteAction::FinishSignIn
            | RemoteAction::CancelSignIn
            | RemoteAction::SignOut
    )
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
            self.invalidate();
        }
        let watermark = s
            .pending
            .iter()
            .filter(|(_, a)| boundary(**a))
            .map(|(id, _)| *id)
            .chain(
                s.replies
                    .values()
                    .filter(|r| boundary(r.action))
                    .map(|r| r.id),
            )
            .max()
            .unwrap_or(0);
        self.observe_boundary(watermark);
    }
    fn invalidate(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.registered = false;
        self.pending.clear();
        self.active_consent = None;
    }
    fn observe_boundary(&mut self, id: u64) {
        if id > self.boundary {
            self.boundary = id;
            self.invalidate();
        }
    }
    pub fn prompting(&self) -> bool {
        self.active_consent.is_some()
    }
    pub fn can_prompt(&self, s: &RemoteSnapshot, kind: ConsentKind) -> bool {
        s.pending.is_empty() && !self.prompting() && Self::phase_allows(s, kind)
    }
    pub fn capture(&mut self, s: &RemoteSnapshot, kind: ConsentKind) -> Option<Consent> {
        self.observe(s);
        if !self.can_prompt(s, kind) {
            return None;
        }
        self.next_consent = self.next_consent.wrapping_add(1);
        self.active_consent = Some(self.next_consent);
        Some(Consent {
            epoch: self.epoch,
            serial: self.next_consent,
            kind,
        })
    }
    fn phase_allows(s: &RemoteSnapshot, kind: ConsentKind) -> bool {
        match kind {
            ConsentKind::SignIn => {
                matches!(
                    s.account_phase,
                    AccountPhase::SignedOut | AccountPhase::VerificationRequired
                ) && s.user.is_none()
            }
            ConsentKind::Register | ConsentKind::SignOut => {
                s.account_phase == AccountPhase::SignedIn && s.user.is_some()
            }
        }
    }
    pub fn finish(&mut self, c: &Consent, s: &RemoteSnapshot, confirmed: bool) -> bool {
        self.observe(s);
        let owned = self.active_consent == Some(c.serial) && self.epoch == c.epoch;
        if self.active_consent == Some(c.serial) {
            self.active_consent = None;
        }
        confirmed && owned && s.pending.is_empty() && Self::phase_allows(s, c.kind)
    }
    pub fn track_registration(&mut self, id: u64, s: &RemoteSnapshot) {
        self.observe(s);
        if let Some(actor) = self.actor.clone() {
            self.pending.insert(id, (actor, self.epoch));
        }
    }
    pub fn complete(&mut self, reply: &RemoteReply, s: &RemoteSnapshot) {
        self.observe(s);
        if boundary(reply.action) {
            self.observe_boundary(reply.id);
        }
        if let Some((actor, epoch)) = self.pending.remove(&reply.id)
            && reply.action == RemoteAction::RegisterDevice
            && reply.succeeded
            && self.actor.as_ref() == Some(&actor)
            && epoch == self.epoch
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
            RemoteAction::BeginSignIn
                | RemoteAction::FinishSignIn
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
    fn same_user_boundary_invalidates_open_consent_and_old_registration() {
        let mut j = Journey::default();
        let mut s = user("qa-a");
        let c = j.capture(&s, ConsentKind::SignOut).unwrap();
        j.track_registration(1, &s);
        s.pending.insert(2, RemoteAction::RestoreAccount);
        j.observe(&s);
        s.pending.clear();
        assert!(!j.finish(&c, &s, true));
        j.complete(&registered(1), &s);
        assert!(!j.registered);
    }
    #[test]
    fn older_boundary_reply_does_not_erase_newer_registration_receipt() {
        let mut j = Journey::default();
        let mut s = user("qa-a");
        let mut r = registered(2);
        r.action = RemoteAction::RestoreAccount;
        s.replies.insert(2, r.clone());
        j.observe(&s);
        j.track_registration(3, &s);
        j.complete(&r, &s);
        j.complete(&registered(3), &s);
        assert!(j.registered);
        let c = j.capture(&s, ConsentKind::Register).unwrap();
        j.observe(&s);
        assert!(j.finish(&c, &s, true));
    }
    #[test]
    fn consent_cancel_duplicate_and_replay_do_not_authorize_actions() {
        let mut j = Journey::default();
        let s = RemoteSnapshot {
            account_phase: AccountPhase::SignedOut,
            ..Default::default()
        };
        let c = j.capture(&s, ConsentKind::SignIn).unwrap();
        assert!(j.capture(&s, ConsentKind::SignIn).is_none());
        assert!(!j.finish(&c, &s, false));
        assert!(!j.prompting());
        let next = j.capture(&s, ConsentKind::SignIn).unwrap();
        assert!(!j.finish(&c, &s, true));
        assert!(j.prompting());
        assert!(j.finish(&next, &s, true));
        assert!(!j.finish(&next, &s, true));
    }
    #[test]
    fn consent_cannot_cross_actor_or_authorize_unsigned_device_registration() {
        let mut j = Journey::default();
        let a = user("qa-a");
        let c = j.capture(&a, ConsentKind::Register).unwrap();
        assert!(!j.finish(&c, &user("qa-b"), true));
        let out = RemoteSnapshot {
            account_phase: AccountPhase::SignedOut,
            ..Default::default()
        };
        assert!(j.capture(&out, ConsentKind::Register).is_none());
        assert!(j.capture(&out, ConsentKind::SignOut).is_none());
        assert!(j.capture(&a, ConsentKind::SignIn).is_none());
    }
    #[test]
    fn completed_boundary_between_dialog_open_and_confirm_is_detected() {
        let mut j = Journey::default();
        let mut s = RemoteSnapshot {
            account_phase: AccountPhase::SignedOut,
            ..Default::default()
        };
        let c = j.capture(&s, ConsentKind::SignIn).unwrap();
        let mut r = registered(5);
        r.action = RemoteAction::ConfigureAccount;
        s.replies.insert(5, r);
        assert!(!j.finish(&c, &s, true));
        assert!(j.capture(&s, ConsentKind::SignIn).is_some());
    }
    #[test]
    fn pending_work_blocks_confirmation_without_releasing_a_newer_dialog() {
        let mut j = Journey::default();
        let mut s = user("qa-a");
        let c = j.capture(&s, ConsentKind::Register).unwrap();
        s.pending.insert(9, RemoteAction::RefreshComputers);
        assert!(!j.finish(&c, &s, true));
        assert!(j.capture(&s, ConsentKind::Register).is_none());
        s.pending.clear();
        assert!(j.capture(&s, ConsentKind::Register).is_some());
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
        s.pending.insert(2, RemoteAction::BeginSignIn);
        assert_eq!(callback_attempt(&s), None);
        s.pending.clear();
        s.account_phase = AccountPhase::SignedOut;
        assert_eq!(callback_attempt(&s), None);
    }
}
