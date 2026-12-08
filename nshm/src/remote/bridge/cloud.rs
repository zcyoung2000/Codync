use super::super::cloud::DeviceIdentity;
use super::super::secrets::Secret;
use super::*;
use reqwest::{Method, Url, blocking::Client};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone)]
pub(super) struct Cloud {
    http: Client,
    base: Url,
    token: Secret,
    identity: Arc<DeviceIdentity>,
    user: String,
    expires: Instant,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Credential {
    hint: String,
    problem: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    blocking: Option<bool>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Setup {
    page: String,
    commands: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    steps: Option<Vec<String>>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Offer {
    label: String,
    detail: String,
    url: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Provider {
    provider: String,
    name: String,
    region: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<String>,
    key_prompt: String,
    setup: Setup,
    #[serde(skip_serializing_if = "Option::is_none")]
    offer: Option<Offer>,
    credential: Option<Credential>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Machine {
    cloud_computer_id: String,
    provider: String,
    provider_name: String,
    region: String,
    name: String,
    computer_id: Option<String>,
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    snapshots: Option<bool>,
    backup_at: Option<u64>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Inventory {
    available: bool,
    limit: u32,
    providers: Vec<Provider>,
    cloud_computers: Vec<Machine>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Computer {
    computer_id: String,
    name: String,
    sign_key: String,
    online: Option<bool>,
    last_seen_at: Option<u64>,
    claimed_at: Option<u64>,
    cloud: Option<Placement>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Placement {
    provider_name: String,
    region: String,
    state: String,
}

fn path_id(value: &str) -> Result<&str> {
    ensure!(
        !value.is_empty()
            && value.len() <= 256
            && !value.contains("..")
            && value != "."
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')),
        "Unsafe Cloud object ID"
    );
    Ok(value)
}

fn bounded(value: &Value, depth: usize) -> Result<()> {
    ensure!(depth <= 8, "Cloud public nesting exceeds budget");
    match value {
        Value::String(value) => ensure!(
            value.len() <= 4096
                && !value
                    .chars()
                    .any(|character| character.is_control() && !matches!(character, '\n' | '\t')),
            "Cloud public string invalid"
        ),
        Value::Array(list) => {
            ensure!(list.len() <= 500, "Cloud list exceeds budget");
            for value in list {
                bounded(value, depth + 1)?;
            }
        }
        Value::Object(object) => {
            ensure!(object.len() <= 32, "Cloud object exceeds budget");
            for value in object.values() {
                bounded(value, depth + 1)?;
            }
        }
        Value::Number(number) => ensure!(
            number.as_u64().is_some_and(|value| value <= MAX_REVISION),
            "Cloud numeric value invalid"
        ),
        _ => {}
    }
    Ok(())
}

fn https(value: &str) -> Result<()> {
    let url = Url::parse(value)?;
    ensure!(
        url.scheme() == "https" && url.username().is_empty() && url.password().is_none(),
        "Cloud public link must be HTTPS"
    );
    Ok(())
}

impl Machine {
    fn public(&self) -> Result<Value> {
        path_id(&self.cloud_computer_id)?;
        path_id(&self.provider)?;
        ensure!(
            matches!(
                self.state.as_str(),
                "starting" | "running" | "stopping" | "stopped" | "failed"
            ),
            "Unknown Cloud machine state"
        );
        if let Some(id) = &self.computer_id {
            path_id(id)?;
        }
        let mut value = serde_json::to_value(self)?;
        bounded(&value, 0)?;
        value["revision"] = managed::revision(&value).into();
        Ok(value)
    }
}

impl Inventory {
    pub(super) fn public(&self) -> Result<Value> {
        ensure!(
            self.limit <= 500 && self.providers.len() <= 500 && self.cloud_computers.len() <= 500,
            "Cloud inventory exceeds budget"
        );
        let mut ids = BTreeSet::new();
        for provider in &self.providers {
            path_id(&provider.provider)?;
            ensure!(ids.insert(&provider.provider), "Duplicate Cloud provider");
            if !provider.setup.page.is_empty() {
                https(&provider.setup.page)?;
            }
            if let Some(offer) = &provider.offer {
                https(&offer.url)?;
            }
            bounded(&serde_json::to_value(provider)?, 0)?;
        }
        let mut machines = Vec::new();
        let mut ids = BTreeSet::new();
        for machine in &self.cloud_computers {
            ensure!(
                ids.insert(&machine.cloud_computer_id),
                "Duplicate Cloud machine"
            );
            machines.push(machine.public()?);
        }
        let value = json!({"loaded":true,"available":self.available,"limit":self.limit,"providers":self.providers,"machines":machines,"error":null});
        ensure!(
            serde_json::to_vec(&value)?.len() <= 4 * 1024 * 1024,
            "Cloud public inventory exceeds budget"
        );
        Ok(value)
    }

    pub(super) fn validate(&self, action: Action, body: &Value) -> Result<()> {
        match action {
            Action::CloudCreate | Action::CloudSaveKey | Action::CloudRemoveKey => {
                let provider = self
                    .providers
                    .iter()
                    .find(|provider| Some(provider.provider.as_str()) == body["provider"].as_str())
                    .ok_or_else(|| anyhow::anyhow!("Provider no longer listed"))?;
                if action == Action::CloudCreate {
                    ensure!(
                        self.available
                            && self.cloud_computers.len() < self.limit as usize
                            && provider
                                .credential
                                .as_ref()
                                .is_some_and(|credential| credential.blocking != Some(true)),
                        "Cloud creation unavailable or over quota"
                    );
                } else if action == Action::CloudRemoveKey {
                    ensure!(
                        provider.credential.is_some()
                            && !self
                                .cloud_computers
                                .iter()
                                .any(|machine| machine.provider == provider.provider),
                        "Provider key still in use or absent"
                    );
                } else {
                    ensure!(self.available, "Cloud credential storage unavailable");
                }
            }
            Action::CloudRename | Action::CloudDeleteSnapshots | Action::CloudDelete => {
                let machine = self
                    .cloud_computers
                    .iter()
                    .find(|machine| {
                        Some(machine.cloud_computer_id.as_str()) == body["cloudComputerId"].as_str()
                    })
                    .ok_or_else(|| anyhow::anyhow!("Cloud machine no longer listed"))?;
                ensure!(
                    machine.public()?["revision"] == body["revision"],
                    "Cloud machine revision changed"
                );
                if action == Action::CloudDeleteSnapshots {
                    ensure!(
                        machine.snapshots != Some(false)
                            && (machine.computer_id.is_some() || machine.state == "failed"),
                        "Cloud snapshots unavailable while preparing"
                    );
                }
            }
            _ => anyhow::bail!("Unsupported Cloud action"),
        }
        Ok(())
    }
}

impl Computer {
    fn public(&self, all: &[Self], managed: Option<&managed::Computer>) -> Result<Value> {
        path_id(&self.computer_id)?;
        let key = super::super::protocol::unb64_n::<32>(&self.sign_key)?;
        ensure!(
            super::super::protocol::computer_id(&key) == self.computer_id,
            "Cloud computer signing identity inconsistent"
        );
        let used = |id: &str, name: &str| {
            managed.is_some_and(|computer| {
                computer.public["id"] == id && computer.public["name"] == name
            })
        };
        let older = self.online != Some(true)
            && all.iter().any(|other| {
                other.computer_id != self.computer_id
                    && other.name == self.name
                    && (other.online == Some(true) || used(&other.computer_id, &other.name))
                    && (other.claimed_at.is_none()
                        || self.last_seen_at.is_none()
                        || self.last_seen_at <= other.claimed_at)
            });
        let mut value = json!({"computerId":self.computer_id,"name":self.name,"online":self.online==Some(true),"olderCopy":older,"cloud":self.cloud});
        bounded(&value, 0)?;
        if let Some(cloud) = &self.cloud {
            ensure!(
                matches!(
                    cloud.state.as_str(),
                    "starting" | "running" | "stopping" | "stopped" | "failed"
                ),
                "Unknown account computer state"
            );
        }
        value["revision"] = managed::revision(&value).into();
        Ok(value)
    }
}

pub(super) fn computers_public(
    computers: &[Computer],
    managed: Option<&managed::Computer>,
) -> Result<Value> {
    ensure!(
        computers.len() <= 500,
        "Account computer list exceeds budget"
    );
    let mut ids = BTreeSet::new();
    let values = computers
        .iter()
        .map(|computer| {
            ensure!(
                ids.insert(&computer.computer_id),
                "Duplicate account computer"
            );
            computer.public(computers, managed)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(values.into())
}

impl Cloud {
    pub(super) fn new(account: &mut AccountSession, deadline: Instant) -> Result<Self> {
        let user = account
            .user()
            .ok_or_else(|| anyhow::anyhow!("Sign in first"))?
            .id
            .clone();
        account.set_deadline(deadline);
        let token = account.session_token()?;
        ensure!(
            account.user().is_some_and(|current| current.id == user),
            "Account changed during token request"
        );
        Ok(Self {
            http: super::super::http_client(Duration::from_secs(20))?,
            base: super::super::endpoint(account.cloud_url())?,
            token,
            identity: account.device_identity()?,
            user,
            expires: Instant::now() + Duration::from_secs(45),
        })
    }

    pub(super) fn current(&self, account: &AccountSession) -> bool {
        Instant::now() < self.expires && account.user().is_some_and(|user| user.id == self.user)
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        signed: bool,
        deadline: Instant,
    ) -> Result<Value> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        ensure!(!remaining.is_zero(), "Cloud deadline expired");
        let url = self.base.join(path)?;
        ensure!(url.origin() == self.base.origin(), "Cloud origin changed");
        let bytes = body
            .map(serde_json::to_vec)
            .transpose()?
            .unwrap_or_default();
        let mut request = self
            .http
            .request(method.clone(), url.clone())
            .bearer_auth(self.token.expose())
            .header("Codync-App", super::super::APP_HEADER)
            .timeout(remaining.min(Duration::from_secs(20)));
        if signed {
            request = request.header(
                "Codync-Sig",
                self.identity
                    .signature_header(method.as_str(), &url, &bytes),
            );
        }
        if body.is_some() {
            request = request
                .header("Content-Type", "application/json")
                .body(bytes);
        }
        super::super::service::public_response(
            request
                .send()
                .map_err(|_| anyhow::anyhow!("Cloud operation uncertain"))?,
        )
    }

    pub(super) fn inventory(&self, deadline: Instant) -> Result<Inventory> {
        let inventory: Inventory = serde_json::from_value(self.request(
            Method::GET,
            "v1/cloud-computers",
            None,
            false,
            deadline,
        )?)?;
        inventory.public()?;
        Ok(inventory)
    }

    pub(super) fn computers(&self, deadline: Instant) -> Result<Vec<Computer>> {
        let value = self.request(Method::GET, "v1/computers", None, true, deadline)?;
        let computers: Vec<Computer> = serde_json::from_value(value["computers"].clone())?;
        computers_public(&computers, None)?;
        Ok(computers)
    }

    pub(super) fn validate_remove(
        &self,
        computers: &[Computer],
        managed: Option<&managed::Computer>,
        body: &Value,
    ) -> Result<()> {
        ensure!(
            body["userId"] == self.user,
            "Account removal identity changed"
        );
        let computer = computers
            .iter()
            .find(|computer| Some(computer.computer_id.as_str()) == body["computerId"].as_str())
            .ok_or_else(|| anyhow::anyhow!("Account computer absent"))?;
        ensure!(
            computer.online == Some(false)
                && computer.cloud.is_none()
                && !managed.is_some_and(|managed| managed.public["id"] == computer.computer_id),
            "Only other offline non-cloud computers may be removed"
        );
        ensure!(
            computer.public(computers, managed)?["revision"] == body["revision"],
            "Account computer revision changed"
        );
        Ok(())
    }

    pub(super) fn join(
        &self,
        host: &Host,
        identity: &Value,
        user: &str,
        deadline: Instant,
    ) -> Result<Value> {
        ensure!(self.user == user, "Account identity changed before claim");
        let mut status = host.call("cloudStatus", &json!({}), deadline)?;
        ensure!(
            status["owner"].is_null() && status["relay"] == "codync",
            "Host is already owned or on a private relay"
        );
        if status["enabled"] != true {
            status = host.call("setCloud", &json!({"enabled":true}), deadline)?;
        }
        ensure!(
            status["enabled"] == true
                && status["relay"] == "codync"
                && super::super::endpoint(status["url"].as_str().unwrap_or_default())? == self.base,
            "Host and account Cloud differ"
        );
        let challenge =
            self.request(Method::POST, "v1/claims", Some(&json!({})), false, deadline)?;
        let claim_id = path_id(challenge["claimId"].as_str().unwrap_or_default())?;
        let nonce = schema::text(&challenge, "nonce", 512).map_err(anyhow::Error::msg)?;
        let signed = host.call(
            "claimSign",
            &json!({"claimId":claim_id,"nonce":nonce,"userId":user}),
            deadline,
        )?;
        ensure!(
            signed["computerId"] == identity["computerId"]
                && signed["signKey"] == identity["signKey"]
                && signed["boxKey"] == identity["boxKey"],
            "Claim Host identity mismatch"
        );
        let key =
            super::super::protocol::unb64_n::<32>(signed["signKey"].as_str().unwrap_or_default())?;
        let signature =
            super::super::protocol::unb64_n::<64>(signed["sig"].as_str().unwrap_or_default())?;
        let input = super::super::protocol::claim_input(
            claim_id,
            &nonce,
            user,
            signed["computerId"].as_str().unwrap_or_default(),
            signed["boxKey"].as_str().unwrap_or_default(),
        );
        super::super::protocol::verify(&key, input.as_bytes(), &signature)?;
        let mut wire = json!({"computerId":signed["computerId"],"signKey":signed["signKey"],"boxKey":signed["boxKey"],"sig":signed["sig"]});
        for field in ["name", "platform", "version"] {
            wire[field] = schema::text(&signed, field, 512)
                .map_err(anyhow::Error::msg)?
                .into();
        }
        wire["device"] = if signed["device"].is_null() {
            Value::Null
        } else {
            schema::text(&signed, "device", 512)
                .map_err(anyhow::Error::msg)?
                .into()
        };
        let response = self.request(
            Method::POST,
            &format!("v1/claims/{claim_id}/complete"),
            Some(&wire),
            false,
            deadline,
        )?;
        ensure!(
            response["computer"]["computerId"] == identity["computerId"]
                && response["computer"]["signKey"] == identity["signKey"],
            "Cloud claim receipt identity mismatch"
        );
        Ok(json!({"computerId":identity["computerId"],"accountUserId":user}))
    }

    pub(super) fn revoke_current_device(&self, deadline: Instant) -> Result<()> {
        let value = self.request(Method::GET, "v1/devices", None, false, deadline)?;
        let devices = value["devices"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("Invalid account device list"))?;
        ensure!(devices.len() <= 500, "Account device list exceeds budget");
        let key = self.identity.public_key_b64();
        let own = devices
            .iter()
            .filter(|device| device["deviceKey"] == key)
            .collect::<Vec<_>>();
        ensure!(own.len() <= 1, "Duplicate account device identity");
        if let Some(device) = own.first() {
            let id = path_id(device["deviceId"].as_str().unwrap_or_default())?;
            let response = self.request(
                Method::DELETE,
                &format!("v1/devices/{id}"),
                None,
                false,
                deadline,
            )?;
            ensure!(
                response == json!({}),
                "Invalid account device revocation receipt"
            );
        }
        Ok(())
    }

    pub(super) fn perform(&self, action: Action, body: &Value, deadline: Instant) -> Result<Value> {
        let (method, path, wire) = match action {
            Action::CloudCreate => (
                Method::POST,
                "v1/cloud-computers".to_owned(),
                Some(json!({"provider":body["provider"],"name":body["name"]})),
            ),
            Action::CloudSaveKey => (
                Method::PUT,
                format!(
                    "v1/cloud-credentials/{}",
                    path_id(body["provider"].as_str().unwrap_or_default())?
                ),
                Some(json!({"key":body["key"]})),
            ),
            Action::CloudRemoveKey => (
                Method::DELETE,
                format!(
                    "v1/cloud-credentials/{}",
                    path_id(body["provider"].as_str().unwrap_or_default())?
                ),
                None,
            ),
            Action::CloudRename => (
                Method::PATCH,
                format!(
                    "v1/cloud-computers/{}",
                    path_id(body["cloudComputerId"].as_str().unwrap_or_default())?
                ),
                Some(json!({"name":body["name"]})),
            ),
            Action::CloudDelete => (
                Method::DELETE,
                format!(
                    "v1/cloud-computers/{}",
                    path_id(body["cloudComputerId"].as_str().unwrap_or_default())?
                ),
                None,
            ),
            Action::CloudDeleteSnapshots => (
                Method::DELETE,
                format!(
                    "v1/cloud-computers/{}/snapshots",
                    path_id(body["cloudComputerId"].as_str().unwrap_or_default())?
                ),
                None,
            ),
            Action::RemoveAccountComputer => (
                Method::DELETE,
                format!(
                    "v1/computers/{}",
                    path_id(body["computerId"].as_str().unwrap_or_default())?
                ),
                None,
            ),
            _ => anyhow::bail!("Unsupported Cloud mutation"),
        };
        let response = self.request(method, &path, wire.as_ref(), false, deadline)?;
        match action {
            Action::CloudCreate | Action::CloudRename => {
                let machine: Machine = serde_json::from_value(response["cloudComputer"].clone())?;
                ensure!(
                    machine.name == body["name"],
                    "Cloud did not confirm the requested name"
                );
                if action == Action::CloudRename {
                    ensure!(
                        machine.cloud_computer_id == body["cloudComputerId"],
                        "Cloud machine identity mismatch"
                    );
                } else {
                    ensure!(
                        machine.provider == body["provider"],
                        "Cloud provider identity mismatch"
                    );
                }
                Ok(json!({"cloudComputer":machine.public()?}))
            }
            Action::CloudSaveKey => {
                let credential: Credential =
                    serde_json::from_value(response["credential"].clone())?;
                let value = serde_json::to_value(credential)?;
                bounded(&value, 0)?;
                ensure!(
                    !value
                        .to_string()
                        .contains(body["key"].as_str().unwrap_or_default()),
                    "Cloud echoed a write-only provider key"
                );
                Ok(json!({"credential":value}))
            }
            _ => {
                ensure!(response == json!({}), "Invalid Cloud mutation receipt");
                Ok(Value::Null)
            }
        }
    }
}
