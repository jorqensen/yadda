//! Lets AI apps use the snippets, through the Model Context Protocol (MCP). Off by default.
//!
//! An AI app starts `yadda-mcp.exe`, which only passes messages on to a pipe that's open here
//! while this is turned on. Each connection has a thread that speaks the protocol. What the AI asks for
//! is done on the UI thread, where the store is.

mod tools;

use std::collections::VecDeque;
use std::future::poll_fn;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::task::{Poll, Waker};

use gpui::{App, Task};
use serde_json::{Value, json};
use yadda_win::{NAMES, PipeServer};

pub use tools::TOOLS;

/// The versions of the protocol that work the same for what we use, the newest first.
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const EXE: &str = "yadda-mcp.exe";

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const UNKNOWN_METHOD: i32 = -32601;

/// A tool's result, or what went wrong, both for the AI to read.
type Outcome = Result<String, String>;

/// Serves AI apps until it's dropped.
pub struct Server {
    requests: Arc<Requests>,
    _pipe: PipeServer,
    _task: Task<()>,
}

impl Server {
    pub fn start(cx: &mut App) -> io::Result<Self> {
        let requests = Arc::new(Requests::default());
        let from_pipe = requests.clone();
        let pipe = PipeServer::start(NAMES.ai_pipe, move |message| {
            answer(message, |tool, args| from_pipe.ask(tool, args))
        })?;
        let to_do = requests.clone();
        let task = cx.spawn(async move |cx| {
            loop {
                let request = to_do.next().await;
                let outcome = cx.update(|cx| tools::run(&request.tool, request.args, cx));
                // Fails if the AI app is gone.
                let _ = request.reply.send(outcome);
            }
        });
        Ok(Self {
            requests,
            _pipe: pipe,
            _task: task,
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.requests.close();
    }
}

/// The exe that AI apps start, if it's in its place beside ours.
pub fn exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.with_file_name(EXE);
    exe.is_file().then_some(exe)
}

/// The setup that most AI apps take, in their settings file.
pub fn config(exe: &Path) -> String {
    let config = json!({ "mcpServers": { "yadda": { "command": exe } } });
    format!("{config:#}")
}

/// The command that adds it to Claude Code, for all the user's projects.
pub fn claude_code_command(exe: &Path) -> String {
    format!("claude mcp add --scope user yadda -- \"{}\"", exe.display())
}

/// A tool the AI uses, waiting for the UI thread.
struct Request {
    tool: String,
    args: Value,
    reply: mpsc::Sender<Outcome>,
}

/// Hands requests from the connections' threads to the UI thread.
#[derive(Default)]
struct Requests(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
    requests: VecDeque<Request>,
    waker: Option<Waker>,
    closed: bool,
}

impl Requests {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Blocks until the UI thread is done with it.
    fn ask(&self, tool: &str, args: Value) -> Outcome {
        let turned_off = || Err("The MCP server was just turned off in Yadda.".to_owned());
        let (reply, outcome) = mpsc::channel();
        let waker = {
            let mut waiting = self.lock();
            if waiting.closed {
                return turned_off();
            }
            waiting.requests.push_back(Request {
                tool: tool.to_owned(),
                args,
                reply,
            });
            waiting.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
        // Closing drops the request, and `reply` with it.
        outcome.recv().unwrap_or_else(|_| turned_off())
    }

    async fn next(&self) -> Request {
        poll_fn(|cx| {
            let mut waiting = self.lock();
            match waiting.requests.pop_front() {
                Some(request) => Poll::Ready(request),
                None => {
                    waiting.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }

    /// Turns down what's waiting and what comes after.
    fn close(&self) {
        let mut waiting = self.lock();
        waiting.closed = true;
        waiting.requests.clear();
    }
}

/// The reply to a JSON-RPC message, if it needs one. `call` runs a tool.
fn answer(message: &str, call: impl FnOnce(&str, Value) -> Outcome) -> Option<String> {
    let Ok(mut message) = serde_json::from_str::<Value>(message) else {
        return Some(error(Value::Null, PARSE_ERROR, "not valid JSON"));
    };
    let id = message.get("id").cloned();
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        let id = id.unwrap_or_default();
        return Some(error(id, INVALID_REQUEST, "not a request"));
    };
    // Without an id it's a notification. There are none we act on.
    let id = id?;
    let result = match method {
        "initialize" => {
            let asked = message["params"]["protocolVersion"].as_str();
            let version = PROTOCOLS.into_iter().find(|v| Some(*v) == asked);
            json!({
                "protocolVersion": version.unwrap_or(PROTOCOLS[0]),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "yadda", "title": "Yadda", "version": env!("CARGO_PKG_VERSION") },
                "instructions": tools::INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools::list() }),
        "tools/call" => {
            let args = message["params"]["arguments"].take();
            let tool = message["params"]["name"].as_str().unwrap_or_default();
            let outcome = call(tool, args);
            let failed = outcome.is_err();
            let text = outcome.unwrap_or_else(|e| e);
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => return Some(error(id, UNKNOWN_METHOD, "unknown method")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}

fn error(id: Value, code: i32, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(message: Value, outcome: Outcome) -> Value {
        let reply = answer(&message.to_string(), |_, _| outcome).unwrap();
        serde_json::from_str(&reply).unwrap()
    }

    fn unused() -> Outcome {
        Err("unused".into())
    }

    #[test]
    fn agrees_on_a_version() {
        for (asked, agreed) in [("2025-06-18", "2025-06-18"), ("1999-01-01", PROTOCOLS[0])] {
            let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": asked } });
            let reply = reply(message, unused());
            assert_eq!(reply["result"]["protocolVersion"], agreed);
            assert_eq!(reply["id"], 1);
        }
    }

    #[test]
    fn calls_tools() {
        let message = json!({ "id": "a", "method": "tools/call", "params": { "name": "x", "arguments": { "n": 1 } } });
        let text = answer(&message.to_string(), |tool, args| {
            assert_eq!((tool, &args["n"]), ("x", &json!(1)));
            Ok("done".into())
        });
        let done: Value = serde_json::from_str(&text.unwrap()).unwrap();
        assert_eq!(done["result"]["content"][0]["text"], "done");
        assert_eq!(done["result"]["isError"], false);
        assert_eq!(done["id"], "a");
        assert_eq!(reply(message, Err("no".into()))["result"]["isError"], true);
        // Nothing in it is needed for this to not panic.
        reply(json!({ "id": 1, "method": "tools/call" }), unused());
    }

    #[test]
    fn answers_what_it_should() {
        let call = |_: &str, _: Value| unused();
        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert_eq!(answer(note, call), None);
        let code = |message: &str| {
            let reply = answer(message, call).unwrap();
            serde_json::from_str::<Value>(&reply).unwrap()["error"]["code"].clone()
        };
        assert_eq!(code("{"), PARSE_ERROR);
        assert_eq!(code("[]"), INVALID_REQUEST);
        assert_eq!(code(r#"{"id":1,"method":"nope"}"#), UNKNOWN_METHOD);
    }

    #[test]
    fn closing_turns_requests_down() {
        let requests = Arc::new(Requests::default());
        let asking = std::thread::spawn({
            let requests = requests.clone();
            move || requests.ask("x", Value::Null)
        });
        while requests.lock().requests.is_empty() {
            std::thread::yield_now();
        }
        requests.close();
        assert!(asking.join().unwrap().is_err());
        assert!(requests.ask("x", Value::Null).is_err());
    }
}
