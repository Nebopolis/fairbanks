//! The host socket. A host serves [`Service`] as JSON lines on its
//! checkout's socket, and [`HostClient`] forwards every call there, so a
//! worker's server, hook and feed work through the same calls as the
//! supervisor's server. A path the host's process holds while it lives,
//! a [`fair_os::HeldPath`], marks the socket file.

use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, Once, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use fair_base::RuntimeDir;
use fair_checkout::Claim;
use fair_form::{Fault, Format, Json, JsonLine, Printout, Raw};
use fair_os::{Disk, Env, LinesOf, ShortPrefix, SocketAt, UserSocket, UserStream};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::calls::{Replies, Request};
use crate::events::FeedItem;
use crate::{Caller, Error, Service, Unread};

/// Exact-match version of the host socket wire protocol and plugin contract.
pub const PROTOCOL_VERSION: u32 = 12;

/// Environment variable pointing an externally orchestrated worker directly at a host Unix socket path.
const HOST_SOCKET_ENV: &str = "FAIRBANKS_HOST_SOCKET";

/// The explicit host Unix socket path from [`HOST_SOCKET_ENV`], when set and non-empty.
#[must_use]
pub fn host_socket_env() -> Option<PathBuf> {
    Env::read::<PathBuf>(HOST_SOCKET_ENV)
        .present()
        .ok()
        .flatten()
        .filter(|path| !path.as_os_str().is_empty())
}

/// How often an open `Request::Feed` handler checks the shutdown flag while waiting for items.
const FEED_STOP_POLL: Duration = Duration::from_millis(50);

/// Environment variable set by `plugin/bin/fairbanks` to declare the plugin's exact protocol version.
pub const PLUGIN_PROTOCOL_ENV: &str = "FAIRBANKS_PLUGIN_PROTOCOL";

/// Environment variable set by `plugin/bin/fairbanks` to its own path, so a process it started can start a new build the same way.
const PLUGIN_LAUNCHER_ENV: &str = "FAIRBANKS_PLUGIN_LAUNCHER";

/// The plugin's launcher that started this process, when one did.
#[must_use]
pub fn plugin_launcher() -> Option<PathBuf> {
    Env::read::<PathBuf>(PLUGIN_LAUNCHER_ENV)
        .present()
        .ok()
        .flatten()
        .filter(|path| !path.as_os_str().is_empty())
}

/// Parsed `FAIRBANKS_PLUGIN_PROTOCOL` value read from the environment.
struct PluginProtocol(Option<u32>);

impl Format for PluginProtocol {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<PluginProtocol, Fault> {
        Ok(PluginProtocol(raw.text()?.trim().parse::<u32>().ok()))
    }
}

/// Verifies `FAIRBANKS_PLUGIN_PROTOCOL` (when set by the plugin shim) matches [`PROTOCOL_VERSION`] exactly.
///
/// # Errors
/// When the environment variable is set to an unparseable value or a protocol version other than [`PROTOCOL_VERSION`].
pub fn check_plugin_protocol() -> Result<(), Error> {
    let found = match Env::read::<PluginProtocol>(PLUGIN_PROTOCOL_ENV).present() {
        Ok(None) => return Ok(()),
        Ok(Some(PluginProtocol(parsed))) => parsed,
        Err(_) => None,
    };
    if found == Some(PROTOCOL_VERSION) {
        return Ok(());
    }
    Err(Error::from(Unread::ProtocolVersion {
        found,
        expected: PROTOCOL_VERSION,
    }))
}

/// A request as a line on the host socket carries it, with its protocol version and the caller its client speaks for.
#[derive(Debug, Serialize, Deserialize)]
struct RequestLine {
    protocol: u32,
    #[serde(default)]
    caller: Caller,
    #[serde(flatten)]
    request: Request,
}

/// The protocol version prefix read before decoding a request's variant so version skew fails cleanly.
#[derive(Deserialize)]
struct RequestVersion {
    #[serde(default)]
    protocol: Option<u32>,
}

/// A decoded incoming socket line, either matching [`PROTOCOL_VERSION`] or rejected for version skew.
enum IncomingRequest {
    Matched(Box<RequestLine>),
    VersionMismatch { found: Option<u32> },
}

