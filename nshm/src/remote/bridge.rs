use super::account::{AccountConfig, AccountSession, CallbackOutcome, Provider};
use super::ledger::{Action, Ledger, Outcome, Receipt};
use super::secrets::SecretStore;
use super::service::{Host, Refusal};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

mod cloud;
mod managed;
mod schema;
#[cfg(test)]
mod tests;

const CAPACITY: usize = 8;
const MAX_REVISION: u64 = (1_u64 << 53) - 1;

pub(super) struct Options {
    directory: PathBuf,
    host: HostSource,
    account: Option<AccountConfig>,
    callback_scheme: Option<String>,
    store: Arc<dyn SecretStore>,
}

enum HostSource {
    Configured(crate::Config),
    #[cfg(test)]
    Fixed(Host),
}

impl HostSource {
    fn load(&self) -> Result<Host> {
        match self {
            Self::Configured(config) => {
                ensure!(
                    super::loopback(&super::endpoint(&config.base_url)?),
                    "Local Host only"
                );
                let token = crate::read_token(config)
                    .ok_or_else(|| anyhow::anyhow!("Host token absent"))?;
                Host::new(&config.base_url, super::secrets::Secret::new(token))
            }
            #[cfg(test)]
            Self::Fixed(host) => Ok(host.clone()),
        }
    }
}

#[derive(Default)]
struct State {
    scope: Option<String>,
    revision: u64,
    locked: bool,
    starting: bool,
    error: Option<&'static str>,
    overview: Value,
    receipts: Vec<Receipt>,
}

struct Shared {
    closed: AtomicBool,
    finished: AtomicBool,
    reserved: AtomicBool,
    transition: AtomicBool,
    count: AtomicUsize,
    state: Mutex<State>,
}

struct Core {
    shared: Arc<Shared>,
    jobs: mpsc::SyncSender<Job>,
}

impl Drop for Core {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
    }
}

#[derive(Clone)]
pub struct Session(Arc<Core>);

struct Permit {
    shared: Arc<Shared>,
    cancelled: AtomicBool,
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.shared.count.fetch_sub(1, Ordering::AcqRel);
    }
}

pub struct Pending {
    receiver: mpsc::Receiver<std::result::Result<Value, String>>,
    permit: Arc<Permit>,
    scope: String,
    id: Option<String>,
}

impl Pending {
    pub fn wait(self) -> std::result::Result<Value, String> {
        match self.receiver.recv_timeout(Duration::from_secs(35)) {
            Ok(Err(_)) if self.id.is_some() => Ok(json!({"scope":self.scope,"id":self.id,
                "outcome":"unknown","message":"Remote receipt could not be committed; do not retry"})),
            Ok(value) => {
                if self.id.is_none() {
                    let state = self.permit.shared.state.lock().expect("remote state");
                    if self.permit.shared.closed.load(Ordering::Acquire)
                        || state.scope.as_deref() != Some(&self.scope)
                    {
                        return Err("Remote read belongs to an inactive scope".into());
                    }
                }
                value
            }
            Err(_) if self.id.is_some() => Ok(json!({"scope":self.scope,"id":self.id,
                "outcome":"unknown","message":"Remote completion unavailable; do not retry"})),
            Err(_) => Err("Remote read ended or exceeded its deadline".into()),
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.permit.cancelled.store(true, Ordering::Release);
    }
}

enum Operation {
    Read(String),
    Mutate(Action),
    Ack,
}

struct Job {
    operation: Operation,
    body: Value,
    scope: String,
    id: Option<String>,
    deadline: Instant,
    permit: Arc<Permit>,
    reply: mpsc::SyncSender<std::result::Result<Value, String>>,
}

impl Session {
    pub fn configured(
        configuration: &super::configuration::Configuration,
    ) -> std::result::Result<Self, String> {
        #[cfg(target_os = "macos")]
        let store: Arc<dyn SecretStore> = Arc::new(super::secrets::MacKeychain);
        #[cfg(not(target_os = "macos"))]
        let store: Arc<dyn SecretStore> = Arc::new(super::secrets::MemorySecrets::default());
        let directory = crate::send_receipts::storage_path()
            .parent()
            .ok_or("Native state directory absent")?
            .join("nsh-remote");
        Self::start(Options {
            directory,
            host: HostSource::Configured(crate::Config::from_env()),
            callback_scheme: Some(super::configuration::APP_ID.into()),
            account: Some(configuration.account()),
            store,
        })
    }

