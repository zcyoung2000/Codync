use super::*;
use sha2::{Digest, Sha256};

pub(super) struct Computer {
    pub identity: Value,
    pub public: Value,
    pub(super) host: Host,
}

pub(super) struct Preview {
    pub public: Value,
    identity: Value,
    join: bool,
    scope: String,
}

impl Preview {
    pub(super) fn current(&self, scope: &str) -> bool {
        self.scope == scope
            && self.public["expiresAt"]
                .as_i64()
                .is_some_and(|expiry| expiry > super::super::now_ms())
    }

    pub(super) fn validate(
        &self,
        computer: &Computer,
        scope: &str,
        join: bool,
        user: Option<&str>,
        deadline: Instant,
    ) -> Result<()> {
        ensure!(
            self.current(scope)
                && self.join == join
                && self.identity == computer.identity
                && self.public["computerRevision"] == computer.public["revision"]
                && self.public["userId"].as_str() == user,
            "Impact preview identity, target or expiry changed"
        );
        ensure!(
            computer.names(join, user, deadline)? == self.public["names"],
            "Affected device names changed; inspect a new preview"
        );
        Ok(())
    }
}

pub(super) fn revision(value: &Value) -> String {
    let digest: [u8; 32] = Sha256::digest(serde_json::to_vec(value).expect("public JSON")).into();
    super::super::protocol::b64(&digest)
}

fn string(value: &Value, key: &str) -> Result<String> {
    schema::text(value, key, 512).map_err(anyhow::Error::msg)
}

fn optional(value: &Value, key: &str) -> Result<Value> {
    if value.get(key).is_none_or(Value::is_null) {
        return Ok(Value::Null);
    }
    Ok(string(value, key)?.into())
}

fn boolean(value: &Value, key: &str) -> Result<bool> {
    value[key]
        .as_bool()
        .ok_or_else(|| anyhow::anyhow!("Invalid public Remote boolean"))
}

fn list<'value>(value: &'value Value, field: &str) -> Result<&'value [Value]> {
    let list = value[field]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("Invalid public Remote list"))?;
    ensure!(list.len() <= 500, "Public Remote list exceeds budget");
    Ok(list)
}

fn request(value: &Value, pairing: bool) -> Result<Value> {
    let expiry = value["expiresAt"]
        .as_i64()
        .filter(|value| *value > 0 && *value <= MAX_REVISION as i64)
        .ok_or_else(|| anyhow::anyhow!("Invalid Remote request expiry"))?;
    let code = optional(value, "code")?;
    ensure!(
        code.is_null()
            || code.as_str().is_some_and(
                |code| code.len() == 6 && code.bytes().all(|byte| byte.is_ascii_digit())
            ),
        "Invalid comparison code"
    );
    let mut public = json!({"id":string(value,"requestId")?,"deviceName":string(value,"deviceName")?,
        "platform":string(value,"platform")?,"email":optional(value,"email")?,"code":code,"expiresAt":expiry});
    if pairing {
        public["canJoin"] = boolean(value, "canJoin")?.into();
        public["phoneOnly"] = boolean(value, "phoneOnly")?.into();
        let names = list(value, "removes")?;
        ensure!(
            names.iter().all(|value| value
                .as_str()
                .is_some_and(|name| name.len() <= 512 && !name.chars().any(char::is_control))),
            "Invalid affected names"
        );
        public["removes"] = names.to_vec().into();
    }
    public["revision"] = revision(value).into();
    Ok(public)
}

impl Computer {
    fn names(&self, join: bool, user: Option<&str>, deadline: Instant) -> Result<Value> {
        if join {
            let names = self.host.call(
                "joinWouldRemove",
                &json!({"userId":user.ok_or_else(||anyhow::anyhow!("Sign in first"))?}),
                deadline,
            )?;
            let names = list(&names, "names")?;
            ensure!(
                names.iter().all(|value| value
                    .as_str()
                    .is_some_and(|name| name.len() <= 512 && !name.chars().any(char::is_control))),
                "Invalid affected device names"
            );
            Ok(names.to_vec().into())
        } else {
            let devices = self.public["devices"]
                .as_array()
                .ok_or_else(|| anyhow::anyhow!("Devices unavailable"))?;
            Ok(devices
                .iter()
                .map(|device| device["name"].clone())
                .collect::<Vec<_>>()
                .into())
        }
    }

