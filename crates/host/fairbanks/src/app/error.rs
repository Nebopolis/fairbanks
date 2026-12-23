//! What a command fails with: the job's error, in the protocol's words, or the plugin's.

use std::io;

/// What a command fails with: the job's error, which the host's edge words as the protocol's, or the plugin's.
#[derive(Debug)]
pub(crate) enum Error {
    /// The host, or a command that needs none, failed.
    Host(fair_host::Error),
    /// The plugin failed.
    Plugin(fair_mcp::Error),
    /// The `check` command's words did not read as a check call.
    Call(fair_run::CallUnread),
    /// The command failed or had nothing to work on, in its own words.
    Said(fair_base::Foreign),
}

// The host's or the plugin's words, passed on.
fair_base::error!(Error: fair_lang::FindingCites {
    Error::Host(err) => [source(err)],
    Error::Plugin(err) => [source(err)],
    Error::Call(err) => [source(err)],
    Error::Said(why) => [source(why)],
});

impl From<fair_run::CallUnread> for Error {
    fn from(err: fair_run::CallUnread) -> Error {
        Error::Call(err)
    }
}

impl From<fair_host::Error> for Error {
    fn from(err: fair_host::Error) -> Error {
        Error::Host(err)
    }
}

impl From<fair_mcp::Error> for Error {
    fn from(err: fair_mcp::Error) -> Error {
        Error::Plugin(err)
    }
}

/// A design folder or its repository that does not read is the host's error, which its edge words.
impl From<fair_project::ProjectError> for Error {
    fn from(err: fair_project::ProjectError) -> Error {
        Error::Host(err.into())
    }
}

/// What the operating system did not do is the host's error, which its edge words.
impl From<fair_os::OsError> for Error {
    fn from(err: fair_os::OsError) -> Error {
        Error::Host(err.into())
    }
}

/// The operating system's failure is the host's error, by its kind; an error made with words of its own keeps them.
impl From<io::Error> for Error {
    fn from(err: io::Error) -> Error {
        if err.get_ref().is_some() {
            Error::Said(fair_base::Foreign::new(err))
        } else {
            Error::Host(fair_protocol::Error::from(err).into())
        }
    }
}