impl Format for IncomingRequest {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<IncomingRequest, Fault> {
        let Json(header) = Json::<RequestVersion>::read(raw)?;
        if header.protocol != Some(PROTOCOL_VERSION) {
            return Ok(IncomingRequest::VersionMismatch {
                found: header.protocol,
            });
        }
        let Json(line) = Json::<RequestLine>::read(raw)?;
        Ok(IncomingRequest::Matched(Box::new(line)))
    }
}

/// How long a caller waits for `holds`.
pub const HOLDS_WAIT: Duration = Duration::from_secs(5);

/// The host's Unix socket file name inside `.fairbanks/`.
const SOCKET: &str = "host.sock";

/// The prefix of the folder of the short socket paths.
const SHORT_PREFIX: ShortPrefix = fair_base::fixed!(ShortPrefix, "fairbanks");

/// The end of a host's socket that a process of another session sends its calls through, each as the one caller it speaks for. A call that cannot fail gives its stand-in when the host has gone away, and a feed ends.
#[derive(Clone, Debug)]
pub struct HostClient {
    at: SocketAt,
    timeout: Option<Duration>,
    caller: Caller,
}

/// A claim on a checkout with its host socket bound, which serves the host once it starts. Holding it means no other live host answers on the checkout's socket.
#[derive(Debug)]
pub struct HostLock {
    claim: Arc<Claim>,
    at: SocketAt,
    socket: UserSocket,
}

/// A served host socket. Dropping it stops accepting, removes the socket file and gives up the claim.
#[derive(Debug)]
pub struct HostSocket {
    serving: Arc<Serving>,
}

/// The reply line of a call whose reply is a `T`, its error typed as in the process. A feed replies with one item per line instead.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Reply<T> {
    Ok(T),
    Err(Error),
}

impl<T> From<Result<T, Error>> for Reply<T> {
    fn from(result: Result<T, Error>) -> Reply<T> {
        result.map_or_else(Reply::Err, Reply::Ok)
    }
}

impl<T> Reply<T> {
    fn into_result(self) -> Result<T, Error> {
        match self {
            Reply::Ok(value) => Ok(value),
            Reply::Err(error) => Err(error),
        }
    }
}

/// A call's reply as the socket sends it, written once as its JSON, with whether the call succeeded.
pub(crate) struct ReplyLine {
    succeeded: bool,
    line: Printout,
}

impl ReplyLine {
    /// The reply of a call that gave `result`.
    pub(crate) fn of<T: Serialize>(result: Result<T, Error>) -> ReplyLine {
        let succeeded = result.is_ok();
        match Printout::of(&JsonLine(&Reply::from(result))) {
            Ok(line) => ReplyLine { succeeded, line },
            Err(err) => ReplyLine {
                succeeded: false,
                line: Printout::of(&JsonLine(&Reply::<()>::from(Err(Error::from(err)))))
                    .unwrap_or_else(|_| Printout::empty()),
            },
        }
    }

    /// Whether the call succeeded.
    pub(crate) fn succeeded(&self) -> bool {
        self.succeeded
    }
}

impl HostLock {
    /// Binds the socket of the checkout `claim` is on, which the caller took the claim on; none while another live process owns the socket file. Only the claim's holder touches the socket file, so two sessions never both replace a stale one.
    ///
    /// # Errors
    /// When the runtime folder or the socket cannot be made, or the socket's short path lies in another user's directory.
    pub fn bind(claim: Arc<Claim>) -> Result<Option<HostLock>, Error> {
        let at = HostSocket::at(claim.root());
        let Some(socket) = UserSocket::bind(&at)? else {
            return Ok(None);
        };
        Ok(Some(HostLock { claim, at, socket }))
    }

