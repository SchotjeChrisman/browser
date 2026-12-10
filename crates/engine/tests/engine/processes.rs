//! Finds and kills the helper processes WebKit starts below this test, by reading /proc.

use std::collections::HashMap;
use std::process::Command;

pub const WEB_PROCESS: &str = "WPEWebProcess";
/// The kernel keeps 15 characters of a process name, enough to tell WebKit's helpers apart.
const WEBKIT_PREFIX: &str = "WPE";
const ZOMBIE: &str = "Z";

#[derive(Debug, Clone)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    parent: u32,
    state: String,
}

/// WebKit's running helpers that descend from this process, so another WPE browser on the
/// same machine is left alone.
pub fn webkit_helpers() -> Vec<Process> {
    let processes: HashMap<u32, Process> = all_processes()
        .into_iter()
        .map(|process| (process.pid, process))
        .collect();
    let descends_from_this_test = |process: &Process| {
        let mut ancestor = process.parent;
        while let Some(parent) = processes.get(&ancestor) {
            if parent.pid == std::process::id() {
                return true;
            }
            ancestor = parent.parent;
        }
        false
    };
    processes
        .values()
        .filter(|process| process.name.starts_with(WEBKIT_PREFIX) && process.state != ZOMBIE)
        .filter(|process| descends_from_this_test(process))
        .cloned()
        .collect()
}

pub fn kill(process: &Process) {
    let status = Command::new("kill")
        .args(["-KILL", &process.pid.to_string()])
        .status();
    assert!(
        status.is_ok_and(|status| status.success()),
        "kill of {process:?} failed"
    );
}

fn all_processes() -> Vec<Process> {
    let entries = std::fs::read_dir("/proc").expect("/proc lists the processes");
    let stat_files = entries.flatten().map(|entry| entry.path().join("stat"));
    stat_files
        .filter_map(|file| parse_stat(&std::fs::read_to_string(file).ok()?))
        .collect()
}

/// A stat line reads "pid (name) state parent ..."; the name may itself hold spaces and brackets.
fn parse_stat(stat: &str) -> Option<Process> {
    let (pid, rest) = stat.split_once(" (")?;
    let (name, rest) = rest.rsplit_once(") ")?;
    let mut fields = rest.split(' ');
    Some(Process {
        pid: pid.parse().ok()?,
        name: name.to_owned(),
        state: fields.next()?.to_owned(),
        parent: fields.next()?.parse().ok()?,
    })
}
