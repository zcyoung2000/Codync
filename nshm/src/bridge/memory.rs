use super::*;
use sha2::{Digest, Sha256};

pub(super) fn verify(method: &str, body: &Value, value: &Value) -> Result<(), String> {
    if method == "memory" {
        let revision = value["memoryRev"]
            .as_u64()
            .ok_or("Memory revision missing")?;
        if body.get("minimumMemoryRev").is_some() && revision < numeric(body, "minimumMemoryRev")? {
            return Err("Memory reply predates requested revision; no cached success".into());
        }
        return Ok(());
    }
    if value["file"] != body["file"] || value["shared"] != body["shared"] {
        return Err("Memory file/layer identity mismatch".into());
    }
    let content = value["content"]
        .as_str()
        .ok_or("Memory file absent or removed")?;
    let hash: String = Sha256::digest(content.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if value["hash"] != hash {
        return Err("Memory file content hash mismatch".into());
    }
    let versions = value["versions"]
        .as_array()
        .filter(|rows| rows.len() <= 20)
        .ok_or("invalid Memory versions")?;
    let mut ids = std::collections::BTreeSet::new();
    for version in versions {
        let id = version["id"]
            .as_i64()
            .ok_or("invalid Memory version identity")?;
        let owner = if body["shared"] == true {
            Value::Null
        } else {
            body["botId"].clone()
        };
        if !ids.insert(id) || version["name"] != body["file"] || version["bot"] != owner {
            return Err("Memory version owner/file mismatch or duplicated ID".into());
        }
    }
    if body.get("listedVersion").is_some()
        && (value["hash"] != body["listedHash"]
            || !versions.iter().any(|version| {
                version["id"] == body["listedVersion"] && version["content"] == value["content"]
            }))
    {
        return Err("Memory file changed since listing; refresh required".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_revision_and_listed_file_identity_do_not_regress() {
        assert!(
            verify(
                "memory",
                &json!({"minimumMemoryRev":"8"}),
                &json!({"memoryRev":7})
            )
            .is_err()
        );
        let body = json!({"botId":"owner","file":"notes.md","shared":false,"listedVersion":4,
            "listedHash":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"});
        let value = json!({"file":"notes.md","shared":false,"content":"abc","hash":body["listedHash"],
            "versions":[{"id":4,"name":"notes.md","bot":"owner","content":"abc"}]});
        assert!(verify("memoryFile", &body, &value).is_ok());
        let mut changed = value.clone();
        changed["versions"][0]["bot"] = "other".into();
        assert!(verify("memoryFile", &body, &changed).is_err());
        changed = value.clone();
        changed["versions"][0]["id"] = 5.into();
        assert!(verify("memoryFile", &body, &changed).is_err());
        changed = value;
        changed["content"] = "new".into();
        assert!(verify("memoryFile", &body, &changed).is_err());
    }
}
