//! **A production deployment** (ADR-0396): what `PW_DEPLOYMENT=production`
//! refuses at start, and what it serves.
//!
//! The development server serves every program with a test's controls beside
//! it, and keys its addresses with constants this repository publishes. A
//! production deployment of the same binary:
//! - is refused at start, before anything is opened and every reason said at
//!   once, where it would lose what its readers write, reach its database
//!   across a network in the clear, or serve a build made for development
//!   ([`refused`]);
//! - serves its program's routes and the platform's own, and nothing else
//!   ([`serves`]);
//! - keys its addresses with a key of its own ([`keyed_by`]);
//! - tells a reader what failed and not why (`Server::told`), and its log
//!   what failed and how its database did ([`log`]).
//!
//! TLS is its proxy's, on the same machine: this server listens on the
//! loopback alone.

use std::ffi::OsString;
use std::path::Path;
use std::sync::OnceLock;

use pw_host::ComponentContract;

use crate::Server;
use crate::identity::{Deployment, Identity, NO_SIGN_IN, SessionKeys, SessionLifetimes};

/// What a deployment's environment says by a name: none where it is unset or
/// empty.
pub(crate) type Said<'a> = &'a dyn Fn(&str) -> Option<String>;

/// This process's environment.
pub(crate) fn environment(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

// ---------------------------------------------------------------------------
// What it refuses at start
// ---------------------------------------------------------------------------

/// The setting that names the database of the tables a program declares: the
/// one a production deployment is given.
const TABLES: &str = "PW_TABLES_DATABASE_URL";

/// The settings that open an adapter written by hand for one program's data.
/// Neither adapter can tell a commit its database refused from one it did not
/// answer, so a host keeps what it cannot know with no end to it (ADR-0460):
/// they are for development, tests and measurements.
const BY_HAND: [&str; 2] = ["PW_FEED_DATABASE_URL", "PW_STORE_DATABASE_URL"];

/// What a command that schedules another imports (`pw-core`'s
/// `SCHEDULES_INTERFACE`).
const SCHEDULES: &str = "pw:host/schedules";

/// **What a build says its program needs**, read before anything is opened.
pub(crate) struct Program {
    contracts: Vec<ComponentContract>,
    uploads: Vec<crate::uploads::Declared>,
    is_packaged: bool,
}

impl Program {
    /// The program of the build in `build`, delivered from `dist`.
    pub(crate) fn of(dist: &Path, build: &Path) -> Result<Program, String> {
        let path = build.join("contracts.json");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Program {
            contracts: ComponentContract::from_json(&text)
                .map_err(|e| format!("contracts.json: {e}"))?,
            uploads: crate::uploads::declared_by(build)?,
            is_packaged: crate::delivery_says(dist, "versioned"),
        })
    }

    fn imports(&self, of: &str) -> bool {
        let imported = self.contracts.iter().flat_map(|c| &c.imports);
        imported.into_iter().any(|i| i.interface.starts_with(of))
    }

    /// The setting that names where it keeps what it was told, where it keeps
    /// something: the database of the layer [`Server::from_build_served`]
    /// gives it. A run it scheduled is kept there too.
    fn database(&self) -> Option<&'static str> {
        if crate::tables::imports_tables(&self.contracts) {
            Some(TABLES)
        } else if self.imports("feed:") {
            Some("PW_FEED_DATABASE_URL")
        } else if self.imports("kiokun:") {
            None
        } else if self.imports("store:") || self.imports(SCHEDULES) {
            Some("PW_STORE_DATABASE_URL")
        } else {
            None
        }
    }
}

/// **The settings among `stated` that are no text**, which every reader of one
/// takes for one that is not there: refused, so that none is passed over.
pub(crate) fn not_text(stated: impl Iterator<Item = (OsString, OsString)>) -> Vec<String> {
    let is_a_setting = |name: &str| name.starts_with("PW_") || name.starts_with("KIOKUN_");
    stated
        .filter(|(_, value)| value.to_str().is_none())
        .filter_map(|(name, _)| name.into_string().ok())
        .filter(|name| is_a_setting(name))
        .map(|name| format!("{name} is no text"))
        .collect()
}