    pub(super) fn preview(
        &self,
        scope: &str,
        join: bool,
        user: Option<String>,
        deadline: Instant,
    ) -> Result<Preview> {
        let names = self.names(join, user.as_deref(), deadline)?;
        Ok(Preview {
            public: json!({"token":uuid::Uuid::new_v4().to_string(),"computerId":self.public["id"],
            "computerRevision":self.public["revision"],"userId":user,"names":names,"namesKnown":true,"expiresAt":super::super::now_ms()+30000}),
            identity: self.identity.clone(),
            join,
            scope: scope.to_owned(),
        })
    }

    pub(super) fn read(host: Host, deadline: Instant) -> Result<Self> {
        let hello = host.call("hello", &json!({}), deadline)?;
        let identity = json!({"computerId":string(&hello,"computerId")?,"signKey":string(&hello,"signKey")?,"boxKey":string(&hello,"boxKey")?});
        let signing_key = super::super::protocol::unb64_n::<32>(
            identity["signKey"].as_str().unwrap_or_default(),
        )?;
        ensure!(
            super::super::protocol::computer_id(&signing_key) == identity["computerId"],
            "Host signing identity inconsistent"
        );
        super::super::protocol::unb64_n::<32>(identity["boxKey"].as_str().unwrap_or_default())?;
        let status = host.call("cloudStatus", &json!({}), deadline)?;
        let owner = if status["owner"].is_null() {
            Value::Null
        } else {
            json!({"userId":string(&status["owner"],"userId")?,"email":optional(&status["owner"],"email")?})
        };
        let url = optional(&status, "url")?;
        if let Some(url) = url.as_str() {
            super::super::endpoint(url)?;
        }
        let cloud = json!({"enabled":boolean(&status,"enabled")?,"url":url,"tokenSet":boolean(&status,"tokenSet")?,
            "connected":boolean(&status,"connected")?,"lastError":if status["lastError"].is_null() { Value::Null } else { "Host reports a Cloud connection error".into() },
            "relay":string(&status,"relay")?,"approval":string(&status,"approval")?,
            "assistants":status.get("assistants").filter(|value| value.is_boolean()).cloned().unwrap_or(Value::Null),
            "owner":owner,"canJoinAccount":boolean(&status,"canJoinAccount")?,"joinsAccountOnEnable":boolean(&status,"joinsAccountOnEnable")?});
        ensure!(
            matches!(cloud["relay"].as_str(), Some("codync" | "private"))
                && matches!(cloud["approval"].as_str(), Some("code" | "auto")),
            "Unsupported cloud policy"
        );
        let devices = host.call("devices", &json!({}), deadline)?;
        let devices = list(&devices,"devices")?.iter().map(|device| {
            let key = string(device,"key")?;
            super::super::protocol::unb64_n::<32>(&key)?;
            let source = match device["source"].as_str() { Some("local") => "qr",Some("account") => "account",_ => anyhow::bail!("Invalid device source") };
            ensure!(device["lastSeenAt"].is_null() || device["lastSeenAt"].as_u64().is_some_and(|value| value <= MAX_REVISION),"Invalid last seen time");
            Ok(json!({"key":key,"name":string(device,"name")?,"platform":string(device,"platform")?,
                "source":source,"connected":boolean(device,"connected")?,"lastSeenAt":device["lastSeenAt"]}))
        }).collect::<Result<Vec<_>>>()?;
        let access = host.call("accessRequests", &json!({}), deadline)?;
        let pairing = host.call("pairingRequests", &json!({}), deadline)?;
        let access = list(&access, "requests")?
            .iter()
            .map(|value| request(value, false))
            .collect::<Result<Vec<_>>>()?;
        let pairing = list(&pairing, "requests")?
            .iter()
            .map(|value| request(value, true))
            .collect::<Result<Vec<_>>>()?;
        let mut public = json!({"id":identity["computerId"],"name":string(&hello,"name")?,"online":true,"manageable":true,
            "transport":"local","cloud":cloud,"devices":devices,"accessRequests":access,"pairingRequests":pairing});
        public["revision"] = revision(&public).into();
        ensure!(
            serde_json::to_vec(&public)?.len() <= 4 * 1024 * 1024,
            "Managed projection exceeds total budget"
        );
        Ok(Self {
            identity,
            public,
            host,
        })
    }

