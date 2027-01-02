//! **The connections a host has open** (ADR-0446): how many it takes, and how
//! they end when it is told to stop.
//!
//! Each connection holds a thread, and most of them a page's subscription,
//! held until there is something to tell it. So:
//! - a deployment says how many it takes ([`AT_MOST`]), and one past them is
//!   answered 503 by the thread that accepts, which starts none for it
//!   ([`turn_away`]);
//! - subscriptions take three quarters of them at most ([`Connections::hold`]),
//!   those kept for a next request an eighth ([`Connections::may_keep`]), and
//!   commands an eighth (`order::Order::under_way`, ADR-0460), so that readers who only have a page open never keep another's press out;
//! - told to stop, a host takes no more, lets go of those that wait for
//!   something, and finishes those that are being answered
//!   ([`Connections::stop`], [`Connections::closed_within`]).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// How many connections a host takes at once where its deployment does not
/// say (`PW_CONNECTIONS`).
pub(crate) const AT_MOST: usize = 2048;

/// **How long one write to a connection may wait for its reader.** A write
/// ends as soon as the reader takes some of it, so a slow one is not cut off;
/// one who takes nothing holds a thread no longer than this.
pub(crate) const WRITE_AT_MOST: Duration = Duration::from_secs(30);

/// How long a host told to stop goes on answering what it was asked. A press
/// is one transaction: one cut off here has not happened, or has whole. Less
/// than the ten seconds or more a service manager waits before it ends a
/// process itself.
pub(crate) const STOP_WITHIN: Duration = Duration::from_secs(8);

/// The connections open, and whether their host is stopping.
pub(crate) struct Connections {
    at_most: usize,
    count: Mutex<Count>,
    closed: Condvar,
    stopping: AtomicBool,
}

/// What is counted of them.
#[derive(Default)]
struct Count {
    open: usize,
    /// Those a subscription holds.
    held: usize,
    /// Those turned away, and when that was last said.
    turned_away: usize,
    said: Option<Instant>,
}

impl Connections {
    pub(crate) fn new(at_most: usize) -> Connections {
        Connections {
            at_most,
            count: Mutex::default(),
            closed: Condvar::new(),
            stopping: AtomicBool::new(false),
        }
    }

    fn count(&self) -> std::sync::MutexGuard<'_, Count> {
        self.count.lock().expect("open connections")
    }

    /// **One more open, until what is answered here is dropped**; none where
    /// as many are open as the host takes. Asked and counted at once, so the
    /// last place is given once.
    pub(crate) fn enter(self: &Arc<Self>) -> Option<Entered> {
        let mut count = self.count();
        if count.open >= self.at_most {
            count.turned_away += 1;
            return None;
        }
        count.open += 1;
        Some(Entered(self.clone()))
    }

    /// **One more open, however many there are**: an asking of the operator's
    /// (ADR-0454), one at a time, who may be asking because the host is full.
    pub(crate) fn enter_beside(self: &Arc<Self>) -> Entered {
        self.count().open += 1;
        Entered(self.clone())
    }

    /// How many it takes.
    pub(crate) fn at_most(&self) -> usize {
        self.at_most
    }

    /// How many are open.
    pub(crate) fn open(&self) -> usize {
        self.count().open
    }

    /// **Whether one more may be kept for its next request**: `at_most` of
    /// them, and no more than an eighth of what the host takes, so that with
    /// the subscriptions, those who ask nothing never have every place.
    pub(crate) fn may_keep(&self, at_most: usize) -> bool {
        self.open() <= at_most.min(self.at_most / 8)
    }

    /// **One of them held for a page's subscription, until what is answered
    /// here is dropped**; none where three quarters of what the host takes are:
    /// the rest is for everything else.
    pub(crate) fn hold(&self) -> Option<Held<'_>> {
        let mut count = self.count();
        if count.held >= self.at_most - self.at_most / 4 {
            return None;
        }
        count.held += 1;
        Some(Held(self))
    }

    /// How many were turned away since this last answered, where it is time to
    /// say so: at once, and then each minute.
    pub(crate) fn turned_away(&self) -> Option<usize> {
        let mut count = self.count();
        let lately = |said: Instant| said.elapsed() < Duration::from_secs(60);
        if count.turned_away == 0 || count.said.is_some_and(lately) {
            return None;
        }
        count.said = Some(Instant::now());
        Some(std::mem::take(&mut count.turned_away))
    }

    /// The host is stopping: whatever waits for something ends.
    pub(crate) fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }

    pub(crate) fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    /// **How many are still open once all are closed, or `within` has
    /// passed.**
    pub(crate) fn closed_within(&self, within: Duration) -> usize {
        let (count, _) = self
            .closed
            .wait_timeout_while(self.count(), within, |count| count.open > 0)
            .expect("open connections");
        count.open
    }
}

/// One connection open, while this lives.
pub(crate) struct Entered(Arc<Connections>);

