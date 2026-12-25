//! Starting a process that runs plug-in code: an ordinary child, or on Windows in strict mode
//! one inside an AppContainer (`appcontainer.rs`), which only its parent can make.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// What to start. Only a contained process needs `plugin` and `shared`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct Spawn<'a> {
    pub(crate) program: &'a Path,
    pub(crate) args: Vec<OsString>,
    /// The plug-in's file or folder, which a contained process must be let read.
    pub(crate) plugin: &'a Path,
    /// Where in `args` the shared memory and the semaphore are named, with their handles: a
    /// contained process gets the handles, its namespace does not hold the names.
    pub(crate) shared: &'a [(usize, isize)],
}

/// The started process and its pipes.
pub(crate) struct Started {
    pub(crate) process: Process,
    pub(crate) input: Box<dyn Write + Send>,
    pub(crate) output: Box<dyn Read + Send>,
}

/// A process started by [`spawn`].
pub(crate) enum Process {
    Plain(Child),
    #[cfg(windows)]
    Contained(super::contained::Contained),
}

impl Process {
    pub(crate) fn running(&mut self) -> bool {
        match self {
            Process::Plain(child) => matches!(child.try_wait(), Ok(None)),
            #[cfg(windows)]
            Process::Contained(child) => child.running(),
        }
    }

    /// Ends the process, if it has not ended, and waits for it.
    pub(crate) fn end(&mut self) {
        match self {
            Process::Plain(child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            #[cfg(windows)]
            Process::Contained(child) => child.end(),
        }
    }

    /// How the process ended, for an error message ("still running" if it has not).
    pub(crate) fn status(&mut self) -> String {
        match self {
            Process::Plain(child) => match child.try_wait() {
                Ok(Some(status)) => status.to_string(),
                Ok(None) => "still running".to_string(),
                Err(error) => error.to_string(),
            },
            #[cfg(windows)]
            Process::Contained(child) => child.status(),
        }
    }
}

/// Starts `spawn.program` with pipes for its standard input and output and nothing for its
/// errors. In strict mode on Windows it starts inside the AppContainer, or not at all.
pub(crate) fn spawn(spawn: Spawn) -> std::io::Result<Started> {
    #[cfg(windows)]
    if super::restrict::mode() == super::restrict::Mode::Strict {
        return super::contained::spawn(spawn);
    }
    let Spawn {
        program,
        args,
        plugin: _,
        shared: _,
    } = spawn;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    super::hide_console(&mut command);
    let mut child = command.spawn()?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        return Err(std::io::Error::other("no pipes"));
    };
    Ok(Started {
        process: Process::Plain(child),
        input: Box::new(input),
        output: Box::new(output),
    })
}
