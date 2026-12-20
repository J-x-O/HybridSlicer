//! Running plugin code safely: each call gets a fresh wasmi instance with no file, network or
//! clock access, a cap on its memory, an instruction budget and a time limit. Anything that goes
//! wrong (a trap, a spent budget, an answer outside its memory) comes back as an error that
//! names the plugin; the plugin never sees the person's files or the app's memory.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use wasmi::{Caller, Config, Engine, Extern, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder, TypedResumableCall};

/// The most memory one instance may have.
pub const MAX_MEMORY: usize = 512 * 1024 * 1024;
/// The memory and the largest answer of a call that does a whole job (a whole file, an
/// export). 2 GiB keeps every address a positive 32-bit number.
pub const HEAVY_MEMORY: usize = 2048 * 1024 * 1024;
pub const HEAVY_OUTPUT: usize = 1024 * 1024 * 1024;
/// The largest plugin file.
pub const MAX_MODULE: usize = 32 * 1024 * 1024;
/// The largest answer a plugin may give.
pub const MAX_OUTPUT: usize = 256 * 1024 * 1024;
/// How many instructions run between two looks at the clock and the cancel button.
const SLICE: u64 = 20_000_000;

/// How long a call may run.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub fuel: u64,
    pub time: Duration,
    /// The most memory the plugin may grow to, and the largest answer it may give.
    pub memory: usize,
    pub output: usize,
}

impl Budget {
    /// For a call that is one step of something bigger (a layer, an event, a menu click).
    pub fn light(input_len: usize) -> Budget {
        Budget { fuel: 50_000_000 + 4_000 * input_len as u64, time: Duration::from_secs(60), memory: MAX_MEMORY, output: MAX_OUTPUT }
    }

    /// For a call that does a whole job (a whole file, an export).
    pub fn heavy(input_len: usize) -> Budget {
        Budget { fuel: 10_000_000_000 + 4_000 * input_len as u64, time: Duration::from_secs(300), memory: HEAVY_MEMORY, output: HEAVY_OUTPUT }
    }
}

/// What the host lends a call besides its input: the cancel button and somewhere to report
/// progress. Both are optional.
#[derive(Clone, Default)]
pub struct Hooks {
    pub cancelled: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    pub progress: Option<Arc<dyn Fn(i64, i64) + Send + Sync>>,
}

pub fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let mut c = Config::default();
        c.consume_fuel(true);
        // The features a plugin may use, the same set the craft apps allow (SIMD and 64-bit
        // memory are left out of the build altogether).
        c.wasm_multi_memory(false).wasm_custom_page_sizes(false).wasm_wide_arithmetic(false);
        Engine::new(&c)
    })
}

/// Reads a plugin file into a module, without running anything.
pub fn compile(bytes: &[u8]) -> Result<Module, String> {
    if bytes.len() > MAX_MODULE {
        return Err(format!("The file is larger than {} MiB.", MAX_MODULE >> 20));
    }
    if !craft_wasm::is_wasm(bytes) {
        return Err("This isn't a WebAssembly file.".into());
    }
    let v = craft_wasm::validate(bytes);
    if !v.valid {
        return Err(format!("The WebAssembly file is damaged or uses features plugins can't: {}", v.error.unwrap_or_default()));
    }
    Module::new(engine(), bytes).map_err(|e| format!("The WebAssembly file can't be loaded: {e}"))
}

pub struct HostState {
    limits: StoreLimits,
    name: String,
    hooks: Hooks,
    settings: Option<PathBuf>,
    started: Instant,
    time: Duration,
    log_lines: u32,
}

/// The host functions a plugin of API level 2 may import, with the permission each needs.
pub const IMPORTS: &[(&str, &str)] = &[
    ("hs_progress", "progress"),
    ("hs_cancelled", "progress"),
    ("hs_log", "progress"),
    ("hs_settings_get", "settings"),
    ("hs_settings_set", "settings"),
    ("hs_settings_delete", "settings"),
];

const MAX_LOG_LINES: u32 = 200;
const MAX_KEY: usize = 256;
const MAX_SETTING: usize = 1024 * 1024;

