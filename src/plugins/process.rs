//! Plugins that run as their own program: a native program built for this computer, or a Python
//! script. HybridSlicer starts the program once, keeps it running for the session and talks to it
//! over its standard input and output (protocol `hs-stdio/1`, see `docs/plugins.md`). It is given
//! the same input and values as a WebAssembly plugin's `hs_run` and `hs_event`, so every kind of
//! plugin works this way too.
//!
//! These programs are not in a sandbox: they run with the person's own rights, which is why
//! installing one asks first. What the host still guards is its own side: a time limit per call,
//! the Cancel button, the size of what comes back, and a program that crashes or talks nonsense
//! only fails its call (it is started again for the next one).
//!
//! A frame is a header length (u32, little-endian), the header as JSON, then `header.len` bytes.

use super::sandbox::Hooks;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

/// The protocol this host speaks.
pub const PROTOCOL: &str = "hs-stdio/1";
/// The longest frame header either side may send.
const MAX_HEADER: usize = 1024 * 1024;
/// The largest payload the host reads; a call's own budget may allow less.
const MAX_PAYLOAD: usize = super::sandbox::HEAVY_OUTPUT;
/// How long a program may take to say it is ready after it starts.
const START_TIME: Duration = Duration::from_secs(60);
/// How long a program may take to stop after Cancel before it is ended.
const CANCEL_GRACE: Duration = Duration::from_secs(2);
const MAX_LOG_LINES: u32 = 200;
const MAX_KEY: usize = 256;
const MAX_SETTING: usize = 1024 * 1024;

/// How to start one plugin's program, and what it may do.
#[derive(Clone, Debug)]
pub struct Spec {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The SHA-256 of the package: a running program belongs to these exact files.
    pub hash: String,
    pub kind: super::manifest::RuntimeKind,
    /// The unpacked package.
    pub dir: PathBuf,
    /// The file to run, inside `dir`.
    pub entry: PathBuf,
    /// For Python: the versions the plugin needs.
    pub python: String,
    /// Its own folder for what it keeps: its working folder, and where `settings` values live.
    pub data: PathBuf,
    /// Where its `settings` values live, when it may keep any.
    pub settings: Option<PathBuf>,
    pub progress: bool,
    /// The most seconds one job may take, when the manifest asks for more.
    pub time: Option<u64>,
}

/// The Python plugins are run with, as words: the program and its first arguments.
static PYTHON: RwLock<Option<Vec<String>>> = RwLock::new(None);

/// Sets the Python plugins run with (Preferences › Python for plugins). Empty: the default.
pub fn set_python(command: &str) {
    let words = command_words(command);
    *PYTHON.write().unwrap_or_else(|e| e.into_inner()) = (!words.is_empty()).then_some(words);
}

/// A command as words. A path to a program that exists is one word even with spaces in it
/// (`C:\Program Files\Python\python.exe`); otherwise words split at spaces, and quotes keep a
/// word together (`"C:\My Python\python.exe" -X utf8`).
fn command_words(command: &str) -> Vec<String> {
    let command = command.trim();
    if command.is_empty() {
        return Vec::new();
    }
    if Path::new(command).is_file() {
        return vec![command.to_owned()];
    }
    let mut words = Vec::new();
    let (mut word, mut quoted, mut any) = (String::new(), false, false);
    for c in command.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if any {
                    words.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any {
        words.push(word);
    }
    words
}

/// The Python plugins run with: the one set in Preferences, else `HYBRIDSLICER_PYTHON`, else
/// `python3` (`py -3` on Windows).
pub fn python_command() -> Vec<String> {
    if let Some(p) = PYTHON.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return p;
    }
    if let Some(p) = std::env::var("HYBRIDSLICER_PYTHON").ok().filter(|s| !s.trim().is_empty()) {
        return command_words(&p);
    }
    if cfg!(windows) { vec!["py".into(), "-3".into()] } else { vec!["python3".into()] }
}

/// The version of the Python plugins run with, as `3.11.4`, asked once per command.
pub fn python_version() -> Result<String, String> {
    static SEEN: Mutex<Vec<(Vec<String>, Result<String, String>)>> = Mutex::new(Vec::new());
    let cmd = python_command();
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, v)) = seen.iter().find(|(c, _)| *c == cmd) {
        return v.clone();
    }
    let mut c = Command::new(&cmd[0]);
    c.args(&cmd[1..]).args(["-c", "import sys; print('%d.%d.%d' % sys.version_info[:3])"]).stdin(Stdio::null()).stderr(Stdio::null());
    no_window(&mut c);
    let v = match c.output() {
        Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned()),
        Ok(_) => Err(format!("{} didn't run as Python.", cmd.join(" "))),
        Err(e) => Err(format!("Python ({}) can't be started: {e}. Set it under File › Preferences › Plugins.", cmd.join(" "))),
    };
    seen.push((cmd, v.clone()));
    v
}

