//! What the plugin's commands fail with.

/// Every error the plugin's commands return.
#[derive(Debug)]
pub enum Error {
    /// Reading the client or writing to it failed.
    #[non_exhaustive]
    Client(std::io::ErrorKind),
    /// What a restart carried does not read as this build's, as its reader says.
    #[non_exhaustive]
    Carried(fair_base::Foreign),
    /// The checkout of the host a restart carried is gone.
    Gone,
    /// A feed's `--after` is not a list of marks, as its reader says.
    #[non_exhaustive]
    Marks(fair_base::Unparsed),
    /// A host refused a call, the host side failed, or a job's claim or records did not read or write.
    Host(fair_protocol::Error),
    /// The runtime did not read what its hook gave.
    Runtime(fair_agent::AgentError),
    /// A file of the plugin's was not written.
    Os(fair_os::OsError),
}

// The plugin's own words of what failed under it, citing what the protocol's errors cite.
fair_base::error!(Error: <fair_protocol::Error as fair_base::TypedText>::Ref {
    Error::Client(kind) => ["the client stream failed: ", text(kind)],
    Error::Carried(why) => ["the carried state does not read: ", source(why)],
    Error::Gone => ["the carried state does not read: its checkout is gone"],
    Error::Marks(why) => ["`--after` is not a list of job:event pairs: ", source(why)],
    Error::Host(err) => [source(err)],
    Error::Runtime(err) => [source(err)],
    Error::Os(err) => [source(err)],
});

/// Says `why` on this process's error output, for whoever reads it. An error output nobody reads stops nothing.
pub fn warn(why: impl std::fmt::Display) {
    use std::io::Write as _;

    let _ = writeln!(std::io::stderr(), "fairbanks: {why}");
}

impl From<fair_agent::AgentError> for Error {
    fn from(err: fair_agent::AgentError) -> Error {
        Error::Runtime(err)
    }
}

impl From<fair_protocol::Error> for Error {
    fn from(err: fair_protocol::Error) -> Error {
        Error::Host(err)
    }
}

impl From<fair_os::OsError> for Error {
    fn from(err: fair_os::OsError) -> Error {
        Error::Os(err)
    }
}
