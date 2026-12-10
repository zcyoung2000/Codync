use crate::remote_transfer::{Incoming, MAX_FILE};
use codync_nshm::{
    Runtime, Snapshot,
    shared_files::{Pending, Target},
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const MAX_CACHED_FILES: usize = 8;
pub const MAX_CACHED_BYTES: usize = 2 * MAX_FILE;

#[derive(Clone)]
pub struct Transfer {
    pub incoming: Incoming,
    pub error: Option<String>,
    pending: Option<Arc<Mutex<Pending>>>,
    started: Instant,
}

impl PartialEq for Transfer {
    fn eq(&self, other: &Self) -> bool {
        self.incoming == other.incoming
            && self.error == other.error
            && self.started == other.started
            && match (&self.pending, &other.pending) {
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                (None, None) => true,
                _ => false,
            }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct State {
    pub transfers: BTreeMap<Target, Transfer>,
    pub notice: String,
}

impl State {
    pub fn reconcile(&mut self, snapshot: &Snapshot) {
        self.transfers.retain(|target, _| target.current(snapshot));
    }

    pub fn reserve(&mut self, snapshot: &Snapshot, target: &Target) -> bool {
        self.reconcile(snapshot);
        if !target.current(snapshot) {
            self.notice = "Agent 文件目标已变化或离线；未读取".into();
            return false;
        }
        if self.transfers.contains_key(target) {
            return false;
        }
        let reserved = self
            .transfers
            .keys()
            .fold(0_usize, |sum, key| sum.saturating_add(key.file().size));
        if self.transfers.len() >= MAX_CACHED_FILES
            || reserved.saturating_add(target.file().size) > MAX_CACHED_BYTES
        {
            self.notice = "Agent 文件预览缓存限 40 MiB / 8 项；请先清除预览".into();
            return false;
        }
        let mut incoming = Incoming::new(&target.file().name);
        incoming.expected = Some(target.file().clone());
        incoming.total = Some(target.file().size);
        self.transfers.insert(
            target.clone(),
            Transfer {
                incoming,
                error: None,
                pending: None,
                started: Instant::now(),
            },
        );
        self.notice.clear();
        true
    }

    pub fn request(&mut self, runtime: &Runtime, snapshot: &Snapshot, target: Target) {
        if self.reserve(snapshot, &target) {
            self.next(runtime, &target, 0);
        }
    }

    fn next(&mut self, runtime: &Runtime, target: &Target, offset: usize) {
        match runtime.read_shared_file(target.clone(), offset) {
            Ok(pending) => {
                if let Some(transfer) = self.transfers.get_mut(target) {
                    transfer.pending = Some(Arc::new(Mutex::new(pending)));
                    transfer.started = Instant::now();
                }
            }
            Err(error) => self.fail(target, error),
        }
    }

    fn fail(&mut self, target: &Target, error: String) {
        if let Some(transfer) = self.transfers.get_mut(target) {
            transfer.error = Some(error);
            transfer.incoming.failed = true;
            transfer.incoming.complete = false;
            transfer.incoming.bytes = Arc::new(Vec::new());
            transfer.pending = None;
        }
    }

    pub fn apply(
        &mut self,
        snapshot: &Snapshot,
        target: &Target,
        offset: usize,
        value: &Value,
    ) -> Option<usize> {
        self.reconcile(snapshot);
        let transfer = self.transfers.get_mut(target)?;
        transfer.pending = None;
        match transfer.incoming.append(offset, value) {
            Ok(true) => None,
            Ok(false) => Some(transfer.incoming.bytes.len()),
            Err(error) => {
                self.fail(target, error.into());
                None
            }
        }
    }

    pub fn poll(&mut self, runtime: &Runtime, snapshot: &Snapshot) {
        self.reconcile(snapshot);
        let ready: Vec<_> = self
            .transfers
            .iter()
            .filter_map(|(target, transfer)| {
                let pending = transfer.pending.as_ref()?;
                let result = pending
                    .lock()
                    .expect("shared file read")
                    .poll()
                    .or_else(|| {
                        (transfer.started.elapsed() > Duration::from_secs(30))
                            .then(|| Err("Agent 文件读取超时；未自动重试".into()))
                    })?;
                Some((target.clone(), result))
            })
            .collect();
        for (target, result) in ready {
            match result {
                Ok(chunk) if chunk.target == target => {
                    if let Some(offset) = self.apply(snapshot, &target, chunk.offset, &chunk.value)
                    {
                        self.next(runtime, &target, offset);
                    }
                }
                Ok(_) => self.fail(&target, "Agent 文件响应身份不匹配".into()),
                Err(error) => self.fail(&target, error),
            }
        }
    }
}

#[cfg(test)]
#[path = "local_shared_files_tests.rs"]
mod tests;
