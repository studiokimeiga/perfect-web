//! **Asks a host for one of its program's operator's commands** (ADR-0454), on
//! the machine that the host runs on:
//!
//! ```sh
//! pleris-operate store.restock '"espresso"' 12
//! ```
//!
//! Each argument is JSON. It ends with 0 where the command committed, 1 where it
//! did not, 2 where it was not asked, and 3 where that is not known, as where no
//! answer came: it may have, and asked again under the same name it commits once.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;

const USAGE: &str = "usage: pleris-operate [--name NAME] COMMAND [ARGUMENT, in JSON]...";
/// Where `deploy/machine/pleris.service` has the host listen.
const SOCKET: &str = "/run/pleris/operator.sock";

/// The most that a host reads of one asking.
const ASKED_AT_MOST: usize = 64 * 1024;

/// What is asked: the command, its arguments, and the asking's name.
struct Asking {
    command: String,
    arguments: Vec<serde_json::Value>,
    name: String,
}

fn asking(mut said: impl Iterator<Item = String>) -> Result<Asking, String> {
    let usage = || USAGE.to_string();
    let mut first = said.next().ok_or_else(usage)?;
    let mut name = None;
    if first == "--name" {
        name = Some(said.next().ok_or_else(usage)?);
        first = said.next().ok_or_else(usage)?;
    }
    if first.starts_with('-') {
        return Err(usage());
    }
    let arguments = said
        .map(|argument| {
            serde_json::from_str(&argument)
                .map_err(|_| format!("`{argument}` is no JSON: a text is written '\"so\"'"))
        })
        .collect::<Result<_, _>>()?;
    let name = name.map_or_else(a_name, Ok)?;
    Ok(Asking {
        command: first,
        arguments,
        name,
    })
}

/// A name no other asking has.
fn a_name() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut random| random.read_exact(&mut bytes))
        .map_err(|e| format!("no name could be made: {e}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The asking, as it is sent.
fn line(asking: &Asking) -> Result<String, String> {
    let line = serde_json::json!({
        "command": asking.command,
        "arguments": asking.arguments,
        "name": asking.name,
    });
    let line = format!("{line}\n");
    match line.len() > ASKED_AT_MOST {
        true => Err(format!("an asking is {ASKED_AT_MOST} bytes at most")),
        false => Ok(line),
    }
}

/// What the host answers, where it does.
fn answered(mut host: UnixStream, line: &str) -> Option<serde_json::Value> {
    host.write_all(line.as_bytes()).ok()?;
    let mut said = String::new();
    BufReader::new(host).read_line(&mut said).ok()?;
    serde_json::from_str(&said).ok()
}

/// How it ends says whether it committed, though no one reads what it writes.
fn main() -> ExitCode {
    let asked = asking(std::env::args().skip(1)).and_then(|asking| Ok((line(&asking)?, asking)));
    let (line, asking) = match asked {
        Ok(asked) => asked,
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "pleris-operate: {why}");
            return ExitCode::from(2);
        }
    };
    let at = std::env::var("PW_OPERATOR_SOCKET").unwrap_or_else(|_| SOCKET.to_string());
    let host = match UnixStream::connect(&at) {
        Ok(host) => host,
        Err(e) => {
            let _ = writeln!(
                std::io::stderr(),
                "pleris-operate: no host answers at {at}: {e}"
            );
            return ExitCode::from(2);
        }
    };
    let said = answered(host, &line).unwrap_or_default();
    if let Some(why) = said["why"].as_str() {
        let _ = writeln!(std::io::stderr(), "pleris-operate: {why}");
    }
    if !said["answer"].is_null() {
        let _ = writeln!(std::io::stdout(), "{}", said["answer"]);
    }
    match said["committed"].as_bool() {
        Some(true) => ExitCode::SUCCESS,
        Some(false) => ExitCode::from(1),
        None => {
            let _ = writeln!(
                std::io::stderr(),
                "pleris-operate: it may have committed. Ask again with --name {}: it commits once",
                asking.name
            );
            ExitCode::from(3)
        }
    }
}
