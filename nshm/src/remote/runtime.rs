//! UI boundary for account, local phone approval, Cloud and encrypted Channel operations.
//! Every network/Keychain call runs on this worker. Snapshot Debug omits capabilities,
//! credentials, RPC payloads and user data. No mutation is retried automatically.

use super::account::{AccountConfig, AccountSession, AccountUser, CallbackOutcome, Provider};
use super::channel::{Channel, PinnedComputer};
use super::host::{CloudStatus, LocalHost, PairingDecision, PairingOffer, PairingRequest};
use super::secrets::{Secret, SecretStore};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const MAX_JOBS: usize = 32;
const MAX_EVENTS: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountPhase {
    #[default]
    Unconfigured,
    SignedOut,
    WaitingForBrowser,
    VerificationRequired,
    SignedIn,
}

#[derive(Clone, PartialEq, Eq)]
pub struct BrowserPrompt {
    pub attempt: u64,
    /// Open once through the OS browser; do not log or persist this capability.
    pub url: String,
}
impl fmt::Debug for BrowserPrompt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrowserPrompt")
            .field("attempt", &self.attempt)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelRoute {
    Direct,
    Relay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinPreview {
    pub user_id: String,
    pub names: Vec<String>,
}

#[derive(Clone, PartialEq)]
pub struct ChannelEvent {
    /// Acknowledge only after applying payload and saving the official events revision.
    pub sequence: u64,
    pub computer_id: String,
    pub payload: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteAction {
    RefreshLocal,
    PairingOffer,
    ClearPairingOffer,
    DecidePairing,
    RevokeDevice,
    SetCloud,
    SetRelay,
    ConfigureAccount,
    RestoreAccount,
    BeginSignIn,
    FinishSignIn,
    CancelSignIn,
    SignOut,
    RegisterDevice,
    RefreshComputers,
    PreviewJoin,
    ClaimLocalHost,
    ConnectDirect,
    ConnectRelay,
    Disconnect,
    ChannelCall,
    SubscribeEvents,
}

#[derive(Clone, PartialEq)]
pub struct RemoteReply {
    pub id: u64,
    pub action: RemoteAction,
    pub succeeded: bool,
    /// Safe fixed diagnostic; never includes a service response, URL, token or callback.
    pub error: Option<String>,
    /// RPC/Cloud result for the caller; keep out of logging and analytics.
    pub value: Option<Value>,
}
impl fmt::Debug for RemoteReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteReply")
            .field("id", &self.id)
            .field("action", &self.action)
            .field("succeeded", &self.succeeded)
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct RemoteSnapshot {
    pub account_phase: AccountPhase,
    pub user: Option<AccountUser>,
    pub browser: Option<BrowserPrompt>,
    /// Survives browser_opened(); use this for native URL delivery until completion/cancel.
    pub sign_in_attempt: Option<u64>,
    pub cloud: Option<CloudStatus>,
    /// Short-lived display capability; cleared on expiry or ClearPairingOffer.
    pub pairing_offer: Option<PairingOffer>,
    pub pairing_requests: Vec<PairingRequest>,
    pub devices: Vec<Value>,
    pub computers: Option<Value>,
    pub join_preview: Option<JoinPreview>,
    pub connected_computer: Option<String>,
    pub channel_route: Option<ChannelRoute>,
    pub channel_needs_resync: bool,
    pub channel_events: BTreeMap<u64, ChannelEvent>,
    /// Includes queued and running operations. Limit + retained replies is 32.
    pub pending: BTreeMap<u64, RemoteAction>,
    /// Retained until acknowledge(id); no silent result eviction or mutation replay.
    pub replies: BTreeMap<u64, RemoteReply>,
    pub notice: String,
}
impl fmt::Debug for RemoteSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteSnapshot")
            .field("account_phase", &self.account_phase)
            .field("has_browser", &self.browser.is_some())
            .field("has_pairing_offer", &self.pairing_offer.is_some())
            .field("pending", &self.pending)
            .field("reply_count", &self.replies.len())
            .field("event_count", &self.channel_events.len())
            .field("channel_route", &self.channel_route)
            .field("channel_needs_resync", &self.channel_needs_resync)
            .finish_non_exhaustive()
    }
}