/// Checks that the Python plugins run with is one this plugin works with.
pub fn check_python(need: &str) -> Result<String, String> {
    let have = python_version()?;
    if !need.is_empty() && !super::manifest::version_fits(need, &have)? {
        return Err(format!("The plugin needs Python {need}, and the Python it would run with is {have}. Pick another under File › Preferences › Plugins."));
    }
    Ok(have)
}

fn no_window(_c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        _c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console window pops up
    }
}

/// One frame read from the program.
struct Frame {
    header: Value,
    payload: Vec<u8>,
}

/// A started program.
struct Running {
    child: Arc<Mutex<Child>>,
    /// Frames to write to its input. A thread of its own writes them, so a program that stops
    /// reading never holds up the waiting, the time limit or Cancel.
    input: Sender<(Value, Vec<u8>)>,
    /// Why writing to it failed, once it has.
    write_failed: Arc<Mutex<Option<String>>>,
    /// Frames it wrote, at most `QUEUED_FRAMES` waiting; the reader waits for room.
    frames: Receiver<Result<Frame, String>>,
    /// Lines of its error output the log may still take in this call.
    log_left: Arc<AtomicU32>,
}

impl Running {
    fn send(&self, header: Value, payload: Vec<u8>) {
        let _ = self.input.send((header, payload));
    }

    fn write_error(&self) -> Option<String> {
        self.write_failed.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// How many frames from a program may wait to be read before it has to wait itself.
const QUEUED_FRAMES: usize = 256;
/// The longest line of its error output the log keeps; the rest of the line is skipped.
const MAX_LOG_LINE: usize = 1024;

/// One plugin's program, as calls see it: one call at a time. Each plugin has two: one for
/// its work and one for its events, so a card or a plate tool answers while a long run (a
/// support build in the background) keeps the other busy.
#[derive(Default)]
struct Slot {
    running: Mutex<Option<Running>>,
    /// The child again, so `stop` can end it while a call is waiting on it.
    child: Mutex<Option<Arc<Mutex<Child>>>>,
}

fn slots() -> &'static Mutex<HashMap<String, Arc<Slot>>> {
    static SLOTS: OnceLock<Mutex<HashMap<String, Arc<Slot>>>> = OnceLock::new();
    SLOTS.get_or_init(Default::default)
}

fn slot(hash: &str) -> Arc<Slot> {
    Arc::clone(slots().lock().unwrap_or_else(|e| e.into_inner()).entry(hash.to_owned()).or_default())
}

/// The slot of a plugin's events, beside the one of its work.
fn events_key(hash: &str) -> String {
    format!("{hash}#events")
}

/// Ends the programs of the plugin with this hash, if they run (it was removed or replaced).
pub fn stop(hash: &str) {
    let gone: Vec<Arc<Slot>> = {
        let mut all = slots().lock().unwrap_or_else(|e| e.into_inner());
        [all.remove(hash), all.remove(&events_key(hash))].into_iter().flatten().collect()
    };
    for s in gone {
        end(&s);
    }
}

/// Ends every plugin program (the app is closing).
pub fn stop_all() {
    let all: Vec<Arc<Slot>> = slots().lock().unwrap_or_else(|e| e.into_inner()).drain().map(|(_, s)| s).collect();
    for s in all {
        end(&s);
    }
}

fn end(s: &Slot) {
    if let Some(c) = s.child.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let mut c = c.lock().unwrap_or_else(|e| e.into_inner());
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// Writes one frame.
fn write_frame(w: &mut impl Write, header: &Value, payload: &[u8]) -> std::io::Result<()> {
    let h = serde_json::to_vec(header).map_err(std::io::Error::other)?;
    w.write_all(&(h.len() as u32).to_le_bytes())?;
    w.write_all(&h)?;
    w.write_all(payload)?;
    w.flush()
}

/// Reads one frame; `Ok(None)` when the program closed its output.
fn read_frame(r: &mut impl Read) -> Result<Option<Frame>, String> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.to_string()),
    }
    let n = u32::from_le_bytes(len) as usize;
    if n > MAX_HEADER {
        return Err(format!("it sent a frame header of {n} bytes"));
    }
    let mut h = vec![0; n];
    r.read_exact(&mut h).map_err(|e| e.to_string())?;
    let header: Value = serde_json::from_slice(&h).map_err(|_| "it sent a frame header that isn't JSON".to_string())?;
    if !header.is_object() || !header["type"].is_string() {
        return Err("it sent a frame without a \"type\"".into());
    }
    let len = match &header["len"] {
        Value::Null => 0,
        v => v.as_u64().ok_or("it sent a frame whose \"len\" isn't a number")? as usize,
    };
    if len > MAX_PAYLOAD {
        return Err(format!("it sent more than {} MiB", MAX_PAYLOAD >> 20));
    }
    let mut payload = vec![0; len];
    r.read_exact(&mut payload).map_err(|e| e.to_string())?;
    Ok(Some(Frame { header, payload }))
}