impl Drop for Entered {
    fn drop(&mut self) {
        self.0.count().open -= 1;
        self.0.closed.notify_all();
    }
}

/// One of them held for a subscription, while this lives.
pub(crate) struct Held<'a>(&'a Connections);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0.count().held -= 1;
    }
}

/// What one past the most a host takes is answered.
const BUSY: &str = "HTTP/1.1 503 Service Unavailable\r\ncontent-type: text/plain\r\n\
    content-length: 4\r\nretry-after: 1\r\ncache-control: no-store\r\n\
    x-content-type-options: nosniff\r\nconnection: close\r\n\r\nbusy";

/// **One past the most a host takes, answered by the thread that accepts**,
/// which waits for nothing: what has come of its request is read, so that
/// closing it does not take the answer back (a reset does), and the answer is
/// what a new socket always has room for.
pub(crate) fn turn_away(mut stream: TcpStream) {
    if stream.set_nonblocking(true).is_err() {
        return;
    }
    let _ = stream.read(&mut [0; 4096]);
    let _ = stream.write_all(BUSY.as_bytes());
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

/// **How many connections a deployment takes**, as `PW_CONNECTIONS` says.
pub(crate) fn at_most(said: Option<String>) -> Result<usize, String> {
    let Some(said) = said else {
        return Ok(AT_MOST);
    };
    said.parse()
        .ok()
        .filter(|most| (4..=65_536).contains(most))
        .ok_or_else(|| {
            format!("PW_CONNECTIONS is how many connections it takes at once, 4 to 65536: `{said}`")
        })
}

/// **The files `at_most` connections need**: three each (its socket, its
/// reader's and its request's), and 256 for the databases, the build, what its
/// data keeps, and the one more that a read of a page's key has for a moment.
fn files_for(at_most: usize) -> u64 {
    at_most as u64 * 3 + 256
}

/// **This process allowed the files `at_most` connections need**, which is
/// more than a process is usually given; refused where its service manager
/// allows it fewer, since `accept` would then fail before the host is full.
#[cfg(unix)]
pub(crate) fn allow_files_for(at_most: usize) -> Result<(), String> {
    let needed = files_for(at_most);
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: both calls are given a pointer to a whole `rlimit` that lives
    // across them.
    let allowed = unsafe {
        libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) == 0
            && (limit.rlim_cur >= needed || {
                limit.rlim_cur = needed;
                limit.rlim_max >= needed && libc::setrlimit(libc::RLIMIT_NOFILE, &limit) == 0
            })
    };
    if allowed {
        return Ok(());
    }
    Err(format!(
        "{at_most} connections need {needed} open files, and it may have {} (its service's \
         LimitNOFILE, or fewer PW_CONNECTIONS)",
        limit.rlim_max
    ))
}

#[cfg(not(unix))]
pub(crate) fn allow_files_for(_at_most: usize) -> Result<(), String> {
    Ok(())
}

/// Where a signal's handler says that one came.
#[cfg(unix)]
static TOLD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// **`then` is run once when the process is told to stop**: SIGTERM, which a
/// service manager sends, or SIGINT. Told the same way again, the process ends
/// at once, as it does before this is called: both are what the system does
/// for a signal nothing handles, and nothing is lost by it.
#[cfg(unix)]
pub(crate) fn when_told_to_stop(then: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    use std::os::fd::IntoRawFd;

    /// All a handler may do: say so, by a call that is safe in one.
    extern "C" fn tell(_: libc::c_int) {
        let to = TOLD.load(Ordering::SeqCst);
        // SAFETY: `write` is async-signal-safe, and is given one byte that
        // lives as long as the program.
        unsafe { libc::write(to, b"!".as_ptr().cast(), 1) };
    }

    let (mut told, teller) = std::io::pipe()?;
    std::thread::Builder::new()
        .name("stopping".to_string())
        .spawn(move || {
            if told.read_exact(&mut [0]).is_ok() {
                then();
            }
        })?;
    TOLD.store(teller.into_raw_fd(), Ordering::SeqCst);
    for signal in [libc::SIGTERM, libc::SIGINT] {
        // SAFETY: a zeroed `sigaction` is one with an empty mask, and its
        // handler is set before it is given; the old one is not asked for.
        let failed = unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = tell as extern "C" fn(libc::c_int) as libc::sighandler_t;
            // A wait another thread is in goes on, and the second is the
            // system's.
            action.sa_flags = libc::SA_RESTART | libc::SA_RESETHAND;
            libc::sigaction(signal, &action, std::ptr::null_mut()) != 0
        };
        if failed {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn when_told_to_stop(_then: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    Ok(())
}

/// **The thread that waits for connections, let go of its wait**: by one more,
/// from this process.
pub(crate) fn wake(port: u16) {
    let here = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let _ = TcpStream::connect_timeout(&here, Duration::from_secs(1));
}
