//! **What an operator asks of a host, on its own machine** (ADR-0454).
//!
//! Someone runs what a program serves: an item sells out, an order is ready. The
//! program says what they may do, in commands `invoked_by Operator`, and
//! `pleris-operate` asks for one at a socket of the host's. There is no route to
//! it, and no password: whoever may open the socket is the operator, and its
//! directory is closed to all but the host's own user and root ([`may_listen`]).
//!
//! An asking is one line of JSON, and so is what it is answered. They are taken
//! one at a time.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use pw_host::engine::{HostFn, Val};

use crate::{Server, identity, production};

/// Where a deployment says its socket is; it takes no asking where it says none.
pub(crate) const SETTING: &str = "PW_OPERATOR_SOCKET";

/// The platform's `context.user_named`, by its key.
pub(crate) const USER: &str = "pw:host/operator#user";

/// The most one asking may hold.
const ASKED_AT_MOST: u64 = 64 * 1024;

/// How long one who has opened the socket has to ask, and to be answered: the
/// next waits for them.
const ASKED_WITHIN: Duration = Duration::from_secs(5);

/// **The handle of the reader an operator's command names**: the engine serves
/// their rows for it to that command alone.
pub(crate) fn user_operation() -> HostFn {
    Arc::new(|args: &[Val]| match args {
        [Val::String(id)] if !id.is_empty() => Ok(vec![Val::String(id.clone())]),
        _ => Err("`context.user_named` is given a reader's id, and was not".to_string()),
    })
}

/// **Whether a socket at `at` is the operator's alone to open**: in a directory
/// of this user's own that no one else may enter. The socket's own mode is not
/// enough: it is there for a moment before any is set.
pub(crate) fn may_listen(at: &Path) -> Result<(), String> {
    let refused = |why: &str| Err(format!("{SETTING} is `{}`, {why}", at.display()));
    let Some(directory) = at.parent().filter(|_| at.is_absolute()) else {
        return refused("which is no absolute path");
    };
    let Ok(found) = std::fs::metadata(directory) else {
        return refused("whose directory is not there");
    };
    // SAFETY: it takes nothing, and cannot fail.
    let own = unsafe { libc::geteuid() };
    if !found.is_dir() || found.uid() != own || found.mode() & 0o077 != 0 {
        return refused("whose directory another user may enter: it is to be this one's, 0700");
    }
    match std::fs::symlink_metadata(at) {
        Ok(there) if !there.file_type().is_socket() => refused("where there is something else"),
        _ => Ok(()),
    }
}

/// The socket, listened at. One that a host before this left is taken away; one
/// that a host still answers at is not.
pub(crate) fn listen(at: &Path) -> Result<UnixListener, String> {
    may_listen(at)?;
    if UnixStream::connect(at).is_ok() {
        return Err(format!("another host answers at {SETTING}"));
    }
    let _ = std::fs::remove_file(at);
    let failed = |e| format!("{SETTING} cannot be listened at: {e}");
    let listener = UnixListener::bind(at).map_err(failed)?;
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o600)).map_err(failed)?;
    Ok(listener)
}

/// **What an asking came to.**
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Said {
    pub committed: bool,
    /// What the command answered, as a press is told it: `Ok`, or the error it
    /// declares.
    pub answer: Option<serde_json::Value>,
    /// Why there is no answer.
    pub why: Option<String>,
}

impl Said {
    fn no(why: impl Into<String>) -> Said {
        Said {
            committed: false,
            answer: None,
            why: Some(why.into()),
        }
    }

    fn line(&self) -> String {
        let said = serde_json::json!({
            "committed": self.committed,
            "answer": self.answer,
            "why": self.why,
        });
        format!("{said}\n")
    }
}

/// One line, read: the command, its arguments and the asking's name.
fn read(line: &str) -> Option<(String, Vec<serde_json::Value>, String)> {
    let asked: serde_json::Value = serde_json::from_str(line).ok()?;
    Some((
        asked["command"].as_str()?.to_string(),
        asked["arguments"].as_array()?.clone(),
        asked["name"].as_str()?.to_string(),
    ))
}