    fn start(options: Options) -> std::result::Result<Self, String> {
        let shared = Arc::new(Shared {
            closed: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            reserved: AtomicBool::new(false),
            transition: AtomicBool::new(false),
            count: AtomicUsize::new(0),
            state: Mutex::new(State {
                starting: true,
                ..State::default()
            }),
        });
        let (jobs, receiver) = mpsc::sync_channel(CAPACITY);
        let working = shared.clone();
        thread::Builder::new()
            .name("codync-tsx-remote".into())
            .spawn(move || {
                match Worker::open(options, working.clone()) {
                    Ok(worker) => worker.run(receiver),
                    Err(_) => {
                        let mut state = working.state.lock().expect("remote state");
                        state.starting = false;
                        state.error = Some("Remote state unavailable; existing files preserved");
                    }
                }
                working.finished.store(true, Ordering::Release);
            })
            .map_err(|_| "Cannot start Remote worker")?;
        Ok(Self(Arc::new(Core { shared, jobs })))
    }

    pub fn poll(&self) -> Value {
        let state = self.0.shared.state.lock().expect("remote state");
        json!({"scope":if self.0.shared.closed.load(Ordering::Acquire) { None } else { state.scope.as_ref() },
            "revision":state.revision,"locked":state.locked,"starting":state.starting,
            "error":state.error,"receipts":state.receipts})
    }

    pub fn read(&self, method: String, body: Value) -> std::result::Result<Pending, String> {
        schema::read(&method, &body)?;
        self.submit(Operation::Read(method), body, None)
    }

    pub fn mutate(
        &self,
        action: String,
        body: Value,
        label: String,
    ) -> std::result::Result<Pending, String> {
        if label.is_empty() || label.len() > 256 || label.chars().any(char::is_control) {
            return Err("Invalid Remote action label".into());
        }
        let action = schema::action(&action, &body)?;
        self.submit(
            Operation::Mutate(action),
            body,
            Some(uuid::Uuid::new_v4().to_string()),
        )
    }

    pub fn acknowledge(&self, body: Value) -> std::result::Result<Pending, String> {
        schema::exact(&body, &["expectedScope", "receiptId", "originalScope"])?;
        for key in ["expectedScope", "receiptId", "originalScope"] {
            schema::id(&body, key)?;
        }
        self.submit(Operation::Ack, body, None)
    }

    fn submit(
        &self,
        operation: Operation,
        body: Value,
        id: Option<String>,
    ) -> std::result::Result<Pending, String> {
        let shared = &self.0.shared;
        let mut state = shared.state.lock().expect("remote state");
        let scope = schema::id(&body, "expectedScope")?;
        if shared.closed.load(Ordering::Acquire) || state.scope.as_deref() != Some(scope.as_str()) {
            return Err("Remote is closed, initializing or its identity changed; not sent".into());
        }
        if matches!(operation, Operation::Mutate(_)) && state.locked {
            return Err("Remote has pending or Unknown work; not sent".into());
        }
        if matches!(operation, Operation::Mutate(_)) && state.receipts.len() >= 32 {
            return Err("Remote durable receipt capacity reached; not sent".into());
        }
        shared
            .count
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < CAPACITY).then_some(count + 1)
            })
            .map_err(|_| "Remote queue is full; not sent")?;
        let permit = Arc::new(Permit {
            shared: shared.clone(),
            cancelled: AtomicBool::new(false),
        });
        let (reply, receiver) = mpsc::sync_channel(1);
        let identity_change = matches!(
            operation,
            Operation::Mutate(Action::FinishSignIn | Action::SignOut | Action::DeleteAccount)
        );
        let mutation = matches!(operation, Operation::Mutate(_));
        self.0
            .jobs
            .try_send(Job {
                operation,
                body,
                scope: scope.clone(),
                id: id.clone(),
                deadline: Instant::now() + Duration::from_secs(30),
                permit: permit.clone(),
                reply,
            })
            .map_err(|_| "Remote queue unavailable; not sent")?;
        if mutation {
            shared.reserved.store(true, Ordering::Release);
            state.locked = true;
        }
        if identity_change {
            shared.transition.store(true, Ordering::Release);
            state.scope = None;
            state.overview = Value::Null;
        }
        Ok(Pending {
            receiver,
            permit,
            scope,
            id,
        })
    }

    pub fn close(&self) {
        self.0.shared.closed.store(true, Ordering::Release);
        self.0.shared.state.lock().expect("remote state").scope = None;
    }
}