fn memory_of(caller: &Caller<'_, HostState>) -> Option<Memory> {
    match caller.get_export("memory") {
        Some(Extern::Memory(m)) => Some(m),
        _ => None,
    }
}

fn read_bytes(caller: &Caller<'_, HostState>, ptr: i32, len: i32, cap: usize) -> Option<Vec<u8>> {
    let (ptr, len) = (u32::try_from(ptr).ok()? as usize, u32::try_from(len).ok()? as usize);
    if len > cap {
        return None;
    }
    let mem = memory_of(caller)?;
    let mut buf = vec![0; len];
    mem.read(caller, ptr, &mut buf).ok()?;
    Some(buf)
}

/// The file a setting lives in: its key in hex, so no key can name another folder.
fn setting_file(caller: &Caller<'_, HostState>, key: &[u8]) -> Option<PathBuf> {
    let dir = caller.data().settings.as_ref()?;
    let name: String = key.iter().map(|b| format!("{b:02x}")).collect();
    Some(dir.join(name))
}

fn linker() -> Result<Linker<HostState>, String> {
    let mut l = Linker::new(engine());
    let e = |e: wasmi::errors::LinkerError| e.to_string();
    l.func_wrap("env", "hs_progress", |caller: Caller<'_, HostState>, done: i64, total: i64| {
        if let Some(p) = &caller.data().hooks.progress {
            let total = total.max(0);
            p(done.clamp(0, if total > 0 { total } else { i64::MAX }), total);
        }
    })
    .map_err(e)?;
    l.func_wrap("env", "hs_cancelled", |caller: Caller<'_, HostState>| -> i32 {
        let s = caller.data();
        let late = s.started.elapsed() > s.time;
        (late || s.hooks.cancelled.as_ref().is_some_and(|c| c())) as i32
    })
    .map_err(e)?;
    l.func_wrap("env", "hs_log", |mut caller: Caller<'_, HostState>, level: i32, ptr: i32, len: i32| -> i32 {
        if !(0..=3).contains(&level) {
            return -3;
        }
        if caller.data().log_lines >= MAX_LOG_LINES {
            return 1;
        }
        let Some(bytes) = read_bytes(&caller, ptr, len, 64 * 1024) else { return -1 };
        let Ok(text) = String::from_utf8(bytes) else { return -2 };
        let shown: String = text.chars().take(1024).map(|c| if c.is_control() { ' ' } else { c }).collect();
        let s = caller.data_mut();
        s.log_lines += 1;
        let tag = ["error", "warning", "info", "debug"][level as usize];
        eprintln!("plugin {} ({tag}): {shown}", s.name);
        0
    })
    .map_err(e)?;
    l.func_wrap("env", "hs_settings_get", |mut caller: Caller<'_, HostState>, key: i32, key_len: i32, out: i32, out_cap: i32| -> i32 {
        let Some(k) = read_bytes(&caller, key, key_len, MAX_KEY) else { return -1 };
        let Some(file) = setting_file(&caller, &k) else { return -1 };
        let Ok(v) = std::fs::read(file) else { return -1 };
        if v.len() <= out_cap.max(0) as usize {
            let (Some(mem), Ok(at)) = (memory_of(&caller), u32::try_from(out)) else { return -1 };
            if mem.write(&mut caller, at as usize, &v).is_err() {
                return -1;
            }
        }
        v.len() as i32
    })
    .map_err(e)?;
    l.func_wrap("env", "hs_settings_set", |caller: Caller<'_, HostState>, key: i32, key_len: i32, value: i32, value_len: i32| -> i32 {
        let (Some(k), Some(v)) = (read_bytes(&caller, key, key_len, MAX_KEY), read_bytes(&caller, value, value_len, MAX_SETTING)) else { return -1 };
        let Some(file) = setting_file(&caller, &k) else { return -1 };
        if crate::save::write_private(&file, &v).is_err() { -1 } else { 0 }
    })
    .map_err(e)?;
    l.func_wrap("env", "hs_settings_delete", |caller: Caller<'_, HostState>, key: i32, key_len: i32| -> i32 {
        let Some(k) = read_bytes(&caller, key, key_len, MAX_KEY) else { return -1 };
        let Some(file) = setting_file(&caller, &k) else { return -1 };
        let _ = std::fs::remove_file(file);
        0
    })
    .map_err(e)?;
    Ok(l)
}