/// **Each asking at `listener`, one after another**, for as long as the host
/// runs.
pub(crate) fn answer_each(server: &Arc<Server>, listener: &UnixListener) {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => answer(server, stream),
            // As where the process has no file left: not asked again at once.
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn answer(server: &Arc<Server>, stream: UnixStream) {
    let _ = stream.set_read_timeout(Some(ASKED_WITHIN));
    let _ = stream.set_write_timeout(Some(ASKED_WITHIN));
    let mut line = String::new();
    let read_whole = BufReader::new((&stream).take(ASKED_AT_MOST)).read_line(&mut line);
    let said = match read(&line) {
        Some((command, arguments, name)) if read_whole.is_ok() => {
            // Counted among what the host is answering, which it finishes
            // before it ends (ADR-0446).
            match server.connections.enter() {
                Some(_entered) if !server.connections.is_stopping() => {
                    server.operate(&command, &arguments, &name)
                }
                _ => Said::no("the host takes nothing more just now: ask again"),
            }
        }
        _ => Said::no("this is no asking"),
    };
    let _ = (&stream).write_all(said.line().as_bytes());
}

impl Server {
    /// The commands of the program that an operator may ask for.
    fn operators_commands(&self) -> Vec<&str> {
        self.contracts
            .iter()
            .filter(|c| self.is_operators(&c.component_id))
            .map(|c| c.component_id.as_str())
            .collect()
    }

    /// Whether `component_id` is a command `invoked_by Operator`.
    pub(crate) fn is_operators(&self, component_id: &str) -> bool {
        self.contracts
            .iter()
            .find(|c| c.component_id == component_id)
            .and_then(|c| c.exports.first()?.component.as_ref())
            .is_some_and(|e| e.invoked_by.as_deref() == Some("Operator"))
    }

    /// **`command`, asked for by an operator under `name`**, run as any other: in
    /// one transaction, its events with its writes, and every open page told.
    /// Asked again under its name it is answered from its receipt where it
    /// committed, and runs again where it did not.
    pub(crate) fn operate(
        &self,
        command: &str,
        arguments: &[serde_json::Value],
        name: &str,
    ) -> Said {
        if !self.is_operators(command) {
            let each = match self.operators_commands() {
                none if none.is_empty() => "the program has none".to_string(),
                some => format!("it has {}", some.join(", ")),
            };
            return Said::no(format!(
                "`{command}` is no command of the operator's: {each}"
            ));
        }
        // What is wrong with the asking is told whoever asked, who wrote it.
        if let Err(why) = Self::command_interaction(command, "its name", Some(name)) {
            return Said::no(why);
        }
        if let Err(why) = self.command_arguments(command, arguments) {
            return Said::no(why);
        }
        let principals = self.identity.principals();
        let behalf = principals.on_an_operators_behalf();
        let (key, _, sent) = self.receipt_keys(behalf.session(), command, name, arguments);
        if let Ok(Some((first, _))) = self.recalled_interaction(&key)
            && first != sent
        {
            return Said::no(format!("`{name}` was first asked with other arguments"));
        }
        let answered =
            self.command_platform_answer(command, behalf.session(), arguments, Some(name));
        self.tell_waiting();
        let failed = format!("`{command}` did not commit");
        let said = match answered {
            Ok(answered) => Said {
                committed: answered.committed,
                answer: answered.result,
                why: answered.why.map(|why| match self.production {
                    true => format!("{failed}: the host's log says what is known of it"),
                    false => format!("{failed}: {why}"),
                }),
            },
            Err(why) => Said::no(self.told(failed, &why)),
        };
        production::say(&match said.committed {
            true => format!("the operator's `{command}` committed"),
            false => format!("the operator's `{command}` committed nothing"),
        });
        said
    }
}

impl identity::Principals {
    /// **The session an operator's command runs in**: no reader's, and never a
    /// browser's. One for them all, so what is asked twice under one name is one
    /// asking.
    fn on_an_operators_behalf(&self) -> identity::OnBehalf {
        self.on_behalf("operator", identity::OPERATING, "")
    }
}
