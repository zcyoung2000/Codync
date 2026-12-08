use super::*;

pub(super) fn exact(body: &Value, fields: &[&str]) -> std::result::Result<(), String> {
    let object = body.as_object().ok_or("Remote body must be an object")?;
    if serde_json::to_vec(body)
        .map_err(|_| "Invalid Remote JSON")?
        .len()
        > 32 * 1024
        || object.keys().any(|key| !fields.contains(&key.as_str()))
    {
        return Err("Unexpected Remote field or input budget exceeded".into());
    }
    Ok(())
}

pub(super) fn text(body: &Value, field: &str, limit: usize) -> std::result::Result<String, String> {
    body[field]
        .as_str()
        .filter(|value| {
            !value.is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("Invalid Remote {field}"))
}

pub(super) fn id(body: &Value, field: &str) -> std::result::Result<String, String> {
    let value = text(body, field, 256)?;
    if matches!(field, "expectedScope" | "originalScope" | "receiptId") {
        uuid::Uuid::parse_str(&value).map_err(|_| format!("Invalid Remote {field}"))?;
    }
    Ok(value)
}

pub(super) fn read(method: &str, body: &Value) -> std::result::Result<(), String> {
    let fields: &[&str] = match method {
        "overview" => &["expectedScope"],
        "receipt" => &["expectedScope", "receiptId"],
        "joinPreview" | "leavePreview" => &["expectedScope", "computerId", "revision"],
        _ => return Err("Unsupported Remote read; no request sent".into()),
    };
    exact(body, fields)?;
    for field in fields {
        id(body, field)?;
    }
    Ok(())
}

pub(super) fn action(name: &str, body: &Value) -> std::result::Result<Action, String> {
    let (action, fields): (Action, &[&str]) = match name {
        "beginSignIn" => (Action::BeginSignIn, &["provider"]),
        "finishSignIn" => (Action::FinishSignIn, &["attempt", "callback"]),
        "cancelSignIn" => (Action::CancelSignIn, &["attempt"]),
        "signOut" => (Action::SignOut, &["userId"]),
        "deleteAccount" => (Action::DeleteAccount, &["userId"]),
        "joinAccount" => (
            Action::JoinAccount,
            &["computerId", "revision", "previewToken", "userId"],
        ),
        "leaveAccount" => (
            Action::LeaveAccount,
            &["computerId", "revision", "previewToken"],
        ),
        "cloudSaveKey" => (Action::CloudSaveKey, &["provider", "key"]),
        "cloudRemoveKey" => (Action::CloudRemoveKey, &["provider"]),
        "cloudCreate" => (Action::CloudCreate, &["provider", "name"]),
        "cloudRename" => (
            Action::CloudRename,
            &["cloudComputerId", "revision", "name"],
        ),
        "cloudDeleteSnapshots" => (
            Action::CloudDeleteSnapshots,
            &["cloudComputerId", "revision"],
        ),
        "cloudDelete" => (Action::CloudDelete, &["cloudComputerId", "revision"]),
        "removeAccountComputer" => (
            Action::RemoveAccountComputer,
            &["computerId", "revision", "userId"],
        ),
        "setCloud" => (
            Action::SetCloud,
            &["computerId", "revision", "enabled", "accountChoice"],
        ),
        "setRelay" => (
            Action::SetRelay,
            &["computerId", "revision", "url", "token"],
        ),
        "setApproval" => (Action::SetApproval, &["computerId", "revision", "approval"]),
        "setAssistants" => (
            Action::SetAssistants,
            &["computerId", "revision", "enabled"],
        ),
        "pairingOffer" => (
            Action::PairingOffer,
            &["computerId", "revision", "shortCode"],
        ),
        "clearPairingOffer" => (Action::ClearPairingOffer, &["computerId"]),
        "decidePairing" => (
            Action::DecidePairing,
            &[
                "computerId",
                "revision",
                "requestId",
                "requestRevision",
                "decision",
            ],
        ),
        "decideAccess" => (
            Action::DecideAccess,
            &[
                "computerId",
                "revision",
                "requestId",
                "requestRevision",
                "approve",
            ],
        ),
        "revokeDevice" => (Action::RevokeDevice, &["computerId", "revision", "key"]),
        _ => return Err("Unsupported Remote action; no side effect attempted".into()),
    };
    let mut allowed = fields.to_vec();
    allowed.push("expectedScope");
    exact(body, &allowed)?;
    id(body, "expectedScope")?;
    for field in fields {
        match *field {
            "enabled" | "approve" => {
                if !body[field].is_boolean() {
                    return Err(format!("{field} must be boolean"));
                }
            }
            "shortCode" => {
                if body[field] != true {
                    return Err("Pairing requires shortCode:true".into());
                }
            }
            "token" => {
                if let Some(token) = body.get(field)
                    && token.as_str().is_none_or(|value| {
                        value.len() > 4096 || value.chars().any(char::is_control)
                    })
                {
                    return Err("Invalid relay token".into());
                }
            }
            "url" => {
                if let Some(url) = body.get(field).filter(|value| !value.is_null()) {
                    crate::remote::endpoint(url.as_str().ok_or("Invalid relay URL")?)
                        .map_err(|_| "Invalid relay URL")?;
                } else if body.get(field).is_none() {
                    return Err("Relay url is required, null resets default".into());
                }
            }
            "accountChoice" => {
                if body.get(field).is_some()
                    && !matches!(body[field].as_str(), Some("none" | "ownRelay"))
                {
                    return Err("Invalid account choice".into());
                }
            }
            "provider" => {
                if action == Action::BeginSignIn
                    && !matches!(body[field].as_str(), Some("apple" | "google" | "github"))
                {
                    return Err("Unsupported sign-in provider".into());
                }
                id(body, field)?;
            }
            "name" => {
                let name = text(body, field, 256)?;
                if name.trim() != name || name.encode_utf16().count() > 64 {
                    return Err("Cloud name must be trimmed and at most 64 UTF-16 units".into());
                }
            }
            "key" if action == Action::CloudSaveKey => {
                let key = text(body, field, 4096)?;
                if key.trim() != key {
                    return Err("Provider key must be trimmed".into());
                }
            }
            "attempt" => {
                let attempt = text(body, field, 20)?;
                if attempt.parse::<u64>().is_err() {
                    return Err("Invalid account attempt".into());
                }
            }
            "callback" => {
                text(body, field, 16 * 1024)?;
            }
            "approval" => {
                if !matches!(body[field].as_str(), Some("code" | "auto")) {
                    return Err("Invalid approval policy".into());
                }
            }
            "decision" => {
                if !matches!(
                    body[field].as_str(),
                    Some("decline" | "approve" | "phoneOnly" | "joinAccount")
                ) {
                    return Err("Invalid pairing decision".into());
                }
            }
            _ => {
                id(body, field)?;
            }
        }
    }
    Ok(action)
}
