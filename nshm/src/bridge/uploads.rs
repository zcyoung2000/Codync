use super::*;
use base64::Engine as _;

pub const CHUNK_LIMIT: usize = 384 * 1024;
const FILE_LIMIT: u64 = 20 * 1024 * 1024;
const SESSION_LIMIT: u64 = 40 * 1024 * 1024;
const STAGE_CAPACITY: usize = 8;

pub(super) struct Stage {
    generation: u64,
    context: Value,
    name: String,
    size: u64,
    media_type: String,
    offset: u64,
    busy: bool,
    complete: bool,
    expires: Instant,
}

pub(super) struct Job {
    body: Value,
    bytes: Vec<u8>,
    context: Value,
    generation: u64,
    permit: Arc<ReadPermit>,
    reply: mpsc::SyncSender<Value>,
    deadline: Instant,
}

pub(super) fn validate_begin(body: &Value) -> Result<(), String> {
    exact(body, &["botId", "generation", "name", "size", "type"])?;
    string(body, "botId")?;
    numeric(body, "generation")?;
    let name = string(body, "name")?;
    if name.len() > 200
        || name.starts_with('.')
        || name.contains(['/', '\\'])
        || name.trim() != name
    {
        return Err("upload name must be a visible file name, not a path".into());
    }
    body["size"]
        .as_u64()
        .filter(|size| *size <= FILE_LIMIT)
        .ok_or("file exceeds 20 MiB budget")?;
    body["type"]
        .as_str()
        .filter(|kind| kind.len() <= 200 && !kind.chars().any(char::is_control))
        .ok_or("invalid media type")?;
    Ok(())
}

fn prune(stages: &mut BTreeMap<String, Stage>, generation: u64) {
    stages.retain(|_, stage| stage.generation == generation && stage.expires > Instant::now());
}

pub(super) fn begin(
    shared: &Shared,
    job: &super::Job,
    snapshot: &Snapshot,
) -> Result<Value, String> {
    chat::writable(snapshot, true)?;
    let mut stages = shared.uploads.lock().expect("upload stages");
    prune(&mut stages, job.generation);
    let size = job.payload["size"].as_u64().expect("validated size");
    if stages.len() >= STAGE_CAPACITY
        || stages.values().map(|stage| stage.size).sum::<u64>() + size > SESSION_LIMIT
    {
        return Err("upload stage capacity reached; release unused stages".into());
    }
    let upload = uuid::Uuid::new_v4().to_string();
    stages.insert(
        upload.clone(),
        Stage {
            generation: job.generation,
            context: runtime_context(snapshot),
            name: string(&job.payload, "name")?,
            size,
            media_type: job.payload["type"].as_str().unwrap().into(),
            offset: 0,
            busy: false,
            complete: false,
            expires: Instant::now() + Duration::from_secs(120),
        },
    );
    Ok(
        json!({"ok":true,"kind":"uploadStage","uploadId":upload,"chunkLimit":CHUNK_LIMIT,"fileLimit":FILE_LIMIT}),
    )
}

pub(super) fn discard(shared: &Shared, job: &super::Job) -> Result<(), String> {
    let mut stages = shared.uploads.lock().expect("upload stages");
    let id = string(&job.payload, "uploadId")?;
    let stage = stages.get(&id).ok_or("upload stage absent")?;
    if stage.generation != job.generation
        || Some(&stage.context) != job.context.as_ref()
        || stage.busy
    {
        return Err("upload stage belongs to another selection or is in flight".into());
    }
    stages.remove(&id);
    Ok(())
}

pub(super) fn consume(
    shared: &Shared,
    job: &super::Job,
    body: &Value,
) -> Result<Vec<String>, String> {
    let ids = body["files"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut stages = shared.uploads.lock().expect("upload stages");
    prune(&mut stages, job.generation);
    let mut uploads = Vec::new();
    for id in ids {
        let id = id.as_str().ok_or("invalid upload ID")?;
        let stage = stages
            .get(id)
            .ok_or("upload was not staged by this Session")?;
        if !stage.complete
            || stage.busy
            || Some(&stage.context) != job.context.as_ref()
            || uploads.iter().any(|other| other == id)
        {
            return Err("upload incomplete, duplicated or belongs to another conversation".into());
        }
        uploads.push(id.to_owned());
    }
    for id in &uploads {
        stages.remove(id);
    }
    Ok(uploads)
}

pub(super) fn submit(
    session: &Session,
    body: Value,
    bytes: Vec<u8>,
) -> Result<PendingRead, String> {
    exact(&body, &["botId", "generation", "uploadId", "offset"])?;
    string(&body, "botId")?;
    let id = string(&body, "uploadId")?;
    let generation = numeric(&body, "generation")?;
    let offset = body["offset"].as_u64().ok_or("invalid upload offset")?;
    if bytes.len() > CHUNK_LIMIT {
        return Err("upload chunk exceeds 384 KiB budget".into());
    }
    let shared = &session.0.shared;
    let _admission = shared.admission.lock().expect("bridge admission");
    if shared.closed.load(Ordering::Acquire)
        || shared.selecting.load(Ordering::Acquire)
        || shared.generation.load(Ordering::Acquire) != generation
    {
        return Err("Session closed or upload selection changed".into());
    }
    let context = selection_context(&shared.cache.lock().expect("bridge cache")["snapshot"]);
    if context["online"] != true || context["selectedBot"] != body["botId"] {
        return Err("upload target offline or changed".into());
    }
    let mut stages = shared.uploads.lock().expect("upload stages");
    prune(&mut stages, generation);
    let stage = stages
        .get_mut(&id)
        .ok_or("upload stage absent or expired")?;
    if stage.context != context
        || stage.offset != offset
        || stage.busy
        || stage.complete
        || offset + bytes.len() as u64 > stage.size
        || bytes.is_empty() && stage.size != 0
    {
        return Err("upload offset, size or identity invalid; no retry performed".into());
    }
    shared
        .read_count
        .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
            (count < READ_CAPACITY).then_some(count + 1)
        })
        .map_err(|_| "native IO capacity reached")?;
    let permit = Arc::new(ReadPermit {
        shared: shared.clone(),
        cancelled: AtomicBool::new(false),
    });
    let (reply, receiver) = mpsc::sync_channel(1);
    stage.busy = true;
    if session
        .0
        .uploads
        .try_send(Job {
            body,
            bytes,
            context: context.clone(),
            generation,
            permit: permit.clone(),
            reply,
            deadline: Instant::now() + Duration::from_secs(20),
        })
        .is_err()
    {
        stage.busy = false;
        return Err("upload worker queue full or closed".into());
    }
    Ok(PendingRead {
        receiver,
        _permit: permit,
        generation,
        context,
        scoped: true,
    })
}

