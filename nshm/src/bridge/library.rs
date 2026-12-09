use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};

const CHUNK: usize = crate::shared_files::CHUNK;
const MAX_ARTIFACT: usize = 5 * 1024 * 1024;
const MAX_UPLOAD: usize = 20 * 1024 * 1024;

fn digest(value: &Value) -> Result<&str, String> {
    value
        .as_str()
        .filter(|hash| {
            hash.len() == 64
                && hash
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
        .ok_or_else(|| "invalid artifact SHA-256".into())
}

pub(super) fn validate(method: &str, body: &Value) -> Result<(), String> {
    if method == "readArtifact" {
        exact(body, &["botId", "generation", "artifact"])?;
        let artifact = &body["artifact"];
        exact(
            artifact,
            &[
                "id",
                "botId",
                "entryId",
                "title",
                "size",
                "sha256",
                "createdAt",
                "updatedAt",
                "rev",
            ],
        )?;
        let id = string(artifact, "id")?;
        uuid::Uuid::parse_str(&id).map_err(|_| "invalid artifact ID")?;
        if artifact["botId"] != body["botId"] {
            return Err("artifact owner mismatch".into());
        }
        let size = artifact["size"].as_u64().ok_or("artifact size required")?;
        if size == 0 || size > MAX_ARTIFACT as u64 {
            return Err("artifact exceeds 5 MiB budget".into());
        }
        digest(&artifact["sha256"])?;
        let created = artifact["createdAt"]
            .as_i64()
            .filter(|time| *time >= 0)
            .ok_or("artifact createdAt required")?;
        artifact["updatedAt"]
            .as_i64()
            .filter(|time| *time >= created)
            .ok_or("artifact updatedAt required")?;
        string(artifact, "title")?;
        if artifact
            .get("entryId")
            .is_some_and(|entry| !entry.is_null())
        {
            string(artifact, "entryId")?;
        }
        if artifact
            .get("rev")
            .is_some_and(|revision| revision.as_i64().is_none_or(|rev| rev < 0))
        {
            return Err("invalid artifact revision".into());
        }
    } else {
        exact(
            body,
            &["botId", "generation", "entryId", "uploadId", "name", "size"],
        )?;
        uuid::Uuid::parse_str(&string(body, "uploadId")?).map_err(|_| "invalid uploadId")?;
        string(body, "entryId")?;
        let name = string(body, "name")?;
        if name.contains(['/', '\\', ':']) || matches!(name.as_str(), "." | "..") {
            return Err("invalid attachment display name".into());
        }
        let size = body["size"].as_u64().ok_or("attachment size required")?;
        if size == 0 || size > MAX_UPLOAD as u64 {
            return Err("attachment exceeds 20 MiB budget".into());
        }
    }
    Ok(())
}

fn same_artifact(actual: &Value, expected: &Value) -> bool {
    [
        "id",
        "botId",
        "entryId",
        "title",
        "size",
        "sha256",
        "createdAt",
        "updatedAt",
    ]
    .iter()
    .all(|key| actual[*key] == expected[*key])
        && actual["rev"].as_i64().unwrap_or(0) == expected["rev"].as_i64().unwrap_or(0)
}

fn listed(list: &Value, method: &str, body: &Value) -> Result<(), String> {
    let rows = list["items"]
        .as_array()
        .filter(|rows| rows.len() <= 4096)
        .ok_or("invalid or oversized Library list")?;
    let matches = rows
        .iter()
        .filter(|row| {
            if method == "readArtifact" {
                row["kind"] == "artifact" && same_artifact(&row["artifact"], &body["artifact"])
            } else {
                row["kind"] == "attachment"
                    && row["entryId"] == body["entryId"]
                    && row["file"]["id"] == body["uploadId"]
                    && row["file"]["name"] == body["name"]
                    && row["file"]["size"] == body["size"]
            }
        })
        .count();
    if matches != 1 {
        return Err("Library target absent, duplicated or changed; no read performed".into());
    }
    Ok(())
}

pub(super) fn listed_shared_file(
    list: &Value,
    entry_id: &str,
    file_id: &str,
) -> Result<crate::shared_files::SharedFile, String> {
    let rows = list["items"]
        .as_array()
        .filter(|rows| rows.len() <= 4096)
        .ok_or("invalid or oversized Library list")?;
    let matches: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["kind"] == "file"
                && row["entryId"].as_str() == Some(entry_id)
                && row["file"]["id"].as_str() == Some(file_id)
        })
        .collect();
    if matches.len() != 1 {
        return Err("Library file target absent or duplicated; no file read performed".into());
    }
    crate::shared_files::SharedFile::parse(&matches[0]["file"]).ok_or_else(|| {
        "invalid or unsupported Library file metadata; no file read performed".into()
    })
}