struct Worker {
    shared: Arc<Shared>,
    ledger: Ledger,
    account: Option<AccountSession>,
    account_identity: Option<String>,
    cloud: Option<cloud::Cloud>,
    inventory: Option<cloud::Inventory>,
    computers: Vec<cloud::Computer>,
    previews: BTreeMap<String, managed::Preview>,
    phase: &'static str,
    attempt: Option<u64>,
    callback_scheme: Option<String>,
    host: HostSource,
    managed: Option<managed::Computer>,
    host_identity: Option<Value>,
    overview: Value,
}

impl Worker {
    fn open(options: Options, shared: Arc<Shared>) -> Result<Self> {
        ensure!(
            options.directory.is_absolute(),
            "Remote state directory must be absolute"
        );
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&options.directory)?;
        let ledger = Ledger::open(options.directory)?;
        let mut account = options
            .account
            .map(|config| AccountSession::new(config, options.store))
            .transpose()?;
        let mut phase = if account.is_some() {
            "signedOut"
        } else {
            "unconfigured"
        };
        let mut account_error = None;
        if let Some(account) = &mut account {
            if account.restore().is_err() {
                account_error = Some("Saved account could not be verified");
            }
            if account.user().is_some() {
                phase = "signedIn";
            }
        }
        let mut overview = empty_overview(account.is_some(), options.callback_scheme.as_deref());
        overview["errors"]["account"] = json!(account_error);
        let account_identity = account
            .as_ref()
            .and_then(AccountSession::user)
            .map(|user| user.id.clone());
        Ok(Self {
            shared,
            ledger,
            account,
            account_identity,
            cloud: None,
            inventory: None,
            computers: Vec::new(),
            previews: BTreeMap::new(),
            phase,
            attempt: None,
            callback_scheme: options.callback_scheme,
            host: options.host,
            managed: None,
            host_identity: None,
            overview,
        })
    }

    fn publish(&mut self) {
        let mut state = self.shared.state.lock().expect("remote state");
        let scope = (!self.ledger.sealed()
            && !self.shared.closed.load(Ordering::Acquire)
            && !self.shared.transition.load(Ordering::Acquire))
        .then(|| self.ledger.scope().to_owned());
        let receipts = self.ledger.retained();
        let locked = self.ledger.admission_locked() || self.shared.reserved.load(Ordering::Acquire);
        if state.scope != scope {
            state.revision = 0;
        }
        let mut overview = self.overview.clone();
        overview["revision"] = state.revision.into();
        if state.overview != overview || state.receipts != receipts || state.locked != locked {
            if state.revision == MAX_REVISION {
                state.scope = None;
                state.error = Some("Remote revision exhausted; reopen the session");
                return;
            }
            state.revision += 1;
        }
        state.starting = false;
        state.scope = scope;
        state.locked = locked;
        state.overview = overview;
        state.overview["revision"] = state.revision.into();
        state.receipts = receipts;
    }

    fn account_projection(&mut self) {
        if self.ledger.sealed() {
            return;
        }
        let identity = self
            .account
            .as_ref()
            .and_then(AccountSession::user)
            .map(|user| user.id.clone());
        if identity != self.account_identity {
            if self.ledger.rotate_scope().is_err() {
                self.shared.closed.store(true, Ordering::Release);
                self.overview = Value::Null;
                return;
            }
            self.account_identity = identity;
            self.clear_cloud();
        }
        let user = self
            .account
            .as_ref()
            .and_then(AccountSession::user)
            .and_then(|user| {
                let email = user
                    .email_addresses
                    .iter()
                    .find(|email| Some(&email.id) == user.primary_email_address_id.as_ref());
                if user.id.is_empty()
                    || user.id.len() > 256
                    || user.id.chars().any(char::is_control)
                    || email.is_some_and(|email| {
                        email.email_address.len() > 512
                            || email.email_address.chars().any(char::is_control)
                    })
                {
                    return None;
                }
                Some(
                    json!({"userId":user.id,"email":email.map(|email|email.email_address.clone())}),
                )
            });
        if self.phase == "signedIn" && user.is_none() {
            self.phase = "verificationRequired";
        }
        self.overview["account"] = json!({"configured":self.account.is_some(),"ready":self.account.is_some(),
            "phase":self.phase,"user":user,"attempt":self.attempt.map(|attempt|attempt.to_string()),
            "callbackScheme":self.callback_scheme,"error":self.overview["errors"]["account"]});
    }

    fn refresh(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(25);
        let computer = self
            .host
            .load()
            .and_then(|host| managed::Computer::read(host, deadline));
        match computer {
            Ok(computer) => {
                if self
                    .host_identity
                    .as_ref()
                    .is_some_and(|old| *old != computer.identity)
                    && self.ledger.rotate_scope().is_err()
                {
                    self.shared.closed.store(true, Ordering::Release);
                    return;
                }
                self.overview["managed"] = json!([computer.public]);
                self.host_identity = Some(computer.identity.clone());
                self.overview["errors"]["managed"] = Value::Null;
                self.managed = Some(computer);
            }
            Err(_) => {
                self.managed = None;
                self.overview["managed"] = json!([]);
                self.overview["errors"]["managed"] =
                    "Managed Host is unavailable; controls disabled".into();
            }
        }
        self.refresh_cloud(deadline);
        self.account_projection();
        if serde_json::to_vec(&self.overview)
            .map_or(true, |bytes| bytes.len() > 4 * 1024 * 1024 - 4096)
        {
            self.managed = None;
            self.clear_cloud();
            self.overview["managed"] = json!([]);
            self.overview["errors"]["managed"] =
                "Combined Remote projection exceeds budget; controls disabled".into();
            self.overview["errors"]["computers"] =
                "Combined Remote projection exceeds budget; controls disabled".into();
        }
        self.publish();
    }

    fn cloud(&mut self, deadline: Instant) -> Result<&cloud::Cloud> {
        let account = self
            .account
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("Account unconfigured"))?;
        account.set_deadline(deadline);
        if !self
            .cloud
            .as_ref()
            .is_some_and(|cloud| cloud.current(account))
        {
            self.cloud = Some(cloud::Cloud::new(account, deadline)?);
        }
        self.cloud
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Cloud unavailable"))
    }

    fn clear_cloud(&mut self) {
        self.cloud = None;
        self.inventory = None;
        self.computers.clear();
        self.overview["computers"] = json!([]);
        self.overview["cloud"] = json!({"loaded":false,"available":false,"limit":0,"providers":[],"machines":[],"error":null});
    }

    fn refresh_cloud(&mut self, deadline: Instant) {
        if self
            .account
            .as_ref()
            .and_then(AccountSession::user)
            .is_none()
        {
            self.clear_cloud();
            return;
        }
        let result = (|| -> Result<_> {
            let cloud = self.cloud(deadline)?.clone();
            let inventory = cloud.inventory(deadline)?;
            let computers = cloud.computers(deadline)?;
            let public = cloud::computers_public(&computers, self.managed.as_ref())?;
            Ok((inventory, computers, public))
        })();
        match result {
            Ok((inventory, computers, public)) => {
                self.overview["cloud"] = inventory.public().unwrap_or(Value::Null);
                self.overview["computers"] = public;
                self.overview["errors"]["computers"] = Value::Null;
                self.inventory = Some(inventory);
                self.computers = computers;
            }
            Err(_) => {
                self.clear_cloud();
                self.overview["cloud"]["error"] = "Cloud inventory could not be verified".into();
                self.overview["errors"]["computers"] =
                    "Account computer list could not be verified".into();
            }
        }
    }

    fn run(mut self, receiver: mpsc::Receiver<Job>) {
        self.account_projection();
        self.publish();
        self.refresh();
        let mut next_refresh = Instant::now() + Duration::from_secs(5);
        while !self.shared.closed.load(Ordering::Acquire) {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(job) => {
                    drop(self.shared.state.lock().expect("remote admission"));
                    let result = self
                        .execute(&job)
                        .map_err(|_| "Remote request could not be completed safely".to_owned());
                    if matches!(job.operation, Operation::Mutate(_)) {
                        self.shared.reserved.store(false, Ordering::Release);
                        self.shared.transition.store(false, Ordering::Release);
                        next_refresh = Instant::now();
                    }
                    self.publish();
                    let _ = job.reply.send(result);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() >= next_refresh
                && !self.ledger.admission_locked()
                && !self.shared.reserved.load(Ordering::Acquire)
            {
                self.refresh();
                next_refresh = Instant::now() + Duration::from_secs(5);
            }
        }
        let _ = self.ledger.close();
        self.publish();
    }

    fn execute(&mut self, job: &Job) -> Result<Value> {
        if let Operation::Mutate(action) = job.operation {
            return self.mutate(job, action);
        }
        self.current(job)?;
        let value = match &job.operation {
            Operation::Read(method) if method == "overview" => {
                let state = self.shared.state.lock().expect("remote state");
                state.overview.clone()
            }
            Operation::Read(method) if method == "receipt" => {
                let id = schema::id(&job.body, "receiptId").map_err(anyhow::Error::msg)?;
                let receipt = self
                    .ledger
                    .retained()
                    .into_iter()
                    .find(|receipt| receipt.id == id)
                    .ok_or_else(|| anyhow::anyhow!("Exact Remote receipt unavailable"))?;
                receipt_result(&receipt)
            }
            Operation::Read(method)
                if matches!(method.as_str(), "joinPreview" | "leavePreview") =>
            {
                let computer = managed::Computer::read(self.host.load()?, job.deadline)?;
                computer.validate(Action::LeaveAccount, &job.body)?;
                let join = method == "joinPreview";
                let user = self
                    .account
                    .as_ref()
                    .and_then(AccountSession::user)
                    .map(|user| user.id.clone());
                if join {
                    ensure!(user.is_some(), "Sign in before join preview");
                }
                self.previews
                    .retain(|_, preview| preview.current(&job.scope));
                ensure!(self.previews.len() < 8, "Remote preview capacity reached");
                let preview = computer.preview(&job.scope, join, user, job.deadline)?;
                let value = preview.public.clone();
                self.previews.insert(
                    value["token"].as_str().unwrap_or_default().to_owned(),
                    preview,
                );
                value
            }
            Operation::Ack => {
                self.ledger.acknowledge(
                    job.body["receiptId"].as_str().unwrap_or_default(),
                    job.body["originalScope"].as_str().unwrap_or_default(),
                )?;
                json!({"acknowledged":true})
            }
            _ => anyhow::bail!("Unsupported Remote read"),
        };
        self.current(job)?;
        Ok(json!({"scope":job.scope,"value":value}))
    }

    fn current(&self, job: &Job) -> Result<()> {
        ensure!(
            !self.shared.closed.load(Ordering::Acquire)
                && !job.permit.cancelled.load(Ordering::Acquire)
                && Instant::now() < job.deadline
                && self.ledger.scope() == job.scope
                && !self.ledger.sealed(),
            "Remote identity, consumer or deadline changed"
        );
        Ok(())
    }

    fn mutate(&mut self, job: &Job, action: Action) -> Result<Value> {
        let id = job
            .id
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Remote request ID absent"))?;
        if self.current(job).is_err() {
            return Ok(not_sent(
                &job.scope,
                "Remote identity, consumer or deadline changed",
            ));
        }
        let receipt = self.ledger.admit_request(&job.scope, id.clone(), action)?;
        if let Some(account) = &mut self.account {
            account.set_deadline(job.deadline);
        }
        let prepared = self.prepare(job, action);
        if prepared.is_err() || self.current(job).is_err() {
            let receipt = self
                .ledger
                .complete(&receipt.id, &job.scope, Outcome::NotSent)?;
            return Ok(receipt_result(&receipt));
        }
        self.ledger.dispatch(id, &job.scope)?;
        self.publish();
        if self.shared.closed.load(Ordering::Acquire)
            || job.permit.cancelled.load(Ordering::Acquire)
            || Instant::now() >= job.deadline
            || self.ledger.scope() != job.scope
        {
            let receipt = self.ledger.complete(id, &job.scope, Outcome::NotSent)?;
            return Ok(receipt_result(&receipt));
        }
        let result = self.perform(job, action);
        let (receipt, value) = match result {
            Ok((value, Some(changed))) => (
                self.ledger.complete_identity(id, &job.scope, changed)?,
                value,
            ),
            Ok((value, None)) => (
                self.ledger.complete(id, &job.scope, Outcome::Succeeded)?,
                value,
            ),
            Err(error) => {
                let outcome = if error.is::<Refusal>() {
                    Outcome::Failed
                } else {
                    Outcome::Unknown
                };
                (self.ledger.complete(id, &job.scope, outcome)?, Value::Null)
            }
        };
        if receipt.next_scope.is_some() {
            self.account_identity = self
                .account
                .as_ref()
                .and_then(AccountSession::user)
                .map(|user| user.id.clone());
            self.clear_cloud();
        }
        if matches!(
            action,
            Action::CloudCreate
                | Action::CloudSaveKey
                | Action::CloudRemoveKey
                | Action::CloudRename
                | Action::CloudDelete
                | Action::CloudDeleteSnapshots
                | Action::RemoveAccountComputer
        ) {
            self.clear_cloud();
        }
        self.account_projection();
        if receipt.outcome == Outcome::Succeeded && self.managed.is_some() {
            self.overview["managed"] = json!([]);
            self.overview["errors"]["managed"] = "Waiting for verified Host refresh".into();
        }
        let mut answer = receipt_result(&receipt);
        if !value.is_null() {
            answer["value"] = value;
        }
        Ok(answer)
    }

    fn prepare(&mut self, job: &Job, action: Action) -> Result<()> {
        match action {
            Action::JoinAccount | Action::LeaveAccount => {
                let computer = managed::Computer::read(self.host.load()?, job.deadline)?;
                computer.validate(action, &job.body)?;
                let user = self
                    .account
                    .as_ref()
                    .and_then(AccountSession::user)
                    .map(|user| user.id.clone());
                let join = action == Action::JoinAccount;
                if join {
                    ensure!(
                        user.as_deref() == job.body["userId"].as_str() && user.is_some(),
                        "Account changed before join"
                    );
                    ensure!(
                        computer.public["cloud"]["owner"].is_null()
                            && computer.public["cloud"]["relay"] == "codync",
                        "Host cannot join this account"
                    );
                    self.cloud(job.deadline)?;
                } else {
                    ensure!(
                        !computer.public["cloud"]["owner"].is_null(),
                        "Host already outside account"
                    );
                }
                let preview = self
                    .previews
                    .get(job.body["previewToken"].as_str().unwrap_or_default())
                    .ok_or_else(|| anyhow::anyhow!("Native preview absent"))?;
                preview.validate(&computer, &job.scope, join, user.as_deref(), job.deadline)?;
                self.managed = Some(computer);
            }
            Action::CloudCreate
            | Action::CloudSaveKey
            | Action::CloudRemoveKey
            | Action::CloudRename
            | Action::CloudDelete
            | Action::CloudDeleteSnapshots => {
                let cloud = self.cloud(job.deadline)?.clone();
                let inventory = cloud.inventory(job.deadline)?;
                inventory.validate(action, &job.body)?;
                self.inventory = Some(inventory);
            }
            Action::RemoveAccountComputer => {
                let cloud = self.cloud(job.deadline)?.clone();
                let computers = cloud.computers(job.deadline)?;
                cloud.validate_remove(&computers, self.managed.as_ref(), &job.body)?;
                ensure!(
                    !self
                        .host_identity
                        .as_ref()
                        .is_some_and(|identity| identity["computerId"] == job.body["computerId"]),
                    "Cannot remove this managed Host as another computer"
                );
                self.computers = computers;
            }
            Action::BeginSignIn => ensure!(
                self.account.is_some() && self.phase != "signedIn",
                "Account sign-in unavailable"
            ),
            Action::FinishSignIn | Action::CancelSignIn => ensure!(
                self.attempt.map(|attempt| attempt.to_string()).as_deref()
                    == job.body["attempt"].as_str(),
                "Account attempt changed"
            ),
            Action::SignOut | Action::DeleteAccount => {
                ensure!(
                    self.account
                        .as_ref()
                        .and_then(AccountSession::user)
                        .is_some_and(|user| Some(user.id.as_str()) == job.body["userId"].as_str()),
                    "Account user changed"
                );
                if action == Action::SignOut {
                    self.cloud(job.deadline)?;
                }
            }
            Action::ClearPairingOffer => ensure!(
                self.host_identity
                    .as_ref()
                    .is_some_and(|identity| identity["computerId"] == job.body["computerId"]),
                "Managed identity changed"
            ),
            _ => {
                let host = self.host.load()?;
                let computer = managed::Computer::read(host, job.deadline)?;
                let previous = self
                    .managed
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Managed Host unavailable"))?;
                if computer.identity != previous.identity {
                    self.ledger.rotate_scope()?;
                    self.host_identity = Some(computer.identity);
                    self.managed = None;
                    self.overview["managed"] = json!([]);
                    anyhow::bail!("Host identity changed");
                }
                computer.validate(action, &job.body)?;
                if action == Action::SetCloud
                    && job.body["enabled"] == true
                    && self
                        .account
                        .as_ref()
                        .and_then(AccountSession::user)
                        .is_some()
                    && computer.public["cloud"]["owner"].is_null()
                {
                    ensure!(
                        job.body["accountChoice"] == "ownRelay",
                        "Explicit account impact choice required"
                    );
                }
                self.managed = Some(computer);
            }
        }
        Ok(())
    }

    fn perform(&mut self, job: &Job, action: Action) -> Result<(Value, Option<bool>)> {
        let body = &job.body;
        match action {
            Action::JoinAccount | Action::LeaveAccount => {
                let preview = self
                    .previews
                    .remove(body["previewToken"].as_str().unwrap_or_default())
                    .ok_or_else(|| anyhow::anyhow!("Native preview no longer valid"))?;
                ensure!(
                    preview.current(&job.scope),
                    "Native impact preview expired before dispatch"
                );
                let computer = self
                    .managed
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Managed Host unavailable"))?;
                if action == Action::JoinAccount {
                    let cloud = self
                        .cloud
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("Cloud preflight unavailable"))?;
                    let value = cloud
                        .join(
                            &computer.host,
                            &computer.identity,
                            body["userId"].as_str().unwrap_or_default(),
                            job.deadline,
                        )
                        .map_err(|_| {
                            anyhow::anyhow!("Account join sequence uncertain; do not retry")
                        })?;
                    Ok((value, None))
                } else {
                    let response = computer.host.call("unclaim", &json!({}), job.deadline)?;
                    ensure!(response == json!({}), "Invalid account leave receipt");
                    Ok((Value::Null, None))
                }
            }
            Action::CloudCreate
            | Action::CloudSaveKey
            | Action::CloudRemoveKey
            | Action::CloudRename
            | Action::CloudDelete
            | Action::CloudDeleteSnapshots
            | Action::RemoveAccountComputer => {
                let cloud = self
                    .cloud
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Cloud preflight unavailable"))?;
                let value = cloud.perform(action, body, job.deadline)?;
                Ok((value, None))
            }
            Action::BeginSignIn => {
                let provider = match body["provider"].as_str() {
                    Some("apple") => Provider::Apple,
                    Some("google") => Provider::Google,
                    Some("github") => Provider::GitHub,
                    _ => anyhow::bail!("Unsupported sign-in provider"),
                };
                let browser = self
                    .account
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("Account unconfigured"))?
                    .begin_sign_in(provider)?;
                self.attempt = Some(browser.attempt);
                self.phase = "waitingForBrowser";
                Ok((
                    json!({"attempt":browser.attempt.to_string(),"url":browser.url}),
                    None,
                ))
            }
            Action::FinishSignIn => {
                let account = self
                    .account
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("Account unconfigured"))?;
                let outcome = account.finish_callback(
                    self.attempt
                        .ok_or_else(|| anyhow::anyhow!("Account attempt absent"))?,
                    body["callback"].as_str().unwrap_or_default(),
                )?;
                if outcome == CallbackOutcome::Ignored {
                    return Err(Refusal.into());
                }
                self.attempt = None;
                self.phase = if outcome == CallbackOutcome::SignedIn {
                    "signedIn"
                } else {
                    "verificationRequired"
                };
                Ok((
                    json!({"phase":self.phase}),
                    Some(outcome == CallbackOutcome::SignedIn),
                ))
            }
            Action::CancelSignIn => {
                self.account
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("Account unconfigured"))?
                    .cancel_sign_in();
                self.attempt = None;
                self.phase = "signedOut";
                Ok((Value::Null, None))
            }
            Action::ClearPairingOffer => {
                Ok((json!({"displayCleared":true,"hostCodeRevoked":false}), None))
            }
            Action::SignOut | Action::DeleteAccount => {
                let account = self
                    .account
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("Account unconfigured"))?;
                if action == Action::SignOut {
                    account.sign_out_native()?;
                    self.cloud
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("Sign-out Cloud preflight unavailable"))?
                        .revoke_current_device(job.deadline)
                        .map_err(|_| anyhow::anyhow!("Sign-out device cleanup uncertain"))?;
                } else {
                    account.delete_account()?;
                }
                self.attempt = None;
                self.phase = "signedOut";
                Ok((Value::Null, Some(true)))
            }
            _ => {
                let computer = self
                    .managed
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Managed Host unavailable"))?;
                let value = computer.perform(action, body, job.deadline)?;
                Ok((value, None))
            }
        }
    }
}