/// Splits a plugin's `(len << 32) | ptr` answer.
fn split(answer: i64) -> Result<(usize, usize), String> {
    if answer < 0 {
        return Err(format!("it stopped with error code {answer}"));
    }
    Ok(((answer as u64 & 0xffff_ffff) as usize, (answer as u64 >> 32) as usize))
}

/// Copies `bytes` into the instance through its `hs_alloc`.
fn put(store: &mut Store<HostState>, inst: &wasmi::Instance, mem: Memory, bytes: &[u8], memory: usize) -> Result<i32, String> {
    if bytes.len() > memory / 2 {
        return Err("its input is too large".into());
    }
    let alloc = inst.get_typed_func::<i32, i32>(&mut *store, "hs_alloc").map_err(|_| "it has no hs_alloc(i32) -> i32".to_string())?;
    store.set_fuel(SLICE).map_err(|e| e.to_string())?;
    let ptr = alloc.call(&mut *store, bytes.len() as i32).map_err(|e| format!("hs_alloc failed: {e}"))?;
    if ptr == 0 && !bytes.is_empty() {
        return Err("it couldn't make room for its input".into());
    }
    mem.write(&mut *store, ptr as u32 as usize, bytes).map_err(|_| "hs_alloc gave room outside its memory".to_string())?;
    Ok(ptr)
}

fn new_store(name: &str, settings: Option<PathBuf>, hooks: &Hooks, time: Duration, memory: usize) -> Store<HostState> {
    let limits = StoreLimitsBuilder::new().memory_size(memory).memories(1).instances(1).tables(4).table_elements(100_000).build();
    let mut store = Store::new(engine(), HostState { limits, name: name.to_owned(), hooks: hooks.clone(), settings, started: Instant::now(), time, log_lines: 0 });
    store.limiter(|s| &mut s.limits);
    store
}

/// Runs a typed call in slices of [`SLICE`] instructions, stopping at the budget, the time limit
/// or the cancel button.
fn drive<P: wasmi::WasmParams, R: wasmi::WasmResults>(store: &mut Store<HostState>, f: &wasmi::TypedFunc<P, R>, params: P, budget: Budget) -> Result<R, String> {
    let mut left = budget.fuel;
    let take = |left: &mut u64| {
        let n = (*left).min(SLICE);
        *left -= n;
        n
    };
    store.set_fuel(take(&mut left)).map_err(|e| e.to_string())?;
    let mut call = f.call_resumable(&mut *store, params).map_err(|e| e.to_string())?;
    loop {
        match call {
            TypedResumableCall::Finished(r) => return Ok(r),
            TypedResumableCall::HostTrap(t) => return Err(t.host_error().to_string()),
            TypedResumableCall::OutOfFuel(more) => {
                if left == 0 {
                    return Err("it ran out of its instruction budget".into());
                }
                let s = store.data();
                if s.started.elapsed() > budget.time {
                    return Err(format!("it took longer than {} seconds", budget.time.as_secs()));
                }
                if s.hooks.cancelled.as_ref().is_some_and(|c| c()) {
                    return Err("Cancelled".into());
                }
                store.set_fuel(take(&mut left)).map_err(|e| e.to_string())?;
                call = more.resume(&mut *store).map_err(|e| e.to_string())?;
            }
        }
    }
}

/// Calls the plugin's `hs_run` with `input` and `params` (JSON) in a fresh instance and returns
/// its answer.
pub fn run(module: &Module, name: &str, settings: Option<PathBuf>, input: &[u8], params: &[u8], budget: Budget, hooks: &Hooks) -> Result<Vec<u8>, String> {
    call(module, name, settings, Some(input), params, budget, hooks)
}