fn check(shared: &Shared, job: &Job, runtime: &Runtime) -> Result<(), String> {
    if shared.closed.load(Ordering::Acquire)
        || job.permit.cancelled.load(Ordering::Acquire)
        || job.generation != shared.generation.load(Ordering::Acquire)
        || shared.selecting.load(Ordering::Acquire)
    {
        return Err("upload cancelled or selection changed".into());
    }
    let snapshot = runtime.snapshot();
    if runtime_context(&snapshot) != job.context || !snapshot.online {
        return Err("upload Runtime identity changed".into());
    }
    chat::writable(&snapshot, true)?;
    let stages = shared.uploads.lock().expect("upload stages");
    let stage = stages
        .get(job.body["uploadId"].as_str().unwrap())
        .ok_or("upload stage released")?;
    if stage.expires <= Instant::now()
        || stage.offset != job.body["offset"].as_u64().unwrap()
        || !stage.busy
    {
        return Err("upload stage expired or changed".into());
    }
    Ok(())
}

fn execute(shared: &Shared, job: &Job) -> Result<Value, String> {
    let (runtime, config) = shared
        .runtime
        .lock()
        .expect("bridge runtime")
        .as_ref()
        .cloned()
        .ok_or("Runtime closed")?;
    check(shared, job, &runtime)?;
    let id = job.body["uploadId"].as_str().unwrap();
    let (name, size, media_type) = {
        let stages = shared.uploads.lock().expect("upload stages");
        let stage = stages.get(id).ok_or("upload released")?;
        (stage.name.clone(), stage.size, stage.media_type.clone())
    };
    let offset = job.body["offset"].as_u64().unwrap();
    let end = offset + job.bytes.len() as u64;
    let done = end == size;
    let mut body = json!({"botId":job.body["botId"],"uploadId":id,"name":name,"offset":offset,
        "data":base64::engine::general_purpose::STANDARD.encode(&job.bytes),"done":done});
    if let Some(task) = job.context["selectedThread"]["taskId"].as_str() {
        body["taskId"] = task.into();
    }
    let answer = features::call(&config, "upload", body, job.deadline, || {
        check(shared, job, &runtime)
    })
    .map_err(|(outcome, message)| format!("{outcome}: {message}; upload invalidated, no retry"))?;
    check(shared, job, &runtime)?;
    if done
        && (answer["attachment"]["id"] != id
            || answer["attachment"]["name"] != name
            || answer["attachment"]["size"] != size)
        || !done && !answer["attachment"].is_null()
    {
        return Err("upload receipt does not match the exact file and offset; no retry".into());
    }
    let mut stages = shared.uploads.lock().expect("upload stages");
    let stage = stages.get_mut(id).ok_or("upload released")?;
    stage.offset = end;
    stage.busy = false;
    stage.complete = done;
    Ok(
        json!({"ok":true,"sessionId":shared.id,"generation":job.generation.to_string(),"context":job.context,
        "botId":job.body["botId"],"uploadId":id,"offset":end,"done":done,
        "attachment":done.then(|| json!({"id":id,"name":name,"size":size,"type":media_type}))}),
    )
}

pub(super) fn run(shared: Arc<Shared>, receiver: mpsc::Receiver<Job>) {
    loop {
        match receiver.recv_timeout(Duration::from_millis(25)) {
            Ok(job) => {
                let answer = execute(&shared, &job).unwrap_or_else(|message| {
                    shared.uploads.lock().expect("upload stages").remove(job.body["uploadId"].as_str().unwrap());
                    json!({"ok":false,"sessionId":shared.id,"generation":job.generation.to_string(),"context":job.context,
                        "uploadId":job.body["uploadId"],"error":{"code":"upload","message":message}})
                });
                if job.permit.cancelled.load(Ordering::Acquire) || job.reply.send(answer).is_err() {
                    shared
                        .uploads
                        .lock()
                        .expect("upload stages")
                        .remove(job.body["uploadId"].as_str().unwrap());
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) if !shared.closed.load(Ordering::Acquire) => {}
            Err(_) => break,
        }
    }
    shared.uploads.lock().expect("upload stages").clear();
}
