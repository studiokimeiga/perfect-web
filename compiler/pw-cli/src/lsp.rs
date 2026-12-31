//! **`pw lsp`: what `pw check` says, in an editor** (ADR-0459). The Language
//! Server Protocol over standard input and output, and nothing else: no
//! network, nothing kept on disk, and no text of a program in what it logs.
//!
//! One thread reads messages. The other, `pw`'s own, holds the programs and
//! checks them, a while after the last change to any.

mod format;
mod names;
mod programs;
mod symbols;
mod text;
mod wire;

use std::io::Write;
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// How long nothing must have changed before a check: about the time between
/// two keys, so that a word is checked when it is written and not at each
/// letter.
const QUIET: Duration = Duration::from_millis(150);

pub fn serve() -> ExitCode {
    // Where a check stopped, and not what it said, which may quote a program.
    std::panic::set_hook(Box::new(|info| {
        eprintln!(
            "pw lsp: internal compiler error at {}",
            info.location().map(|at| at.to_string()).unwrap_or_default()
        );
    }));
    let (send, messages) = channel();
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        loop {
            match wire::read(&mut input) {
                Ok(Some(message)) => {
                    if send.send(message).is_err() {
                        return;
                    }
                }
                Ok(None) => return,
                Err(e) => {
                    eprintln!("pw lsp: the connection ended: {e}");
                    return;
                }
            }
        }
    });
    Server::new(std::io::stdout()).run(&messages)
}

/// How the server ends, where it does.
type End = Option<ExitCode>;

struct Server<W> {
    output: W,
    programs: programs::Programs,
    /// When to check, where something has changed since the last.
    due: Option<Instant>,
    checking: bool,
    /// What was asked of a program that is not checked yet: the request's id,
    /// its method and its parameters.
    waiting: Vec<(Value, String, Value)>,
    initialized: bool,
    shut_down: bool,
}

impl<W: Write> Server<W> {
    fn new(output: W) -> Server<W> {
        Server {
            output,
            programs: programs::Programs::default(),
            due: None,
            checking: false,
            waiting: Vec::new(),
            initialized: false,
            shut_down: false,
        }
    }

    fn run(&mut self, messages: &Receiver<Vec<u8>>) -> ExitCode {
        loop {
            let next = match self.due {
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(due) => messages.recv_timeout(due.saturating_duration_since(Instant::now())),
            };
            let end = match next {
                Ok(message) => self.take(&message),
                Err(RecvTimeoutError::Timeout) => self.settle(messages),
                // An editor that is gone without a word.
                Err(RecvTimeoutError::Disconnected) => Some(ExitCode::FAILURE),
            };
            if let Some(code) = end {
                return code;
            }
        }
    }

    /// Check what has changed, say what is news, and answer what was asked
    /// meanwhile.
    fn settle(&mut self, messages: &Receiver<Vec<u8>>) -> End {
        self.checking = true;
        let end = self.check(messages);
        self.checking = false;
        if end.is_some() || self.due.is_some() {
            return end;
        }
        for (id, method, params) in std::mem::take(&mut self.waiting) {
            let end = self.answer(&id, &method, &params);
            if end.is_some() {
                return end;
            }
        }
        None
    }

    /// Check what has changed, and say what is news. What came during a check
    /// is read before anything is said, and where that changed a file, nothing
    /// is: it would be of a text the editor no longer shows.
    fn check(&mut self, messages: &Receiver<Vec<u8>>) -> End {
        self.due = None;
        while self.programs.check_one() {
            while let Ok(message) = messages.try_recv() {
                let end = self.take(&message);
                if end.is_some() {
                    return end;
                }
            }
            if self.due.is_some() || self.shut_down {
                return None;
            }
        }
        for told in self.programs.news() {
            let end = self.send(&json!({
                "jsonrpc": "2.0",
                "method": "textDocument/publishDiagnostics",
                "params": told,
            }));
            if end.is_some() {
                return end;
            }
        }
        None
    }