    /// Binds the host socket at an explicit path `path` while holding `claim`; none while another live process owns the socket file.
    ///
    /// # Errors
    /// When the parent folder or socket cannot be made, or the socket's short path lies in another user's directory.
    pub fn bind_at(claim: Arc<Claim>, path: &Path) -> Result<Option<HostLock>, Error> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            Disk::make_dir(parent)?;
        }
        let at = HostSocket::at_path(path);
        let Some(socket) = UserSocket::bind(&at)? else {
            return Ok(None);
        };
        Ok(Some(HostLock { claim, at, socket }))
    }

    /// The claim it holds, which the host it serves holds too.
    #[must_use]
    pub fn claim(&self) -> Arc<Claim> {
        Arc::clone(&self.claim)
    }

    /// The bound Unix socket path.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn socket_path(&self) -> &Path {
        self.at.path()
    }

    /// Serves `service` on the socket until the returned handle drops, a client finishes the host, or the host ends.
    #[must_use]
    pub fn serve(self, service: Arc<dyn Service>) -> HostSocket {
        let HostLock { claim, at, socket } = self;
        let weak = Arc::downgrade(&service);
        let ends = Arc::clone(&service);
        let serving = Arc::new(Serving {
            at,
            stop: AtomicBool::new(false),
            closing: Once::new(),
            closed: (Mutex::default(), Condvar::new()),
            service: Mutex::new(Some(service)),
            accepting: Mutex::new(None),
            claim: Mutex::new(Some(claim)),
        });
        let accepting = Arc::clone(&serving);
        let mut slot = serving
            .accepting
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // The accept loop owns the socket, so the socket file goes when the loop ends.
        let handle = thread::spawn(move || {
            loop {
                let stream = socket.accept();
                if accepting.stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let service = Weak::clone(&weak);
                let serving = Arc::clone(&accepting);
                thread::spawn(move || handle(&service, &serving, &stream));
            }
        });
        *slot = Some(handle);
        drop(slot);
        let ending = Arc::downgrade(&serving);
        ends.on_end(Box::new(move |finished| {
            if let Some(serving) = ending.upgrade() {
                serving.close(finished);
            }
        }));
        HostSocket { serving }
    }
}

/// What the socket's threads and its handle share.
struct Serving {
    at: SocketAt,
    stop: AtomicBool,
    /// Runs the one close, which every other closer waits for.
    closing: Once,
    /// Signals [`HostSocket::wait_finished`] as either part moves.
    closed: (Mutex<Closed>, Condvar),
    /// Keeps the served `Service` alive until the socket closes; handlers hold only `Weak`.
    service: Mutex<Option<Arc<dyn Service>>>,
    /// The accept loop, which holds the socket until it ends.
    accepting: Mutex<Option<JoinHandle<()>>>,
    /// The claim, held until the socket file is gone.
    claim: Mutex<Option<Arc<Claim>>>,
}

/// How far the socket's close went.
#[derive(Debug, Default)]
struct Closed {
    /// Whether the host's job finished, once [`Serving::close`] completed.
    finished: Option<bool>,
    /// The clients' finishes whose replies are not written yet.
    finishing: usize,
}

/// A client's finish whose reply is not written yet, which [`HostSocket::wait_finished`] waits for.
struct Replying<'s>(&'s Serving);

impl Replying<'_> {
    /// A finish a client asked of `serving`.
    fn to_finish(serving: &Serving) -> Replying<'_> {
        serving.moved(|closed| closed.finishing += 1);
        Replying(serving)
    }
}

impl Drop for Replying<'_> {
    fn drop(&mut self) {
        self.0.moved(|closed| closed.finishing -= 1);
    }
}