fn not_sent(scope: &str, message: &str) -> Value {
    json!({"scope":scope,"id":"","outcome":"notSent","message":message})
}

fn receipt_result(receipt: &Receipt) -> Value {
    let outcome = match receipt.outcome {
        Outcome::Queued | Outcome::Dispatched | Outcome::Unknown => "unknown",
        Outcome::Succeeded => "succeeded",
        Outcome::Failed => "failed",
        Outcome::NotSent => "notSent",
    };
    let mut value = json!({"scope":receipt.scope,"id":receipt.id,"outcome":outcome,
        "message":"Exact Remote operation receipt; no automatic retry"});
    if let Some(next_scope) = &receipt.next_scope {
        value["nextScope"] = next_scope.clone().into();
    }
    value
}

fn empty_overview(configured: bool, scheme: Option<&str>) -> Value {
    json!({"revision":0,"account":{"configured":configured,"ready":false,"phase":"unconfigured",
        "user":null,"attempt":null,"callbackScheme":scheme,"error":null},
        "capabilities":{"account":configured,"ssh":false,"sshInstall":false,"cloud":true},
        "managed":[],"ssh":{"profiles":[],"status":{},"needsLinger":[],"defaultRemotePort":19222},
        "computers":[],"cloud":{"loaded":false,"available":false,"limit":0,"providers":[],"machines":[],"error":null},
        "errors":{"account":null,"managed":null,"ssh":"SSH native adapter is not connected","computers":null}})
}