    fn send(&mut self, message: &Value) -> End {
        // An editor that no longer reads is gone.
        let sent = wire::write(&mut self.output, message);
        sent.is_err().then_some(ExitCode::FAILURE)
    }

    fn refuse(&mut self, id: &Value, code: i64, why: &str) -> End {
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": why },
        }))
    }

    fn take(&mut self, message: &[u8]) -> End {
        let Ok(message) = serde_json::from_slice::<Value>(message) else {
            return self.refuse(&Value::Null, -32700, "this is not JSON");
        };
        let Some(method) = message["method"].as_str() else {
            // An answer, to what was never asked, is passed by.
            if message.get("result").or(message.get("error")).is_some() {
                return None;
            }
            return self.refuse(&message["id"], -32600, "a message names its method");
        };
        match message.get("id") {
            Some(id) => self.answer(id, method, &message["params"]),
            None => self.hear(method, &message["params"]),
        }
    }

    fn answer(&mut self, id: &Value, method: &str, params: &Value) -> End {
        let result = match method {
            _ if self.shut_down => return self.refuse(id, -32600, "the server is shut down"),
            "initialize" if self.initialized => {
                return self.refuse(id, -32600, "the server is initialized already");
            }
            "initialize" => {
                self.initialized = true;
                let hover = &params["capabilities"]["textDocument"]["hover"];
                let formats = hover["contentFormat"].as_array();
                self.programs.markdown =
                    formats.is_some_and(|all| all.iter().any(|format| *format == "markdown"));
                json!({
                    "capabilities": {
                        "positionEncoding": "utf-16",
                        "textDocumentSync": {
                            "openClose": true,
                            // Each change is the whole text.
                            "change": 1,
                            "save": { "includeText": false },
                        },
                        "hoverProvider": true,
                        "definitionProvider": true,
                        "documentSymbolProvider": true,
                        "documentFormattingProvider": true,
                        "codeActionProvider": { "codeActionKinds": ["quickfix"] },
                    },
                    "serverInfo": { "name": "pw", "version": env!("CARGO_PKG_VERSION") },
                })
            }
            _ if !self.initialized => {
                return self.refuse(id, -32002, "the server is not initialized");
            }
            "shutdown" => {
                // What is not checked yet is told to nobody.
                self.shut_down = true;
                self.due = None;
                for (id, ..) in std::mem::take(&mut self.waiting) {
                    let end = self.refuse(&id, -32803, "the server is shut down");
                    if end.is_some() {
                        return end;
                    }
                }
                Value::Null
            }
            // An answer would be of the text before.
            _ if (self.due.is_some() || self.checking) && programs::is_of_a_program(method) => {
                let asked = (id.clone(), method.to_string(), params.clone());
                self.waiting.push(asked);
                return None;
            }
            _ => match programs::guarded(|| self.programs.answer(method, params)) {
                Ok(Some(Ok(result))) => result,
                Ok(None) => return self.refuse(id, -32601, "this server does not do that"),
                Ok(Some(Err(why))) | Err(why) => return self.refuse(id, -32803, &why),
            },
        };
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    fn hear(&mut self, method: &str, params: &Value) -> End {
        if method == "exit" {
            return Some(match self.shut_down {
                true => ExitCode::SUCCESS,
                false => ExitCode::FAILURE,
            });
        }
        if !self.initialized || self.shut_down {
            return None;
        }
        if method == "$/cancelRequest" {
            let asked = self
                .waiting
                .iter()
                .position(|(id, ..)| *id == params["id"])?;
            let (id, ..) = self.waiting.remove(asked);
            return self.refuse(&id, -32800, "it was cancelled");
        }
        let document = &params["textDocument"];
        let version = document["version"].as_i64();
        let uri = document["uri"].as_str().unwrap_or_default();
        match method {
            "textDocument/didOpen" => {
                let text = document["text"].as_str().unwrap_or_default();
                self.programs
                    .open(uri.to_string(), version, text.to_string());
            }
            "textDocument/didChange" => {
                let changes = params["contentChanges"].as_array();
                let last = changes.and_then(|changes| changes.last());
                let text = last.and_then(|change| change["text"].as_str())?;
                // What was asked of a place was of the text before.
                let (of_it, rest) = std::mem::take(&mut self.waiting)
                    .into_iter()
                    .partition(|(_, _, asked)| asked["textDocument"]["uri"] == uri);
                self.waiting = rest;
                let of_it: Vec<(Value, String, Value)> = of_it;
                for (id, ..) in of_it {
                    let end = self.refuse(&id, -32801, "the text was changed");
                    if end.is_some() {
                        return end;
                    }
                }
                self.programs.change(uri, version, text.to_string());
            }
            "textDocument/didClose" => self.programs.close(uri),
            // The disk may hold another text of a file that is not open.
            "textDocument/didSave" | "workspace/didChangeWatchedFiles" => {}
            _ => return None,
        }
        self.due = Some(Instant::now() + QUIET);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A notification of the one file, as an editor frames it no more.
    fn said(method: &str, version: i64, text: &str) -> Vec<u8> {
        json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": {
                "textDocument": { "uri": "untitled:1", "version": version, "text": text },
                "contentChanges": [{ "text": text }],
            },
        })
        .to_string()
        .into_bytes()
    }

    /// Each version told, with how many findings.
    fn told(output: &[u8]) -> Vec<(i64, usize)> {
        let mut input = output;
        std::iter::from_fn(|| wire::read(&mut input).ok().flatten())
            .filter_map(|message| serde_json::from_slice::<Value>(&message).ok())
            .map(|message| {
                let params = &message["params"];
                (
                    params["version"].as_i64().unwrap_or(-1),
                    params["diagnostics"].as_array().map_or(0, Vec::len),
                )
            })
            .collect()
    }

    #[test]
    fn what_a_check_found_in_a_text_that_is_gone_is_not_told() {
        let right = "module app\n\nfn one() -> Int !{} {\n    1\n}\n";
        let wrong = right.replace("    1", "    \"1\"");
        let mut server = Server::new(Vec::new());
        server.initialized = true;
        let (send, messages) = channel();
        server.take(&said("textDocument/didOpen", 1, &wrong));
        // It comes while the first is checked.
        assert!(send.send(said("textDocument/didChange", 2, right)).is_ok());
        server.settle(&messages);
        assert_eq!(told(&server.output), []);
        assert!(server.due.is_some(), "it is to be checked again");
        server.settle(&messages);
        assert_eq!(told(&server.output), [(2, 0)]);
        // And one that nothing came during is told.
        server.take(&said("textDocument/didChange", 3, &wrong));
        server.settle(&messages);
        assert_eq!(told(&server.output), [(2, 0), (3, 1)]);
    }

    #[test]
    fn nothing_is_told_after_it_is_shut_down() {
        let shutdown = br#"{ "id": 1, "method": "shutdown" }"#;
        let wrong = "module app\n\nfn one() -> Int !{} {\n    \"1\"\n}\n";
        let mut server = Server::new(Vec::new());
        server.initialized = true;
        server.take(&said("textDocument/didOpen", 1, wrong));
        server.take(shutdown);
        assert!(server.due.is_none(), "there is nothing to check");
        // Nor what is being checked when it comes.
        let mut server = Server::new(Vec::new());
        server.initialized = true;
        let (send, messages) = channel();
        server.take(&said("textDocument/didOpen", 1, wrong));
        assert!(send.send(shutdown.to_vec()).is_ok());
        server.settle(&messages);
        // The one answer, which is of no version.
        assert_eq!(told(&server.output), [(-1, 0)]);
    }
}
