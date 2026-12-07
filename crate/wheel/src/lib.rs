//! This crate contains boilerplate that is useful in almost every Rust crate.

use {
    std::{
        collections::HashMap,
        convert::Infallible as Never,
        fmt,
    },
    itertools::Itertools as _,
};
pub use wheel_derive::{
    FromArc,
    IsVerbose,
    bin,
    lib,
    main,
};
#[cfg(feature = "night")] use {
    std::{
        io::prelude::*,
        process::Stdio,
    },
    noisy_float::prelude::*,
    crate::{
        io::Annotate as _,
        process::SyncCommandOutputExt as _,
    },
};
#[cfg(all(feature = "night", feature = "tokio"))] use {
    tokio::{
        io::AsyncWriteExt as _,
        process::Command,
    },
    crate::process::AsyncCommandOutputExt as _,
};

// used in proc macro:
#[doc(hidden)] pub use {
    clap,
    clap_complete,
};
#[cfg(feature = "console-subscriber")] #[doc(hidden)] pub use console_subscriber;
#[cfg(feature = "rocket")] #[doc(hidden)] pub use rocket;
#[cfg(feature = "tokio")] #[doc(hidden)] pub use tokio;

#[cfg(feature = "tokio")] pub mod fs;
#[cfg(feature = "github")] pub mod github;
#[cfg(feature = "gui")] pub mod gui;
pub mod io;
pub mod process;
pub mod traits;

/// Prints the given prompt to stdout, then reads and returns a line from stdin.
#[macro_export] macro_rules! input_sync {
    ($($arg:tt)*) => {{
        use std::io::{
            prelude::*,
            stdin,
            stdout,
        };

        print!($($arg)*);
        $crate::io::Annotate::at_stdout(stdout().flush().and_then(|()| {
            let mut buf = String::default();
            stdin().read_line(&mut buf)?;
            Ok(buf)
        }))
    }};
}

#[cfg(feature = "tokio")]
/// Prints the given prompt to stdout, then reads and returns a line from stdin.
#[macro_export] macro_rules! input_async {
    ($($arg:tt)*) => {{
        let mut stdout = $crate::tokio::io::stdout();
        let buf = format!($($arg)*);
        async {
            $crate::io::Annotate::at_stdout($crate::tokio::io::AsyncWriteExt::write_all(&mut stdout, buf.as_bytes()).await)?;
            $crate::io::Annotate::at_stdout($crate::tokio::io::AsyncWriteExt::flush(&mut stdout).await)?;
            let mut buf = String::default();
            $crate::io::Annotate::at_stdin($crate::tokio::io::AsyncBufReadExt::read_line(&mut $crate::tokio::io::BufReader::new($crate::tokio::io::stdin()), &mut buf).await)?;
            Ok::<_, $crate::io::Error>(buf)
        }.await
    }};
}

/// Prints the given text to stdout, without appending a newline but making sure it's actually displayed
#[macro_export] macro_rules! print_flush_sync {
    ($($arg:tt)*) => {{
        use std::io::{
            prelude::*,
            stdout,
        };

        print!($($arg)*);
        $crate::io::Annotate::at_stdout(stdout().flush())
    }};
}

#[cfg(feature = "tokio")]
/// Prints the given text to stdout, without appending a newline but making sure it's actually displayed
#[macro_export] macro_rules! print_flush_async {
    ($($arg:tt)*) => {{
        let buf = format!($($arg)*);
        async {
            let mut stdout = $crate::tokio::io::stdout();
            $crate::io::Annotate::at_stdout($crate::tokio::io::AsyncWriteExt::write_all(&mut stdout, buf.as_bytes()).await)?;
            $crate::io::Annotate::at_stdout($crate::tokio::io::AsyncWriteExt::flush(&mut stdout).await)
        }.await
    }};
}