pub(super) fn read(
    config: &Config,
    method: &str,
    body: &Value,
    deadline: Instant,
    check: impl Fn() -> Result<(), String>,
) -> Result<Value, String> {
    let owner = json!({"botId":body["botId"]});
    check()?;
    let catalog = reads::bounded_call(config, "library", owner.clone(), deadline)?;
    listed(&catalog, method, body)?;
    let artifact = method == "readArtifact";
    let size = if artifact {
        body["artifact"]["size"].as_u64()
    } else {
        body["size"].as_u64()
    }
    .expect("validated size") as usize;
    let mut bytes = Vec::with_capacity(size);
    while bytes.len() < size {
        check()?;
        let offset = bytes.len();
        let wire = if artifact {
            json!({"botId":body["botId"],"artifactId":body["artifact"]["id"],"offset":offset})
        } else {
            json!({"botId":body["botId"],"uploadId":body["uploadId"],"offset":offset})
        };
        let reply = reads::bounded_call(config, method, wire, deadline)?;
        check()?;
        if reply["size"].as_u64() != Some(size as u64)
            || (artifact && !same_artifact(&reply["artifact"], &body["artifact"]))
        {
            return Err("Library content version or size changed".into());
        }
        let length = (size - offset).min(CHUNK);
        let encoded = reply["data"]
            .as_str()
            .filter(|encoded| encoded.len() == 4 * length.div_ceil(3))
            .ok_or("invalid Library chunk length")?;
        let decoded = STANDARD
            .decode(encoded)
            .map_err(|_| "invalid Library chunk base64")?;
        if decoded.len() != length {
            return Err("Library decoded chunk exceeds declared size".into());
        }
        bytes.extend_from_slice(&decoded);
    }
    check()?;
    listed(
        &reads::bounded_call(config, "library", owner, deadline)?,
        method,
        body,
    )?;
    check()?;
    if artifact
        && Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
            != digest(&body["artifact"]["sha256"])?
    {
        return Err("artifact content SHA-256 mismatch".into());
    }
    Ok(
        json!({"data":STANDARD.encode(&bytes),"size":size,"integrity":if artifact {"sha256"} else {"size-and-chunks-no-server-hash"},
        "target":body}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_file_read_requires_one_exact_bot_shared_file_row() {
        let file = json!({"id":"f80551bc-7e73-4fae-99ac-09e51b775843","name":"image.png","size":3,
            "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"});
        let row = json!({"kind":"file","entryId":"entry","file":file.clone()});
        let catalog = json!({"items":[row]});
        let target =
            listed_shared_file(&catalog, "entry", "f80551bc-7e73-4fae-99ac-09e51b775843").unwrap();
        assert_eq!(target.name, "image.png");
        assert_eq!(target.size, 3);

        for invalid in [
            json!({"items":[{"kind":"attachment","entryId":"entry","file":file}]}),
            json!({"items":[{"kind":"file","entryId":"other","file":file}]}),
            json!({"items":[row.clone(),row.clone()]}),
            json!({"items":[{"kind":"file","entryId":"entry","file":{"id":"f80551bc-7e73-4fae-99ac-09e51b775843",
                "name":"image.png","size":MAX_UPLOAD+1,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}}]}),
            json!({"items":[{"kind":"file","entryId":"entry","file":{"id":"f80551bc-7e73-4fae-99ac-09e51b775843",
                "name":"image.png","size":3,"sha256":"invalid"}}]}),
        ] {
            assert!(
                listed_shared_file(&invalid, "entry", "f80551bc-7e73-4fae-99ac-09e51b775843",)
                    .is_err()
            );
        }
    }

    #[test]
    fn library_targets_require_canonical_owner_version_and_distinct_upload_identity() {
        let artifact = json!({"id":"6c90b8b1-9587-4cc5-8a08-aad502e03568","botId":"owner","entryId":"entry","title":"Report","size":3,
            "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","createdAt":1,"updatedAt":2,"rev":3});
        let body = json!({"botId":"owner","generation":"0","artifact":artifact});
        assert!(validate("readArtifact", &body).is_ok());
        let list = json!({"items":[{"kind":"artifact","artifact":body["artifact"]}]});
        assert!(listed(&list, "readArtifact", &body).is_ok());
        let mut changed = list.clone();
        changed["items"][0]["artifact"]["rev"] = 4.into();
        assert!(listed(&changed, "readArtifact", &body).is_err());
        let upload = json!({"botId":"owner","generation":"0","entryId":"entry","uploadId":"f80551bc-7e73-4fae-99ac-09e51b775843","name":"image.png","size":3});
        assert!(validate("readUpload", &upload).is_ok());
        assert!(listed(&json!({"items":[{"kind":"file","entryId":"entry","file":{"id":upload["uploadId"],"name":"image.png","size":3}}]}),"readUpload",&upload).is_err());
    }
}
