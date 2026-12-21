//! The in-app agent (View › Agent): the person's own Claude Code, Codex or OpenCode works on the
//! open plate through the window's tools. craft-agent runs the program and draws the chat panel;
//! this module says what HybridSlicer offers it.
//!
//! - `context.rs`: the app's names, its instructions to the agent, the tool list and which
//!   calls wait for the person's Allow.
//! - [`Forwarder`]: the agent's calls arrive on a thread of their own. Each one goes to the window
//!   as a [`Call`] and waits there for its answer, so a tool can answer later: `slice` answers
//!   when the slice is done, `view_picture` when the picture is taken.
//!
//! The window side, which runs the calls on the plate, is `app/agent.rs`. The `--mcp` server is
//! the way in for agents outside the window; the tools here share its names where they overlap.

pub mod context;

use craft_agent::bridge::Bridge;
use craft_agent::{AgentTools, Roots, ToolResult, Wanted};
use serde_json::Value;
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::sync::{Arc, RwLock};
use std::time::Duration;

pub use context::{tool_list, HybridContext};

/// One tool call waiting for the window.
pub struct Call {
    pub name: String,
    pub args: Value,
    /// The agent folders this call is confined to.
    pub roots: Roots,
    /// False once the turn that asked was stopped or is over: the call then runs nothing.
    pub wanted: Wanted,
    pub reply: Sender<ToolResult>,
}

/// The agent's side of the tools: lists them, and hands each call to the window.
pub struct Forwarder {
    calls: Sender<Call>,
    window: egui::Context,
}

impl Forwarder {
    pub fn new(calls: Sender<Call>, window: egui::Context) -> Self {
        Self { calls, window }
    }
}

impl AgentTools for Forwarder {
    fn tools(&mut self) -> Vec<Value> {
        tool_list()
    }

    fn call(&mut self, name: &str, args: &Value, roots: &Roots) -> ToolResult {
        self.call_while(name, args, roots, &(Arc::new(|| true) as Wanted))
    }

    fn call_while(&mut self, name: &str, args: &Value, roots: &Roots, wanted: &Wanted) -> ToolResult {
        let (reply, answer) = std::sync::mpsc::channel();
        let call = Call { name: name.to_owned(), args: args.clone(), roots: roots.clone(), wanted: wanted.clone(), reply };
        if self.calls.send(call).is_err() {
            return ToolResult::error("the window closed");
        }
        self.window.request_repaint();
        loop {
            match answer.recv_timeout(Duration::from_millis(250)) {
                Ok(result) => return result,
                // The person stopped the turn while a slice was still running: stop waiting.
                Err(RecvTimeoutError::Timeout) if !wanted() => return ToolResult::error("stopped before the window answered"),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return ToolResult::error("the window dropped the call"),
            }
        }
    }
}

/// Answer the agent's requests from a thread of its own until its program is gone. `roots` is
/// read for each request, so a change in Preferences counts from the next call on.
pub fn serve(bridge: Bridge, mut tools: Forwarder, roots: Arc<RwLock<Roots>>) {
    let spawned = std::thread::Builder::new().name("hybridslicer-agent-tools".into()).spawn(move || loop {
        let now = roots.read().map(|r| r.clone()).unwrap_or_default();
        if bridge.serve_wait(&mut tools, &now, Duration::from_millis(500)).is_none() {
            break;
        }
    });
    if let Err(e) = spawned {
        eprintln!("Couldn't start the agent's tools: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_reaches_the_window_and_its_answer_comes_back() {
        let (tx, rx) = std::sync::mpsc::channel::<Call>();
        let window = std::thread::spawn(move || {
            let call = rx.recv().unwrap();
            assert_eq!(call.name, "window_state");
            call.reply.send(ToolResult::text("plate is empty")).unwrap();
        });
        let mut f = Forwarder::new(tx, egui::Context::default());
        let r = f.call("window_state", &serde_json::json!({}), &Roots::default());
        window.join().unwrap();
        assert!(!r.is_error);
        assert_eq!(r.first_text(), "plate is empty");
    }

    #[test]
    fn a_stopped_turn_stops_waiting_for_the_window() {
        let (tx, _rx) = std::sync::mpsc::channel::<Call>();
        let mut f = Forwarder::new(tx, egui::Context::default());
        let r = f.call_while("slice", &serde_json::json!({}), &Roots::default(), &(Arc::new(|| false) as Wanted));
        assert!(r.is_error);
    }
}