/// Commands intentionally have no Debug implementation: several carry capabilities.
pub enum RemoteOperation {
    RefreshLocal,
    PairingOffer {
        short_code: bool,
    },
    ClearPairingOffer,
    /// Pass the complete request the user inspected. Changed/expired requests are refused.
    DecidePairing {
        expected: PairingRequest,
        decision: PairingDecision,
    },
    RevokeDevice {
        key: String,
    },
    SetCloud {
        enabled: bool,
    },
    SetRelay {
        url: String,
        token: Option<Secret>,
    },
    /// Explicit config; does not read Keychain or restore automatically.
    ConfigureAccount(AccountConfig),
    RestoreAccount,
    BeginSignIn(Provider),
    FinishSignIn {
        attempt: u64,
        callback: Secret,
    },
    CancelSignIn,
    SignOut,
    RegisterDevice {
        name: String,
    },
    RefreshComputers,
    PreviewJoin,
    /// User confirmed this account and this exact device-removal preview.
    ClaimLocalHost {
        expected: JoinPreview,
    },
    /// Requires an account identity. Pins must come from a trusted account/QR.
    ConnectDirect {
        computer: PinnedComputer,
        base: String,
    },
    /// Uses the configured account Cloud, never an untrusted fallback URL.
    ConnectRelay {
        computer: PinnedComputer,
    },
    Disconnect,
    ChannelCall {
        method: String,
        body: Value,
    },
    SubscribeEvents {
        since: i64,
    },
}
impl RemoteOperation {
    fn action(&self) -> RemoteAction {
        match self {
            Self::RefreshLocal => RemoteAction::RefreshLocal,
            Self::PairingOffer { .. } => RemoteAction::PairingOffer,
            Self::ClearPairingOffer => RemoteAction::ClearPairingOffer,
            Self::DecidePairing { .. } => RemoteAction::DecidePairing,
            Self::RevokeDevice { .. } => RemoteAction::RevokeDevice,
            Self::SetCloud { .. } => RemoteAction::SetCloud,
            Self::SetRelay { .. } => RemoteAction::SetRelay,
            Self::ConfigureAccount(_) => RemoteAction::ConfigureAccount,
            Self::RestoreAccount => RemoteAction::RestoreAccount,
            Self::BeginSignIn(_) => RemoteAction::BeginSignIn,
            Self::FinishSignIn { .. } => RemoteAction::FinishSignIn,
            Self::CancelSignIn => RemoteAction::CancelSignIn,
            Self::SignOut => RemoteAction::SignOut,
            Self::RegisterDevice { .. } => RemoteAction::RegisterDevice,
            Self::RefreshComputers => RemoteAction::RefreshComputers,
            Self::PreviewJoin => RemoteAction::PreviewJoin,
            Self::ClaimLocalHost { .. } => RemoteAction::ClaimLocalHost,
            Self::ConnectDirect { .. } => RemoteAction::ConnectDirect,
            Self::ConnectRelay { .. } => RemoteAction::ConnectRelay,
            Self::Disconnect => RemoteAction::Disconnect,
            Self::ChannelCall { .. } => RemoteAction::ChannelCall,
            Self::SubscribeEvents { .. } => RemoteAction::SubscribeEvents,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitError {
    Busy,
    Closed,
}
impl fmt::Display for SubmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Busy => "请先消费已有的远程操作结果",
            Self::Closed => "远程 worker 已关闭",
        })
    }
}
impl std::error::Error for SubmitError {}
struct Job {
    id: u64,
    operation: RemoteOperation,
}

/// Cloneable handle. submit/snapshot/acknowledge never perform network or Keychain IO.
#[derive(Clone)]
pub struct RemoteRuntime(Arc<Core>);
struct Core {
    state: Arc<Mutex<RemoteSnapshot>>,
    sender: mpsc::SyncSender<Job>,
    next: AtomicU64,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}