/// Members of this trait can be returned from a main function annotated with [`main`].
pub trait MainOutput {
    /// Exits from the program using this value, displaying it and the given command name (usually `CARGO_PKG_NAME`) in case of an error.
    fn exit(self, cmd_name: &'static str, debug: bool) -> !;
}

impl MainOutput for Never {
    fn exit(self, _: &'static str, _: bool) -> ! {
        match self {}
    }
}

impl MainOutput for () {
    fn exit(self, _: &'static str, _: bool) -> ! {
        std::process::exit(0)
    }
}

impl MainOutput for bool {
    fn exit(self, _: &'static str, _: bool) -> ! {
        std::process::exit(if self { 0 } else { 1 })
    }
}

impl MainOutput for i32 {
    fn exit(self, _: &'static str, _: bool) -> ! {
        std::process::exit(self)
    }
}

impl MainOutput for std::process::ExitStatus {
    #[cfg_attr(unix, allow(unused))]
    fn exit(self, cmd_name: &'static str, debug: bool) -> ! {
        #[cfg(unix)] {
            std::process::exit(std::os::unix::process::ExitStatusExt::into_raw(self))
        }
        #[cfg(not(unix))] {
            if let Some(code) = self.code() {
                std::process::exit(code)
            } else {
                self.success().exit(cmd_name, debug)
            }
        }
    }
}

impl<T: MainOutput, E: fmt::Debug + fmt::Display> MainOutput for Result<T, E> {
    fn exit(self, cmd_name: &'static str, debug: bool) -> ! {
        match self {
            Ok(x) => x.exit(cmd_name, debug),
            Err(e) => {
                eprintln!("{cmd_name}: {e}");
                if debug {
                    eprintln!("debug info: {e:?}");
                }
                std::process::exit(1)
            }
        }
    }
}

/// Implement this trait for your `main` arguments to use the `verbose_debug` argument on [`main`].
pub trait IsVerbose {
    /// Returns whether a `--verbose` argument is present.
    fn is_verbose(&self) -> bool;
}