fn start(spec: &Spec) -> Result<Running, String> {
    let entry = spec.dir.join(&spec.entry);
    let mut cmd = match spec.kind {
        super::manifest::RuntimeKind::Python => {
            check_python(&spec.python)?;
            let py = python_command();
            let mut c = Command::new(&py[0]);
            // -u: unbuffered; -B: no __pycache__ in the package, which would change its files.
            c.args(&py[1..]).arg("-u").arg("-B").arg(&entry);
            c.env("PYTHONDONTWRITEBYTECODE", "1").env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
            c
        }
        _ => Command::new(&entry),
    };
    let data = spec.data.clone();
    let work = if std::fs::create_dir_all(&data).is_ok() { data.clone() } else { spec.dir.clone() };
    cmd.current_dir(&work)
        .env("HYBRIDSLICER_PLUGIN_DIR", &spec.dir)
        .env("HYBRIDSLICER_PLUGIN_DATA", &data)
        .env("HYBRIDSLICER_VERSION", env!("CARGO_PKG_VERSION"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("it can't be started ({}): {e}", entry.display()))?;
    let mut stdin = child.stdin.take().ok_or("it has no input")?;
    let mut stdout = child.stdout.take().ok_or("it has no output")?;
    let stderr = child.stderr.take().ok_or("it has no error output")?;
    let (tx, rx) = std::sync::mpsc::sync_channel(QUEUED_FRAMES);
    let name = spec.name.clone();
    let (input, to_write) = std::sync::mpsc::channel::<(Value, Vec<u8>)>();
    let write_failed = Arc::new(Mutex::new(None));
    let failed = Arc::clone(&write_failed);
    std::thread::Builder::new()
        .name(format!("plugin {name} input"))
        .spawn(move || {
            // Ends when the program is dropped (no more frames) or stops taking input.
            for (header, payload) in to_write {
                if let Err(e) = write_frame(&mut stdin, &header, &payload) {
                    *failed.lock().unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
                    return;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name(format!("plugin {name} output"))
        .spawn(move || loop {
            match read_frame(&mut stdout) {
                Ok(Some(f)) => {
                    if tx.send(Ok(f)).is_err() {
                        return;
                    }
                }
                Ok(None) => return,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let log_left = Arc::new(AtomicU32::new(MAX_LOG_LINES));
    let left = Arc::clone(&log_left);
    std::thread::Builder::new()
        .name(format!("plugin {name} log"))
        .spawn(move || {
            log_lines(BufReader::new(stderr), MAX_LOG_LINE, |line| {
                if left.load(Ordering::Relaxed) > 0 {
                    left.fetch_sub(1, Ordering::Relaxed);
                    eprintln!("plugin {name}: {}", String::from_utf8_lossy(line));
                }
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(Running { child: Arc::new(Mutex::new(child)), input, write_failed, frames: rx, log_left })
}

/// Hands each line of `r` to `line`, cut to `max` bytes; the rest of a longer line is read
/// and dropped, so a program writing without line breaks can't fill the memory.
fn log_lines(mut r: impl BufRead, max: usize, mut line: impl FnMut(&[u8])) {
    let mut kept = Vec::with_capacity(256);
    loop {
        let (used, end) = match r.fill_buf() {
            Ok([]) | Err(_) => break,
            Ok(buf) => match buf.iter().position(|&b| b == b'\n') {
                Some(at) => {
                    kept.extend_from_slice(&buf[..at.min(max.saturating_sub(kept.len()))]);
                    (at + 1, true)
                }
                None => {
                    kept.extend_from_slice(&buf[..buf.len().min(max.saturating_sub(kept.len()))]);
                    (buf.len(), false)
                }
            },
        };
        r.consume(used);
        if end {
            if kept.last() == Some(&b'\r') {
                kept.pop();
            }
            line(&kept);
            kept.clear();
        }
    }
    if !kept.is_empty() {
        line(&kept);
    }
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// What a call asks for.
pub enum Request<'a> {
    /// `hs_run`: the input and the values (with `_context`).
    Run { params: &'a Value, input: &'a [u8] },
    /// `hs_event`: one event.
    Event(&'a Value),
}

/// Makes one call, starting the program first when it isn't running.
pub fn call(spec: &Spec, req: Request<'_>, time: Duration, output: usize, hooks: &Hooks) -> Result<Vec<u8>, String> {
    let wrap = |e: String| if e == "Cancelled" { e } else { format!("The plugin {} failed: {e}.", spec.name) };
    let time = match spec.time {
        Some(t) if time >= Duration::from_secs(300) => Duration::from_secs(t).max(time),
        _ => time,
    };
    let s = slot(&match req {
        Request::Run { .. } => spec.hash.clone(),
        Request::Event(_) => events_key(&spec.hash),
    });
    let mut guard = s.running.lock().unwrap_or_else(|e| e.into_inner());
    let alive = guard.as_ref().is_some_and(|r| r.child.lock().unwrap_or_else(|e| e.into_inner()).try_wait().ok().flatten().is_none());
    if !alive {
        *guard = None;
        let r = start(spec).map_err(wrap)?;
        *s.child.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&r.child));
        let hello = json!({"type": "hello", "protocol": PROTOCOL, "abi": super::manifest::ABI, "app": env!("CARGO_PKG_VERSION"),
            "language": crate::i18n::I18N.code(crate::i18n::lang()), "plugin": {"id": spec.id, "version": spec.version}});
        r.send(hello, Vec::new());
        let ready = wait(spec, &r, None, START_TIME, 0, hooks);
        if let Err(e) = ready {
            kill(&r);
            return Err(wrap(e));
        }
        *guard = Some(r);
    }
    let r = guard.as_ref().ok_or("not running")?;
    r.log_left.store(MAX_LOG_LINES, Ordering::Relaxed);
    // Frames it sent since the last call ended (late progress, a cancelled call's answer).
    while r.frames.try_recv().is_ok() {}
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (header, payload): (Value, Vec<u8>) = match req {
        Request::Run { params, input } => (json!({"type": "run", "id": id, "params": params, "len": input.len()}), input.to_vec()),
        Request::Event(e) => (json!({"type": "event", "id": id, "event": e}), Vec::new()),
    };
    r.send(header, payload);
    let answer = wait(spec, r, Some(id), time, output, hooks);
    match answer {
        Ok(out) => Ok(out),
        Err(e) => {
            // A failure the program reported itself, or a Cancel it heeded, leaves it running.
            // Anything else (a crash, nonsense, the time limit) ends it; the next call starts it again.
            let crashed = r.child.lock().unwrap_or_else(|e| e.into_inner()).try_wait().ok().flatten();
            let own = e == "Cancelled" || e.starts_with("it reported: ");
            let stale = !own || crashed.is_some();
            let wrote = r.write_error();
            if stale {
                kill(r);
                *guard = None;
            }
            match (wrote, crashed) {
                (_, Some(status)) if e.starts_with("it stopped") => Err(wrap(format!("it stopped ({status})"))),
                (Some(w), _) if e.starts_with("it stopped") => Err(wrap(format!("it stopped reading its input ({w})"))),
                _ => Err(wrap(e)),
            }
        }
    }
}

fn kill(r: &Running) {
    let mut c = r.child.lock().unwrap_or_else(|e| e.into_inner());
    let _ = c.kill();
    let _ = c.wait();
}

/// Waits for the answer to call `id` (or for `ready` when `id` is `None`), serving the
/// program's progress, log and settings frames meanwhile.
fn wait(spec: &Spec, r: &Running, id: Option<u64>, time: Duration, output: usize, hooks: &Hooks) -> Result<Vec<u8>, String> {
    let started = Instant::now();
    let mut cancelled_at: Option<Instant> = None;
    let mut log_lines = 0;
    loop {
        // The limits count on every turn, however busy the program keeps the queue.
        if let Some(at) = cancelled_at {
            if at.elapsed() > CANCEL_GRACE {
                kill(r); // it didn't stop: end it, the next call starts it afresh
                return Err("Cancelled".into());
            }
        } else if started.elapsed() > time {
            return Err(format!("it took longer than {} seconds", time.as_secs()));
        } else if hooks.cancelled.as_ref().is_some_and(|c| c()) {
            match id {
                Some(id) => {
                    r.send(json!({"type": "cancel", "id": id}), Vec::new());
                    cancelled_at = Some(Instant::now());
                }
                None => return Err("Cancelled".into()),
            }
        }
        if r.write_error().is_some() {
            return Err("it stopped".into());
        }
        let frame = match r.frames.recv_timeout(Duration::from_millis(50)) {
            Ok(Ok(f)) => f,
            Ok(Err(e)) => return Err(e),
            Err(RecvTimeoutError::Disconnected) => return Err("it stopped".into()),
            Err(RecvTimeoutError::Timeout) => continue,
        };
        let h = &frame.header;
        let for_us = |h: &Value| id.is_some_and(|id| h["id"].as_u64() == Some(id));
        match h["type"].as_str().unwrap_or_default() {
            "ready" if id.is_none() => {
                return if h["protocol"].as_str() == Some(PROTOCOL) { Ok(Vec::new()) } else { Err(format!("it speaks {}, and HybridSlicer speaks {PROTOCOL}", h["protocol"])) };
            }
            "result" if for_us(h) => {
                if cancelled_at.is_some() {
                    return Err("Cancelled".into());
                }
                if frame.payload.len() > output {
                    return Err(format!("its answer is larger than {} MiB", output >> 20));
                }
                return Ok(frame.payload);
            }
            "error" if for_us(h) => {
                if cancelled_at.is_some() {
                    return Err("Cancelled".into());
                }
                let msg: String = h["message"].as_str().unwrap_or("no reason given").chars().take(1024).collect();
                return Err(format!("it reported: {msg}"));
            }
            // The answer to an earlier call that was cancelled or ran out of time.
            "result" | "error" => {}
            "progress" => {
                if let (true, Some(p)) = (spec.progress, &hooks.progress) {
                    let total = h["total"].as_i64().unwrap_or(0).max(0);
                    let done = h["done"].as_i64().unwrap_or(0).clamp(0, if total > 0 { total } else { i64::MAX });
                    p(done, total);
                }
            }
            "log" => {
                if log_lines < MAX_LOG_LINES {
                    log_lines += 1;
                    let level = h["level"].as_u64().unwrap_or(2).min(3) as usize;
                    let text: String = h["text"].as_str().unwrap_or_default().chars().take(1024).map(|c| if c.is_control() { ' ' } else { c }).collect();
                    eprintln!("plugin {} ({}): {text}", spec.name, ["error", "warning", "info", "debug"][level]);
                }
            }
            t @ ("settings.get" | "settings.set" | "settings.delete") => {
                let reply = settings(spec, t, h, &frame.payload);
                let (head, body) = match reply {
                    Ok(Some(v)) => (json!({"type": "settings.reply", "req": h["req"], "ok": true, "len": v.len()}), v),
                    Ok(None) => (json!({"type": "settings.reply", "req": h["req"], "ok": true, "found": false}), Vec::new()),
                    Err(e) => (json!({"type": "settings.reply", "req": h["req"], "ok": false, "message": e}), Vec::new()),
                };
                r.send(head, body);
            }
            other => return Err(format!("it sent a frame the host doesn't know ({other:?})")),
        }
    }
}

/// Serves one settings frame: the value for `get` (`None` when there is none), nothing for the others.
fn settings(spec: &Spec, kind: &str, h: &Value, payload: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let dir = spec.settings.as_ref().ok_or("the plugin's permissions don't list \"settings\"")?;
    let key = h["key"].as_str().ok_or("no key")?;
    if key.is_empty() || key.len() > MAX_KEY {
        return Err(format!("a key is 1 to {MAX_KEY} bytes"));
    }
    let file = setting_file(dir, key);
    match kind {
        "settings.get" => Ok(std::fs::read(file).ok()),
        "settings.set" => {
            if payload.len() > MAX_SETTING {
                return Err("a value is at most 1 MiB".into());
            }
            crate::save::write_private(&file, payload).map(|_| None)
        }
        _ => {
            let _ = std::fs::remove_file(file);
            Ok(None)
        }
    }
}

/// The file a setting lives in: its key in hex, as the WebAssembly plugins' are.
fn setting_file(dir: &Path, key: &str) -> PathBuf {
    dir.join(key.bytes().map(|b| format!("{b:02x}")).collect::<String>())
}

/// The program and arguments a plugin is started with, for the install question and reports.
pub fn command_line(spec: &Spec) -> Vec<OsString> {
    match spec.kind {
        super::manifest::RuntimeKind::Python => python_command().into_iter().map(OsString::from).chain([spec.dir.join(&spec.entry).into_os_string()]).collect(),
        _ => vec![spec.dir.join(&spec.entry).into_os_string()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_go_both_ways() {
        let mut b = Vec::new();
        write_frame(&mut b, &json!({"type": "result", "id": 3, "len": 5}), b"hello").unwrap();
        let f = read_frame(&mut b.as_slice()).unwrap().unwrap();
        assert_eq!((f.header["id"].as_u64(), f.payload.as_slice()), (Some(3), b"hello".as_slice()));
        assert!(read_frame(&mut [].as_slice()).unwrap().is_none());
    }

    #[test]
    fn bad_frames_are_refused() {
        let frame = |h: &[u8]| {
            let mut b = (h.len() as u32).to_le_bytes().to_vec();
            b.extend_from_slice(h);
            b
        };
        assert!(read_frame(&mut frame(b"not json").as_slice()).is_err());
        assert!(read_frame(&mut frame(br#"{"id": 1}"#).as_slice()).is_err());
        assert!(read_frame(&mut frame(br#"{"type": "result", "len": "x"}"#).as_slice()).is_err());
        assert!(read_frame(&mut frame(br#"{"type": "result", "len": 10}"#).as_slice()).is_err(), "a payload cut short");
        assert!(read_frame(&mut (u32::MAX).to_le_bytes().as_slice()).is_err());
    }

    /// The test plugin: one Python script whose `act` value picks what it does.
    /// A program given as words keeps a quoted path with spaces together.
    #[test]
    fn commands_split_into_words_but_not_inside_quotes() {
        assert_eq!(command_words("py -3"), vec!["py", "-3"]);
        assert_eq!(command_words(r#"  "C:\Program Files\Python\python.exe" -X utf8 "#), vec![r"C:\Program Files\Python\python.exe", "-X", "utf8"]);
        assert!(command_words("   ").is_empty());
        let dir = std::env::temp_dir().join(format!("hs py {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("python");
        std::fs::write(&exe, b"").unwrap();
        assert_eq!(command_words(&exe.display().to_string()), vec![exe.display().to_string()]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Error output is taken line by line, each cut short, however long a line runs.
    #[test]
    fn log_lines_are_cut_short() {
        let mut text = b"short\r\n".to_vec();
        text.extend(std::iter::repeat_n(b'x', 100_000));
        text.extend_from_slice(b"\nlast");
        let mut got = Vec::new();
        log_lines(std::io::BufReader::with_capacity(64, &text[..]), 10, |l| got.push(String::from_utf8_lossy(l).into_owned()));
        assert_eq!(got, vec!["short".to_string(), "x".repeat(10), "last".to_string()]);
    }

    const SCRIPT: &str = r#"
import os, sys, time
import hybridslicer_plugin as hs

@hs.run
def work(data, p):
    act = p.text("act")
    if act == "mirror":
        m = hs.Mesh.from_bytes(data)
        return hs.Mesh([(-x, y, z) for (x, y, z) in m.vertices], [(a, c, b) for (a, b, c) in m.triangles])
    if act == "context":
        return {"context": p.context, "pid": os.getpid(), "cwd": os.getcwd(), "dir": os.environ["HYBRIDSLICER_PLUGIN_DIR"]}
    if act == "progress":
        for i in range(3):
            hs.progress(i + 1, 3)
        hs.log("done counting")
        return "counted"
    if act == "settings":
        hs.settings_set("greeting", "hej")
        got = hs.settings_get("greeting")
        hs.settings_delete("greeting")
        return {"got": got.decode(), "after": hs.settings_get("greeting")}
    if act == "fail":
        raise ValueError("the bead is too thin")
    if act == "crash":
        os._exit(3)
    if act == "noise":
        sys.stdout.buffer.write(b"\x05\x00\x00\x00hello")
        sys.stdout.buffer.flush()
        time.sleep(5)
    if act == "patient":
        while not hs.cancelled():
            time.sleep(0.01)
        raise RuntimeError("stopped")
    if act == "stubborn":
        time.sleep(60)
    if act == "chatty":
        while True:
            hs.progress(1, 2)
            time.sleep(0.002)
    return b""

@hs.event
def on_event(e):
    return {"message": "clicked " + e.get("target", "")}

hs.main()
"#;

    fn python_here() -> bool {
        let ok = python_version().is_ok();
        if !ok {
            eprintln!("No python3 here: the Python plugin tests are skipped.");
        }
        ok
    }

    /// A Python plugin package in a folder of its own, with an id of its own so tests running
    /// side by side each get their own program.
    fn package(id: &str, extra: &str) -> (super::super::Plugin, PathBuf) {
        let dir = std::env::temp_dir().join(format!("hs-py-{id}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = format!(
            r#"{{"id": "test.{id}", "name": "Py {id}", "version": "1", "kind": "mesh-tool", "runtime": {{"type": "python", "entry": "main.py", "python": ">=3.8"}},
               "params": {{"act": {{"type": "string"}}}}, "permissions": ["progress", "settings"]{extra}}}"#
        );
        std::fs::write(dir.join("manifest.json"), manifest).unwrap();
        std::fs::write(dir.join("main.py"), SCRIPT).unwrap();
        std::fs::write(dir.join("hybridslicer_plugin.py"), include_str!("../../plugins/sdk-python/hybridslicer_plugin.py")).unwrap();
        let data = dir.join("data");
        let p = super::super::Plugin::from_folder(&dir).unwrap().with_data_dir(&data);
        (p, dir)
    }

    fn run(p: &super::super::Plugin, act: &str, input: &[u8], hooks: &Hooks) -> Result<Vec<u8>, String> {
        let mut params = serde_json::Map::new();
        params.insert("act".into(), act.into());
        p.run(input, &params, json!({"kind": "mesh-tool", "target": "run"}), super::super::sandbox::Budget::light(input.len()), hooks)
    }

    #[test]
    fn a_python_plugin_answers_calls_and_events_and_keeps_running() {
        if !python_here() {
            return;
        }
        let (p, dir) = package("basics", "");
        assert!(p.trusted() && p.runtime_kind() == super::super::manifest::RuntimeKind::Python);
        let hooks = Hooks::default();
        // A model goes there and back, mirrored.
        let m = crate::mesh::make_box(glam::Vec3::new(2.0, 3.0, 4.0)).transformed(&glam::Mat4::from_translation(glam::Vec3::new(1.0, 0.0, 0.0)));
        let out = super::super::hooks::mesh::decode(&run(&p, "mirror", &super::super::hooks::mesh::encode(&m), &hooks).unwrap()).unwrap();
        assert_eq!(out.t.len(), m.t.len());
        let (lo, hi) = out.bounds();
        assert!((lo.x + 3.0).abs() < 1e-5 && (hi.x + 1.0).abs() < 1e-5, "mirrored in x: {lo:?} {hi:?}");
        assert!((out.volume() - m.volume()).abs() < 1e-3, "still a closed solid facing out");
        // The values and the context arrive; it runs in its data folder; and the second call
        // reaches the same running program.
        let a: Value = serde_json::from_slice(&run(&p, "context", b"", &hooks).unwrap()).unwrap();
        let b: Value = serde_json::from_slice(&run(&p, "context", b"", &hooks).unwrap()).unwrap();
        assert_eq!(a["context"]["kind"], "mesh-tool");
        assert_eq!(a["pid"], b["pid"]);
        assert_eq!(PathBuf::from(a["cwd"].as_str().unwrap()).canonicalize().unwrap(), dir.join("data").canonicalize().unwrap());
        // Events.
        let e = p.event(&json!({"type": "click", "target": "go"}), &hooks).unwrap();
        assert_eq!(e["message"], "clicked go");
        // A failure is the call's own, and the program goes on.
        let err = run(&p, "fail", b"", &hooks).unwrap_err();
        assert!(err.contains("the bead is too thin") && err.contains("Py basics"), "{err}");
        let c: Value = serde_json::from_slice(&run(&p, "context", b"", &hooks).unwrap()).unwrap();
        assert_eq!(c["pid"], a["pid"]);
        p.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_and_settings_reach_the_host() {
        if !python_here() {
            return;
        }
        let (p, dir) = package("progress", "");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = Arc::clone(&seen);
        let hooks = Hooks { progress: Some(Arc::new(move |d, t| s.lock().unwrap().push((d, t)))), cancelled: None };
        assert_eq!(run(&p, "progress", b"", &hooks).unwrap(), b"counted");
        assert_eq!(*seen.lock().unwrap(), vec![(1, 3), (2, 3), (3, 3)]);
        let v: Value = serde_json::from_slice(&run(&p, "settings", b"", &hooks).unwrap()).unwrap();
        assert_eq!(v, json!({"got": "hej", "after": null}));
        p.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_crash_or_nonsense_fails_the_call_and_the_next_call_starts_afresh() {
        if !python_here() {
            return;
        }
        let (p, dir) = package("crash", "");
        let hooks = Hooks::default();
        let pid = |p: &super::super::Plugin| serde_json::from_slice::<Value>(&run(p, "context", b"", &hooks).unwrap()).unwrap()["pid"].clone();
        let first = pid(&p);
        let err = run(&p, "crash", b"", &hooks).unwrap_err();
        assert!(err.contains("stopped"), "{err}");
        let second = pid(&p);
        assert_ne!(first, second, "started again");
        let err = run(&p, "noise", b"", &hooks).unwrap_err();
        assert!(err.contains("isn't JSON"), "{err}");
        assert_ne!(pid(&p), second, "a program that talks nonsense is ended");
        p.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_asks_first_and_ends_a_program_that_doesnt_listen() {
        if !python_here() {
            return;
        }
        let (p, dir) = package("cancel", "");
        let soon = |ms: u64| {
            let t = Instant::now() + Duration::from_millis(ms);
            Hooks { progress: None, cancelled: Some(Arc::new(move || Instant::now() > t)) }
        };
        // A program that looks at cancelled() stops by itself and keeps running.
        let pid = |p: &super::super::Plugin| serde_json::from_slice::<Value>(&run(p, "context", b"", &Hooks::default()).unwrap()).unwrap()["pid"].clone();
        let before = pid(&p);
        assert_eq!(run(&p, "patient", b"", &soon(200)).unwrap_err(), "Cancelled");
        assert_eq!(pid(&p), before);
        // One that doesn't is ended after the grace time.
        let t = Instant::now();
        assert_eq!(run(&p, "stubborn", b"", &soon(200)).unwrap_err(), "Cancelled");
        assert!(t.elapsed() < Duration::from_secs(10));
        assert_ne!(pid(&p), before);
        // Nor does a steady stream of progress keep it from being ended.
        let t = Instant::now();
        assert_eq!(run(&p, "chatty", b"", &soon(200)).unwrap_err(), "Cancelled");
        assert!(t.elapsed() < Duration::from_secs(10));
        p.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_python_package_needs_its_files_and_a_fitting_python() {
        let dir = std::env::temp_dir().join(format!("hs-py-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"id": "t.m", "name": "M", "version": "1", "kind": "ui", "runtime": {"type": "python", "entry": "main.py"}}"#).unwrap();
        let err = super::super::Plugin::from_folder(&dir).unwrap_err();
        assert!(err.contains("no file main.py"), "{err}");
        if python_here() {
            assert!(check_python(">=99").unwrap_err().contains("needs Python >=99"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The Rust SDK's native build: `plugins/examples/subdivide` built as a program answers as its
    /// WebAssembly build does. Builds the example with cargo, so it is left out of a normal run:
    /// `cargo test -- --ignored native_sdk`.
    #[test]
    #[ignore]
    fn native_sdk_build_answers_like_the_webassembly_build() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let example = root.join("plugins/examples/subdivide");
        let built = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .args(["build", "--release", "--bin", "subdivide", "--manifest-path"])
            .arg(example.join("Cargo.toml"))
            .status()
            .unwrap();
        assert!(built.success());
        let sys = super::super::manifest::this_system();
        let dir = std::env::temp_dir().join(format!("hs-native-subdivide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let exe = if cfg!(windows) { "subdivide.exe" } else { "subdivide" };
        std::fs::copy(example.join("target/release").join(exe), dir.join("bin").join(exe)).unwrap();
        let mut m: Value = serde_json::from_slice(&std::fs::read(example.join("manifest.json")).unwrap()).unwrap();
        m["runtime"] = json!({"type": "native", "entry": {sys: format!("bin/{exe}")}});
        std::fs::write(dir.join("manifest.json"), serde_json::to_vec(&m).unwrap()).unwrap();
        let native = super::super::Plugin::from_folder(&dir).unwrap().with_data_dir(&dir.join("data"));
        let wasm = super::super::Plugin::from_file(&root.join("tests/fixtures/plugins/subdivide.wasm")).unwrap();
        let input = super::super::hooks::mesh::encode(&crate::mesh::make_sphere(glam::Vec3::ZERO, 5.0, 24, 12));
        let mut params = serde_json::Map::new();
        params.insert("times".into(), 2.into());
        let ctx = json!({"kind": "mesh-tool", "target": "run"});
        let a = native.run(&input, &params, ctx.clone(), super::super::sandbox::Budget::heavy(input.len()), &Hooks::default()).unwrap();
        let b = wasm.run(&input, &params, ctx, super::super::sandbox::Budget::heavy(input.len()), &Hooks::default()).unwrap();
        assert_eq!(a, b, "the same model, byte for byte");
        native.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