    pub(super) fn validate(&self, action: Action, body: &Value) -> Result<()> {
        ensure!(
            body["computerId"] == self.public["id"],
            "Managed target changed"
        );
        if action == Action::ClearPairingOffer {
            return Ok(());
        }
        ensure!(
            body["revision"] == self.public["revision"],
            "Managed target revision changed"
        );
        match action {
            Action::SetAssistants | Action::SetApproval => {
                ensure!(
                    !self.public["cloud"]["owner"].is_null(),
                    "Account-owned Host required"
                );
                if action == Action::SetAssistants {
                    ensure!(
                        self.public["cloud"]["assistants"].is_boolean(),
                        "Host does not support assistants"
                    );
                }
            }
            Action::SetRelay => {
                ensure!(
                    self.public["cloud"]["enabled"] == true,
                    "Enable Cloud first"
                );
                ensure!(
                    body.get("token").is_none() || self.public["cloud"]["relay"] == "private",
                    "Relay token is only for an existing private relay"
                );
            }
            Action::SetCloud => ensure!(
                body["enabled"] != true
                    || self.public["cloud"]["joinsAccountOnEnable"] != true
                    || body["accountChoice"] == "ownRelay",
                "Account impact choice required"
            ),
            Action::DecideAccess | Action::DecidePairing => {
                let field = if action == Action::DecideAccess {
                    "accessRequests"
                } else {
                    "pairingRequests"
                };
                let request = self.public[field]
                    .as_array()
                    .and_then(|requests| {
                        requests
                            .iter()
                            .find(|request| request["id"] == body["requestId"])
                    })
                    .ok_or_else(|| anyhow::anyhow!("Inspected request absent"))?;
                ensure!(
                    request["revision"] == body["requestRevision"]
                        && request["expiresAt"]
                            .as_i64()
                            .is_some_and(|expiry| expiry > super::super::now_ms()),
                    "Request changed or expired"
                );
                if action == Action::DecideAccess {
                    ensure!(
                        body["approve"] != true
                            || request["code"].as_str().is_some_and(|code| code.len() == 6),
                        "Comparison code not ready"
                    );
                } else {
                    ensure!(
                        body["decision"] == "decline"
                            || request["code"].as_str().is_some_and(|code| code.len() == 6),
                        "Pairing comparison code not ready"
                    );
                    match body["decision"].as_str() {
                        Some("approve") => ensure!(
                            request["canJoin"] == false,
                            "Choose phone-only or join account explicitly"
                        ),
                        Some("phoneOnly") => ensure!(
                            request["canJoin"] == true && request["phoneOnly"] == true,
                            "Phone-only unavailable"
                        ),
                        Some("joinAccount") => {
                            ensure!(request["canJoin"] == true, "Account join unavailable")
                        }
                        Some("decline") => {}
                        _ => anyhow::bail!("Invalid pairing decision"),
                    }
                }
            }
            Action::RevokeDevice => ensure!(
                self.public["devices"]
                    .as_array()
                    .is_some_and(|devices| devices
                        .iter()
                        .any(|device| device["key"] == body["key"])),
                "Device no longer listed"
            ),
            _ => {}
        }
        Ok(())
    }