/// Use this trait together with a `custom_exit` argument on [`main`] to customize the behavior of the program when exiting with an error.
pub trait CustomExit {
    /// Exits from the program using this value, displaying it and the given command name (usually `CARGO_PKG_NAME`) in case of an error.
    fn exit(self, cmd_name: &'static str);
}

impl CustomExit for Never {
    fn exit(self, _: &'static str) {
        match self {}
    }
}

impl CustomExit for () {
    fn exit(self, _: &'static str) {}
}

impl<T: CustomExit, E: CustomExit> CustomExit for Result<T, E> {
    fn exit(self, cmd_name: &'static str) {
        match self {
            Ok(x) => x.exit(cmd_name),
            Err(e) => e.exit(cmd_name),
        }
    }
}

/// Converts a [`reqwest::Error`] into a [`std::io::Error`] with an appropriate [`std::io::ErrorKind`].
#[cfg(feature = "reqwest")]
pub fn io_error_from_reqwest(e: reqwest::Error) -> std::io::Error {
    std::io::Error::new(if e.is_timeout() {
        std::io::ErrorKind::TimedOut
    } else {
        std::io::ErrorKind::Other //TODO use an approprriate error kind where possible
    }, e)
}

/// Repeatedly prompts the user until they input a valid choice.
pub fn choose_sync<T>(prompt: &str, mut choices: HashMap<String, T>) -> io::Result<T> {
    let mut label = input_sync!("{prompt} [{}] ", choices.keys().join("/"))?;
    loop {
        if let Some(choice) = choices.remove(label.trim_end_matches(&['\r', '\n'][..])) {
            return Ok(choice)
        }
        label = input_sync!("unrecognized answer, type {}: ", choices.keys().join(" or "))?;
    }
}

#[cfg(feature = "tokio")]
/// Repeatedly prompts the user until they input a valid choice.
pub async fn choose_async<T>(prompt: &str, mut choices: HashMap<String, T>) -> io::Result<T> {
    let mut label = input_async!("{prompt} [{}] ", choices.keys().join("/"))?;
    loop {
        if let Some(choice) = choices.remove(label.trim_end_matches(&['\r', '\n'][..])) {
            return Ok(choice)
        }
        label = input_async!("unrecognized answer, type {}: ", choices.keys().join(" or "))?;
    }
}

/// Repeatedly prompts the user until they answer “yes” or “no”.
pub fn yesno_sync(prompt: &str) -> io::Result<bool> {
    let mut label = input_sync!("{prompt} [y/n] ")?;
    loop {
        match &*label.trim_end_matches(&['\r', '\n'][..]).to_ascii_lowercase() {
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => label = input_sync!("unrecognized answer, type “yes” or “no”: ")?,
        }
    }
}

#[cfg(all(feature = "night", feature = "tokio"))]
/// Report an error to `night`, my personal status monitor system, with a base priority of 29 and a priority delta of 1.
///
/// Only works if called on vendredi as a user who has access to `nightd report` via sudo.
pub async fn night_report(path: &str, extra: Option<&str>) -> process::Result<std::process::Output> {
    let mut cmd = Command::new("sudo");
    cmd.arg("-u").arg("fenhl").arg("/opt/night/bin/nightd").arg("report").arg(path);
    if extra.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn().at_command("sudo -u fenhl /opt/night/bin/nightd report")?;
    if let Some(extra) = extra {
        child.stdin.take().expect("configured above").write_all(extra.as_ref()).await.at_command("sudo -u fenhl /opt/night/bin/nightd report")?;
    }
    child.check("sudo -u fenhl /opt/night/bin/nightd report").await
}

#[cfg(all(feature = "night", feature = "tokio"))]
/// Report an error to `night`, my personal status monitor system.
///
/// Only works if called on vendredi as a user who has access to `nightd report` via sudo.
pub async fn night_report_priority(path: &str, extra: Option<&str>, base_priority: N64, priority_delta: R64) -> process::Result<std::process::Output> {
    let mut cmd = Command::new("sudo");
    cmd.arg("-u").arg("fenhl").arg("/opt/night/bin/nightd").arg("report").arg("--base-priority").arg(base_priority.to_string()).arg("--priority-delta").arg(priority_delta.to_string()).arg(path);
    if extra.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn().at_command("sudo -u fenhl /opt/night/bin/nightd report")?;
    if let Some(extra) = extra {
        child.stdin.take().expect("configured above").write_all(extra.as_ref()).await.at_command("sudo -u fenhl /opt/night/bin/nightd report")?;
    }
    child.check("sudo -u fenhl /opt/night/bin/nightd report").await
}

#[cfg(feature = "night")]
/// Report an error to `night`, my personal status monitor system, with a base priority of 29 and a priority delta of 1.
///
/// Only works if called on vendredi as a user who has access to `nightd report` via sudo.
pub fn night_report_sync(path: &str, extra: Option<&str>) -> process::Result<std::process::Output> {
    let mut cmd = std::process::Command::new("sudo");
    cmd.arg("-u").arg("fenhl").arg("/opt/night/bin/nightd").arg("report").arg(path);
    if extra.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn().at_command("sudo -u fenhl /opt/night/bin/nightd report")?;
    if let Some(extra) = extra {
        child.stdin.take().expect("configured above").write_all(extra.as_ref()).at_command("sudo -u fenhl /opt/night/bin/nightd report")?;
    }
    child.check("sudo -u fenhl /opt/night/bin/nightd report")
}

#[cfg(feature = "night")]
/// Report an error to `night`, my personal status monitor system.
///
/// Only works if called on vendredi as a user who has access to `nightd report` via sudo.
pub fn night_report_priority_sync(path: &str, extra: Option<&str>, base_priority: N64, priority_delta: R64) -> process::Result<std::process::Output> {
    let mut cmd = std::process::Command::new("sudo");
    cmd.arg("-u").arg("fenhl").arg("/opt/night/bin/nightd").arg("report").arg("--base-priority").arg(base_priority.to_string()).arg("--priority-delta").arg(priority_delta.to_string()).arg(path);
    if extra.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn().at_command("sudo -u fenhl /opt/night/bin/nightd report")?;
    if let Some(extra) = extra {
        child.stdin.take().expect("configured above").write_all(extra.as_ref()).at_command("sudo -u fenhl /opt/night/bin/nightd report")?;
    }
    child.check("sudo -u fenhl /opt/night/bin/nightd report")
}