impl fmt::Debug for Serving {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Serving")
            .field("at", &self.at)
            .field("stop", &self.stop.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl Serving {
    /// Stops accepting, removes the socket file, releases the service reference, and gives up the claim, of a host whose job `finished` or not. It returns once that is done, whoever began it.
    fn close(&self, finished: bool) {
        self.closing.call_once(|| {
            self.stop.store(true, Ordering::SeqCst);
            // Wakes the accept loop so it sees the stop flag, ends, and removes the socket file; a loop the wake did not reach is not waited for.
            let woke = UserSocket::connect(&self.at).is_ok_and(|stream| stream.is_some());
            let accepting = (self
                .accepting
                .lock()
                .unwrap_or_else(PoisonError::into_inner))
            .take();
            if woke && let Some(accepting) = accepting {
                let _ = accepting.join();
            }
            let service = (self.service.lock().unwrap_or_else(PoisonError::into_inner)).take();
            drop(service);
            let claim = (self.claim.lock().unwrap_or_else(PoisonError::into_inner)).take();
            drop(claim);
        });
        self.moved(|closed| closed.finished = Some(finished || closed.finished == Some(true)));
    }

    /// Moves how far the close went, and wakes [`HostSocket::wait_finished`].
    fn moved(&self, make: impl FnOnce(&mut Closed)) {
        let (closed, notify) = &self.closed;
        make(&mut closed.lock().unwrap_or_else(PoisonError::into_inner));
        notify.notify_all();
    }
}

impl HostSocket {
    /// Where the host socket of the checkout `root` is bound: in its runtime folder when that path fits a socket address, else a short path named by a hash of it.
    fn at(root: &Path) -> SocketAt {
        let root = Disk::real(root);
        SocketAt::of(
            &RuntimeDir::of(&root).path().join(SOCKET),
            &root,
            &SHORT_PREFIX,
        )
    }

    /// A socket bound at an explicit path `path`.
    fn at_path(path: &Path) -> SocketAt {
        let owner_of = path.parent().unwrap_or(path);
        SocketAt::of(path, owner_of, &SHORT_PREFIX)
    }

    /// The bound Unix socket path.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        self.serving.at.path()
    }

    /// Marks on the claim it holds whether its host restarts on a new build, which [`crate::OnDisk::standing`] reads while no host answers; nothing once the socket closed.
    ///
    /// # Errors
    /// When the claim's record cannot be written.
    pub fn mark_restart(&self, restarting: bool) -> Result<(), Error> {
        let held = self
            .serving
            .claim
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match held.as_ref() {
            Some(claim) => Ok(fair_checkout::mark_claim(claim, restarting)?),
            None => Ok(()),
        }
    }

    /// Removes the runtime files that killed processes left in the runtime folder of `root` and among the short socket paths, which it leaves alone while their directory is open to other users.
    pub fn sweep(root: &Path) {
        UserSocket::sweep(&HostSocket::at(root));
    }

    /// True once the socket closed, as a client finished the host or the host ended.
    #[must_use]
    pub fn finished(&self) -> bool {
        self.serving.stop.load(Ordering::SeqCst)
    }

    /// Blocks until the host ended and each client that finished it has its reply; whether its job finished.
    #[must_use]
    pub fn wait_finished(&self) -> bool {
        let (closed, wake) = &self.serving.closed;
        let mut now = closed.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            match *now {
                Closed {
                    finished: Some(finished),
                    finishing: 0,
                } => return finished,
                Closed { .. } => now = wake.wait(now).unwrap_or_else(PoisonError::into_inner),
            }
        }
    }
}

impl Drop for HostSocket {
    fn drop(&mut self) {
        self.serving.close(false);
    }
}

