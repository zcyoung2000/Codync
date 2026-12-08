use nsh_core::prelude::*;
use nsh_core::JsonValue;
use serde_json::json;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

#[native_module("codync-system")]
fn native(registry: &mut Registry) {
    registry.class::<SpeechOutput>();
}

struct Shared {
    closed: AtomicBool,
    generation: AtomicU64,
    state: Mutex<JsonValue>,
    admission: Mutex<()>,
}

struct Request {
    id: u64,
    text: String,
    rate: u32,
}

trait Output {
    fn begin(&mut self, text: &str, rate: u32) -> Result<(), String>;
    fn ended(&mut self) -> Result<bool, String>;
    fn stop(&mut self);
}

#[derive(Default)]
struct SystemOutput(Option<Child>);

impl Output for SystemOutput {
    fn begin(&mut self, text: &str, rate: u32) -> Result<(), String> {
        if !cfg!(target_os = "macos") {
            return Err("System speech output is currently available on macOS only".into());
        }
        let mut child = Command::new("/usr/bin/say")
            .args(["-r", &rate.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Cannot start system speech output")?;
        let written = child.stdin.take().ok_or("Speech input unavailable").and_then(|mut input| {
            input.write_all(text.as_bytes()).map_err(|_| "Cannot write speech input")
        });
        if let Err(error) = written {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.into());
        }
        self.0 = Some(child);
        Ok(())
    }

    fn ended(&mut self) -> Result<bool, String> {
        let Some(child) = &mut self.0 else { return Ok(true) };
        match child.try_wait().map_err(|_| "Cannot observe speech output")? {
            Some(status) => { self.0 = None; if status.success() { Ok(true) } else { Err("System speech output failed".into()) } }
            None => Ok(false),
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn run(shared: Arc<Shared>, receiver: mpsc::Receiver<Request>, mut output: impl Output) {
    let mut active = None;
    while !shared.closed.load(Ordering::Acquire) {
        let current = shared.generation.load(Ordering::Acquire);
        if active.is_some_and(|id| id != current) {
            output.stop();
            active = None;
            *shared.state.lock().expect("speech state") = json!({"id":current.to_string(),"state":"stopped"});
        }
        match receiver.recv_timeout(Duration::from_millis(20)) {
            Ok(request) if {
                let _admission = shared.admission.lock().expect("speech admission");
                !shared.closed.load(Ordering::Acquire) && request.id == shared.generation.load(Ordering::Acquire)
            } => {
                output.stop();
                match output.begin(&request.text, request.rate) {
                    Ok(()) => {
                        active = Some(request.id);
                        *shared.state.lock().expect("speech state") = json!({"id":request.id.to_string(),"state":"speaking"});
                    }
                    Err(error) => {
                        active = None;
                        *shared.state.lock().expect("speech state") = json!({"id":request.id.to_string(),"state":"failed","error":error});
                    }
                }
            }
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if let Some(id) = active {
            let result = output.ended();
            if !matches!(result, Ok(false)) {
                output.stop();
                active = None;
                *shared.state.lock().expect("speech state") = match result {
                    Ok(_) => json!({"id":id.to_string(),"state":"ended"}),
                    Err(error) => json!({"id":id.to_string(),"state":"failed","error":error}),
                };
            }
        }
    }
    output.stop();
}

/// Owns one bounded speech output worker; it never renders UI or recognizes speech.
#[class]
pub struct SpeechOutput {
    shared: Arc<Shared>,
    sender: mpsc::SyncSender<Request>,
}

#[class]
impl SpeechOutput {
    /// Creates an idle output instance without starting audio.
    pub fn new() -> Result<Self, String> {
        let shared = Arc::new(Shared { closed: AtomicBool::new(false), generation: AtomicU64::new(0), state: Mutex::new(json!({"state":"idle","id":"0"})), admission: Mutex::new(()) });
        let (sender, receiver) = mpsc::sync_channel(4);
        let worker = shared.clone();
        std::thread::Builder::new().name("codync-speech-output".into()).spawn(move || run(worker, receiver, SystemOutput::default())).map_err(|_| "Cannot start speech worker")?;
        Ok(Self { shared, sender })
    }

    /// Speaks at 75–400 words per minute; text is bounded to 16 KiB and is sent on stdin.
    pub fn speak(&self, text: String, rate: u32) -> Result<String, String> {
        let _admission = self.shared.admission.lock().expect("speech admission");
        if self.shared.closed.load(Ordering::Acquire) { return Err("Speech output closed".into()); }
        if text.trim().is_empty() || text.len() > 16 * 1024 || !(75..=400).contains(&rate) { return Err("Invalid speech text or rate".into()); }
        let id = self.shared.generation.load(Ordering::Acquire).checked_add(1).ok_or("Speech generation exhausted")?;
        self.sender.try_send(Request { id, text, rate }).map_err(|_| "Speech queue is full or closed")?;
        self.shared.generation.store(id, Ordering::Release);
        Ok(id.to_string())
    }

    /// Returns state for this instance only, without waiting for audio or process I/O.
    pub fn poll(&self) -> JsonValue {
        self.shared.state.lock().expect("speech state").clone()
    }

    /// Stops only the speech process owned by this instance; queued old work is discarded.
    pub fn stop(&self) {
        self.shared.generation.fetch_add(1, Ordering::AcqRel);
    }

    /// Refuses more work and stops this instance's output on the worker.
    pub fn close(&self) {
        self.shared.closed.store(true, Ordering::Release);
    }
}

impl Drop for SpeechOutput {
    fn drop(&mut self) { self.shared.closed.store(true, Ordering::Release); }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct SilentOutput(Arc<Mutex<Vec<String>>>);
    impl Output for SilentOutput {
        fn begin(&mut self, text: &str, _: u32) -> Result<(), String> { self.0.lock().unwrap().push(text.into()); Ok(()) }
        fn ended(&mut self) -> Result<bool, String> { Ok(false) }
        fn stop(&mut self) { self.0.lock().unwrap().push("stop".into()); }
    }

    #[test]
    fn a_retired_request_is_never_spoken_and_close_stops_owned_output() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let shared = Arc::new(Shared { closed: AtomicBool::new(false), generation: AtomicU64::new(2), state: Mutex::new(json!({})), admission: Mutex::new(()) });
        let (sender, receiver) = mpsc::sync_channel(4);
        sender.send(Request { id: 1, text: "retired".into(), rate: 175 }).unwrap();
        sender.send(Request { id: 2, text: "current".into(), rate: 175 }).unwrap();
        drop(sender);
        run(shared, receiver, SilentOutput(calls.clone()));
        assert_eq!(*calls.lock().unwrap(), ["stop", "current", "stop"]);
    }
}