impl Drop for Core {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

enum HostSource {
    Fixed(LocalHost),
    Configured { base: String, token_path: PathBuf },
}
impl HostSource {
    fn load(&self) -> Result<LocalHost> {
        match self {
            Self::Fixed(host) => Ok(host.clone()),
            Self::Configured { base, token_path } => {
                // Validate before touching the configured token file.
                ensure!(
                    super::loopback(&super::endpoint(base)?),
                    "local Host control requires loopback"
                );
                let token = match std::env::var("CODYNC_TOKEN") {
                    Ok(token) => token,
                    Err(_) => std::fs::read_to_string(token_path)
                        .map_err(|_| anyhow::anyhow!("Host token unavailable"))?,
                };
                LocalHost::new(base, Secret::new(token.trim()))
            }
        }
    }
}
impl RemoteRuntime {
    /// Injectable boundary for isolated tests / embedders. No account or Keychain is read at start.
    pub fn new(host: LocalHost, store: Arc<dyn SecretStore>) -> Self {
        Self::start(HostSource::Fixed(host), store)
    }
    pub(crate) fn configured(base: String, token_path: PathBuf) -> Self {
        #[cfg(target_os = "macos")]
        let store: Arc<dyn SecretStore> = Arc::new(super::secrets::MacKeychain);
        #[cfg(not(target_os = "macos"))]
        let store: Arc<dyn SecretStore> = Arc::new(NoSecretStore);
        Self::start(HostSource::Configured { base, token_path }, store)
    }
    fn start(host: HostSource, store: Arc<dyn SecretStore>) -> Self {
        let state = Arc::new(Mutex::new(RemoteSnapshot::default()));
        let (sender, receiver) = mpsc::sync_channel(MAX_JOBS);
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_state, thread_stop) = (state.clone(), stop.clone());
        let thread = thread::Builder::new()
            .name("codync-nsh-remote".into())
            .spawn(move || {
                Worker {
                    host,
                    store,
                    account: None,
                    channel: None,
                    computer: None,
                    next_event: 1,
                    state: thread_state,
                }
                .run(receiver, thread_stop);
            })
            .expect("start remote worker");
        Self(Arc::new(Core {
            state,
            sender,
            next: AtomicU64::new(1),
            stop,
            thread: Mutex::new(Some(thread)),
        }))
    }
    pub fn snapshot(&self) -> RemoteSnapshot {
        self.0.state.lock().expect("remote state lock").clone()
    }
    pub fn submit(&self, operation: RemoteOperation) -> std::result::Result<u64, SubmitError> {
        if self.0.stop.load(Ordering::SeqCst) {
            return Err(SubmitError::Closed);
        }
        let mut state = self.0.state.lock().expect("remote state lock");
        if state.pending.len() + state.replies.len() >= MAX_JOBS {
            return Err(SubmitError::Busy);
        }
        let id = self.0.next.fetch_add(1, Ordering::Relaxed);
        state.pending.insert(id, operation.action());
        if let Err(error) = self.0.sender.try_send(Job { id, operation }) {
            state.pending.remove(&id);
            return Err(match error {
                mpsc::TrySendError::Full(_) => SubmitError::Busy,
                mpsc::TrySendError::Disconnected(_) => SubmitError::Closed,
            });
        }
        Ok(id)
    }
    pub fn acknowledge(&self, id: u64) {
        self.0
            .state
            .lock()
            .expect("remote state lock")
            .replies
            .remove(&id);
    }
    pub fn acknowledge_events(&self, through: u64) {
        self.0
            .state
            .lock()
            .expect("remote state lock")
            .channel_events
            .retain(|id, _| *id > through);
    }
    /// After the OS browser has accepted the URL; does not cancel the pending sign-in.
    pub fn browser_opened(&self, attempt: u64) {
        let mut state = self.0.state.lock().expect("remote state lock");
        if state
            .browser
            .as_ref()
            .is_some_and(|browser| browser.attempt == attempt)
        {
            state.browser = None;
        }
    }
    /// Signal only; safe for window/application teardown. In-flight mutations are not retried.
    pub fn close(&self) {
        self.0.stop.store(true, Ordering::SeqCst);
    }
    /// Tests/controlled shutdown only: waits for a bounded in-flight network call, not for the UI thread.
    pub fn close_and_join(&self) {
        self.close();
        if let Some(thread) = self.0.thread.lock().expect("remote thread lock").take() {
            let _ = thread.join();
        }
    }
}
#[cfg(not(target_os = "macos"))]
struct NoSecretStore;
#[cfg(not(target_os = "macos"))]
impl SecretStore for NoSecretStore {
    fn get(&self, _: &str) -> Result<Option<Secret>> {
        anyhow::bail!("secure credential store unavailable")
    }
    fn put(&self, _: &str, _: &Secret) -> Result<()> {
        anyhow::bail!("secure credential store unavailable")
    }
    fn delete(&self, _: &str) -> Result<()> {
        anyhow::bail!("secure credential store unavailable")
    }
}