/// **What a production deployment of the build in `build` is refused for**,
/// all of it, before anything is opened: a deployment that may not start has
/// changed nothing.
pub(crate) fn refused(
    deployment: &Deployment,
    (dist, build): (&Path, &Path),
    said: Said<'_>,
) -> Vec<String> {
    let mut refused = refused_at(deployment, said);
    refused.extend(unread(deployment, said));
    match Program::of(dist, build) {
        Ok(program) => refused.extend(refused_of(&program, said)),
        Err(why) => refused.push(why),
    }
    refused
}

/// The settings a server reads as it starts that it would refuse.
fn unread(deployment: &Deployment, said: Said<'_>) -> Vec<String> {
    let says = |name: &str| said(name);
    let (choice, payments) = (says("PW_IDENTITY"), says("PW_PAYMENTS"));
    let (idle, lifetime) = (says("PW_SESSION_IDLE"), says("PW_SESSION_LIFETIME"));
    let (seats, wait) = (says("PW_RENDER_SEATS"), says("PW_RENDER_SEAT_WAIT"));
    let (feed, tables) = (says("PW_FEED_SCHEMA"), says("PW_TABLES_SCHEMA"));
    [
        Identity::default()
            .choose(deployment, choice.as_deref(), said)
            .err(),
        SessionLifetimes::stated(idle.as_deref(), lifetime.as_deref()).err(),
        crate::payments::configure(false, &deployment.origin, 0, payments.as_deref(), None).err(),
        crate::feed_pg::RenderSeats::stated(seats.as_deref(), wait.as_deref()).err(),
        crate::hosts::test_schema(feed.as_deref(), deployment).err(),
        crate::tables_pg::test_schema(tables.as_deref(), deployment).err(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// What it is refused for as it is stated: an origin that is not `https`,
/// sessions nothing signs, a measurement's setting, a database for an adapter
/// written by hand, or one on another machine.
fn refused_at(deployment: &Deployment, said: Said<'_>) -> Vec<String> {
    let mut refused = Vec::new();
    if !deployment.origin.starts_with("https://") {
        refused.push(format!(
            "it is not at `{}`: PW_ORIGIN is its public origin, https://…, whose TLS its proxy ends",
            deployment.origin
        ));
    } else if let Err(why) = deployment.cookies() {
        refused.push(why);
    }
    if said("PW_FEED_TRANSACTIONS").is_some() {
        refused.push(
            "PW_FEED_TRANSACTIONS leaves a command's isolation to the database: a measurement's \
             setting"
                .to_string(),
        );
    }
    // No database's address is ever said: it may hold a password.
    let by_hand = BY_HAND.iter().filter(|name| said(name).is_some());
    refused.extend(by_hand.map(|name| {
        format!(
            "{name} is for development and tests: use {TABLES}, for tables the program declares"
        )
    }));
    if said(TABLES).is_some_and(|url| !is_on_this_machine(&url)) {
        refused.push(format!(
            "{TABLES} is no database on this machine (its socket, or its loopback): this server \
             speaks to one without TLS"
        ));
    }
    refused
}

/// Whether every host a PostgreSQL address names is this machine: a Unix
/// socket, `localhost` or a loopback address. One that names none is not.
fn is_on_this_machine(url: &str) -> bool {
    use postgres::config::Host;
    let Ok(config) = url.parse::<postgres::Config>() else {
        return false;
    };
    let is_here = |host: &Host| match host {
        Host::Tcp(name) => {
            name == "localhost"
                || name
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        }
        #[cfg(unix)]
        Host::Unix(_) => true,
    };
    let (names, addresses) = (config.get_hosts(), config.get_hostaddrs());
    (!names.is_empty() || !addresses.is_empty())
        && names.iter().all(is_here)
        && addresses.iter().all(|address| address.is_loopback())
}

/// Why a program that keeps something is refused without its place.
const LOST: &str = "what the program keeps would be lost with this process, or with its build";

/// What it is refused for as `program` needs it: a build made for
/// development, data kept where it would be lost, or data that is a sample.
fn refused_of(program: &Program, said: Said<'_>) -> Vec<String> {
    let is_kiokun = program.imports("kiokun:");
    let database = match program.database() {
        Some(name) if BY_HAND.contains(&name) => Some(format!(
            "what it keeps would be where {name} says, which is for development and tests: a \
             program for production declares tables, and {TABLES} names their database"
        )),
        Some(name) if said(name).is_none() => Some(format!("{name} is not said: {LOST}")),
        _ => None,
    };
    let mut refused: Vec<String> = database.into_iter().collect();
    // Each a directory that is there: one made where a disk was not mounted
    // would be lost with it.
    let places = [
        (!program.uploads.is_empty(), "PW_BLOB_DIR", LOST),
        (
            is_kiokun,
            "KIOKUN_DATA",
            "the repository's sample would be served",
        ),
        (
            is_kiokun,
            "KIOKUN_APP",
            "its labels would be the codes they stand for",
        ),
        (
            is_kiokun,
            "KIOKUN_CACHE",
            "its search index would be kept in the checkout this was built in",
        ),
    ];
    for (_, name, why) in places.into_iter().filter(|(needed, ..)| *needed) {
        match said(name) {
            None => refused.push(format!("{name} is not said: {why}")),
            Some(at) if !Path::new(&at).is_dir() => {
                refused.push(format!("{name} is `{at}`, where there is no directory"));
            }
            Some(_) => {}
        }
    }
    refused.extend(crate::uploads::lowered_as_said(program.uploads.clone(), said).err());
    if !program.uploads.is_empty() && said("PW_IDENTITY").as_deref() == Some(NO_SIGN_IN) {
        refused.push(
            "it takes uploads, which only a reader who is signed in may send, and PW_IDENTITY is \
             `none`"
                .to_string(),
        );
    }
    if is_kiokun && program.database().is_none() && program.imports(SCHEDULES) {
        refused.push("it schedules runs, and the dictionary's data keeps none".to_string());
    }
    if !program.is_packaged {
        refused.push(
            "its build is a development one: a production one is packaged by \
             `node optimize-assets.mjs`, which names its files by what they hold"
                .to_string(),
        );
    }
    refused
}

/// **Its reasons said, and the process ended**, where there are any.
pub(crate) fn refuse(reasons: &[String]) {
    if reasons.is_empty() {
        return;
    }
    for reason in reasons {
        eprintln!("pw dev server: a production deployment is refused: {reason}");
    }
    std::process::exit(1);
}

// ---------------------------------------------------------------------------
// What it serves
// ---------------------------------------------------------------------------

/// Where it says that it serves.
pub(crate) const HEALTH: &str = "/_pw/health";

/// Where a payment provider tells it what was paid.
pub(crate) const WEBHOOK: &str = "/payments/webhook";

/// **The platform's own routes**, each as it is asked for: its health, what a
/// page's runtime asks for, and the relying party's, which say so where there
/// is no sign-in.
pub(crate) const PLATFORM: [(&str, &str); 8] = [
    ("GET", HEALTH),
    ("GET", "/pw-handlers"),
    ("GET", "/pw-read"),
    ("GET", "/stream"),
    ("GET", "/sign-in"),
    ("GET", crate::identity::CALLBACK),
    ("GET", "/sign-up"),
    ("POST", "/sign-out"),
];

/// The build's compiled modules, each under its own path, which answers only
/// for one the build names.
pub(crate) const MODULES: [&str; 4] = ["/bundle/", "/computed/", "/handler/", "/speculation/"];

/// **The routes that are the host's, whoever asks**: each alone, or, where it
/// ends with `/`, every path under it. `pw check` refuses a page declared at
/// one (PW7001), by its own list, which this is; and one at `/{slug}`, which
/// it does not refuse, is not at any of these.
pub(crate) const RESERVED: [&str; 22] = [
    "/_pw/",
    "/bench/",
    "/bundle/",
    "/command/",
    "/computed/",
    "/dev-idp/",
    "/handler/",
    "/metrics",
    WEBHOOK,
    "/pw-handlers",
    "/pw-read",
    "/pw-render.wasm",
    "/pw-resume.wasm",
    "/pw-runtime-device.mjs",
    "/pw-runtime.mjs",
    "/sign-in",
    crate::identity::CALLBACK,
    "/sign-out",
    "/sign-up",
    "/speculation/",
    "/StorePage.html",
    "/stream",
];

/// Whether `path` is the host's ([`RESERVED`]).
pub(crate) fn is_the_hosts(path: &str) -> bool {
    let has = |r: &&str| path == *r || (r.ends_with('/') && path.starts_with(*r));
    RESERVED.iter().any(has)
}

/// **Whether a production deployment serves `method` at `route`**: the
/// program's pages, commands and uploads, its build's files, and the
/// platform's own ([`PLATFORM`]). Whatever else a development server answers,
/// a test's controls among them, it does not have.
pub(crate) fn serves(server: &Server, method: &str, route: &str) -> bool {
    let is_the_programs = match method {
        "GET" => {
            MODULES.iter().any(|under| route.starts_with(under))
                || server.delivery.sent.contains(route)
                || server.page_route_at(route).is_some()
        }
        "POST" => {
            route.strip_prefix("/command/").is_some_and(|id| {
                server.components.contains_key(id)
                    && server.is_command(id)
                    && !server.invoked_by_platform(id)
            }) || (route == WEBHOOK && server.payments.get().is_some())
        }
        _ => false,
    };
    is_the_programs || PLATFORM.contains(&(method, route)) || server.uploads.claims(method, route)
}

// ---------------------------------------------------------------------------
// What it says of a failure
// ---------------------------------------------------------------------------

/// **That `what` failed for `why`, on one line of the log.** The words of
/// `why` are not written there: they may hold what a reader wrote, or what a
/// database keeps (the rule of 2026-10-27, for traces). Where its database
/// failed, the line says how, in words of this server's own.
pub(crate) fn log(what: &str, why: &str) {
    match the_databases(why) {
        Some(how) => say(&format!("{what}: {how}")),
        None => say(what),
    }
}

/// **One line of the log**, which is all a server writes once it serves: of
/// words of its own, and names its program declares. Written in one step, and
/// a line that nothing takes, as on a disk that is full, ends nothing.
pub(crate) fn say(line: &str) {
    // Nor may a name end the line: what followed would be a line of its own.
    let line = line.replace(char::is_control, " ");
    #[cfg(test)]
    logged().push(line.clone());
    let line = format!("pw dev server: {line}\n");
    // A test's is with what else the test says, which only the macro is.
    #[cfg(test)]
    eprint!("{line}");
    #[cfg(not(test))]
    let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
}

/// How the database failed, where `why` is a failure of it: by the class of
/// its SQLSTATE, or that it did not answer. A reader may write what one looks
/// like, so it is one only where a database has failed so
/// ([`pw_table_postgres::failed_lately`]).
fn the_databases(why: &str) -> Option<&'static str> {
    let code = why.split("PostgreSQL").skip(1).find_map(|said| {
        let code = said.split(':').next()?.trim_start();
        pw_table_postgres::failed_lately(code).then_some(code)
    })?;
    Some(match code.get(..2) {
        None => "the database was not reached, or not understood",
        Some("08") => "the database's connection was lost",
        Some("22" | "23") => "the database refused a value",
        Some("28" | "3D" | "3F" | "42") => {
            "the database does not have what was asked for, or keeps it from this server"
        }
        Some("40" | "55") => "another transaction was in its way",
        Some("53") => "the database has no room: no connection, memory or disk left",
        Some("57") => "the database was stopped, or stopped it",
        Some(_) => "the database refused it",
    })
}

/// **A request, said in the log once it has been answered** (ADR-0446), on
/// whichever way out: its method, its route as the program declares it, the
/// status its answer began with, and how long it took.
pub(crate) struct Answering {
    /// Its method and route.
    asked: String,
    /// One that comes with every page, or is held as long as one is open:
    /// said only where it fails.
    is_quiet: bool,
    began: std::time::Instant,
    keeping: std::sync::Arc<crate::Keeping>,
}

/// The request that `asked` for a method at a route, or one that could not be
/// read, being answered on `conn`; none for a development server.
pub(crate) fn answering(
    server: &Server,
    conn: &crate::Conn,
    asked: Option<(&str, &str)>,
) -> Option<Answering> {
    let (asked, is_quiet) = match asked {
        _ if !server.production => return None,
        None => ("a request it could not read".to_string(), false),
        Some((method, route)) => {
            let (route, is_quiet) = declared(server, method, route);
            // A method is the client's word, and may be any.
            let known = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];
            let method = known.into_iter().find(|known| *known == method);
            (
                format!("{} {route}", method.unwrap_or("another method,")),
                is_quiet,
            )
        }
    };
    Some(Answering {
        asked,
        is_quiet,
        began: std::time::Instant::now(),
        keeping: conn.keeping.clone(),
    })
}

/// **`route` as it is declared**, never as it was asked for, which says who
/// someone is or what they looked for; and whether it is a quiet one.
fn declared<'a>(server: &'a Server, method: &str, route: &'a str) -> (&'a str, bool) {
    let get = if method == "HEAD" { "GET" } else { method };
    if let Some((_, own)) = PLATFORM.iter().find(|asked| **asked == (get, route)) {
        return (own, [HEALTH, "/stream"].contains(own));
    }
    if let Some(under) = MODULES.iter().find(|under| route.starts_with(**under)) {
        return (under, true);
    }
    if server.delivery.sent.contains(route) {
        return ("a file of the build", true);
    }
    if serves(server, get, route) {
        // A command's name, and the webhook's route, are in the build.
        let page = server.page_route_at(route).filter(|_| get == "GET");
        let upload = server.uploads.declared_at(get, route);
        return (page.or(upload).unwrap_or(route), false);
    }
    ("a route it does not have", false)
}