    pub(super) fn perform(&self, action: Action, body: &Value, deadline: Instant) -> Result<Value> {
        let (method, wire) = match action {
            Action::SetCloud => ("setCloud", json!({"enabled":body["enabled"]})),
            Action::SetRelay => {
                let mut wire = json!({"url":body["url"]});
                if let Some(token) = body.get("token") {
                    wire["token"] = token.clone();
                }
                ("setCloudUrl", wire)
            }
            Action::SetApproval => ("setApproval", json!({"approval":body["approval"]})),
            Action::SetAssistants => ("setAssistants", json!({"enabled":body["enabled"]})),
            Action::ClearPairingOffer => {
                return Ok(json!({"displayCleared":true,"hostCodeRevoked":false}));
            }
            Action::PairingOffer => ("pairing", json!({"shortCode":true})),
            Action::DecideAccess => (
                "decideAccessRequest",
                json!({"requestId":body["requestId"],"approve":body["approve"]}),
            ),
            Action::DecidePairing => {
                let mut wire =
                    json!({"requestId":body["requestId"],"approve":body["decision"] != "decline"});
                match body["decision"].as_str() {
                    Some("phoneOnly") => wire["join"] = false.into(),
                    Some("joinAccount") => wire["join"] = true.into(),
                    _ => {}
                }
                ("decidePairing", wire)
            }
            Action::RevokeDevice => ("revokeDevice", json!({"key":body["key"]})),
            _ => anyhow::bail!("Unsupported managed action"),
        };
        let response = self.host.call(method, &wire, deadline)?;
        if action == Action::PairingOffer {
            let offer: super::super::host::PairingOffer = serde_json::from_value(response)?;
            ensure!(
                offer.pairing_url.len() <= 16 * 1024 && offer.expires_at > super::super::now_ms(),
                "Pairing capability invalid"
            );
            let url = reqwest::Url::parse(&offer.pairing_url)?;
            ensure!(
                matches!(url.scheme(), "codync" | "codync-dev")
                    && url.host_str() == Some("pair")
                    && url.username().is_empty()
                    && url.password().is_none(),
                "Unexpected pairing URL"
            );
            ensure!(
                offer.short_code.as_ref().is_none_or(|code| code.len() <= 32
                    && code
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')),
                "Invalid short code"
            );
            return Ok(
                json!({"computerId":self.public["id"],"pairingUrl":offer.pairing_url,"shortCode":offer.short_code,"expiresAt":offer.expires_at}),
            );
        }
        if matches!(
            action,
            Action::SetCloud | Action::SetRelay | Action::SetApproval | Action::SetAssistants
        ) {
            ensure!(
                response.is_object() && response["enabled"].is_boolean(),
                "Invalid Host configuration receipt"
            );
            match action {
                Action::SetCloud => ensure!(
                    response["enabled"] == body["enabled"],
                    "Host did not confirm requested Cloud state"
                ),
                Action::SetApproval => ensure!(
                    response["approval"] == body["approval"],
                    "Host did not confirm approval policy"
                ),
                Action::SetAssistants => ensure!(
                    response["assistants"] == body["enabled"],
                    "Host did not confirm assistants state"
                ),
                Action::SetRelay => {
                    if let Some(url) = body["url"].as_str() {
                        let expected = super::super::endpoint(url)?;
                        let actual =
                            super::super::endpoint(response["url"].as_str().unwrap_or_default())?;
                        ensure!(actual == expected, "Host did not confirm relay address");
                    }
                    if let Some(token) = body.get("token").and_then(Value::as_str) {
                        ensure!(
                            response["tokenSet"] == !token.is_empty(),
                            "Host did not confirm relay token state"
                        );
                    }
                }
                _ => {}
            }
        } else {
            ensure!(response == json!({}), "Invalid Host action receipt");
        }
        if action == Action::RevokeDevice {
            return Ok(json!({"hostRevoked":true,"cloudGrantCleanup":"notObserved"}));
        }
        Ok(Value::Null)
    }
}
