//! Runs commands, each in a process group of its own, so that a command can be stopped together with
//! all the processes below it. A signal from the terminal does not reach such a group, so the signals
//! that end this program stop the groups too.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

struct State {
    /// The process groups of the running commands.
    groups: Vec<u32>,
    /// The signal that stopped this program.
    signal: Option<i32>,
}

static STATE: Mutex<State> = Mutex::new(State {
    groups: Vec::new(),
    signal: None,
});

/// From now on, an interrupt, SIGTERM or SIGHUP kills all running commands and makes every `run` fail.
/// A signal that is ignored, as SIGHUP under `nohup`, stays so.
pub fn stop_on_signals() -> io::Result<()> {
    let signals = [SIGINT, SIGTERM, SIGHUP].into_iter();
    let mut signals = Signals::new(signals.filter(|&signal| !is_ignored(signal)))?;
    thread::spawn(move || {
        for signal in signals.forever() {
            let mut state = STATE.lock().unwrap();
            state.signal = Some(signal);
            state.groups.iter().for_each(|&group| kill_group(group));
        }
    });
    Ok(())
}

/// The signal that stopped the commands, if any.
pub fn stopped_by() -> Option<i32> {
    STATE.lock().unwrap().signal
}

/// Runs `command` to its end and returns its output. The flag says whether it was killed because it
/// was still running after `timeout`.
pub fn run(command: &mut Command, timeout: Duration) -> io::Result<(Output, bool)> {
    let stopped = || io::Error::other("stopped by a signal");

    // The lock is held while starting, so that a signal cannot miss the new process.
    let mut state = STATE.lock().unwrap();
    if state.signal.is_some() {
        return Err(stopped());
    }
    let child = command.stdin(Stdio::null()).process_group(0).spawn()?;
    let group = child.id();
    state.groups.push(group);
    drop(state);

    let (done, waiting) = channel::<()>();
    let timer = thread::spawn(move || {
        let expired = waiting.recv_timeout(timeout) == Err(RecvTimeoutError::Timeout);
        if expired {
            kill_group(group);
        }
        expired
    });
    let output = child.wait_with_output();
    drop(done);
    let expired = timer.join().unwrap();

    let mut state = STATE.lock().unwrap();
    state.groups.retain(|&running| running != group);
    if state.signal.is_some() {
        return Err(stopped());
    }
    Ok((output?, expired))
}

fn kill_group(group: u32) {
    // SAFETY: `killpg` has no memory effects. It fails if the group has already ended.
    unsafe { libc::killpg(group as libc::pid_t, libc::SIGKILL) };
}

fn is_ignored(signal: i32) -> bool {
    // SAFETY: without a new action, `sigaction` only writes the current one to `current`, for which
    // all zeroes is a valid value.
    unsafe {
        let mut current: libc::sigaction = std::mem::zeroed();
        libc::sigaction(signal, std::ptr::null(), &mut current);
        current.sa_sigaction == libc::SIG_IGN
    }
}