impl Drop for Answering {
    fn drop(&mut self) {
        let status = self
            .keeping
            .status
            .load(std::sync::atomic::Ordering::SeqCst);
        if self.is_quiet && status < 400 {
            return;
        }
        let took = self.began.elapsed().as_millis();
        say(&match status {
            0 => format!("{}: not answered, {took} ms", self.asked),
            _ => format!("{}: {status}, {took} ms", self.asked),
        });
    }
}

/// **A panic says where it was, and not what it said**, from now on: its words
/// may be a reader's. It loses the request it was in, and no other.
pub(crate) fn hide_panics() {
    std::panic::set_hook(Box::new(|panic| {
        let at = panic.location().map(ToString::to_string);
        say(&format!("a thread panicked at {}", at.unwrap_or_default()));
    }));
}

/// What a test's servers logged, all of them.
#[cfg(test)]
static LOGGED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The lines logged so far, by any test: one that failed as it read them has
/// not made another's unreadable.
#[cfg(test)]
pub(crate) fn logged() -> std::sync::MutexGuard<'static, Vec<String>> {
    LOGGED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

// ---------------------------------------------------------------------------
// What it keys its addresses with
// ---------------------------------------------------------------------------

/// The key a development server names its documents' instances with, which
/// this repository publishes.
const DEVELOPMENT_INSTANCES: &str = "own-renderer-spike-key";

/// A deployment's own: for its resource entries' addresses, and for its
/// documents' instances.
struct Keys {
    entries: String,
    instances: String,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

/// **This process names its entries and instances with keys made from the one
/// `keys` signs with**, from now on: before anything is named.
pub(crate) fn keyed_by(keys: &SessionKeys) {
    let _ = KEYS.set(Keys {
        entries: keys.made_for("entries"),
        instances: keys.made_for("instances"),
    });
}

/// The key resource entries are named with: the deployment's, or a
/// development server's.
pub(crate) struct EntriesKey;

impl pw_resource::IdentityKeyProvider for EntriesKey {
    fn identity_key(&self) -> pw_resource::DeploymentIdentityKey {
        match KEYS.get() {
            Some(keys) => pw_resource::ExplicitIdentityKey(keys.entries.clone()).identity_key(),
            None => pw_resource::DevelopmentIdentityKey.identity_key(),
        }
    }
}

/// The key a document's instances are named with: the deployment's, or a
/// development server's.
pub(crate) fn instances_key() -> &'static str {
    KEYS.get()
        .map_or(DEVELOPMENT_INSTANCES, |keys| keys.instances.as_str())
}