/// Calls the plugin's `hs_event` with one event (JSON) in a fresh instance.
pub fn event(module: &Module, name: &str, settings: Option<PathBuf>, event: &[u8], hooks: &Hooks) -> Result<Vec<u8>, String> {
    call(module, name, settings, None, event, Budget::light(event.len()), hooks)
}

/// One call in a fresh instance: `hs_run` with `input`, or `hs_event` without.
fn call(module: &Module, name: &str, settings: Option<PathBuf>, input: Option<&[u8]>, params: &[u8], budget: Budget, hooks: &Hooks) -> Result<Vec<u8>, String> {
    let wrap = |e: String| if e == "Cancelled" { e } else { format!("The plugin {name} failed: {e}.") };
    (|| {
        let mut store = new_store(name, settings, hooks, budget.time, budget.memory);
        store.set_fuel(SLICE).map_err(|e| e.to_string())?;
        let inst = linker()?.instantiate_and_start(&mut store, module).map_err(|e| format!("it can't start: {e}"))?;
        let mem = inst.get_memory(&store, "memory").ok_or("it has no memory export")?;
        let answer = match input {
            Some(input) => {
                let i = put(&mut store, &inst, mem, input, budget.memory)?;
                let p = put(&mut store, &inst, mem, params, budget.memory)?;
                let f = inst.get_typed_func::<(i32, i32, i32, i32), i64>(&store, "hs_run").map_err(|_| "it has no hs_run(i32, i32, i32, i32) -> i64".to_string())?;
                drive(&mut store, &f, (i, input.len() as i32, p, params.len() as i32), budget)?
            }
            None => {
                let p = put(&mut store, &inst, mem, params, budget.memory)?;
                let f = inst.get_typed_func::<(i32, i32), i64>(&store, "hs_event").map_err(|_| "it has no hs_event(i32, i32) -> i64".to_string())?;
                drive(&mut store, &f, (p, params.len() as i32), budget)?
            }
        };
        let (ptr, len) = split(answer)?;
        if len > budget.output {
            return Err(format!("its answer is larger than {} MiB", budget.output >> 20));
        }
        let mut out = vec![0; len];
        mem.read(&store, ptr, &mut out).map_err(|_| "its answer lies outside its memory".to_string())?;
        Ok(out)
    })()
    .map_err(wrap)
}

/// Reads the manifest of a module that has no `hs_manifest` section, by calling its
/// `hs_abi_version` and `hs_manifest` with a small budget.
pub fn manifest_by_call(module: &Module) -> Result<Vec<u8>, String> {
    let mut store = new_store("?", None, &Hooks::default(), Duration::from_secs(5), MAX_MEMORY);
    store.set_fuel(SLICE).map_err(|e| e.to_string())?;
    let inst = linker()?.instantiate_and_start(&mut store, module).map_err(|e| format!("The plugin can't start: {e}"))?;
    let abi = inst.get_typed_func::<(), i32>(&store, "hs_abi_version").map_err(|_| "The plugin has neither an hs_manifest section nor an hs_abi_version export.".to_string())?;
    let v = abi.call(&mut store, ()).map_err(|e| format!("hs_abi_version failed: {e}"))?;
    if v != super::manifest::ABI as i32 {
        return Err(format!("The plugin is made for plugin ABI {v}, and this HybridSlicer speaks ABI {}.", super::manifest::ABI));
    }
    let f = inst.get_typed_func::<(), i64>(&store, "hs_manifest").map_err(|_| "The plugin has no hs_manifest() -> i64 export.".to_string())?;
    let (ptr, len) = split(f.call(&mut store, ()).map_err(|e| format!("hs_manifest failed: {e}"))?)?;
    if len > super::manifest::MAX_MANIFEST {
        return Err("The manifest is longer than 64 KiB.".into());
    }
    let mem = inst.get_memory(&store, "memory").ok_or("The plugin has no memory export.")?;
    let mut out = vec![0; len];
    mem.read(&store, ptr, &mut out).map_err(|_| "The manifest lies outside the plugin's memory.".to_string())?;
    Ok(out)
}
