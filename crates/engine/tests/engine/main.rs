//! Runs the engine against local fixture pages on WPE's headless display: no compositor, no
//! window. One process can start one engine, so the scenarios share it and run in order
//! instead of as separate tests.
//!
//! Run: scripts/dev.sh cargo test -p browser-engine --test engine
//! One scenario: append `-- <part of its name>`.

mod fixture_server;
mod probe;
mod processes;
mod scenarios;
mod tls_server;

use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use probe::Probe;
use scenarios::SCENARIOS;

fn main() -> ExitCode {
    let name_filter = std::env::args().nth(1).unwrap_or_default();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture");
    let work_directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("engine-test");
    // Left from the run before; a first run has nothing to remove.
    let _ = std::fs::remove_dir_all(&work_directory);
    std::fs::create_dir_all(work_directory.join("scratch")).expect("the work folder can be made");

    let mut probe = Probe::start(&fixtures, &work_directory);
    let mut failure_count = 0;
    for scenario in SCENARIOS
        .iter()
        .filter(|scenario| scenario.name.contains(&name_filter))
    {
        let started = Instant::now();
        let outcome = (scenario.run)(&mut probe);
        probe.close_all();
        let seconds = started.elapsed().as_secs_f32();
        match outcome {
            Ok(()) => println!("ok   {} ({seconds:.1} s)", scenario.name),
            Err(failure) => {
                failure_count += 1;
                println!("FAIL {} ({seconds:.1} s): {failure}", scenario.name);
            }
        }
    }
    println!("{failure_count} scenario(s) failed");
    if failure_count == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