fn handle(service: &Weak<dyn Service>, serving: &Serving, stream: &UserStream) {
    let Ok(Some(line)) = LinesOf::over(stream).next_as::<IncomingRequest>() else {
        return;
    };
    let mut out = stream;
    let RequestLine {
        protocol: _,
        caller,
        request,
    } = match line {
        Ok(IncomingRequest::Matched(line)) => *line,
        Ok(IncomingRequest::VersionMismatch { found }) => {
            let reply = Reply::<()>::Err(Error::from(Unread::ProtocolVersion {
                found,
                expected: PROTOCOL_VERSION,
            }));
            let _ = write_json(&mut out, &reply);
            return;
        }
        Err(fault) => {
            let reply = Reply::<()>::Err(Error::wire(&fault));
            let _ = write_json(&mut out, &reply);
            return;
        }
    };
    if matches!(request, Request::Feed) {
        let Some(svc) = service.upgrade() else {
            return;
        };
        let items = svc.feed(&caller);
        // Drop the strong Service handle before blocking so open feeds never prevent shutdown.
        drop(svc);
        loop {
            if serving.stop.load(Ordering::SeqCst) {
                return;
            }
            match items.recv_timeout(FEED_STOP_POLL) {
                Ok(item) => {
                    // A Unix socket whose peer has closed refuses the write at once.
                    if write_json(&mut out, &item).is_err() {
                        if let Some(svc) = service.upgrade() {
                            svc.feed_closed(&caller, items, Some(item));
                        }
                        return;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }
    let Some(svc) = service.upgrade() else {
        let reply = Reply::<()>::Err(Error::from(crate::Halted::Host));
        let _ = write_json(&mut out, &reply);
        return;
    };
    let finish = matches!(request, Request::Finish(_));
    let _replying = finish.then(|| Replying::to_finish(serving));
    let reply = crate::calls::dispatch(request, svc.as_ref(), &caller);
    drop(svc);
    // Closed before the reply, so the client that finished can start the host again at once,
    // while `wait_finished` wakes only after the reply line is flushed to the client.
    if finish && reply.succeeded() {
        serving.close(true);
    }
    let _ = reply.line.write_to(&mut out);
    let _ = out.flush();
}

/// Writes `value` as one JSON line.
pub(crate) fn write_json<T: Serialize>(out: &mut impl Write, value: &T) -> io::Result<()> {
    Json(value).write_line(out)?;
    out.flush()
}

impl HostClient {
    /// Connects to the host of `root` as `caller`; none when no host runs.
    ///
    /// # Errors
    /// When the socket fails for a reason other than no listener, or another user's process serves it.
    pub(crate) fn connect(root: &Path, caller: Caller) -> Result<Option<HostClient>, Error> {
        let at = HostSocket::at(root);
        Ok(UserSocket::connect(&at)?.map(|_| HostClient {
            at,
            timeout: None,
            caller,
        }))
    }

    /// Connects to a host listening at an explicit Unix socket path `path` as `caller`; none when nothing listens.
    ///
    /// # Errors
    /// When the socket fails for a reason other than no listener, or another user's process serves it.
    pub(crate) fn connect_at(path: &Path, caller: Caller) -> Result<Option<HostClient>, Error> {
        let at = HostSocket::at_path(path);
        Ok(UserSocket::connect(&at)?.map(|_| HostClient {
            at,
            timeout: None,
            caller,
        }))
    }

    /// Returns a clone of this client speaking as `caller`.
    #[must_use]
    pub fn with_caller(&self, caller: Caller) -> HostClient {
        HostClient {
            at: self.at.clone(),
            timeout: self.timeout,
            caller,
        }
    }

    /// Bounds how long each reply may take. Past it, a call fails.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> HostClient {
        self.timeout = Some(timeout);
        self
    }

    fn send(&self, request: Request) -> Result<UserStream, Error> {
        let mut stream =
            UserSocket::connect(&self.at)?.ok_or(Error::from(crate::Halted::Unlistened))?;
        stream.set_read_timeout(self.timeout)?;
        let line = RequestLine {
            protocol: PROTOCOL_VERSION,
            caller: self.caller.clone(),
            request,
        };
        write_json(&mut stream, &line)?;
        Ok(stream)
    }

    /// Sends `request` and gives the outcome of its reply.
    pub(crate) fn exchange<O: Replies>(&self, request: Request) -> O {
        O::from_reply(self.reply(request))
    }

    fn reply<T: DeserializeOwned>(&self, request: Request) -> Result<T, Error> {
        let stream = self.send(request)?;
        match LinesOf::over(stream).next_as::<Json<Reply<T>>>()? {
            None => Err(Error::from(crate::Halted::Closed)),
            Some(Ok(Json(reply))) => reply.into_result(),
            Some(Err(fault)) => Err(Error::wire(&fault)),
        }
    }

    /// What the caller's feed carries.
    pub(crate) fn feed(&self) -> Receiver<FeedItem> {
        let (tx, rx) = mpsc::channel();
        let Ok(stream) = self.send(Request::Feed) else {
            return rx;
        };
        let _ = stream.set_read_timeout(None);
        thread::spawn(move || {
            let mut lines = LinesOf::over(stream);
            while let Ok(Some(Ok(Json(item)))) = lines.next_as::<Json<FeedItem>>() {
                if tx.send(item).is_err() {
                    break;
                }
            }
        });
        rx
    }
}

#[cfg(test)]
#[cfg(feature = "fake")]
mod served {
    use super::*;
    use crate::FakeService;
    use crate::calls::{self, Connection, HostCall as _};
    use crate::views::Brief;
    use fair_agent::SessionId;

    fn client(root: &Path, session_id: &str) -> Connection {
        let caller = Caller::worker(&session_id.parse::<SessionId>().unwrap());
        Connection::Socket(HostClient::connect(root, caller).unwrap().unwrap())
    }

    /// The claim a supervisor session takes on `root` before it binds the socket.
    fn claim(root: &Path) -> Arc<Claim> {
        Arc::new(fair_checkout::take_claim(root).unwrap().unwrap())
    }

    #[test]
    fn a_client_reaches_the_service_through_the_socket() {
        let scratch = fair_os::Scratch::new().unwrap();
        let root = scratch.path();
        let fake = Arc::new(FakeService::default());
        let _socket = HostLock::bind(claim(root))
            .unwrap()
            .unwrap()
            .serve(fake.clone());
        let holds = calls::Holds {}.on(&client(root, FakeService::WORKER));
        assert_eq!(holds.answered(), Some(true));
        let worker = client(root, FakeService::WORKER);
        let Brief::Task(brief) = calls::Brief {}.on(&worker).unwrap() else {
            panic!("expected task brief");
        };
        assert_eq!(brief.task.to_string(), "do the task");
        let submit = calls::Submit {
            summary: Json::read_bytes(b"\"finished\"").unwrap().0,
            ..calls::Submit::default()
        };
        submit.on(&worker).unwrap();
        calls::Pause {}.on(&worker).answered().unwrap();
        assert!(
            calls::Status {}
                .on(&worker)
                .answered()
                .unwrap()
                .slot
                .paused()
        );
        assert_eq!(fake.calls(), ["brief", "submit finished", "pause"]);
    }

    #[test]
    fn a_clients_finish_stops_the_socket_and_frees_the_claim() {
        let scratch = fair_os::Scratch::new().unwrap();
        let root = scratch.path();
        let fake = Arc::new(FakeService::default());
        let socket = HostLock::bind(claim(root))
            .unwrap()
            .unwrap()
            .serve(fake.clone());
        assert!(
            calls::Finish {
                design: fair_project::DesignAtFinish::Merge,
            }
            .on(&client(root, "sup"))
            .is_ok()
        );
        assert!(socket.finished());
        assert!(
            HostClient::connect(root, Caller::default())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn socket_refuses_missing_or_mismatched_protocol_version() {
        let scratch = fair_os::Scratch::new().unwrap();
        let root = scratch.path();
        let fake = Arc::new(FakeService::default());
        let _socket = HostLock::bind(claim(root)).unwrap().unwrap().serve(fake);

        let future = PROTOCOL_VERSION + 1;
        for (raw, expected_found) in [
            ("{\"op\":\"status\"}\n".to_owned(), None),
            (
                format!("{{\"protocol\":{future},\"op\":\"future_call\"}}\n"),
                Some(future),
            ),
        ] {
            let mut stream = UserSocket::connect(&HostSocket::at(root))
                .unwrap()
                .expect("socket listening");
            stream.write_all(raw.as_bytes()).unwrap();
            stream.flush().unwrap();
            let reply = LinesOf::over(stream)
                .next_as::<Json<Reply<()>>>()
                .unwrap()
                .expect("reply line")
                .expect("valid reply json")
                .0;
            let Err(Error::Invalid(Unread::ProtocolVersion { found, expected })) =
                reply.into_result()
            else {
                panic!("expected protocol version mismatch for {raw}");
            };
            assert_eq!(found, expected_found);
            assert_eq!(expected, PROTOCOL_VERSION);
        }
    }

    #[test]
    fn open_feed_client_does_not_pin_service_across_socket_shutdown() {
        let scratch = fair_os::Scratch::new().unwrap();
        let root = scratch.path();
        let fake = Arc::new(FakeService::default());
        let (_tx, rx) = mpsc::channel();
        let (closed_tx, _closed_rx) = mpsc::channel();
        let connected_rx = fake.notify_feed_connected();
        fake.hold_feed(rx, closed_tx);
        let weak = Arc::downgrade(&fake);

        let socket = HostLock::bind(claim(root))
            .unwrap()
            .unwrap()
            .serve(fake.clone());
        let feed_client = client(root, FakeService::WORKER);
        let feed_rx = feed_client.feed();

        // Wait deterministically until the feed handler has called Service::feed().
        connected_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("feed handler connected");
        drop(fake);
        assert!(weak.upgrade().is_some());

        drop(socket);
        // Dropping the socket must release the Service Arc without waiting on the feed client.
        assert!(weak.upgrade().is_none());
        assert!(
            feed_rx.recv_timeout(Duration::from_secs(1)).is_err(),
            "feed stream should close after host socket drops"
        );
    }

    #[test]
    fn bind_at_and_connect_at_roundtrip_external_slot_calls() {
        let scratch = fair_os::Scratch::new().unwrap();
        let root = scratch.path();
        let sock_path = scratch.path().join("custom/fair.sock");
        let fake = Arc::new(FakeService::default());
        fake.set_mode(crate::HostMode::External);
        let slot: crate::SlotId = "s0".parse().unwrap();
        fake.set_open_slots(vec![crate::views::OpenSlot {
            slot,
            kind: crate::views::SlotKind::Task,
            tile: None,
            model: fair_carry::Model::of(None, Some(fair_base::Tier::STANDARD)),
            access: fair_agent::Access::EditsWorktree,
            tools: vec!["brief".to_owned(), "submit".to_owned()],
            worktree: root.join(".fairbanks/clones/s0"),
            project_instructions: true,
            kept: false,
        }]);
        let lock = HostLock::bind_at(claim(root), &sock_path)
            .unwrap()
            .expect("bind_at lock");
        assert_eq!(lock.socket_path(), sock_path);
        let socket = lock.serve(fake.clone());
        assert_eq!(socket.socket_path(), sock_path);

        let conn = Connection::Socket(
            HostClient::connect_at(&sock_path, Caller::default())
                .unwrap()
                .expect("connect_at client"),
        );
        let poll = calls::Poll::default().on(&conn).unwrap();
        assert_eq!(poll.open_slots.len(), 1);
        assert_eq!(poll.open_slots[0].slot, slot);
        let bound = calls::Bind {
            slot,
            worker: None,
            include_brief: false,
        }
        .on(&conn)
        .unwrap();
        assert_eq!(bound.slot, slot);
        assert!(bound.brief.is_none());

        let worker_conn = conn.with_caller(Caller::worker(&bound.worker));
        assert_eq!(calls::Holds {}.on(&worker_conn).answered(), Some(true));
        calls::Unbind {
            worker: bound.worker,
            keep_edits: true,
            reason: None,
        }
        .on(&conn)
        .unwrap();
        assert!(fake.calls().iter().any(|c| c.starts_with("unbind ")));
    }

    #[test]
    fn host_socket_env_uses_standing_at_without_hijacking_other_checkouts() {
        let mark = "FAIR_TEST_HOST_SOCKET_CHILD";
        if let Some(fair_form::Whole(expected)) =
            Env::read::<fair_form::Whole>(mark).present().unwrap()
        {
            let env_path = host_socket_env().expect("FAIRBANKS_HOST_SOCKET set");
            assert_eq!(env_path, Path::new(&expected));
            // `OnDisk::standing` for an unrelated checkout must NOT be hijacked by the env var.
            assert!(
                crate::OnDisk
                    .standing(Path::new("/nonexistent/checkout"), Caller::default())
                    .client()
                    .unwrap()
                    .is_none()
            );
            // Explicit `OnDisk::standing_at` reaches the env socket cleanly.
            let client = crate::OnDisk
                .standing_at(&env_path, Caller::default())
                .client()
                .unwrap()
                .expect("connected via standing_at");
            let status = calls::Status {}
                .on(&Connection::Socket(client))
                .answered()
                .expect("status over env socket");
            assert_eq!(status.mode, crate::HostMode::External);
            return;
        }
        let scratch = fair_os::Scratch::new().unwrap();
        let root = scratch.path();
        let sock_path = scratch.path().join("env/fair.sock");
        let fake = Arc::new(FakeService::default());
        fake.set_mode(crate::HostMode::External);
        let _socket = HostLock::bind_at(claim(root), &sock_path)
            .unwrap()
            .expect("bind_at")
            .serve(fake);
        let exe = fair_os::Program::this().unwrap();
        let mut cmd = std::process::Command::new(exe.path());
        cmd.args([
            "--exact",
            "socket::served::host_socket_env_uses_standing_at_without_hijacking_other_checkouts",
            "--nocapture",
        ])
        .env(mark, sock_path.as_os_str())
        .env(HOST_SOCKET_ENV, sock_path.as_os_str());
        let end = fair_os::Runner::wait(
            &fair_os::Processes,
            fair_os::Run::new(cmd, Duration::from_secs(30)),
        )
        .unwrap();
        assert!(end.by().verdict().passed(), "{end}");
    }

    #[test]
    fn connect_via_symlinked_deep_checkout_reaches_short_socket() {
        let scratch = fair_os::Scratch::new().unwrap();
        let real_root = scratch.path().join("r".repeat(60)).join("c".repeat(60));
        Disk::make_dir(&real_root).unwrap();
        let link_root = scratch.path().join("l".repeat(60)).join("s".repeat(60));
        Disk::make_dir(link_root.parent().unwrap()).unwrap();
        Disk::link(&link_root, &real_root).unwrap();

        let fake = Arc::new(FakeService::default());
        let _socket = HostLock::bind(claim(&real_root))
            .unwrap()
            .unwrap()
            .serve(fake);
        let caller = Caller::worker(&FakeService::WORKER.parse::<SessionId>().unwrap());
        let client = HostClient::connect(&link_root, caller)
            .unwrap()
            .expect("client connected through symlinked deep root");
        assert_eq!(
            calls::Holds {}.on(&Connection::Socket(client)).answered(),
            Some(true)
        );
    }
}