struct Worker {
    host: HostSource,
    store: Arc<dyn SecretStore>,
    account: Option<AccountSession>,
    channel: Option<Channel>,
    computer: Option<String>,
    next_event: u64,
    state: Arc<Mutex<RemoteSnapshot>>,
}
impl Worker {
    fn account(&mut self) -> Result<&mut AccountSession> {
        self.account
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("configure the native account callback first"))
    }
    fn disconnect(&mut self, resync: bool) {
        if let Some(mut channel) = self.channel.take() {
            channel.close();
        }
        self.computer = None;
        let mut state = self.state.lock().expect("remote state lock");
        state.connected_computer = None;
        state.channel_route = None;
        state.channel_needs_resync |= resync;
    }
    fn preview(&mut self) -> Result<JoinPreview> {
        let user_id = self
            .account()?
            .user()
            .ok_or_else(|| anyhow::anyhow!("sign in first"))?
            .id
            .clone();
        let value = self.host.load()?.join_would_remove(&user_id)?;
        let names = serde_json::from_value(value["names"].clone())?;
        Ok(JoinPreview { user_id, names })
    }
    fn connect(&mut self, computer: PinnedComputer, base: Option<String>) -> Result<Value> {
        self.disconnect(false);
        ensure!(
            self.state
                .lock()
                .expect("remote state lock")
                .channel_events
                .is_empty(),
            "apply/acknowledge old events before switching computers"
        );
        let account = self.account()?;
        let identity = account.device_identity()?;
        let route = if base.is_some() {
            ChannelRoute::Direct
        } else {
            ChannelRoute::Relay
        };
        let mut channel = match base {
            Some(base) => Channel::direct(&base, &computer, &identity, false)?,
            None => Channel::relay(account.cloud_url(), &computer, &identity, None)?,
        };
        let hello = channel.call("hello", json!({}), Duration::from_secs(10))?;
        self.computer = Some(computer.id.clone());
        self.channel = Some(channel);
        let mut state = self.state.lock().expect("remote state lock");
        state.connected_computer = Some(computer.id);
        state.channel_route = Some(route);
        state.channel_needs_resync = false;
        Ok(hello)
    }
    fn execute(&mut self, operation: RemoteOperation) -> Result<Option<Value>> {
        match operation {
            RemoteOperation::RefreshLocal => {
                let host = self.host.load()?;
                let cloud = host.cloud_status()?;
                let requests = host.pairing_requests()?;
                let devices = host.devices()?;
                let mut state = self.state.lock().expect("remote state lock");
                state.cloud = Some(cloud);
                state.pairing_requests = requests;
                state.devices = devices;
            }
            RemoteOperation::PairingOffer { short_code } => {
                let offer = self.host.load()?.pairing(short_code)?;
                self.state.lock().expect("remote state lock").pairing_offer = Some(offer);
            }
            RemoteOperation::ClearPairingOffer => {
                self.state.lock().expect("remote state lock").pairing_offer = None;
            }
            RemoteOperation::DecidePairing { expected, decision } => {
                let host = self.host.load()?;
                let requests = host.pairing_requests()?;
                let current = requests
                    .iter()
                    .find(|r| r.request_id == expected.request_id);
                ensure!(
                    current == Some(&expected) && expected.expires_at > super::now_ms(),
                    "pairing request changed/expired"
                );
                match decision {
                    PairingDecision::PhoneOnly => {
                        ensure!(expected.phone_only, "phone-only pairing unavailable")
                    }
                    PairingDecision::JoinAccount => {
                        ensure!(expected.can_join, "account join unavailable")
                    }
                    PairingDecision::Decline => {}
                }
                host.decide_pairing(&expected.request_id, decision)?;
                let requests = host.pairing_requests()?;
                let devices = host.devices()?;
                let mut state = self.state.lock().expect("remote state lock");
                state.pairing_requests = requests;
                state.devices = devices;
            }
            RemoteOperation::RevokeDevice { key } => {
                let host = self.host.load()?;
                host.revoke_device(&key)?;
                let devices = host.devices()?;
                self.state.lock().expect("remote state lock").devices = devices;
            }
            RemoteOperation::SetCloud { enabled } => {
                let status = self.host.load()?.set_cloud_enabled(enabled)?;
                self.state.lock().expect("remote state lock").cloud = Some(status);
            }
            RemoteOperation::SetRelay { url, token } => {
                let status = self.host.load()?.set_relay(&url, token.as_ref())?;
                self.state.lock().expect("remote state lock").cloud = Some(status);
            }
            RemoteOperation::ConfigureAccount(config) => {
                ensure!(
                    self.account.as_ref().is_none_or(|a| a.user().is_none()),
                    "sign out before replacing account config"
                );
                self.disconnect(false);
                self.account = Some(AccountSession::new(config, self.store.clone())?);
                let mut state = self.state.lock().expect("remote state lock");
                state.account_phase = AccountPhase::SignedOut;
                state.user = None;
                state.browser = None;
                state.computers = None;
                state.join_preview = None;
                state.sign_in_attempt = None;
            }
            RemoteOperation::RestoreAccount => {
                let previous = self.account()?.user().map(|user| user.id.clone());
                self.account()?.restore()?;
                let user = self.account()?.user().cloned();
                let changed = previous.as_deref() != user.as_ref().map(|user| user.id.as_str());
                if changed {
                    self.disconnect(false);
                }
                let mut state = self.state.lock().expect("remote state lock");
                if changed {
                    state.computers = None;
                    state.join_preview = None;
                    state.browser = None;
                    state.sign_in_attempt = None;
                }
                state.account_phase = if user.is_some() {
                    AccountPhase::SignedIn
                } else {
                    AccountPhase::SignedOut
                };
                state.user = user;
            }
            RemoteOperation::BeginSignIn(provider) => {
                ensure!(
                    self.account()?.user().is_none(),
                    "sign out before starting a different account sign-in"
                );
                {
                    let mut state = self.state.lock().expect("remote state lock");
                    state.browser = None;
                    state.sign_in_attempt = None;
                    state.account_phase = AccountPhase::SignedOut;
                }
                let browser = self.account()?.begin_sign_in(provider)?;
                let mut state = self.state.lock().expect("remote state lock");
                state.account_phase = AccountPhase::WaitingForBrowser;
                state.sign_in_attempt = Some(browser.attempt);
                state.browser = Some(BrowserPrompt {
                    attempt: browser.attempt,
                    url: browser.url,
                });
            }
            RemoteOperation::FinishSignIn { attempt, callback } => {
                let outcome = self
                    .account()?
                    .finish_callback(attempt, callback.expose())?;
                let user = self.account()?.user().cloned();
                let mut state = self.state.lock().expect("remote state lock");
                match outcome {
                    CallbackOutcome::Ignored => {}
                    CallbackOutcome::SignedIn => {
                        state.account_phase = AccountPhase::SignedIn;
                        state.user = user;
                        state.browser = None;
                        state.sign_in_attempt = None;
                    }
                    CallbackOutcome::VerificationRequired => {
                        state.account_phase = AccountPhase::VerificationRequired;
                        state.browser = None;
                        state.sign_in_attempt = None;
                    }
                }
            }
            RemoteOperation::CancelSignIn => {
                self.account()?.cancel_sign_in();
                let user = self.account()?.user().cloned();
                let mut state = self.state.lock().expect("remote state lock");
                state.account_phase = if user.is_some() {
                    AccountPhase::SignedIn
                } else {
                    AccountPhase::SignedOut
                };
                state.user = user;
                state.browser = None;
                state.sign_in_attempt = None;
            }
            RemoteOperation::SignOut => {
                self.disconnect(false);
                self.account()?.sign_out()?;
                let mut state = self.state.lock().expect("remote state lock");
                state.account_phase = AccountPhase::SignedOut;
                state.user = None;
                state.browser = None;
                state.computers = None;
                state.join_preview = None;
                state.sign_in_attempt = None;
            }
            RemoteOperation::RegisterDevice { name } => {
                return Ok(Some(
                    self.account()?
                        .cloud_client()?
                        .register_device(&name, std::env::consts::OS)?,
                ));
            }
            RemoteOperation::RefreshComputers => {
                let computers = self.account()?.cloud_client()?.computers()?;
                self.state.lock().expect("remote state lock").computers = Some(computers);
            }
            RemoteOperation::PreviewJoin => {
                let preview = self.preview()?;
                self.state.lock().expect("remote state lock").join_preview = Some(preview);
            }
            RemoteOperation::ClaimLocalHost { expected } => {
                ensure!(
                    self.preview()? == expected,
                    "join preview changed; show it again"
                );
                let host = self.host.load()?;
                let result = self
                    .account()?
                    .cloud_client()?
                    .claim_local_host(&host, &expected.user_id)?;
                let status = host.cloud_status()?;
                self.state.lock().expect("remote state lock").cloud = Some(status);
                return Ok(Some(result));
            }
            RemoteOperation::ConnectDirect { computer, base } => {
                return self.connect(computer, Some(base)).map(Some);
            }
            RemoteOperation::ConnectRelay { computer } => {
                return self.connect(computer, None).map(Some);
            }
            RemoteOperation::Disconnect => self.disconnect(false),
            RemoteOperation::ChannelCall { method, body } => {
                let result = self
                    .channel
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("connect first"))?
                    .call(&method, body, Duration::from_secs(20));
                if result.is_err() {
                    self.disconnect(true);
                }
                return result.map(Some);
            }
            RemoteOperation::SubscribeEvents { since } => {
                let id = self
                    .channel
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("connect first"))?
                    .subscribe_events(since)?;
                return Ok(Some(json!({"subscriptionId":id})));
            }
        }
        Ok(None)
    }
    fn pump(&mut self) {
        let Some(channel) = self.channel.as_mut() else {
            return;
        };
        match channel.poll(Duration::from_millis(25)) {
            Ok(None) => {}
            Ok(Some(payload)) => {
                let mut state = self.state.lock().expect("remote state lock");
                if state.channel_events.len() >= MAX_EVENTS || self.next_event == u64::MAX {
                    drop(state);
                    self.disconnect(true);
                    self.state.lock().expect("remote state lock").notice =
                        "远程事件尚未消费；已断开，请从已保存 revision 重新同步。".into();
                    return;
                }
                let sequence = self.next_event;
                self.next_event += 1;
                state.channel_events.insert(
                    sequence,
                    ChannelEvent {
                        sequence,
                        computer_id: self.computer.clone().expect("channel computer"),
                        payload,
                    },
                );
            }
            Err(_) => {
                self.disconnect(true);
                self.state.lock().expect("remote state lock").notice =
                    "远程通道已关闭或验证失败；请显式重连并同步，未重放操作。".into();
            }
        }
    }
    fn run(mut self, receiver: mpsc::Receiver<Job>, stop: Arc<AtomicBool>) {
        while !stop.load(Ordering::SeqCst) {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(Job { id, operation }) => {
                    let action = operation.action();
                    let result = self.execute(operation);
                    let (value, error) = match result {
                        Ok(value) => (value, None),
                        Err(_) => (None, Some(failure_message(action).to_owned())),
                    };
                    let mut state = self.state.lock().expect("remote state lock");
                    state.pending.remove(&id);
                    state.replies.insert(
                        id,
                        RemoteReply {
                            id,
                            action,
                            succeeded: error.is_none(),
                            error,
                            value,
                        },
                    );
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            self.pump();
            let mut state = self.state.lock().expect("remote state lock");
            if state
                .pairing_offer
                .as_ref()
                .is_some_and(|offer| offer.expires_at <= super::now_ms())
            {
                state.pairing_offer = None;
            }
        }
        self.disconnect(false);
        let mut state = self.state.lock().expect("remote state lock");
        let pending = std::mem::take(&mut state.pending);
        for (id, action) in pending {
            state.replies.insert(
                id,
                RemoteReply {
                    id,
                    action,
                    succeeded: false,
                    error: Some("worker 已关闭；该排队操作未执行。".into()),
                    value: None,
                },
            );
        }
        state.browser = None;
        state.sign_in_attempt = None;
        state.pairing_offer = None;
    }
}
fn failure_message(action: RemoteAction) -> &'static str {
    match action {
        RemoteAction::DecidePairing => {
            "配对操作失败或请求已变化；请刷新请求、核对六位码及移除设备列表后重新选择。"
        }
        RemoteAction::ClaimLocalHost => {
            "加入账号失败或确认内容已变化；请核对当前账号、Cloud 与设备移除预览。"
        }
        RemoteAction::ConnectDirect
        | RemoteAction::ConnectRelay
        | RemoteAction::ChannelCall
        | RemoteAction::SubscribeEvents => {
            "加密通道操作失败；请核对身份、配对许可和连接地址。操作未自动重试，发送结果可能未知。"
        }
        RemoteAction::ConfigureAccount
        | RemoteAction::RestoreAccount
        | RemoteAction::BeginSignIn
        | RemoteAction::FinishSignIn
        | RemoteAction::SignOut
        | RemoteAction::CancelSignIn
        | RemoteAction::RegisterDevice
        | RemoteAction::RefreshComputers => {
            "账号操作失败；请核对 NSH callback 配置、网络和会话状态。凭证未写入界面诊断。"
        }
        _ => "本机 Host 操作失败；请检查本机地址、token 配置及 Host 状态。操作未自动重试。",
    }
}
